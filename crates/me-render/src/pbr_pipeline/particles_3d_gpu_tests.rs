use super::*;
use crate::{CameraClearFlags, CanvasDraw, ExtractedCamera, RenderPipelineAsset, particle_3d_frame::{ParticleDrawFrame3D, ParticleSpritePolicy}, pipeline_asset::{AntiAliasingMode, ShadowResolution, UpscalingFilter}, sprite_assets::SpriteAssets};
use me_asset::{AssetMeta, ImporterKind, SpriteFilterMode, SpriteMode};
use me_vfx::{EmitterInput3D, ParticleBlendMode, ParticleBurst, ParticleSimulation3D, ParticleSystem3D};
use std::{fs, path::{Path, PathBuf}};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_5827b1f5")
            .join(format!("gpu-{}-{nonce}", std::process::id()));
        fs::create_dir_all(path.join("assets")).unwrap();
        Self(path)
    }

    fn sprite(&self, name: &str, filter: SpriteFilterMode) -> (String, u32) {
        let path = format!("assets/{name}.png");
        let file = self.0.join(&path);
        image::RgbaImage::from_fn(4, 2, |x, y| image::Rgba(match (x, y) {
            (1, 0) => [128, 0, 0, 128],
            (2, 0) => [0, 255, 0, 255],
            (1, 1) => [0, 0, 255, 255],
            (2, 1) => [255, 255, 0, 255],
            _ => [255, 0, 255, 255],
        })).save(&file).unwrap();
        let mut meta = AssetMeta::for_path(&path, ImporterKind::Sprite);
        meta.sprite.mode = SpriteMode::Multiple;
        meta.sprite.filter_mode = filter;
        let slice = meta.sprite.add_slice("center".into(), [1, 0, 2, 2]).unwrap();
        meta.write(&file).unwrap();
        (path, slice)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn system(color: [f32; 4], size: f32, blend_mode: ParticleBlendMode) -> ParticleSystem3D {
    let mut config = ParticleSystem3D {
        rate_per_second: 0.0, bursts: vec![ParticleBurst { time_seconds: 0.0, count: 1 }], start_speed: [0.0; 2],
        start_size: [size; 2], blend_mode, ..Default::default()
    };
    for key in &mut config.color_gradient { key.value = color; }
    config
}

fn simulation(inputs: &[(u32, Vec3, &ParticleSystem3D)]) -> ParticleSimulation3D {
    let mut sim = ParticleSimulation3D::new(1.0 / 60.0).unwrap();
    let mut world = me_ecs::World::new();
    sim.sync_inputs(inputs.iter().map(|&(hierarchy_order, center, config)| EmitterInput3D {
        key: world.spawn_empty().id().to_bits(), hierarchy_order, hierarchy_active: true, config, world_transform: Mat4::from_translation(center),
    }));
    sim.step();
    sim
}

fn ortho(up: Vec3) -> ExtractedCamera {
    let mut camera = ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, up, 2.0, SIZE[0] as f32 / SIZE[1] as f32);
    camera.proj = glam::camera::rh::proj::directx::orthographic(-3.0, 3.0, -2.0, 2.0, 0.1, 10.0);
    camera
}

fn pixel(bytes: &[u8], [x, y]: [usize; 2]) -> [u8; 4] { bytes.as_chunks::<4>().0[y * SIZE[0] as usize + x] }

fn assert_linear(bytes: &[u8], xy: [usize; 2], expected: [f32; 4]) -> u8 {
    let rgba = pixel(bytes, xy);
    let encoded = expected.map(|channel| {
        let srgb = if channel <= 0.0031308 { channel * 12.92 } else { 1.055 * channel.powf(1.0 / 2.4) - 0.055 };
        (srgb.clamp(0.0, 1.0) * 255.0).round() as u8
    });
    let want = [encoded[0], encoded[1], encoded[2], (expected[3] * 255.0).round() as u8];
    let delta = (0..4).map(|i| rgba[i].abs_diff(want[i])).max().unwrap();
    assert!(delta <= 2, "probe {xy:?}: actual {rgba:?}, expected {want:?}");
    delta
}

#[test]
fn particle_3d_hdr_depth_uv_blend_and_empty_path() {
    use ParticleBlendMode::{Additive, Alpha};
    let fixture = Fixture::new();
    let (nearest_path, nearest_slice) = fixture.sprite("nearest", SpriteFilterMode::Nearest);
    let (linear_path, linear_slice) = fixture.sprite("linear", SpriteFilterMode::Linear);
    let mut assets = SpriteAssets::open(&fixture.0).unwrap();
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless device");
    let adapter = gpu.adapter.get_info();
    let [output, hdr, depth] = std::array::from_fn(|_| OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]));
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let target = || FrameTarget { color: &output.view, depth: None, size: SIZE, format: output.format };
    let snapshot = |renderer: &mut SceneRenderer, assets: &mut SpriteAssets, inputs: &[(u32, Vec3, &ParticleSystem3D)]| {
        ParticleDrawFrame3D::prepare(&simulation(inputs), renderer, assets, ParticleSpritePolicy::Player).unwrap()
    };
    let probe = |renderer: &mut SceneRenderer, scene: &ExtractedScene| {
        // Disabled SSAO leaves both its half-resolution and blur passes unreferenced.
        let mut trace = Trace { forward_preview: Some((&hdr, &depth)), expected_culled: 2, ..Default::default() };
        renderer.render_urp_with_debug(scene, target(), Some(&mut trace));
        let submitted: usize = trace.events.iter().filter(|event| event.stage == "particle_3d").map(|event| {
            let state = event.pipeline.unwrap();
            assert_eq!(state.depth_compare, Some(wgpu::CompareFunction::LessEqual));
            assert!(!state.depth_write);
            let DebugEventKind::Draw { vertices: (0, 6), instances: (first, end) } = event.kind else { panic!("expected billboard instances") };
            (end - first) as usize
        }).sum();
        let frame_camera = renderer.frame_camera(scene, SIZE).unwrap();
        assert_eq!(submitted, scene.particle_draws_3d.submitted_quads_for_frame(&frame_camera));
        (hdr.readback_rgba8(&gpu).unwrap(), depth.readback_rgba8(&gpu).unwrap(), trace.events)
    };
    let mut scene = ExtractedScene { camera: ortho(Vec3::Y), pipeline: RenderPipelineAsset {
        anti_aliasing: AntiAliasingMode::Disabled, upscaling_filter: UpscalingFilter::Bilinear,
        main_light_shadow_resolution: ShadowResolution::Res1024, ..Default::default()
    }, ..Default::default() };
    scene.env.bloom_enabled = false;
    scene.env.ssao_enabled = false;
    scene.env.fog_enabled = false;
    let mut max_delta = 0;

    // Check the same asymmetric slice through both filters and camera projections.
    let mut nearest = system([1.0; 4], 2.0, Alpha);
    (nearest.sprite_path, nearest.sprite_slice_id) = (nearest_path, nearest_slice);
    let mut linear = nearest.clone();
    (linear.sprite_path, linear.sprite_slice_id) = (linear_path, linear_slice);
    let center = Vec3::NEG_Z * 2.0;
    let src_red = ((128.0_f32 / 255.0 + 0.055) / 1.055).powf(2.4);
    let tex_alpha = 128.0 / 255.0;
    for (camera, system) in [
        (ExtractedCamera::from_pose_perspective(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 60.0, 1.5, 0.1, 10.0), &nearest),
        (ortho(Vec3::Y), &nearest),
        (ortho(Vec3::X), &nearest),
        (ortho(Vec3::Y), &linear),
    ] {
        scene.camera = camera;
        scene.particle_draws_3d = snapshot(&mut renderer, &mut assets, &[(0, center, system)]);
        assert_eq!(scene.particle_draws_3d.submitted_quads(&camera), 1);
        let (rgba, _, _) = probe(&mut renderer, &scene);
        for (xy, want) in [([38, 22], [src_red * tex_alpha, 0.0, 0.0, tex_alpha]), ([58, 22], [0.0, 1.0, 0.0, 1.0]),
            ([38, 42], [0.0, 0.0, 1.0, 1.0]), ([58, 42], [1.0, 1.0, 0.0, 1.0])] {
            max_delta = max_delta.max(assert_linear(&rgba, xy, want));
        }
    }

    // Three overlapping quads, including a nonadjacent texture and two blend modes.
    scene.camera = ortho(Vec3::Y);
    let cd = [0.12, 0.20, 0.30, 0.25];
    scene.camera.clear_color = cd;
    nearest.color_gradient.iter_mut().for_each(|key| key.value = [0.75, 0.0, 0.0, 0.5]);
    let mut additive = system([0.0, 0.5, 0.0, 0.25], 2.0, Additive);
    (additive.sprite_path, additive.sprite_slice_id) = (linear.sprite_path.clone(), linear.sprite_slice_id);
    scene.particle_draws_3d = snapshot(&mut renderer, &mut assets, &[
        (0, center, &nearest), (1, Vec3::NEG_Z * 3.0, &additive), (2, Vec3::NEG_Z * 4.0, &nearest),
    ]);
    let (rgba, _, events) = probe(&mut renderer, &scene);
    let labels: Vec<_> = events.iter().filter(|event| event.stage == "particle_3d").map(|event| event.pipeline.unwrap().label).collect();
    assert_eq!(labels, ["particle_3d_alpha", "particle_3d_additive", "particle_3d_alpha"]);
    // The top-right texel is green, so the two red-tinted quads attenuate both the clear and the additive green.
    let over = |d: [f32; 4]| [d[0] * 0.5, d[1] * 0.5, d[2] * 0.5, 0.5 + d[3] * 0.5];
    let mut middle = over(cd);
    middle[1] += 0.5 * 0.25;
    max_delta = max_delta.max(assert_linear(&rgba, [58, 22], over(middle)));
    let a = tex_alpha * 0.5;
    let over_red = |d: [f32; 4]| [src_red * 0.75 * a + d[0] * (1.0 - a), d[1] * (1.0 - a), d[2] * (1.0 - a), a + d[3] * (1.0 - a)];
    max_delta = max_delta.max(assert_linear(&rgba, [38, 22], over_red(over_red(cd))));

    // Existing transparent geometry completes before particle draws. Compare raw depth on both halves.
    scene.draws = ExtractedScene::material_preview(None, 1.5).draws;
    let mut opaque = scene.draws[0].clone();
    opaque.mesh_id = 5;
    opaque.model = Mat4::from_scale_rotation_translation(Vec3::new(1.0, 2.0, 1.0), glam::Quat::IDENTITY, Vec3::new(-0.5, 0.0, -1.0));
    opaque.base_color = [0.05, 0.05, 0.05, 1.0];
    opaque.emissive = [0.0; 4];
    opaque.render_flags = [0.0; 4];
    let mut transparent = opaque.clone();
    transparent.model = Mat4::from_translation(Vec3::new(-1.5, 0.0, 0.0)) * transparent.model;
    transparent.render_flags[3] = 1.0;
    transparent.base_color[3] = 0.5;
    scene.draws = vec![opaque, transparent];
    scene.particle_draws_3d = Default::default();
    let (base, base_depth, before) = probe(&mut renderer, &scene);
    for blend in [Alpha, Additive] {
        let solid = system([0.7, 0.1, 0.2, 0.5], 2.0, blend);
        scene.particle_draws_3d = snapshot(&mut renderer, &mut assets, &[(0, center, &solid)]);
        let (rgba, depth, events) = probe(&mut renderer, &scene);
        assert_eq!(pixel(&rgba, [42, 32]), pixel(&base, [42, 32]));
        assert_ne!(pixel(&rgba, [54, 32]), pixel(&base, [54, 32]));
        assert!(depth == base_depth, "{blend:?} changed the depth attachment");
        let stages: Vec<_> = events.iter().map(|event| event.stage).collect();
        let part = stages.iter().position(|&stage| stage == "particle_3d").unwrap();
        assert_eq!(stages[part - 1], "pbr_transparent");
        assert_eq!(events[part + 1].source_label, "tonemap_agx_pass");
        assert!(!events.iter().any(|e| e.source_label.starts_with("bloom_")));
        assert!(!events.iter().any(|e| e.source_label.starts_with("ssao_")));
        scene.particle_draws_3d = snapshot(&mut renderer, &mut assets, &[(0, Vec3::NEG_Z, &solid)]);
        let (equal, depth, _) = probe(&mut renderer, &scene);
        assert_ne!(pixel(&equal, [42, 32]), pixel(&base, [42, 32]), "equal-depth {blend:?}");
        assert!(depth == base_depth, "equal-depth {blend:?} changed the depth attachment");
    }
    let zero_size = system([1.0; 4], 0.0, Alpha);
    let zero_alpha = system([1.0, 1.0, 1.0, 0.0], 2.0, Additive);
    scene.particle_draws_3d = snapshot(&mut renderer, &mut assets, &[(0, center, &zero_size), (1, center, &zero_alpha)]);
    assert!(scene.particle_draws_3d.is_empty());
    let (same, depth, after) = probe(&mut renderer, &scene);
    assert!(same == base && depth == base_depth, "zero-size and zero-alpha quads changed the empty path");
    let events = |v: Vec<DebugEvent>| v.into_iter().map(|event| (event.stage, event.source_label)).collect::<Vec<_>>();
    assert_eq!(events(before), events(after));

    // Near-plane intersection must reach the actual GPU. With a fully clear background, Additive must also reach final output.
    scene.draws.clear();
    scene.camera = ExtractedCamera::from_pose_perspective(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 90.0, 1.5, 1.0, 20.0);
    scene.camera.proj.x_axis.z = 0.75;
    let red = system([0.8, 0.0, 0.0, 0.5], 1.2, Additive);
    let close = Vec3::NEG_Z * 0.9;
    scene.particle_draws_3d = snapshot(&mut renderer, &mut assets, &[(0, close, &red)]);
    for clear in [CameraClearFlags::Skybox, CameraClearFlags::SolidColor] {
        scene.camera.clear_flags = clear;
        let (rgba, _, _) = probe(&mut renderer, &scene);
        max_delta = max_delta.max(assert_linear(&rgba, [40, 32], [0.0; 4]));
        max_delta = max_delta.max(assert_linear(&rgba, [56, 32], [0.4, 0.0, 0.0, 0.0]));
        renderer.render_frame_with_draws(&scene, target(), CanvasDraw::default());
        let final_rgba = output.readback_rgba8(&gpu).unwrap();
        let draws = std::mem::take(&mut scene.particle_draws_3d);
        renderer.render_frame_with_draws(&scene, target(), CanvasDraw::default());
        scene.particle_draws_3d = draws;
        let clear_rgba = output.readback_rgba8(&gpu).unwrap();
        let [red, _, _, alpha] = pixel(&final_rgba, [56, 32]);
        let [clear_red, _, _, clear_alpha] = pixel(&clear_rgba, [56, 32]);
        assert!(red > clear_red && alpha == clear_alpha, "{clear:?} lost additive radiance or changed coverage");
        assert_eq!(pixel(&final_rgba, [40, 32]), pixel(&clear_rgba, [40, 32]));
    }
    scene.camera = ortho(Vec3::Y);
    scene.camera.clear_flags = CameraClearFlags::SolidColor;
    scene.particle_draws_3d = snapshot(&mut renderer, &mut assets, &[(0, center, &red)]);
    renderer.render_frame_with_draws(&scene, target(), CanvasDraw::default());
    let ortho_rgba = output.readback_rgba8(&gpu).unwrap();
    assert!(pixel(&ortho_rgba, [48, 32])[0] > 0, "orthographic particle-only scene must enter the HDR pass");

    if gpu.caps.supports_msaa_4x && !gpu.caps.is_software && gpu.caps.backend != wgpu::Backend::Gl {
        scene.pipeline.anti_aliasing = AntiAliasingMode::Msaa4x;
        scene.decals.push(crate::ExtractedDecal {
            entity: bevy_ecs::entity::Entity::PLACEHOLDER, model: Mat4::IDENTITY, inv_model: Mat4::IDENTITY,
            proj_axis: Vec3::Z, base_color: [1.0; 4], albedo_tex: 0, normal_tex: 0, orm_tex: 0,
            normal_strength: 1.0, roughness: 0.85, metallic: 0.0,
            channel_mask: crate::decal::DECAL_CHANNEL_ALBEDO, blend_mode: crate::decal::DecalBlendMode::Alpha,
            opacity: 1.0, fade_angle: 0.0, sort_order: 0,
        });
        renderer.render_frame_with_draws(&scene, target(), CanvasDraw::default());
        let resolved = output.readback_rgba8(&gpu).unwrap();
        assert!(pixel(&resolved, [48, 32])[0] > 0, "particle lost after MSAA resolve and decal pass");
        eprintln!("particle 3D MSAA 4x with decal pass verified");
    }

    let missing = ParticleSystem3D { sprite_path: "assets/missing.png".into(), ..nearest };
    let sim = simulation(&[(0, center, &missing)]);
    let editor = ParticleDrawFrame3D::prepare(&sim, &mut renderer, &mut assets, ParticleSpritePolicy::Editor).unwrap();
    assert_eq!(editor.warnings().len(), 1);
    assert_eq!(editor.submitted_quads(&scene.camera), 1);
    assert!(ParticleDrawFrame3D::prepare(&sim, &mut renderer, &mut assets, ParticleSpritePolicy::Player).err().unwrap().contains("assets/missing.png"));
    eprintln!("particle 3D HDR probe: adapter {:?}, backend {:?}, driver {:?} {:?}, Rgba16Float -> Rgba8UnormSrgb, max channel error {max_delta}/255",
        adapter.name, adapter.backend, adapter.driver, adapter.driver_info);
}
