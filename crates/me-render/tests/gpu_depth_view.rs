use me_base::{Mat4, Vec3};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_render::{DebugViewMode, ExtractedCamera, ExtractedScene, FrameTarget, SceneRenderer};

#[test]
fn depth_view_wgsl_validates_forward_and_display_stages() {
    use me_gpu::wgpu::naga::{front::wgsl, valid::{Capabilities, ValidationFlags, Validator}};
    let forward_compare = concat!(
        include_str!("../src/shaders/pbr_forward.wgsl"), "\n", include_str!("../src/shaders/skin_palette.wgsl"), "\n",
        include_str!("../src/shaders/pbr_point_shadow_compare.wgsl"),
    );
    let forward_gather = concat!(
        include_str!("../src/shaders/pbr_forward.wgsl"), "\n", include_str!("../src/shaders/skin_palette.wgsl"), "\n",
        include_str!("../src/shaders/pbr_point_shadow_gather.wgsl"),
    );
    for (label, source) in [
        ("forward compare", forward_compare),
        ("forward gather", forward_gather),
        ("tonemap", include_str!("../src/shaders/tonemap_agx.wgsl")),
        ("post", include_str!("../src/shaders/post_bloom_ssao.wgsl")),
    ] {
        let module = wgsl::parse_str(source).unwrap_or_else(|err| panic!("parse {label} WGSL: {err:?}"));
        Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module).unwrap_or_else(|err| panic!("validate {label} WGSL: {err:?}"));
    }
}

#[test]
fn depth_view_gpu_pixels_measure_axial_scene_units_in_both_projections() {
    const SIZE: u32 = 96;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let output = OffscreenCaptureTarget::new(&gpu, SIZE, SIZE);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let capture = |renderer: &mut SceneRenderer, scene: &ExtractedScene| {
        let target = FrameTarget { color: &output.view, depth: None, size: [SIZE; 2], format: output.format };
        renderer.render_urp_with_debug(scene, target, None);
        output.readback_rgba8(&gpu).expect("readable final output")
    };
    let check = |pixels: &[u8], x: u32, y: u32, gray: u8| {
        let index = (4 * (y * SIZE + x)) as usize;
        let pixel = &pixels[index..index + 4];
        assert!(pixel[..3].iter().all(|c| c.abs_diff(gray) <= 2) && pixel[3] == 255,
            "pixel ({x}, {y}) {pixel:?}, expected opaque gray {gray}");
    };

    let eye = Vec3::new(7.0, -3.0, 11.0);
    let mut scene = ExtractedScene::material_preview(None, 1.0);
    let mut slab = scene.draws[0].clone();
    slab.mesh_id = 0; // Unit cube, with its front face at local Z = +0.5.
    slab.dynamic_occlusion = false;
    scene.env.exposure_ev = 4.0;
    scene.env.fog_enabled = true;
    scene.env.fog_density = 0.15;
    scene.env.bloom_enabled = true;
    scene.env.ssao_enabled = true;

    for (ortho, near, far) in [(false, 0.01, 20_000.0), (false, 0.8, 80.0), (true, 0.0, 0.0)] {
        scene.camera = if ortho {
            ExtractedCamera::from_pose_ortho(eye, Vec3::NEG_X, Vec3::Y, 4.0, 1.0)
        } else {
            ExtractedCamera::from_pose_perspective(eye, Vec3::NEG_X, Vec3::Y, 90.0, 1.0, near, far)
        };
        let pose = scene.camera.view.inverse();
        let place = |x: f32, y: f32, depth: f32| {
            let extent = if ortho { 4.0 } else { depth }; // 90-degree vertical FOV, square target.
            let model = pose * Mat4::from_translation(Vec3::new(x * extent, y * extent, -depth - 0.1))
                * Mat4::from_scale(Vec3::new(0.42 * extent, 0.56 * extent, 0.2));
            me_render::ExtractedMeshDraw { model, ..slab.clone() }
        };
        scene.draws = vec![place(-0.6, 0.0, 2.0), place(0.0, 0.0, 10.0), place(0.6, 0.0, 20.0)];
        if ortho { scene.draws.push(place(0.0, 0.65, -10.0)); }
        let mut glass = place(0.0, 0.0, 3.0);
        glass.render_flags[3] = 1.0;
        glass.base_color[3] = 0.7;
        let mut cutout = place(0.6, 0.0, 4.0);
        cutout.tex_extra[2] = 0.5;
        cutout.base_color[3] = 0.0;
        scene.draws.extend([glass, cutout]);

        scene.debug_mode = DebugViewMode::Lit;
        let lit = capture(&mut renderer, &scene);
        scene.debug_mode = DebugViewMode::Depth;
        let pixels = capture(&mut renderer, &scene);
        check(&pixels, 19, 48, 71);   // 2 units: ~27.8% gray.
        check(&pixels, 48, 48, 128);  // 10 units, through non-depth-writing glass.
        check(&pixels, 77, 48, 191);  // 20 units, through an alpha-cutout hole.
        check(&pixels, 83, 55, 191);  // Same front plane, farther from the center ray.
        check(&pixels, 3, 3, 255);    // Untouched depth, independent of sky and fog.
        if ortho { check(&pixels, 48, 17, 43); }
        scene.debug_mode = DebugViewMode::Lit;
        assert_eq!(capture(&mut renderer, &scene), lit, "leaving Depth changed the lit result");
    }
}
