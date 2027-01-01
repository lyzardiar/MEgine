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
