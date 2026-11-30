use super::*;
use crate::{CameraClearFlags, CameraProjection, ExtractedSprite};
use me_gpu::{GpuDeviceConfig, OffscreenCaptureTarget, OrderedQuad};

const SIZE: [u32; 2] = [64, 48];
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

fn pixel(bytes: &[u8], x: usize, y: usize) -> [u8; 4] {
    bytes[(y * SIZE[0] as usize + x) * 4..][..4].try_into().unwrap()
}

fn max_diff(live: &[u8], frozen: &[u8]) -> u8 {
    assert_eq!(live.len(), frozen.len());
    live.iter().zip(frozen).map(|(a, b)| a.abs_diff(*b)).max().unwrap()
}

fn capture_input<'a>(scene: &'a ExtractedScene, canvas: CanvasDraw<'a>) -> FrameDebugCaptureInput<'a> {
    FrameDebugCaptureInput { target: FrameDebugTarget::GameView, scene, canvas, overlay: None, size: SIZE, format: FORMAT }
}

#[test]
fn frame_debug_core_keeps_glyphs_frozen_and_replays_2d_steps() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: true, ..Default::default() }).unwrap();
    let mut renderer = SceneRenderer::new(gpu.clone(), FORMAT);
    let mut scene = ExtractedScene::default();
    scene.camera.projection = CameraProjection::Orthographic;
    scene.camera.clear_flags = CameraClearFlags::SolidColor;
    scene.camera.clear_color = [32.0 / 255.0, 64.0 / 255.0, 128.0 / 255.0, 1.0];
    scene.camera.proj = glam::camera::rh::proj::directx::orthographic(-2.0, 2.0, -1.5, 1.5, 0.1, 50.0);
    scene.camera.view = Mat4::from_translation(me_base::Vec3::new(0.0, 0.0, -10.0));
    let mut world = me_ecs::World::new();
    scene.sprites.push(ExtractedSprite { entity: world.spawn_empty().id(), model: Mat4::IDENTITY, sprite_guid: None,
        sprite_slice_id: 0, sprite_path: String::new(), missing_texture: false,
        size: Some([1.0, 1.0]), color: [1.0, 1.0, 1.0, 1.0], flip_x: false, flip_y: false,
        draw_mode: me_base::SpriteDrawMode::Simple, sort_key: (0, 0, 0, 0) });
    let mut atlas = GlyphAtlas::new(&gpu, 512);
    let glyph = atlas.allocate_and_upload(&gpu, 2, 2, &[255; 16]).unwrap();
    let [u0, v0] = glyph.uv_min;
    let [u1, v1] = glyph.uv_max;
    let quads = [
        OrderedPrimitive::Quad(OrderedQuad::solid([0.0, 0.0, 8.0, 8.0], [0.0, 1.0, 0.0, 1.0], 0.0, None)),
        OrderedPrimitive::Quad(OrderedQuad::glyph([8.0, 0.0, 8.0, 8.0], [u0, v0, u1, v1], [1.0, 0.0, 0.0, 1.0], None)),
    ];
    let canvas = || CanvasDraw { primitives: &quads, glyph_atlas: Some(&atlas) };
    let (live, _) = renderer.render_headless_capture_with_draws(&scene, SIZE[0], SIZE[1], canvas()).unwrap();
    let mut frozen = renderer.capture_frame_debug(capture_input(&scene, canvas()), None).unwrap();
    assert_eq!(frozen.preview().size(), SIZE);
    assert_eq!(frozen.preview().attachment(), Some(InspectAttachmentKind::Color0));
    assert_eq!(max_diff(&live, &frozen.preview().read_rgba8(&gpu).unwrap()), 0);
    let report = frozen.report();
    assert_eq!(report.passes.iter().map(|pass| pass.pass_label.as_str()).collect::<Vec<_>>(),
        ["clear_2d_target", "world_sprites_2d", "canvas_overlay_2d"]);
    assert_eq!(report.events[0].kind, FrameEventKind::ClearPass);
    assert!(matches!(report.events[1].source, EventSourceSummary::QuadBatch { instance_count: 1, .. }));
    assert!(matches!(report.events[2].source, EventSourceSummary::QuadBatch { solid_quads: 1, glyph_quads: 1, .. }));
    assert_eq!(report.gpu_timing_mode, GpuTimingMode::Unsupported { reason: TimestampUnavailable::DisabledByFlag });
    assert!(report.total_gpu_time_ms.is_none() && report.passes.iter().all(|pass| pass.gpu_time_ms.is_none()));
    assert!(report.total_cpu_encode_us > 0.0);
    atlas.clear();
    let overwrite = atlas.allocate_and_upload(&gpu, 2, 2, &[0; 16]).unwrap();
    assert_eq!(overwrite.uv_min, glyph.uv_min);
    scene.camera.clear_color = [1.0; 4];

    let first = renderer.replay_frame_debug(&mut frozen, None, 0, Default::default()).unwrap().read_rgba8(&gpu).unwrap();
    assert!(first.as_chunks::<4>().0.iter().all(|&pixel| pixel == [32, 64, 128, 255]));
    let sprites = renderer.replay_frame_debug(&mut frozen, None, 1, Default::default()).unwrap().read_rgba8(&gpu).unwrap();
    assert_eq!(pixel(&sprites, 1, 1), [32, 64, 128, 255]);
    assert_ne!(pixel(&sprites, 32, 24), [32, 64, 128, 255]);
    let last = frozen.last_step();
    let final_preview = renderer.replay_frame_debug(&mut frozen, None, last, Default::default()).unwrap().read_rgba8(&gpu).unwrap();
    let glyph_pixel = pixel(&final_preview, 10, 1);
    assert!(glyph_pixel[0] > 128 && glyph_pixel[1] < 64);
    assert_eq!(max_diff(&live, &final_preview), 0);
    assert!(matches!(renderer.replay_frame_debug(&mut frozen, None, last + 1, Default::default()), Err(FrameDebugError::StepOutOfRange { .. })));
    renderer.reset_sprite_assets();
    assert!(!frozen.resources_valid(&renderer));
    assert!(matches!(renderer.replay_frame_debug(&mut frozen, None, last, Default::default()), Err(FrameDebugError::ResourcesChanged)));
    drop(frozen);
    assert_eq!(Arc::strong_count(&renderer.frame_debug_resources), 1);
    assert!(matches!(renderer.capture_frame_debug(FrameDebugCaptureInput { size: [0, 48], ..capture_input(&scene, CanvasDraw::default()) }, None),
        Err(FrameDebugError::TargetViewportUnavailable([0, 48]))));
    eprintln!("2D: 3 true events, clear RGBA 32/64/128/255, final max delta 0, glyph overwrite isolated");
}

#[test]
fn frame_debug_core_previews_shadow_depth_hdr_and_final_srgb() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let mut renderer = SceneRenderer::new(gpu.clone(), FORMAT);
    let scene = ExtractedScene::material_preview(None, SIZE[0] as f32 / SIZE[1] as f32);
    let (live, _) = renderer.render_headless_capture_with_draws(&scene, SIZE[0], SIZE[1], CanvasDraw::default()).unwrap();
    let mut frozen = renderer.capture_frame_debug(capture_input(&scene, CanvasDraw::default()), None).unwrap();
    assert_eq!(max_diff(&live, &frozen.preview().read_rgba8(&gpu).unwrap()), 0);
    let report = frozen.report();
    let step = |label: &str| report.passes.iter().find(|pass| pass.pass_label == label).unwrap().event_range.1 - 1;
    let [depth, forward, bloom, final_step] = ["shadow_csm_pass", "forward_pbr_pass", "bloom_down2", "resolve_cas_fxaa_pass"].map(step);
    assert_eq!(final_step, frozen.last_step());
    assert_eq!(report.events[forward as usize].preferred_attachment(InspectAttachmentKind::Depth), Some(InspectAttachmentKind::Depth));
    assert!(!report.passes[report.events[forward as usize].pass_index as usize].writes.is_empty());
    if gpu.caps.supports_timestamp_query {
        assert!(report.total_gpu_time_ms.is_some_and(|value| value.is_finite() && value >= 0.0));
        assert!(report.passes.iter().all(|pass| pass.gpu_time_ms.is_some_and(|value| value.is_finite() && value >= 0.0)));
    } else {
        assert!(report.total_gpu_time_ms.is_none());
    }
    let rgba = renderer.replay_frame_debug(&mut frozen, None, depth, Default::default()).unwrap().read_rgba8(&gpu).unwrap();
    assert_eq!(frozen.preview().attachment(), Some(InspectAttachmentKind::Depth));
    assert!(rgba.as_chunks::<4>().0.iter().all(|p| p[0] == p[1] && p[1] == p[2] && p[3] == 255));
    assert!(rgba.as_chunks::<4>().0.iter().any(|p| p[0] < 255));
    let rgba = renderer.replay_frame_debug(&mut frozen, None, forward, Default::default()).unwrap().read_rgba8(&gpu).unwrap();
    assert_eq!(frozen.preview().attachment(), Some(InspectAttachmentKind::Color0));
    assert!(rgba.as_chunks::<4>().0.iter().any(|p| p[0] > 0));
    let depth_options = FrameDebugPreviewOptions { attachment: InspectAttachmentKind::Depth, depth: DepthMapping::Linear, ..Default::default() };
    let depth_linear = renderer.replay_frame_debug(&mut frozen, None, forward, depth_options).unwrap().read_rgba8(&gpu).unwrap();
    assert!(depth_linear.as_chunks::<4>().0.iter().all(|p| p[0] == p[2]));
    let red = FrameDebugPreviewOptions { channel: FrameDebugChannel::R, exposure_ev: 1.0, ..Default::default() };
    let bloom_rgba = renderer.replay_frame_debug(&mut frozen, None, bloom, red).unwrap().read_rgba8(&gpu).unwrap();
    assert!(bloom_rgba.as_chunks::<4>().0.iter().all(|p| p[0] == p[2] && p[3] == 255));
    let final_rgba = renderer.replay_frame_debug(&mut frozen, None, final_step, Default::default()).unwrap().read_rgba8(&gpu).unwrap();
    assert_eq!(max_diff(&live, &final_rgba), 0);
    eprintln!("3D: depth fallback, HDR, bloom, and final max delta 0 on {}", gpu.caps.adapter_name);
}

#[test]
fn frame_debug_core_replays_pixel_camera_and_optional_overlay_submits() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let mut renderer = SceneRenderer::new(gpu.clone(), FORMAT);
    let overlay_renderer = EditorOverlayRenderer::new(&gpu, FORMAT);
    let mut world = me_ecs::World::new();
    let mut scene = ExtractedScene { active_camera: Some(world.spawn_empty().id()), ..Default::default() };
    scene.camera.projection = CameraProjection::Orthographic;
    scene.camera.clear_flags = CameraClearFlags::SolidColor;
    scene.camera.clear_color = [0.0, 0.25, 0.0, 1.0];
    scene.camera.view = Mat4::from_translation(me_base::Vec3::new(0.0, 0.0, -10.0));
    scene.camera.pixel_perfect_2d = Some(crate::PixelPerfectCamera2D { reference_resolution: [30, 20], assets_pixels_per_unit: 10 });
    let overlay = FrameDebugOverlay { draw: OverlayDrawDesc { show_grid: false, selection_model: Some(Mat4::IDENTITY), ..Default::default() },
        view_proj: Mat4::IDENTITY, use_depth: false };
    let mut frozen = renderer.capture_frame_debug(FrameDebugCaptureInput { target: FrameDebugTarget::SceneView, overlay: Some(overlay),
        ..capture_input(&scene, CanvasDraw::default()) }, Some(&overlay_renderer)).unwrap();
    assert_eq!(frozen.report().submits, ["me-render-2d-frame", "me-render-overlay-enc"]);
    assert_eq!(frozen.report().passes[0].pass_label, "clear_pixel_perfect_ref");
    assert_eq!(frozen.report().passes[0].color_target.as_ref().unwrap().size, [30, 20]);
    assert_eq!(frozen.report().passes[1].pass_label, "pixel_perfect_upscale");
    assert!(frozen.report().events.iter().skip(2).all(|event| event.submit_index == 1));
    let first = renderer.replay_frame_debug(&mut frozen, Some(&overlay_renderer), 0, Default::default()).unwrap().read_rgba8(&gpu).unwrap();
    assert_eq!(pixel(&first, 0, 0), [0, 64, 0, 255]);
    let integer_resolve = renderer.replay_frame_debug(&mut frozen, Some(&overlay_renderer), 1, Default::default()).unwrap().read_rgba8(&gpu).unwrap();
    assert_eq!(pixel(&integer_resolve, 0, 0), [0, 0, 0, 255]);
    assert_eq!(pixel(&integer_resolve, 11, 11), [0, 64, 0, 255]);
    if gpu.caps.supports_timestamp_query {
        assert!(frozen.report().passes.iter().all(|pass| pass.gpu_time_ms.is_some()));
    }
    eprintln!("pixel camera reference 30x20, integer resolve 64x48, overlay in submit 1");
}

#[test]
fn frame_debug_core_timestamp_limit_retains_tail_passes() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let target = OffscreenCaptureTarget::new(&gpu, 16, 16);
    let mut renderer = SceneRenderer::new(gpu.clone(), FORMAT);
    let scene = ExtractedScene::default();
    let mut report = renderer.capture_frame_debug(capture_input(&scene, CanvasDraw::default()), None).unwrap().report;
    report.passes.clear();
    report.events.clear();
    report.submits.clear();
    report.total_gpu_time_ms = None;
    let mut collector = GpuTimestampCollector::new(&gpu);
    let mut timestamp = collector.as_mut().and_then(GpuTimestampCollector::begin_frame);
    let mut trace = FrameTrace { run: CaptureRun::Capture { report: &mut report, timestamps: timestamp.as_mut() },
        cursor: DrawTruncateCursor::default(), pass_started: None, projection: Mat4::IDENTITY };
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    trace.begin_submit("test-overflow");
    let info = crate::frame_2d::color_pass("test-pass", &target.view, wgpu::LoadOp::Clear(wgpu::Color::BLACK));
    for _ in 0..MAX_TIMESTAMP_PASSES + 2 {
        let writes = trace.begin_pass(&info);
        me_gpu::OrderedQuadRenderer::clear_target_with_timing(&mut encoder, &target.view, wgpu::Color::BLACK, None, info.label, writes);
        trace.event(DebugEvent { kind: DebugEventKind::ClearPass, source_label: "test-pass", stage: "clear", mesh: None, pipeline: None, bindings: &[], cpu_encode_us: 1.0 });
        trace.end_pass(&gpu, &mut encoder, &info);
    }
    trace.end_submit(&mut encoder);
    gpu.queue.submit(Some(encoder.finish()));
    if let Some(pending) = timestamp.and_then(GpuTimestampFrame::request_readback) {
        report.apply_timestamps(pending.wait(&gpu).unwrap());
    }
    assert_eq!(report.events.len(), MAX_TIMESTAMP_PASSES as usize + 2);
    assert_eq!(report.passes.len(), MAX_TIMESTAMP_PASSES as usize + 2);
    assert!(report.passes[MAX_TIMESTAMP_PASSES as usize..].iter().all(|p| p.gpu_time_ms.is_none()));
    assert_eq!(report.timestamp_pool_exhausted, gpu.caps.supports_timestamp_query);
    assert_eq!(report.passes.iter().filter(|p| p.gpu_time_ms.is_some()).count(), if gpu.caps.supports_timestamp_query { MAX_TIMESTAMP_PASSES as usize } else { 0 });
    eprintln!("timestamp overflow: {} pass reports, {} timed", report.passes.len(), report.passes.iter().filter(|p| p.gpu_time_ms.is_some()).count());
}
