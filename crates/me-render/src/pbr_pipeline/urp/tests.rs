use super::*;

#[test]
fn bloom_target_reuse_keeps_two_sizes_and_releases_cached_views() {
    let Ok(gpu) = GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default()) else {
        eprintln!("bloom target reuse skipped: headless adapter unavailable");
        return;
    };
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    renderer.reuse_viewport_attachments = true;
    let scene = renderer.ensure_bloom_pyramid(864, 480);
    let inspector = renderer.ensure_bloom_pyramid(320, 180);
    assert_ne!(scene, inspector);
    assert_eq!(renderer.ensure_bloom_pyramid(864, 480), scene);
    assert_eq!(renderer.ensure_bloom_pyramid(320, 180), inspector);
    assert_eq!(renderer.probe_urp_allocations()[1], 8);

    // RenderTexture's auxiliary bloom state is tracked separately.
    renderer.swap_auxiliary_render_caches();
    renderer.frame_2d.render_texture_label = Some("test render texture".into());
    let auxiliary = renderer.ensure_bloom_pyramid(320, 180);
    assert_ne!(auxiliary, inspector);
    renderer.frame_2d.render_texture_label = None;
    renderer.swap_auxiliary_render_caches();
    assert_eq!(renderer.ensure_bloom_pyramid(864, 480), scene);
    // An oversized active pyramid is not retained after a viewport downsize.
    let large = renderer.ensure_bloom_pyramid(4096, 4096);
    assert_eq!(large[0].texture().width(), 1024);
    renderer.ensure_bloom_pyramid(320, 180);
    assert!(renderer.idle_bloom_pyramid.is_none());

    renderer.release_frame_targets();
    assert!(renderer.bloom_pyramid.is_none() && renderer.idle_bloom_pyramid.is_none());
    assert_ne!(renderer.ensure_bloom_pyramid(864, 480), scene);
}

#[test]
fn urp_ssao_full_resolution_allocates_both_targets_and_falls_back_for_software() {
    use crate::CanvasDraw;
    use crate::frame_debugger::{FrameDebugCaptureInput, FrameDebugTarget};

    let size = [96, 64];
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    // Keep the actual device and shader capabilities, while explicitly exercising each policy.
    for software in [false, true] {
        let mut gpu = me_gpu::GpuDevice::new_headless(me_gpu::GpuDeviceConfig {
            disable_timestamp_query: true,
            ..Default::default()
        }).expect("headless GPU device");
        std::sync::Arc::get_mut(&mut gpu).unwrap().caps.is_software = software;
        let mut renderer = SceneRenderer::new(gpu, format);
        let mut scene = crate::ExtractedScene::material_preview(None, size[0] as f32 / size[1] as f32);
        scene.env.ssao_enabled = true;

        for full_resolution in [false, true] {
            scene.pipeline.ssao_full_resolution = full_resolution;
            let capture = renderer.capture_frame_debug(FrameDebugCaptureInput {
                target: FrameDebugTarget::GameView,
                size,
                format,
                scene: &scene,
                canvas: CanvasDraw::default(),
                overlay: None,
            }, None).unwrap();
            let report = capture.report();
            let expected = if full_resolution && !software { [96, 64] } else { [48, 32] };
            for label in ["ssao_raw", "ssao_blurred"] {
                let resource = report.render_graph.graphs().iter().flat_map(|graph| &graph.resources)
                    .find(|resource| resource.label == label).unwrap_or_else(|| panic!("missing {label}"));
                assert_eq!([resource.desc.width, resource.desc.height], expected, "{label}, software={software}, full_resolution={full_resolution}");
                assert!(resource.physical_slot.is_some(), "{label} has no physical allocation");
                assert!(!resource.live_writers.is_empty() && !resource.live_readers.is_empty(), "{label} is unused");
            }
        }
    }
}

#[test]
fn urp_material_sampler_selects_each_tier_and_preserves_software_fallback() {
    for software in [false, true] {
        let Ok(mut gpu) = GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default()) else {
            eprintln!("material sampler check skipped: headless adapter unavailable");
            return;
        };
        std::sync::Arc::get_mut(&mut gpu).unwrap().caps.is_software = software;
        let renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
        let sampler = |tier| renderer.material_sampler(crate::RenderPipelineAsset::from_tier(tier).anisotropic_filtering);
        use crate::UrpQualityTier::{Balanced, HighFidelity, Performant, Ultra};
        let low = sampler(Performant);
        let medium = sampler(Balanced);
        let high = sampler(HighFidelity);
        assert!(std::ptr::eq(high, sampler(Ultra)));
        assert!(std::ptr::eq(low, sampler(Performant)));
        assert_eq!(std::ptr::eq(low, medium), software);
        assert_eq!(std::ptr::eq(medium, high), software);
        assert_eq!(std::ptr::eq(high, low), software);
    }
}

#[test]
fn urp_msaa_4x_a2c_and_4cascade_csm_render_without_validation_errors() {
    let Ok(gpu) = GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default()) else {
        eprintln!("msaa4x/csm check skipped: headless adapter unavailable");
        return;
    };
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut scene = crate::ExtractedScene::material_preview(None, 16.0 / 9.0);
    scene.pipeline = crate::RenderPipelineAsset::from_tier(crate::UrpQualityTier::Ultra);
    scene.pipeline.main_light_shadow_resolution = crate::ShadowResolution::Res2048;
    // Populate >12 draws including an alpha-cutout double-sided draw to exercise both 4-cascade CSM and A2C.
    let base = scene.draws[0].clone();
    scene.draws.clear();
    for i in 0..14 {
        let mut d = base.clone();
        d.model = me_base::Mat4::from_translation(me_base::Vec3::new((i as f32 - 6.5) * 0.4, 0.0, -(i as f32) * 0.35));
        if i % 3 == 0 {
            d.tex_extra[2] = 0.5; // alpha_cutoff
            d.tex_extra[3] = 1.0; // double_sided
        }
        scene.draws.push(d);
    }
    let (rgba, stats) = renderer.render_headless_capture(&scene, 160, 90).expect("msaa4x + csm capture");
    assert_eq!(rgba.len(), 160 * 90 * 4);
    assert_eq!(stats.draw_count, 14);
    assert!(stats.mean_luma > 0.05, "expected lit MSAA 4x + CSM frame, got luma={}", stats.mean_luma);
}

#[test]
fn transparent_msaa_disabled_when_mid_pass_splits_frame() {
    assert!(use_transparent_msaa(true, should_split_for_mid(false, false, false, false)));
    assert!(!use_transparent_msaa(false, should_split_for_mid(false, false, false, false)));
    assert!(!use_transparent_msaa(true, should_split_for_mid(true, false, false, false)));
    assert!(!use_transparent_msaa(true, should_split_for_mid(false, true, false, false)));
    assert!(!use_transparent_msaa(true, should_split_for_mid(false, false, true, false)));
    assert!(!use_transparent_msaa(true, should_split_for_mid(false, false, false, true)));
}

#[test]
fn singular_view_proj_falls_back_to_identity_inverse() {
    let singular = me_base::Mat4::from_diagonal(me_base::Vec4::new(1.0, 1.0, 0.0, 1.0));
    assert_eq!(globals::safe_inv_view_proj(singular), me_base::Mat4::IDENTITY);
    assert_eq!(globals::safe_inv_view_proj(me_base::Mat4::ZERO), me_base::Mat4::IDENTITY);
    let nan_mat = me_base::Mat4::from_diagonal(me_base::Vec4::splat(f32::NAN));
    assert_eq!(globals::safe_inv_view_proj(nan_mat), me_base::Mat4::IDENTITY);
    let valid = glam::camera::rh::proj::directx::perspective(60.0_f32.to_radians(), 16.0 / 9.0, 0.1, 100.0);
    let inv = globals::safe_inv_view_proj(valid);
    assert!(inv.is_finite());
    assert!((inv * valid).abs_diff_eq(me_base::Mat4::IDENTITY, 1e-4));
}

#[test]
fn cluster_params_disabled_when_projection_singular_or_view_non_finite() {
    let valid = glam::camera::rh::proj::directx::perspective(60.0_f32.to_radians(), 16.0 / 9.0, 0.25, 250.0);
    let mut singular_x = valid;
    singular_x.x_axis.x = 0.0;
    let mut singular_y = valid;
    singular_y.y_axis.y = 0.0;
    let nan_view = me_base::Mat4::from_diagonal(me_base::Vec4::splat(f32::NAN));

    // Confirm extract_perspective_near_far still returns Some on singular x/y axes.
    assert!(crate::clustered_lights::extract_perspective_near_far(singular_x).is_some());
    assert!(crate::clustered_lights::extract_perspective_near_far(singular_y).is_some());
    assert!(globals::resolve_cluster_nf(me_base::Mat4::IDENTITY, valid).is_some());

    let env = crate::SceneEnvironment::default();
    let urp = crate::RenderPipelineAsset::default();
    let camera = crate::ExtractedCamera::default();
    let csm = super::super::csm::CsmPlan::default();
    let build = |cluster_nf| {
        globals::build_frame_globals(globals::FrameGlobalsInput {
            env: &env,
            urp: &urp,
            camera: &camera,
            size: [1280, 720],
            internal_size: [1280, 720],
            output_format: wgpu::TextureFormat::Rgba8UnormSrgb,
            debug_mode: 0,
            msaa_4x: false,
            linear_capture: false,
            solid_clear: true,
            clear_color: [0.0; 4],
            fog_lin: [0.0; 4],
            cam_fwd: Vec3::NEG_Z,
            view_proj_mat: me_base::Mat4::IDENTITY,
            inv_view_proj_mat: me_base::Mat4::IDENTITY,
            unjittered_view_proj_mat: me_base::Mat4::IDENTITY,
            prev_view_proj_mat: me_base::Mat4::IDENTITY,
            csm: &csm,
            sun_resolution: None,
            shadow_size: 1,
            sun_layers: 0,
            dir_light: crate::extract::ExtractedDirLight::default(),
            gpu_lights_len: 32,
            local_vps: [[[[0.0; 4]; 4]; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS],
            first_probe: [0.0; 4],
            extra_reflection_probes: [[0.0; 4]; crate::reflection_probe::MAX_REFLECTION_PROBES - 1],
            reflection_probe_count: 0,
            reflection_probe_boxes_min: [[0.0; 4]; crate::reflection_probe::MAX_REFLECTION_PROBES],
            reflection_probe_boxes_max: [[0.0; 4]; crate::reflection_probe::MAX_REFLECTION_PROBES],
            env_mip_counts: [1, 1],
            surface_time: 0.0,
            wind_params: [0.0; 4],
            wind_extra: [0.0; 4],
            dof_active: false,
            motion_blur_active: false,
            cg_allow: false,
            ssr_active: false,
            vol_fog_active: false,
            taa_active: false,
            taa_slot: None,
            cluster_active: true,
            cluster_nf,
            has_additive_particles: false,
        })
    };

    for (view, proj) in [
        (me_base::Mat4::IDENTITY, singular_x),
        (me_base::Mat4::IDENTITY, singular_y),
        (nan_view, valid),
    ] {
        let nf = globals::resolve_cluster_nf(view, proj);
        assert!(nf.is_none());
        assert_eq!(build(nf).cluster_params_1[3], 0);
    }
    assert_eq!(build(globals::resolve_cluster_nf(me_base::Mat4::IDENTITY, valid)).cluster_params_1[3], 1);
}
