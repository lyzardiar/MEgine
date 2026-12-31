//! Offscreen GPU verification for B65: Depth of Field, Camera Motion Blur, and Projected Decals.
//! Set MENGINE_POST_FX_ARTIFACTS to save the comparison images.

use me_app::{App, CorePlugin};
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, WorldTransform};
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_render::{
    Camera3D, CameraClearFlags, DecalProjector, DirectionalLight, DofSettings, ExtractedScene,
    MeshRenderer, MotionBlurSettings, RenderPlugin, SceneEnvironment, SceneRenderer,
};
use std::path::PathBuf;

const W: u32 = 384;
const H: u32 = 216;
const FOCUS: f32 = 6.0;
const CUBE_SIZE: f32 = 1.8;

fn make_checker(size: u32, cells: u32, a: [u8; 4], b: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    let step = (size / cells).max(1);
    for y in 0..size {
        for x in 0..size {
            let px = if ((x / step) + (y / step)) % 2 == 0 { a } else { b };
            out.extend_from_slice(&px);
        }
    }
    out
}

fn make_decal_cross(size: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let u = (x as f32 + 0.5) / size as f32;
            let v = (y as f32 + 0.5) / size as f32;
            let border = u < 0.08 || u > 0.92 || v < 0.08 || v > 0.92;
            let cross = (u - 0.5).abs() < 0.14 || (v - 0.5).abs() < 0.14;
            let px = if border {
                [245, 220, 40, 255]
            } else if cross {
                [235, 45, 35, 255]
            } else {
                [35, 110, 220, 220]
            };
            out.extend_from_slice(&px);
        }
    }
    out
}

fn save_png(name: &str, rgba: &[u8]) {
    let Some(dir) = std::env::var_os("MENGINE_POST_FX_ARTIFACTS").map(PathBuf::from) else { return };
    std::fs::create_dir_all(&dir).expect("create post FX evidence directory");
    let path = dir.join(name);
    #[cfg(feature = "env-ibl")]
    {
        image::save_buffer(&path, rgba, W, H, image::ColorType::Rgba8).expect("save png");
    }
    #[cfg(not(feature = "env-ibl"))]
    {
        let _ = (path, rgba);
    }
}

fn luma(rgba: &[u8], x: u32, y: u32) -> f32 {
    let i = ((y * W + x) * 4) as usize;
    0.2126 * rgba[i] as f32 + 0.7152 * rgba[i + 1] as f32 + 0.0722 * rgba[i + 2] as f32
}

fn mean_grad_x(rgba: &[u8], x0: u32, y0: u32, x1: u32, y1: u32) -> f32 {
    let mut sum = 0.0f64;
    let mut n = 0usize;
    for y in y0..y1 {
        for x in x0..x1.saturating_sub(1) {
            sum += (luma(rgba, x + 1, y) - luma(rgba, x, y)).abs() as f64;
            n += 1;
        }
    }
    if n == 0 { 0.0 } else { (sum / n as f64) as f32 }
}

fn max_abs_diff(a: &[u8], b: &[u8]) -> u8 {
    a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0)
}

fn region_mean_diff(a: &[u8], b: &[u8], x0: u32, y0: u32, x1: u32, y1: u32) -> f32 {
    let mut sum = 0.0f64;
    let mut n = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * W + x) * 4) as usize;
            for c in 0..3 {
                sum += a[i + c].abs_diff(b[i + c]) as f64;
                n += 1;
            }
        }
    }
    if n == 0 { 0.0 } else { (sum / n as f64) as f32 }
}

fn build_depth_scene(checker_layer: u32, yaw_rad: f32) -> ExtractedScene {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    app.world.spawn((
        Camera3D {
            clear_flags: CameraClearFlags::SolidColor,
            clear_color: [0.10, 0.14, 0.22, 1.0],
            fov_y_degrees: 50.0,
            near: 0.1,
            far: 100.0,
            ..Default::default()
        },
        LocalTransform::from_trs(Vec3::new(0.0, 0.4, 0.0), Quat::from_rotation_y(yaw_rad), Vec3::ONE),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((DirectionalLight::default(), LocalTransform::from_trs(Vec3::ZERO, Quat::from_rotation_x(-0.7) * Quat::from_rotation_y(-0.4), Vec3::ONE), WorldTransform::IDENTITY));
    // Foreground sphere, in front of the focal plane.
    app.world.spawn((
        MeshRenderer { mesh_id: 1, base_color: [1.0, 0.9, 0.85, 1.0], albedo_tex: checker_layer, roughness: 0.6, uv_tiling: [3.0, 3.0], ..Default::default() },
        LocalTransform::from_trs(Vec3::new(-1.15, 0.35, -2.5), Quat::IDENTITY, Vec3::splat(1.1)),
        WorldTransform::IDENTITY,
    ));
    // Place the visible face of the unit cube on the focal plane.
    app.world.spawn((
        MeshRenderer { mesh_id: 0, base_color: [0.85, 1.0, 0.85, 1.0], albedo_tex: checker_layer, roughness: 0.6, uv_tiling: [4.0, 4.0], ..Default::default() },
        LocalTransform::from_trs(Vec3::new(0.0, 0.35, -FOCUS - CUBE_SIZE * 0.5), Quat::IDENTITY, Vec3::splat(CUBE_SIZE)),
        WorldTransform::IDENTITY,
    ));
    // Background sphere, behind the focal plane.
    app.world.spawn((
        MeshRenderer { mesh_id: 1, base_color: [0.8, 0.9, 1.0, 1.0], albedo_tex: checker_layer, roughness: 0.6, uv_tiling: [5.0, 5.0], ..Default::default() },
        LocalTransform::from_trs(Vec3::new(5.4, 0.5, -14.0), Quat::IDENTITY, Vec3::splat(4.0)),
        WorldTransform::IDENTITY,
    ));
    // Ground plane
    app.world.spawn((
        MeshRenderer { mesh_id: 2, base_color: [0.45, 0.48, 0.52, 1.0], roughness: 0.85, ..Default::default() },
        LocalTransform::from_trs(Vec3::new(0.0, -0.7, -8.0), Quat::IDENTITY, Vec3::splat(4.0)),
        WorldTransform::IDENTITY,
    ));
    app.tick(1.0 / 60.0);
    let mut scene = app.world.resource::<ExtractedScene>().clone();
    scene.aspect = W as f32 / H as f32;
    scene.env = SceneEnvironment {
        bloom_enabled: false,
        ssao_enabled: false,
        ..Default::default()
    };
    scene
}

fn build_decal_slope_scene(decal_layer: u32, with_decal: bool) -> ExtractedScene {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    app.world.spawn((
        Camera3D {
            clear_flags: CameraClearFlags::SolidColor,
            clear_color: [0.09, 0.12, 0.18, 1.0],
            fov_y_degrees: 50.0,
            near: 0.1,
            far: 100.0,
            ..Default::default()
        },
        LocalTransform::from_trs(Vec3::new(0.0, 2.2, 4.6), Quat::from_rotation_x(-0.42), Vec3::ONE),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        DirectionalLight { intensity: 3.4, ..Default::default() },
        LocalTransform::from_trs(Vec3::ZERO, Quat::from_rotation_x(-0.8) * Quat::from_rotation_y(0.3), Vec3::ONE),
        WorldTransform::IDENTITY,
    ));
    // Sloped receiving ramp.
    let slope_rot = Quat::from_rotation_x(0.45);
    app.world.spawn((
        MeshRenderer { mesh_id: 2, base_color: [0.72, 0.74, 0.78, 1.0], roughness: 0.8, ..Default::default() },
        LocalTransform::from_trs(Vec3::ZERO, slope_rot, Vec3::new(1.5, 1.0, 1.5)),
        WorldTransform::IDENTITY,
    ));
    // Small transparent sphere beside ramp to exercise opaque -> decal -> transparent split.
    app.world.spawn((
        MeshRenderer { mesh_id: 1, base_color: [0.25, 0.75, 1.0, 0.45], transparent: true, roughness: 0.2, ..Default::default() },
        LocalTransform::from_trs(Vec3::new(2.2, 0.5, -0.6), Quat::IDENTITY, Vec3::splat(0.9)),
        WorldTransform::IDENTITY,
    ));
    if with_decal {
        // Aim local -Z along the slope normal so the decal projects cleanly with clipped box edges.
        let decal_rot = slope_rot * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
        app.world.spawn((
            DecalProjector {
                enabled: true,
                size: [1.8, 1.8, 2.0],
                albedo_tex: decal_layer,
                base_color: [1.0, 1.0, 1.0, 1.0],
                opacity: 0.95,
                fade_angle: 0.1,
                sort_order: 0,
                ..Default::default()
            },
            LocalTransform::from_trs(Vec3::new(0.0, 0.0, 0.0), decal_rot, Vec3::ONE),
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
fn offscreen_capture_verifies_dof_motion_blur_and_slope_decal() {
    let Ok(gpu) = GpuDevice::new_headless(GpuDeviceConfig::default()) else {
        eprintln!("skipped B65 offscreen test: no headless GPU adapter");
        return;
    };
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    let checker = make_checker(128, 8, [245, 245, 245, 255], [20, 20, 24, 255]);
    let checker_layer = renderer.upload_albedo_rgba(128, 128, &checker);
    let decal_tex = make_decal_cross(128);
    let decal_layer = renderer.upload_albedo_rgba(128, 128, &decal_tex);

    // 1. Baseline (all new features OFF)
    let mut scene = build_depth_scene(checker_layer, 0.0);
    let (all_off, _) = renderer.render_headless_capture(&scene, W, H).expect("all_off");
    save_png("all_off.png", &all_off);

    // 2. Depth of Field: foreground (left) & background (right) blurred, midground (center) sharp.
    scene.env.dof = DofSettings {
        enabled: true,
        focus_distance: FOCUS,
        aperture: 1.4,
        max_blur: 14.0,
    };
    let (dof_img, _) = renderer.render_headless_capture(&scene, W, H).expect("dof");
    save_png("dof.png", &dof_img);
    let fg_off = mean_grad_x(&all_off, 40, 60, 120, 150);
    let fg_dof = mean_grad_x(&dof_img, 40, 60, 120, 150);
    let mg_off = mean_grad_x(&all_off, 160, 60, 224, 150);
    let mg_dof = mean_grad_x(&dof_img, 160, 60, 224, 150);
    let bg_off = mean_grad_x(&all_off, 255, 50, 308, 145);
    let bg_dof = mean_grad_x(&dof_img, 255, 50, 308, 145);
    println!("DOF grads: fg {fg_off:.2}->{fg_dof:.2}, mg {mg_off:.2}->{mg_dof:.2}, bg {bg_off:.2}->{bg_dof:.2}");

    // 3. Camera Motion Blur: yaw rotation blurs; camera cut resets to zero velocity.
    let pose_a = build_depth_scene(checker_layer, 0.0);
    let mut pose_b = build_depth_scene(checker_layer, 0.14);
    let (mb_ref, _) = renderer.render_headless_capture(&pose_b, W, H).expect("mb_ref");
    save_png("motion_blur_ref.png", &mb_ref);

    renderer.reset_motion_history();
    let _ = renderer.render_headless_capture(&pose_a, W, H).expect("pose_a");
    pose_b.env.motion_blur = MotionBlurSettings {
        enabled: true,
        intensity: 1.2,
        sample_count: 12,
        max_uv_step: 0.08,
    };
    let (mb_rot, _) = renderer.render_headless_capture(&pose_b, W, H).expect("mb_rot");
    save_png("motion_blur_rot.png", &mb_rot);
    let mb_diff = region_mean_diff(&mb_ref, &mb_rot, 0, 0, W, H);
    let grad_ref = mean_grad_x(&mb_ref, 40, 40, W - 40, H - 40);
    let grad_rot = mean_grad_x(&mb_rot, 40, 40, W - 40, H - 40);
    println!("Motion blur: mean_diff={mb_diff:.2}, grad_x {grad_ref:.2}->{grad_rot:.2}");

    renderer.reset_motion_history();
    let (mb_cut, _) = renderer.render_headless_capture(&pose_b, W, H).expect("mb_cut");
    save_png("motion_blur_cut.png", &mb_cut);
    let cut_diff = max_abs_diff(&mb_ref, &mb_cut);
    println!("Motion blur cut max_abs_diff={cut_diff}");

    // 4. Decal projected onto slope with hard edge clipping + transparent split pass.
    renderer.reset_motion_history();
    let decal_off_scene = build_decal_slope_scene(decal_layer, false);
    let (decal_off, _) = renderer.render_headless_capture(&decal_off_scene, W, H).expect("decal_off");
    save_png("decal_off.png", &decal_off);

    let decal_on_scene = build_decal_slope_scene(decal_layer, true);
    let (decal_on, _) = renderer.render_headless_capture(&decal_on_scene, W, H).expect("decal_on");
    save_png("decal_slope.png", &decal_on);

    let center_diff = region_mean_diff(&decal_off, &decal_on, W / 2 - 20, H / 2 - 20, W / 2 + 20, H / 2 + 20);
    let outer_diff = region_mean_diff(&decal_off, &decal_on, 0, 0, 48, 48);
    println!("Decal slope: center_diff={center_diff:.2}, outer_corner_diff={outer_diff:.2}");

    assert!(mg_off > 5.0, "expected a textured focal plane, grad={mg_off:.2}");
    assert!(fg_dof < fg_off * 0.85, "expected foreground blur: off={fg_off:.2} dof={fg_dof:.2}");
    assert!(bg_dof < bg_off * 0.85, "expected background blur: off={bg_off:.2} dof={bg_dof:.2}");
    assert!(mg_dof > mg_off * 0.85, "expected midground to stay sharp: off={mg_off:.2} dof={mg_dof:.2}");
    assert!(mb_diff > 2.0, "expected rotation blur diff, got {mb_diff:.2}");
    assert!(grad_rot < grad_ref * 0.90, "expected horizontal blur drop: ref={grad_ref:.2} rot={grad_rot:.2}");
    assert_eq!(cut_diff, 0, "camera cut reset must match motion-blur-off pixel-identically");
    assert!(center_diff > 15.0, "expected visible decal inside box, got {center_diff:.2}");
    assert_eq!(outer_diff, 0.0, "expected zero bleed outside decal box, got {outer_diff:.2}");
}
