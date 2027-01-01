use super::gpu::{HIZ_CULL_WGSL, HIZ_DOWNSAMPLE_WGSL};
use super::*;
use me_base::{Vec3, Vec4};
use wgpu::naga::{front::wgsl, valid::{Capabilities, ValidationFlags, Validator}};

fn cpu_hiz_is_occluded(
    aabb_min: Vec3, aabb_max: Vec3, prev_vp: Mat4, depth_size: [u32; 2],
    mips: &[Vec<f32>], mip_sizes: &[[u32; 2]],
) -> bool {
    let mut min_uv = me_base::Vec2::splat(f32::INFINITY);
    let mut max_uv = me_base::Vec2::splat(f32::NEG_INFINITY);
    let mut min_z = f32::INFINITY;
    for i in 0..8 {
        let corner = Vec4::new(
            if i & 1 == 0 { aabb_min.x } else { aabb_max.x },
            if i & 2 == 0 { aabb_min.y } else { aabb_max.y },
            if i & 4 == 0 { aabb_min.z } else { aabb_max.z },
            1.0,
        );
        let clip = prev_vp * corner;
        if !clip.is_finite() || clip.w <= 1e-4 { return false; }
        let ndc = clip.truncate() / clip.w;
        let uv = me_base::Vec2::new(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        min_uv = min_uv.min(uv);
        max_uv = max_uv.max(uv);
        min_z = min_z.min(ndc.z);
    }
    if min_z <= 0.0 || min_z >= 1.0 - HIZ_DEPTH_BIAS
        || max_uv.x <= 0.0 || min_uv.x >= 1.0 || max_uv.y <= 0.0 || min_uv.y >= 1.0
    {
        return false;
    }
    let cmin = min_uv.clamp(me_base::Vec2::ZERO, me_base::Vec2::ONE);
    let cmax = max_uv.clamp(me_base::Vec2::ZERO, me_base::Vec2::ONE);
    let hiz_size = mip_sizes[0];
    let dpx0 = ((cmin.x * depth_size[0] as f32).floor() as i32 - 1).clamp(0, depth_size[0] as i32 - 1) as u32;
    let dpx1 = ((cmax.x * depth_size[0] as f32).floor() as i32 + 1).clamp(0, depth_size[0] as i32 - 1) as u32;
    let dpy0 = ((cmin.y * depth_size[1] as f32).floor() as i32 - 1).clamp(0, depth_size[1] as i32 - 1) as u32;
    let dpy1 = ((cmax.y * depth_size[1] as f32).floor() as i32 + 1).clamp(0, depth_size[1] as i32 - 1) as u32;
    let px0 = (dpx0 >> 1).min(hiz_size[0] - 1);
    let px1 = (dpx1 >> 1).min(hiz_size[0] - 1);
    let py0 = (dpy0 >> 1).min(hiz_size[1] - 1);
    let py1 = (dpy1 >> 1).min(hiz_size[1] - 1);
    let max_mip = mips.len() - 1;
    let span = (px1 - px0).max(py1 - py0);
    let mut level = if span > 1 { (u32::BITS - 1 - span.leading_zeros()).min(max_mip as u32) as usize } else { 0 };
    loop {
        let [mw, mh] = mip_sizes[level];
        let lx0 = (px0 >> level).min(mw - 1);
        let lx1 = (px1 >> level).min(mw - 1);
        let ly0 = (py0 >> level).min(mh - 1);
        let ly1 = (py1 >> level).min(mh - 1);
        if (lx1 - lx0 <= 1 && ly1 - ly0 <= 1) || level >= max_mip {
            let sample = |x: u32, y: u32| mips[level][(y * mw + x) as usize];
            let occ_max = sample(lx0, ly0).max(sample(lx1, ly0)).max(sample(lx0, ly1)).max(sample(lx1, ly1));
            return min_z > occ_max + HIZ_DEPTH_BIAS;
        }
        level += 1;
    }
}

fn build_cpu_pyramid(depth: &[f32], depth_size: [u32; 2]) -> (Vec<Vec<f32>>, Vec<[u32; 2]>) {
    let reduce = |src: &[f32], sw: u32, sh: u32| {
        let dw = (sw / 2).max(1);
        let dh = (sh / 2).max(1);
        let mut dst = vec![0.0f32; (dw * dh) as usize];
        for y in 0..dh {
            for x in 0..dw {
                let (sx, sy) = (x * 2, y * 2);
                let (x1, y1) = ((sx + 1).min(sw - 1), (sy + 1).min(sh - 1));
                let ex = x + 1 == dw && sw & 1 == 1 && sw > 1;
                let ey = y + 1 == dh && sh & 1 == 1 && sh > 1;
                let (x2, y2) = ((sx + 2).min(sw - 1), (sy + 2).min(sh - 1));
                let at = |ix: u32, iy: u32| src[(iy * sw + ix) as usize];
                let mut m = at(sx, sy).max(at(x1, sy)).max(at(sx, y1)).max(at(x1, y1));
                if ex { m = m.max(at(x2, sy)).max(at(x2, y1)); }
                if ey { m = m.max(at(sx, y2)).max(at(x1, y2)); }
                if ex && ey { m = m.max(at(x2, y2)); }
                dst[(y * dw + x) as usize] = m;
            }
        }
        (dst, [dw, dh])
    };
    let (mut cur, mut size) = reduce(depth, depth_size[0], depth_size[1]);
    let (mut mips, mut sizes) = (vec![cur.clone()], vec![size]);
    while size[0] > 1 || size[1] > 1 {
        (cur, size) = reduce(&cur, size[0], size[1]);
        mips.push(cur.clone());
        sizes.push(size);
    }
    (mips, sizes)
}

#[test]
fn hiz_shaders_validate_with_naga() {
    for (name, src) in [("hiz_downsample.wgsl", HIZ_DOWNSAMPLE_WGSL), ("hiz_cull.wgsl", HIZ_CULL_WGSL)] {
        let module = wgsl::parse_str(src).unwrap_or_else(|err| panic!("{name}: {}", err.emit_to_string(src)));
        Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module)
            .unwrap_or_else(|err| panic!("{name}: {}", err.emit_to_string(src)));
    }
}

#[test]
fn hiz_fallback_selection_covers_capabilities_and_limits() {
    let flags = wgpu::DownlevelFlags::COMPUTE_SHADERS | wgpu::DownlevelFlags::INDIRECT_EXECUTION;
    let features = wgpu::Features::INDIRECT_FIRST_INSTANCE;
    let limits = wgpu::Limits::default();
    assert_eq!(select_backend(false, wgpu::Backend::Vulkan, false, flags, features, &limits, true).0, OcclusionBackend::Disabled);
    assert_eq!(select_backend(true, wgpu::Backend::Dx12, false, flags, features, &limits, true), (OcclusionBackend::GpuHiZ, None));
    assert_eq!(select_backend(true, wgpu::Backend::Vulkan, false, flags, features, &limits, true), (OcclusionBackend::GpuHiZ, None));
    assert_eq!(select_backend(true, wgpu::Backend::Dx12, true, flags, features, &limits, true).0, OcclusionBackend::CpuCoarse);
    assert_eq!(select_backend(true, wgpu::Backend::Gl, false, flags, features, &limits, true).0, OcclusionBackend::CpuCoarse);
    assert_eq!(select_backend(true, wgpu::Backend::Vulkan, false, wgpu::DownlevelFlags::INDIRECT_EXECUTION, features, &limits, true).0, OcclusionBackend::CpuCoarse);
    assert_eq!(select_backend(true, wgpu::Backend::Vulkan, false, wgpu::DownlevelFlags::COMPUTE_SHADERS, features, &limits, true).0, OcclusionBackend::CpuCoarse);
    assert_eq!(select_backend(true, wgpu::Backend::Vulkan, false, flags, wgpu::Features::empty(), &limits, true).0, OcclusionBackend::CpuCoarse);
    assert_eq!(select_backend(true, wgpu::Backend::BrowserWebGpu, false, flags, features, &limits, false).0, OcclusionBackend::CpuCoarse);
    let low = wgpu::Limits { max_storage_buffers_per_shader_stage: 2, ..limits };
    assert_eq!(select_backend(true, wgpu::Backend::BrowserWebGpu, false, flags, features, &low, true).0, OcclusionBackend::CpuCoarse);
}

#[test]
fn hiz_npot_max_reduce_preserves_every_far_texel() {
    for size in [[1, 1], [3, 5], [17, 45], [63, 37], [128, 72]] {
        let [w, h] = size;
        for hole_y in [0, h / 2, h - 1] {
            for hole_x in [0, w / 2, w - 1] {
                let mut depth = vec![0.25f32; (w * h) as usize];
                depth[(hole_y * w + hole_x) as usize] = 0.95;
                let (mips, sizes) = build_cpu_pyramid(&depth, size);
                let px = (hole_x >> 1).min(sizes[0][0] - 1);
                let py = (hole_y >> 1).min(sizes[0][1] - 1);
                for (level, (&[mw, mh], data)) in sizes.iter().zip(&mips).enumerate() {
                    let lx = (px >> level).min(mw - 1);
                    let ly = (py >> level).min(mh - 1);
                    assert_eq!(data[(ly * mw + lx) as usize], 0.95, "size={size:?} hole=({hole_x},{hole_y}) mip={level}");
                }
            }
        }
    }
}

#[test]
fn hiz_aabb_test_culls_occluded_and_preserves_edge_cases() {
    let size = [128u32, 72];
    let cam = crate::ExtractedCamera::from_pose_perspective(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 60.0, 128.0 / 72.0, 0.1, 100.0);
    let vp = cam.proj * cam.view;
    let mut depth = vec![1.0f32; (size[0] * size[1]) as usize];
    let wall_clip = vp * Vec4::new(0.0, 0.0, -2.0, 1.0);
    let wall_z = wall_clip.z / wall_clip.w;
    for y in 10..62 {
        for x in 20..108 {
            depth[(y * size[0] + x) as usize] = wall_z;
        }
    }
    let (mips, sizes) = build_cpu_pyramid(&depth, size);
    assert!(cpu_hiz_is_occluded(Vec3::new(-0.4, -0.4, -10.5), Vec3::new(0.4, 0.4, -9.5), vp, size, &mips, &sizes));
    assert!(!cpu_hiz_is_occluded(Vec3::new(-0.4, -0.4, -1.5), Vec3::new(0.4, 0.4, -1.0), vp, size, &mips, &sizes));
    assert!(!cpu_hiz_is_occluded(Vec3::new(4.0, -0.4, -10.5), Vec3::new(5.5, 0.4, -9.5), vp, size, &mips, &sizes));
    assert!(!cpu_hiz_is_occluded(Vec3::new(-0.4, -0.4, -10.0), Vec3::new(0.4, 0.4, 0.5), vp, size, &mips, &sizes));
    assert!(!cpu_hiz_is_occluded(Vec3::NAN, Vec3::ZERO, vp, size, &mips, &sizes));
    assert!(!cpu_hiz_is_occluded(Vec3::new(50.0, 0.0, -10.0), Vec3::new(51.0, 1.0, -9.0), vp, size, &mips, &sizes));
    assert!(!cpu_hiz_is_occluded(Vec3::new(-0.2, -0.2, -120.0), Vec3::new(0.2, 0.2, -110.0), vp, size, &mips, &sizes));

    let ortho = crate::ExtractedCamera::from_pose_ortho(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 2.0, 128.0 / 72.0);
    let ovp = ortho.proj * ortho.view;
    let owall = ovp * Vec4::new(0.0, 0.0, -3.0, 1.0);
    let mut odepth = vec![1.0f32; (size[0] * size[1]) as usize];
    for y in 8..64 {
        for x in 16..112 { odepth[(y * size[0] + x) as usize] = owall.z / owall.w; }
    }
    let (omips, osizes) = build_cpu_pyramid(&odepth, size);
    assert!(cpu_hiz_is_occluded(Vec3::new(-0.5, -0.5, -10.0), Vec3::new(0.5, 0.5, -9.0), ovp, size, &omips, &osizes));
    assert!(!cpu_hiz_is_occluded(Vec3::new(-0.5, -0.5, -2.0), Vec3::new(0.5, 0.5, -1.0), ovp, size, &omips, &osizes));
}

#[cfg(feature = "ron-format")]
#[test]
fn render_pipeline_asset_occlusion_culling_defaults_true_on_legacy_ron() {
    let asset = crate::RenderPipelineAsset::default();
    assert!(asset.occlusion_culling);
    let encoded = ron::to_string(&asset).unwrap();
    let stripped = encoded.replace("occlusion_culling:true,", "").replace(",occlusion_culling:true", "");
    assert_ne!(stripped, encoded);
    let decoded: crate::RenderPipelineAsset = ron::from_str(&stripped).unwrap();
    assert!(decoded.occlusion_culling);
}

#[test]
fn hiz_history_rejects_small_view_changes_resize_and_resource_changes() {
    let base = crate::ExtractedCamera::from_pose_perspective(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 60.0, 16.0 / 9.0, 0.1, 100.0);
    let frame = HiZFrame {
        view_proj: base.proj * base.view, depth_size: [128, 72], msaa_4x: false,
        albedo_count: 1, sampler: AnisotropicMode::default(), mip_bias: 0.0,
    };
    let resources = Arc::new(());
    let history = HiZHistory { frame, resources: Arc::downgrade(&resources) };
    assert!(history.matches_view(&frame, &resources));
    for (eye, direction, fov) in [
        (Vec3::new(0.001, 0.0, 0.0), Vec3::NEG_Z, 60.0),
        (Vec3::ZERO, Vec3::new(0.001, 0.0, -1.0).normalize(), 60.0),
        (Vec3::ZERO, Vec3::NEG_Z, 60.001),
    ] {
        let camera = crate::ExtractedCamera::from_pose_perspective(eye, direction, Vec3::Y, fov, 16.0 / 9.0, 0.1, 100.0);
        let changed_frame = HiZFrame { view_proj: camera.proj * camera.view, ..frame };
        assert!(!history.matches_view(&changed_frame, &resources));
    }
    assert!(!history.matches_view(&HiZFrame { depth_size: [129, 72], ..frame }, &resources));
    assert!(!history.matches_view(&frame, &Arc::new(())));
    let mut hiz = HiZOcclusion { history: Some(history), last_gpu_culled: 2, ..Default::default() };
    hiz.record_non_gpu(OcclusionBackend::Disabled, None, 0, 0);
    assert!(hiz.history.is_none());
    assert_eq!(hiz.last_occluded(), 0);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn hiz_gpu_multi_frame_pixel_identical_and_camera_cut_safe() {
    use crate::{ExtractedCamera, ExtractedDirLight, ExtractedMeshDraw, ExtractedScene, FrameTarget, pbr_pipeline::SceneRenderer};
    use me_gpu::{GpuDeviceConfig, OffscreenCaptureTarget};

    let size = [320u32, 180];
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless GPU device");
    let output = OffscreenCaptureTarget::new(&gpu, size[0], size[1]);
    let mut renderer = SceneRenderer::new(gpu.clone(), output.format);
    let mut scene = ExtractedScene::material_preview(None, size[0] as f32 / size[1] as f32);
    scene.env.ssao_enabled = false;
    scene.env.bloom_enabled = false;
    scene.point_lights.clear();
    scene.dir_light = Some(ExtractedDirLight {
        source: None, cast_shadows: true, direction: Vec3::new(0.4, -0.8, -0.6).normalize(),
        color: Vec3::ONE, intensity: 3.0, ..Default::default()
    });
    let mut world = me_ecs::World::new();
    let base = scene.draws[0].clone();
    let mut cube = |pos: Vec3, scale: Vec3, color: [f32; 4]| ExtractedMeshDraw {
        entity: world.spawn_empty().id(),
        mesh_id: 0,
        dynamic_occlusion: true,
        static_occlusion: false,
        model: Mat4::from_translation(pos) * Mat4::from_scale(scale),
        base_color: color,
        ..base.clone()
    };
    let wall = cube(Vec3::new(0.0, 0.0, -3.0), Vec3::new(4.0, 3.0, 0.4), [0.35, 0.4, 0.5, 1.0]);
    let hidden_a = cube(Vec3::new(-0.5, 0.0, -6.5), Vec3::splat(0.6), [0.9, 0.1, 0.1, 1.0]);
    let hidden_b = cube(Vec3::new(0.5, 0.2, -8.0), Vec3::splat(0.6), [0.1, 0.9, 0.1, 1.0]);
    let side_vis = cube(Vec3::new(3.0, 0.0, -6.5), Vec3::splat(0.7), [0.9, 0.8, 0.1, 1.0]);
    let floor = cube(Vec3::new(0.0, -1.6, -5.0), Vec3::new(14.0, 0.2, 12.0), [0.5, 0.5, 0.5, 1.0]);
    scene.draws = vec![wall.clone(), hidden_a.clone(), hidden_b.clone(), side_vis, floor];
    scene.camera = ExtractedCamera::from_pose_perspective(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 60.0, size[0] as f32 / size[1] as f32, 0.1, 50.0);
    let target = || FrameTarget { color: &output.view, depth: None, size, format: output.format };

    scene.pipeline.occlusion_culling = false;
    let _ = renderer.render_urp_frame(&scene, target(), None, None).unwrap().unwrap();
    let baseline = output.readback_rgba8(&gpu).unwrap();

    scene.pipeline.occlusion_culling = true;
    let f0 = renderer.render_urp_frame(&scene, target(), None, None).unwrap().unwrap();
    let s0 = renderer.occlusion_stats();
    if s0.mode == "hiz_gpu" {
        use crate::pipeline_asset::AntiAliasingMode;

        let render = |r: &mut SceneRenderer, scene: &ExtractedScene| r.render_urp_frame(scene, target(), None, None).unwrap().unwrap();
        let pixels = || output.readback_rgba8(&gpu).unwrap();
        let original_draws = scene.draws.clone();
        let original_camera = scene.camera;
        let warm = |r: &mut SceneRenderer, scene: &mut ExtractedScene| {
            scene.pipeline.occlusion_culling = true;
            render(r, scene);
            render(r, scene);
            let stats = r.flush_occlusion_stats();
            assert!(stats.occluded_meshes >= 2, "expected two occluded cubes before scene change, got {stats:?}");
        };
        let check_changed = |r: &mut SceneRenderer, scene: &mut ExtractedScene, label: &str| {
            render(r, scene);
            let actual = pixels();
            let stats = r.flush_occlusion_stats();
            assert_eq!(stats.tested_meshes, 0, "{label}: history must be ignored on this frame");
            assert_eq!(stats.occluded_meshes, 0, "{label}: stale counts");
            scene.pipeline.occlusion_culling = false;
            render(r, scene);
            assert_eq!(actual, pixels(), "{label}: optimized frame differs from disabled baseline");
        };

        assert!(s0.camera_cut, "first frame must treat history as camera cut");
        assert_eq!(f0.occluded_meshes, 0);
        let _ = renderer.render_urp_frame(&scene, target(), None, None).unwrap().unwrap();
        let opt = output.readback_rgba8(&gpu).unwrap();
        let s1 = renderer.flush_occlusion_stats();
        assert_eq!(s1.mode, "hiz_gpu");
        assert!(!s1.camera_cut);
        assert!(s1.occluded_meshes >= 2, "expected occluded cubes behind wall, got {s1:?}");
        assert_eq!(opt, baseline, "Hi-Z occluded frame must match baseline pixel-for-pixel");

        scene.draws.remove(0);
        check_changed(&mut renderer, &mut scene, "removed wall");

        scene.draws.clone_from(&original_draws);
        warm(&mut renderer, &mut scene);
        scene.draws[0].model = Mat4::from_translation(Vec3::new(12.0, 0.0, 0.0)) * wall.model;
        check_changed(&mut renderer, &mut scene, "moved wall");

        scene.draws.clone_from(&original_draws);
        scene.draws[2].model = Mat4::from_translation(Vec3::new(3.7, 0.0, 0.0)) * hidden_b.model;
        warm(&mut renderer, &mut scene);
        scene.camera = ExtractedCamera::from_pose_perspective(Vec3::new(1.4, 0.0, 0.0), Vec3::NEG_Z, Vec3::Y, 60.0, size[0] as f32 / size[1] as f32, 0.1, 50.0);
        check_changed(&mut renderer, &mut scene, "small camera translation");

        scene.camera = original_camera;
        scene.draws.clone_from(&original_draws);
        warm(&mut renderer, &mut scene);
        scene.pipeline.occlusion_culling = false;
        render(&mut renderer, &scene);
        let disabled = pixels();
        scene.pipeline.occlusion_culling = true;
        render(&mut renderer, &scene);
        let reenabled = renderer.flush_occlusion_stats();
        assert!(reenabled.camera_cut);
        assert_eq!(reenabled.tested_meshes, 0);
        assert_eq!(reenabled.occluded_meshes, 0);
        assert_eq!(pixels(), disabled);
        render(&mut renderer, &scene);
        assert!(renderer.flush_occlusion_stats().occluded_meshes >= 2);

        scene.camera = ExtractedCamera::from_pose_perspective(Vec3::new(0.0, 0.5, -12.0), Vec3::Z, Vec3::Y, 60.0, size[0] as f32 / size[1] as f32, 0.1, 50.0);
        check_changed(&mut renderer, &mut scene, "camera cut");

        if gpu.caps.supports_msaa_4x {
            scene.camera = original_camera;
            scene.pipeline.anti_aliasing = AntiAliasingMode::Msaa4x;
            let mut partial_wall = wall.clone();
            // A uniform alpha equal to the cutoff writes two samples of every covered pixel.
            partial_wall.tex_extra[2] = 0.5;
            partial_wall.base_color[3] = 0.5;
            partial_wall.metallic_roughness_model[3] = 0.0;
            scene.draws = vec![partial_wall];
            render(&mut renderer, &scene);
            let wall_only = pixels();
            scene.draws.extend([hidden_a, hidden_b]);
            render(&mut renderer, &scene);
            let partial_baseline = pixels();
            assert_ne!(wall_only, partial_baseline, "hidden cubes must be visible through uncovered samples");

            scene.pipeline.occlusion_culling = true;
            render(&mut renderer, &scene);
            render(&mut renderer, &scene);
            let stats = renderer.flush_occlusion_stats();
            assert!(stats.tested_meshes >= 2, "expected GPU tests behind the partially covering wall, got {stats:?}");
            assert_eq!(stats.occluded_meshes, 0);
            assert_eq!(pixels(), partial_baseline, "MSAA Hi-Z must preserve geometry visible through uncovered samples");
        }

        scene.draws = original_draws;
    } else {
        assert_eq!(s0.mode, "cpu_coarse");
        assert!(s0.occluded_meshes >= 2, "expected CPU coarse fallback to cull hidden cubes, got {s0:?}");
        assert_eq!(output.readback_rgba8(&gpu).unwrap(), baseline);
    }

    // Explicit software-adapter fallback check.
    let mut sw_gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: true, ..Default::default() }).expect("sw check device");
    Arc::get_mut(&mut sw_gpu).unwrap().caps.is_software = true;
    let sw_out = OffscreenCaptureTarget::new(&sw_gpu, size[0], size[1]);
    let mut sw_renderer = SceneRenderer::new(sw_gpu.clone(), sw_out.format);
    scene.camera = ExtractedCamera::from_pose_perspective(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, 60.0, size[0] as f32 / size[1] as f32, 0.1, 50.0);
    scene.pipeline.occlusion_culling = false;
    let _ = sw_renderer.render_urp_frame(&scene, FrameTarget { color: &sw_out.view, depth: None, size, format: sw_out.format }, None, None).unwrap().unwrap();
    let sw_base = sw_out.readback_rgba8(&sw_gpu).unwrap();
    scene.pipeline.occlusion_culling = true;
    let sw_stats = sw_renderer.render_urp_frame(&scene, FrameTarget { color: &sw_out.view, depth: None, size, format: sw_out.format }, None, None).unwrap().unwrap();
    assert_eq!(sw_renderer.occlusion_stats().mode, "cpu_coarse");
    assert!(sw_stats.occluded_meshes >= 2, "expected cpu_coarse to cull hidden cubes, got {sw_stats:?}");
    assert_eq!(sw_out.readback_rgba8(&sw_gpu).unwrap(), sw_base);
}
