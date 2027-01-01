//! Offscreen GPU verification for Wave 9 C-batch 3D rendering:
//! Clustered Forward Lighting (>256 lights), Advanced PBR (Clearcoat/Subsurface/Anisotropy),
//! TAA + Temporal Upscaling (0.75x render scale), SSR, and Volumetric Fog.

use me_app::{App, CorePlugin};
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, WorldTransform};
use me_gpu::{wgpu, GpuDevice, GpuDeviceConfig};
use me_render::{
    AdvancedPbr3D, AntiAliasingMode, Camera3D, CameraClearFlags, DirectionalLight, ExtractedScene,
    MeshRenderer, PointLight, RenderPlugin, SceneEnvironment, SceneRenderer, SsrSettings,
    VolumetricFogSettings,
};

const W: u32 = 320;
const H: u32 = 180;

fn mean_diff(a: &[u8], b: &[u8]) -> f32 {
    region_mean_diff(a, b, 0, 0, W, H)
}

fn region_mean_diff(a: &[u8], b: &[u8], x0: u32, y0: u32, x1: u32, y1: u32) -> f32 {
    let mut sum = 0u64;
    let mut n = 0u64;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * W + x) * 4) as usize;
            sum += a[i].abs_diff(b[i]) as u64
                + a[i + 1].abs_diff(b[i + 1]) as u64
                + a[i + 2].abs_diff(b[i + 2]) as u64;
            n += 3;
        }
    }
    if n == 0 { 0.0 } else { (sum as f64 / n as f64) as f32 }
}

fn mean_luma(rgba: &[u8]) -> f32 {
    let mut sum = 0.0f64;
    let n = (rgba.len() / 4).max(1) as f64;
    for p in rgba.chunks_exact(4) {
        sum += 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64;
    }
    (sum / n) as f32
}

fn build_wave9_scene(extra_lights: usize, adv_pbr: Option<AdvancedPbr3D>) -> ExtractedScene {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    app.world.spawn((
        Camera3D {
            clear_flags: CameraClearFlags::Skybox,
            clear_color: [0.08, 0.12, 0.18, 1.0],
            fov_y_degrees: 50.0,
            near: 0.1,
            far: 120.0,
            ..Default::default()
        },
        LocalTransform::from_trs(Vec3::new(0.0, 2.2, 6.2), Quat::from_rotation_x(-0.26), Vec3::ONE),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        DirectionalLight { intensity: 3.0, ..Default::default() },
        LocalTransform::from_trs(Vec3::ZERO, Quat::from_rotation_x(-0.55) * Quat::from_rotation_y(0.45), Vec3::ONE),
        WorldTransform::IDENTITY,
    ));
    // Smooth dark reflective floor for SSR
    app.world.spawn((
        MeshRenderer { mesh_id: 2, base_color: [0.18, 0.20, 0.24, 1.0], roughness: 0.08, metallic: 0.85, ..Default::default() },
        LocalTransform::from_trs(Vec3::new(0.0, 0.0, -1.0), Quat::IDENTITY, Vec3::new(4.0, 1.0, 4.0)),
        WorldTransform::IDENTITY,
    ));
    // Center hero sphere (with optional AdvancedPbr3D)
    let hero = app.world.spawn((
        MeshRenderer { mesh_id: 1, base_color: [0.75, 0.22, 0.16, 1.0], roughness: 0.22, metallic: 0.4, ..Default::default() },
        LocalTransform::from_trs(Vec3::new(0.0, 1.2, -1.0), Quat::IDENTITY, Vec3::splat(1.7)),
        WorldTransform::IDENTITY,
    )).id();
    if let Some(ext) = adv_pbr {
        app.world.entity_mut(hero).insert(ext);
    }
    // Bright emissive pillar reflected by SSR floor
    app.world.spawn((
        MeshRenderer {
            mesh_id: 0,
            base_color: [1.0, 0.92, 0.35, 1.0],
            emissive: [4.0, 3.2, 0.6],
            roughness: 0.3,
            ..Default::default()
        },
        LocalTransform::from_trs(Vec3::new(2.2, 1.8, -2.5), Quat::IDENTITY, Vec3::new(0.8, 3.2, 0.8)),
        WorldTransform::IDENTITY,
    ));
    // >256 local point lights to exercise Clustered Forward path
    for i in 0..extra_lights {
        let angle = (i as f32) * 0.29;
        let radius = 2.0 + ((i % 12) as f32) * 0.65;
        let y = 0.6 + ((i % 5) as f32) * 0.7;
        app.world.spawn((
            PointLight {
                color: [
                    0.5 + 0.5 * (i as f32 * 0.7).sin(),
                    0.5 + 0.5 * (i as f32 * 1.1).cos(),
                    0.5 + 0.5 * (i as f32 * 1.7).sin(),
                ],
                intensity: 1.5,
                range: 5.5,
                ..Default::default()
            },
            LocalTransform::from_trs(Vec3::new(angle.cos() * radius, y, -1.0 + angle.sin() * radius), Quat::IDENTITY, Vec3::ONE),
            WorldTransform::IDENTITY,
        ));
    }
    app.tick(1.0 / 60.0);
    let mut scene = app.world.resource::<ExtractedScene>().clone();
    scene.aspect = W as f32 / H as f32;
    scene.env = SceneEnvironment { bloom_enabled: false, ssao_enabled: false, ..Default::default() };
    scene
}

#[test]
fn offscreen_capture_verifies_wave9_clustered_pbr_taa_ssr_and_volumetric_fog() {
    let Ok(gpu) = GpuDevice::new_headless(GpuDeviceConfig::default()) else {
        eprintln!("skipped Wave 9 offscreen GPU test: no headless GPU adapter");
        return;
    };
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);

    // 1. Baseline vs 300-light Clustered Forward (>256 cap)
    let base_scene = build_wave9_scene(0, None);
    let (base_img, _) = renderer.render_headless_capture(&base_scene, W, H).expect("base");
    let mut clustered_scene = build_wave9_scene(300, None);
    clustered_scene.pipeline.clustered_lighting = true;
    let (clustered_img, _) = renderer.render_headless_capture(&clustered_scene, W, H).expect("clustered_300");
    let clustered_delta = mean_diff(&base_img, &clustered_img);
    assert!(clustered_delta > 2.0, "expected 300 clustered lights to illuminate scene, delta={clustered_delta:.2}");

    // 2. Advanced PBR (Clearcoat + Subsurface + Anisotropy)
    let adv_scene = build_wave9_scene(
        0,
        Some(AdvancedPbr3D {
            clearcoat: 1.0,
            clearcoat_roughness: 0.06,
            clearcoat_normal_tex: 0,
            subsurface_color: [1.0, 0.35, 0.2],
            subsurface_strength: 0.85,
            subsurface_wrap: 0.7,
            subsurface_thickness: 0.6,
            anisotropy: 0.8,
            anisotropy_rotation: 0.5,
        }),
    );
    let (adv_img, _) = renderer.render_headless_capture(&adv_scene, W, H).expect("advanced_pbr");
    let adv_delta = region_mean_diff(&base_img, &adv_img, W / 2 - 48, H / 2 - 48, W / 2 + 48, H / 2 + 48);
    assert!(adv_delta > 1.5, "expected Advanced PBR clearcoat/SSS/aniso diff on hero sphere, delta={adv_delta:.2}");

    // 3. TAA + 0.75x Temporal Upscaling (3 frames + cut reset)
    let mut taa_scene = build_wave9_scene(0, None);
    taa_scene.pipeline.anti_aliasing = AntiAliasingMode::Taa;
    taa_scene.pipeline.render_scale = 0.75;
    renderer.reset_motion_history();
    let (taa_f1, _) = renderer.render_headless_capture(&taa_scene, W, H).expect("taa_f1");
    let (taa_f2, _) = renderer.render_headless_capture(&taa_scene, W, H).expect("taa_f2");
    let (taa_f3, _) = renderer.render_headless_capture(&taa_scene, W, H).expect("taa_f3");
    assert_eq!(taa_f3.len(), (W * H * 4) as usize);
    assert!(mean_luma(&taa_f3) > 5.0, "TAA upscaled frame must not be black");
    let conv_12 = mean_diff(&taa_f1, &taa_f2);
    let conv_23 = mean_diff(&taa_f2, &taa_f3);
    assert!(conv_23 <= conv_12 + 4.0, "TAA temporal convergence sanity failed: d12={conv_12:.2}, d23={conv_23:.2}");

    // 4. Screen-Space Reflections (SSR)
    let mut ssr_scene = build_wave9_scene(0, None);
    ssr_scene.env.ssr = SsrSettings {
        enabled: true,
        intensity: 1.4,
        max_distance: 32.0,
        max_roughness: 0.55,
        thickness: 0.35,
        max_steps: 32,
    };
    let (ssr_img, _) = renderer.render_headless_capture(&ssr_scene, W, H).expect("ssr");
    let ssr_delta = region_mean_diff(&base_img, &ssr_img, 0, H / 2, W, H);
    assert!(ssr_delta > 0.4, "expected SSR floor reflection diff, delta={ssr_delta:.2}");

    // 5. Volumetric Fog (geometry + sky scattering)
    let mut vfog_scene = build_wave9_scene(0, None);
    vfog_scene.env.volumetric_fog = VolumetricFogSettings {
        enabled: true,
        density: 0.06,
        anisotropy: 0.65,
        height_falloff: 0.05,
        base_height: 0.0,
        max_distance: 80.0,
        step_count: 24,
        scatter_color: [0.85, 0.90, 0.98],
        ambient_intensity: 0.45,
        shadow_strength: 1.0,
    };
    let (vfog_img, _) = renderer.render_headless_capture(&vfog_scene, W, H).expect("volumetric_fog");
    let vfog_delta = mean_diff(&base_img, &vfog_img);
    assert!(vfog_delta > 2.0, "expected Volumetric Fog visible scattering diff, delta={vfog_delta:.2}");
}
