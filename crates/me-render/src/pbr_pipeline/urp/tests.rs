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
