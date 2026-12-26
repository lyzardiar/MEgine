use me_gpu::wgpu::naga::{Expression, Literal, front::wgsl};

const FORWARD: &str = include_str!("../src/shaders/pbr_forward.wgsl");

fn evaluate(function: &str, inputs: &str, output: &str) -> f32 {
    // Evaluate the actual arithmetic from the shader using WGSL constant expressions.
    let (_, declaration) = FORWARD.split_once(&format!("fn {function}(")).expect("shader function exists");
    let (_, body) = declaration.split_once('{').expect("function body starts");
    let (body, _) = body.split_once('}').expect("straight-line function body ends");
    let body = body.replace("let ", "const ").replace("return ", "const result = ");
    let (constants, _) = FORWARD.split_once("\n\n").expect("shader constants precede bindings");
    let module = wgsl::parse_str(&format!("{constants}\n{inputs}\n{body}\nconst probe: f32 = {output};")).expect("parse shader arithmetic");
    let probe = module.constants.iter().find(|(_, constant)| constant.name.as_deref() == Some("probe")).expect("probe constant exists").1;
    match &module.global_expressions[probe.init] {
        Expression::Literal(Literal::F32(value)) => *value,
        other => panic!("expected a scalar f32 constant, got {other:?}"),
    }
}

fn ggx(roughness: f32, n_dot_h: f32, min_alpha: f32) -> f32 {
    evaluate("distribution_ggx", &format!("const roughness: f32 = {roughness:?};\nconst n_dot_h: f32 = {n_dot_h:?};\nconst min_alpha: f32 = {min_alpha:?};"), "result")
}

#[test]
fn ggx_lobe_stays_finite_and_sharp_at_low_roughness() {
    let roughness = 0.045_f32;
    for cosine in [0.0_f32, 0.9, 1.0_f32.next_down(), 1.0] {
        let a2 = f64::from(roughness).powi(4);
        let d = 1.0 + (a2 - 1.0) * f64::from(cosine).powi(2);
        let expected = a2 / (std::f64::consts::PI * d * d);
        let actual = f64::from(ggx(roughness, cosine, 0.0));
        assert!((actual / expected - 1.0).abs() < 1e-5, "N·H={cosine}: expected {expected}, got {actual}");
    }
    let peak = ggx(roughness, 1.0, 0.0);
    assert!(peak > ggx(0.1, 1.0, 0.0) && peak > ggx(0.2, 1.0, 0.0));
    assert_eq!(ggx(roughness, 1.0_f32.next_up(), 0.0), peak);
    assert_eq!(ggx(roughness, -f32::EPSILON, 0.0), ggx(roughness, 0.0, 0.0));
}

#[test]
fn ggx_lobe_tracks_the_screen_footprint_when_undersampled() {
    let footprint = |normal_dx: f32, normal_dy: f32, view_dx: f32, view_dy: f32| {
        let inputs = format!(
            "const normal_dx = vec3<f32>({normal_dx:?}, 0.0, 0.0);
             const normal_dy = vec3<f32>(0.0, {normal_dy:?}, 0.0);
             const view_dx = vec3<f32>({view_dx:?}, 0.0, 0.0);
             const view_dy = vec3<f32>(0.0, {view_dy:?}, 0.0);"
        );
        evaluate("min_direct_ggx_alpha", &inputs, "result")
    };

    let roughness = 0.045_f32;
    let peak = ggx(roughness, 1.0, 0.0);
    assert_eq!(ggx(roughness, 1.0, footprint(0.0, 0.0, 0.001, 0.0)), peak);

    let half_pixel_cosine = 0.01_f32.cos();
    assert!(peak > 100.0 * ggx(roughness, half_pixel_cosine, 0.0));
    for min_alpha in [footprint(0.02, 0.0, 0.0, 0.0), footprint(0.0, 0.02, 0.0, 0.0), footprint(0.0, 0.0, 0.04, 0.0), footprint(0.0, 0.0, 0.0, 0.04)] {
        let filtered_peak = ggx(roughness, 1.0, min_alpha);
        assert!(filtered_peak < 0.03 * peak);
        assert!(filtered_peak < 3.0 * ggx(roughness, half_pixel_cosine, min_alpha));
    }

    let capped_alpha = footprint(1.0, 1.0, 1.0, 1.0);
    for roughness in [0.2, 0.35, 0.6, 1.0] {
        for cosine in [0.9, 1.0_f32.next_down(), 1.0] {
            assert_eq!(ggx(roughness, cosine, capped_alpha), ggx(roughness, cosine, 0.0));
        }
    }
}

#[test]
fn ibl_lods_keep_specular_below_diffuse_irradiance() {
    let lod = |roughness: f32, mips: u32, channel: &str| evaluate("environment_mips", &format!("const roughness: f32 = {roughness:?};\nconst mip_count: u32 = {mips}u;"), channel);
    for (mips, specular, diffuse) in [(1, 0.0, 0.0), (4, 3.0, 3.0), (7, 6.0, 6.0), (8, 6.0, 7.0), (11, 6.0, 7.0)] {
        assert_eq!(lod(1.0, mips, "result.x"), specular);
        assert_eq!(lod(1.0, mips, "result.y"), diffuse);
    }
    assert_eq!(lod(0.0, 11, "result.x"), 0.0);
    assert!(lod(0.99, 11, "result.x") < 6.0);
}

#[test]
fn pbr_radiance_fits_the_half_float_target() {
    let inputs = "const lit = vec3<f32>(194061.0, -200000.0, 120.0);";
    assert_eq!(evaluate("clamp_hdr_output", inputs, "result.x"), 65504.0);
    assert_eq!(evaluate("clamp_hdr_output", inputs, "result.y"), -65504.0);
    assert_eq!(evaluate("clamp_hdr_output", inputs, "result.z"), 120.0);
}
