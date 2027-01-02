//! `me-cli bench`: End-to-end Release benchmark across Asset Cooking, 1440p GPU PBR,
//! and Full-Stack ECS + QuickJS-NG + Rapier3D + Kira + Anim simulation.

use crate::cook::{cook_project_bench, CookSummary};
use me_anim::{AnimPlugin, AnimationClip, AnimatorStateMachine, Joint, JointPose, JointTrack, Skeleton, SkinMatrices};
use me_app::{App, CorePlugin};
use me_audio::{generate_sine_clip, AudioEngine, AudioListener, AudioPlugin, AudioSource};
use me_base::{Mat4, Vec3};
use me_ecs::{LocalTransform, WorldTransform};
use me_gpu::{wgpu, GpuDevice, GpuDeviceConfig};
use me_physics::{BodyKind, Collider3D, ColliderShape3D, PhysicsPlugin, RigidBody3D};
use me_render::{Camera3D, DirectionalLight, ExtractedScene, MeshRenderer, RenderPlugin, SceneRenderer};
use me_script::{ScriptHost, ScriptPlugin};
use serde::Serialize;
use std::path::Path;
use std::time::Instant;

#[derive(Serialize)]
pub struct AaaGpuStats {
    pub meshes_uploaded: usize,
    pub total_triangles: u64,
    pub render_1440p_avg_ms: f64,
    pub render_1440p_fps: f64,
    pub mean_luma: f32,
    pub capture_png: String,
}

#[derive(Serialize)]
pub struct BenchReport {
    pub adapter: String,
    pub backend: String,
    pub sample_cook: Option<CookSummary>,
    pub aaa_gpu_1440p: Option<AaaGpuStats>,
    pub pbr_1440p_avg_ms: f64,
    pub pbr_1440p_fps: f64,
    pub pbr_1440p_draw_count: usize,
    pub pbr_1440p_mean_luma: f32,
    pub full_stack_1k_avg_ms: f64,
    pub full_stack_1k_fps: f64,
}

const FULL_STACK_JS: &str = r#"
globalThis.onBatchUpdate = function(dt, count, inBuf, cmdBuf) {
    const inU32 = new Uint32Array(inBuf);
    const inF32 = new Float32Array(inBuf);
    const outU32 = new Uint32Array(cmdBuf);
    const outF32 = new Float32Array(cmdBuf);
    let o = 0;
    for (let i = 0; i < count; i++) {
        const b = i * 14;
        outU32[o] = ME_OP_SET_LOCAL_TRANSFORM >>> 0;
        outU32[o + 1] = ME_CMD_TRANSFORM_PAYLOAD_BYTES >>> 0;
        outU32[o + 2] = inU32[b];
        outU32[o + 3] = inU32[b + 1];
        outF32[o + 4] = inF32[b + 2] + 0.1 * dt;
        outF32[o + 5] = inF32[b + 3];
        outF32[o + 6] = inF32[b + 4];
        outF32[o + 7] = 0.0;
        outF32[o + 8] = inF32[b + 6];
        outF32[o + 9] = inF32[b + 7];
        outF32[o + 10] = inF32[b + 8];
        outF32[o + 11] = inF32[b + 9];
        outF32[o + 12] = inF32[b + 10];
        outF32[o + 13] = inF32[b + 11];
        outF32[o + 14] = inF32[b + 12];
        outF32[o + 15] = 0.0;
        o += 16;
    }
    return o * 4;
};
"#;

pub fn run_benchmark(scene_dir: Option<&Path>, out_path: &Path) -> Result<BenchReport, String> {
    let sample_cook = if let Some(dir) = scene_dir
        && dir.exists()
    {
        Some(cook_project_bench(dir, true)?)
    } else {
        None
    };

    // 1. Real GPU 1440p PBR RenderGraph throughput (256 lit meshes)
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|e| e.to_string())?;
    let adapter = gpu.caps.adapter_name.clone();
    let backend = gpu.caps.backend.to_string();
    let gpu_ref = std::sync::Arc::clone(&gpu);
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);

    let mut render_app = App::new();
    render_app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    render_app.world.spawn((
        Camera3D::default(),
        LocalTransform::from_translation(Vec3::new(0.0, 8.0, 18.0)),
        WorldTransform::IDENTITY,
    ));
    render_app.world.spawn((
        DirectionalLight::default(),
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
    ));
    for i in 0..256 {
        let gx = (i % 16) as f32 - 7.5;
        let gz = (i / 16) as f32 - 7.5;
        render_app.world.spawn((
            MeshRenderer {
                mesh_id: if i % 2 == 0 { 1 } else { 3 },
                base_color: [0.25 + (i % 7) as f32 * 0.1, 0.5, 0.75, 1.0],
                metallic: if i % 3 == 0 { 0.7 } else { 0.1 },
                roughness: 0.35,
                ..Default::default()
            },
            LocalTransform::from_translation(Vec3::new(gx * 1.4, 0.5, gz * 1.4)),
            WorldTransform::IDENTITY,
        ));
    }
    render_app.tick(1.0 / 60.0);
    let extracted = render_app.world.resource::<ExtractedScene>();

    // Warmup + GPU capture validation at 1440p
    let (_, stats) = renderer
        .render_headless_capture(extracted, 2560, 1440)
        .map_err(|e| e.to_string())?;
    let offscreen = me_gpu::OffscreenCaptureTarget::new(&gpu_ref, 2560, 1440);
    const GPU_FRAMES: usize = 30;
    let t_gpu = Instant::now();
    for _ in 0..GPU_FRAMES {
        renderer.render_to_view(
            extracted,
            &offscreen.view,
            2560,
            1440,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        );
    }
    let _ = gpu_ref.device.poll(wgpu::PollType::wait_indefinitely());
    let pbr_1440p_avg_ms = (t_gpu.elapsed().as_secs_f64() * 1000.0) / GPU_FRAMES as f64;
    let pbr_1440p_fps = 1000.0 / pbr_1440p_avg_ms.max(1e-6);

    // 1b. Real AAA cooked GLB scene rendering @1440p (e.g. 48 Sun Temple meshes / 606k tris)
    let aaa_gpu_1440p = if let Some(dir) = scene_dir
        && dir.exists()
    {
        run_aaa_scene_gpu_bench(dir, &gpu_ref, out_path)?
    } else {
        None
    };

    // 2. Full-stack integrated simulation (ECS + QuickJS + Rapier3D + Kira + Anim)
    let mut sim_app = App::new();
    sim_app
        .add_plugin(CorePlugin)
        .add_plugin(PhysicsPlugin)
        .add_plugin(AudioPlugin { headless: true })
        .add_plugin(AnimPlugin)
        .add_plugin(ScriptPlugin);

    sim_app
        .world
        .non_send_mut::<ScriptHost>()
        .load_module(FULL_STACK_JS)
        .map_err(|e| e.to_string())?;
    sim_app
        .world
        .non_send_mut::<AudioEngine>()
        .register_clip("step", generate_sine_clip(440.0, 0.05, 48_000));

    sim_app.world.spawn((
        LocalTransform::from_translation(Vec3::new(0.0, -0.5, 0.0)),
        WorldTransform::IDENTITY,
        RigidBody3D {
            kind: BodyKind::Fixed,
            ..Default::default()
        },
        Collider3D {
            shape: ColliderShape3D::Cuboid {
                half_extents: Vec3::new(50.0, 0.5, 50.0),
            },
            ..Default::default()
        },
        AudioListener::default(),
    ));

    for i in 0..1_000 {
        let e = sim_app
            .world
            .spawn((
                LocalTransform::from_translation(Vec3::new(
                    (i % 40) as f32,
                    2.0 + (i % 5) as f32,
                    (i / 40) as f32,
                )),
                WorldTransform::IDENTITY,
            ))
            .id();
        if i < 32 {
            sim_app
                .world
                .entity_mut(e)
                .insert((RigidBody3D::default(), Collider3D::default()));
        }
        if i < 16 {
            let mut sm = AnimatorStateMachine::new("idle");
            sm.add_clip(AnimationClip {
                name: "idle".into(),
                duration: 1.0,
                looping: true,
                tracks: vec![JointTrack::from_poses(0, vec![0.0, 1.0], vec![JointPose::default(), JointPose::default()])],
                morph_tracks: Vec::new(),
            });
            sim_app.world.entity_mut(e).insert((
                Skeleton {
                    joints: vec![Joint {
                        name: "root".into(),
                        parent: None,
                        inverse_bind_matrix: Mat4::IDENTITY,
                        rest_pose: JointPose::default(),
                    }],
                },
                sm,
                SkinMatrices::default(),
                AudioSource {
                    clip_id: "step".into(),
                    play_requested: i == 0,
                    ..Default::default()
                },
            ));
        }
    }

    for _ in 0..5 {
        sim_app.tick(1.0 / 60.0);
    }
    const SIM_FRAMES: usize = 60;
    let t_sim = Instant::now();
    for _ in 0..SIM_FRAMES {
        sim_app.tick(1.0 / 60.0);
    }
    let full_stack_1k_avg_ms = (t_sim.elapsed().as_secs_f64() * 1000.0) / SIM_FRAMES as f64;
    let full_stack_1k_fps = 1000.0 / full_stack_1k_avg_ms.max(1e-6);

    let report = BenchReport {
        adapter,
        backend,
        sample_cook,
        aaa_gpu_1440p,
        pbr_1440p_avg_ms,
        pbr_1440p_fps,
        pbr_1440p_draw_count: stats.draw_count,
        pbr_1440p_mean_luma: stats.mean_luma,
        full_stack_1k_avg_ms,
        full_stack_1k_fps,
    };

    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    std::fs::write(out_path, json).map_err(|e| e.to_string())?;
    Ok(report)
}

fn collect_glbs(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if !name.starts_with('.') {
                collect_glbs(&p, out);
            }
        } else if let Some(ext) = p.extension().and_then(|e| e.to_str())
            && (ext.eq_ignore_ascii_case("glb")
                || ext.eq_ignore_ascii_case("gltf")
                || ext.eq_ignore_ascii_case("obj")
                || ext.eq_ignore_ascii_case("fbx"))
        {
            out.push(p);
        }
    }
}

fn run_aaa_scene_gpu_bench(
    scene_dir: &Path,
    gpu: &std::sync::Arc<GpuDevice>,
    out_path: &Path,
) -> Result<Option<AaaGpuStats>, String> {
    let mut glbs = Vec::new();
    collect_glbs(scene_dir, &mut glbs);
    glbs.sort();
    if glbs.is_empty() {
        return Ok(None);
    }

    let cache = me_asset::CookCache::new(
        scene_dir.join("Library").join("Cache"),
        4 * 1024 * 1024 * 1024,
    )
    .map_err(|e| e.to_string())?;

    let mut renderer =
        SceneRenderer::new(std::sync::Arc::clone(gpu), wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);

    let tex_dir = scene_dir.join("assets").join("Textures");
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    let mut uploaded = 0usize;
    let mut total_tris = 0u64;

    for (idx, path) in glbs.iter().enumerate() {
        let raw = std::fs::read(path).map_err(|e| e.to_string())?;
        let key = me_asset::CookKey::compute(&raw, &[], b"gltf_mesh_v3");
        let mesh = me_asset::cook_gltf_mesh(&cache, key, path).map_err(|e| e.to_string())?;
        let Some(mesh_id) = renderer.upload_mesh(&mesh) else {
            continue;
        };
        uploaded += 1;
        total_tris += (mesh.indices.len() / 3) as u64;
        for axis in 0..3 {
            min[axis] = min[axis].min(mesh.aabb_min[axis]);
            max[axis] = max[axis].max(mesh.aabb_max[axis]);
        }

        // Load matching real PBR albedo & normal textures when present (e.g. st_m00_base.jpg).
        let albedo_tex = load_tex_variant(&tex_dir, idx, "base")
            .map(|(w, h, rgba)| renderer.upload_albedo_rgba(w, h, &rgba))
            .unwrap_or(0);
        let normal_tex = load_tex_variant(&tex_dir, idx, "norm")
            .map(|(w, h, rgba)| renderer.upload_normal_rgba(w, h, &rgba))
            .unwrap_or(0);

        let base_color = if albedo_tex > 0 {
            [1.0, 1.0, 1.0, 1.0]
        } else {
            let tint = 0.72 + ((idx % 7) as f32) * 0.035;
            [tint, tint * 0.95, tint * 0.88, 1.0]
        };
        app.world.spawn((
            MeshRenderer {
                mesh_id,
                base_color,
                metallic: 0.08,
                roughness: 0.62,
                albedo_tex,
                normal_tex,
                ..Default::default()
            },
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
        ));
    }

    let center = (Vec3::from_array(min) + Vec3::from_array(max)) * 0.5;
    let extent = ((Vec3::from_array(max) - Vec3::from_array(min)) * 0.5).length().max(5.0);
    app.world.spawn((
        Camera3D {
            fov_y_degrees: 50.0,
            near: 0.2,
            far: extent * 8.0,
            clear_color: [0.11, 0.27, 0.54, 1.0],
            ..Default::default()
        },
        LocalTransform::from_translation(center + Vec3::new(0.0, extent * 0.14, extent * 0.42)),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        DirectionalLight {
            color: [1.0, 0.95, 0.86],
            intensity: 3.6,
            cast_shadows: true,
            ..Default::default()
        },
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
    ));
    app.tick(1.0 / 60.0);
    let extracted = app.world.resource::<ExtractedScene>();

    let (rgba, cap_stats) = renderer
        .render_headless_capture(extracted, 1280, 720)
        .map_err(|e| e.to_string())?;
    let png_path = out_path
        .parent()
        .unwrap_or_else(|| Path::new("tmp/docs-artifacts/M6"))
        .join("aaa_scene_pbr.png");
    if let Some(p) = png_path.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    if let Some(img) = image::RgbaImage::from_raw(1280, 720, rgba) {
        let _ = img.save(&png_path);
    }

    let offscreen = me_gpu::OffscreenCaptureTarget::new(gpu, 2560, 1440);
    // Warmup
    renderer.render_to_view(
        extracted,
        &offscreen.view,
        2560,
        1440,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    );
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());

    const FRAMES: usize = 30;
    let t0 = Instant::now();
    for _ in 0..FRAMES {
        renderer.render_to_view(
            extracted,
            &offscreen.view,
            2560,
            1440,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        );
    }
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let avg_ms = (t0.elapsed().as_secs_f64() * 1000.0) / FRAMES as f64;
    let fps = 1000.0 / avg_ms.max(1e-6);

    Ok(Some(AaaGpuStats {
        meshes_uploaded: uploaded,
        total_triangles: total_tris,
        render_1440p_avg_ms: avg_ms,
        render_1440p_fps: fps,
        mean_luma: cap_stats.mean_luma,
        capture_png: png_path.display().to_string(),
    }))
}

fn load_tex_variant(tex_dir: &Path, idx: usize, suffix: &str) -> Option<(u32, u32, Vec<u8>)> {
    for ext in ["jpg", "png", "jpeg"] {
        let candidate = tex_dir.join(format!("st_m{idx:02}_{suffix}.{ext}"));
        if candidate.is_file()
            && let Ok(img) = image::open(&candidate)
        {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            return Some((w, h, rgba.into_raw()));
        }
    }
    None
}
