use super::*;
use me_gpu::{CanvasEffect, CanvasEffectSource, CanvasMask, CanvasMaskStencil};

fn sprite(bounds: [f32; 4], slot: u16, tint: [f32; 4]) -> OrderedQuad {
    OrderedQuad::sprite(bounds, [0.0, 0.0, 1.0, 1.0], tint, slot, QuadFilter::Nearest, None)
}

fn solid(bounds: [f32; 4], color: [f32; 4]) -> OrderedQuad { OrderedQuad::solid(bounds, color, 0.0, None) }

fn stencil_pixel(depth: usize) -> [u8; 4] {
    let [_, r, g, b] = CANVAS_STENCIL_PALETTE[depth].to_be_bytes();
    [r, g, b, 255]
}

#[test]
fn frame_debugger_skips_canvas_pass_when_empty_effect_is_rejected() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() }).unwrap();
    let mut renderer = SceneRenderer::new(gpu, FORMAT);
    let mut world = me_ecs::World::new();
    let scene = ortho_scene(&mut world);
    let effect = OrderedPrimitive::CanvasEffect(Arc::new(CanvasEffect {
        origin: [0.0; 2], size: [8, 8], paint_to_grid: Mat4::IDENTITY, source: Vec::new(), shadow: None, outline: None,
    }));

    let canvas = CanvasDraw { primitives: std::slice::from_ref(&effect), glyph_atlas: None };
    let empty = renderer.capture_frame_debug(capture_input(&scene, canvas), None).unwrap();
    assert!(!empty.report().passes.iter().any(|pass| pass.pass_label == "canvas_overlay_2d"));
    assert_contiguous(empty.report());

    let primitives = [effect, OrderedPrimitive::Quad(solid([0.0, 0.0, 8.0, 8.0], [1.0; 4]))];
    let canvas = CanvasDraw { primitives: &primitives, glyph_atlas: None };
    let visible = renderer.capture_frame_debug(capture_input(&scene, canvas), None).unwrap();
    assert_contiguous(visible.report());
    let pass = visible.report().passes.iter().find(|pass| pass.pass_label == "canvas_overlay_2d").unwrap();
    if matches!(visible.report().gpu_timing_mode, GpuTimingMode::Hardware { .. }) {
        assert!(pass.gpu_time_ms.is_some());
    }
}

#[test]
fn canvas_stencil8_orders_masks_and_inspects_replay_without_color_side_effects() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, disable_timestamp_query: true, ..Default::default() }).unwrap();
    let mut renderer = SceneRenderer::new(gpu.clone(), FORMAT);
    let mut table = BindlessTextureTable::new(&gpu, 1);
    let thresholds = table.upload_rgba8(&gpu, 4, 1, &[255, 255, 255, 0, 255, 255, 255, 12, 255, 255, 255, 13, 255, 255, 255, 255], true);
    let opaque = table.upload_rgba8(&gpu, 1, 1, &[255; 4], true);
    renderer.frame_2d.textures = Some(table);
    let mut world = me_ecs::World::new();
    let scene = ortho_scene(&mut world);
    let background = [32, 64, 128, 255];
    let screen = OrderedQuadSpace::Screen(SIZE).view_proj();
    let project = |quad| ProjectedQuad::new(quad, Mat4::IDENTITY, screen, &[], None).unwrap();
    let source = OrderedQuadSource { entity_bits: world.spawn_empty().id().to_bits(), sprite_guid: None, sprite_slice_id: 0, sprite_sort_key: None };
    let pieces = [
        project(sprite([0.0, 0.0, 32.0, 16.0], thresholds, [0.0; 4]).with_debug_source(source)),
        project(sprite([24.0, 0.0, 16.0, 16.0], opaque, [0.0; 4]).with_debug_source(source)),
    ];
    let mut pushes = Vec::new();
    let mut pops = Vec::new();
    let pre = OrderedPrimitive::Quad(solid([48.0, 0.0, 8.0, 8.0], [1.0; 4]));
    pushes.push(pre);
    for depth in 0..8 {
        let cutoff = match depth { 0 => 0.0, 7 => 1.0, _ => 0.05 };
        let mask = CanvasMask::new(pieces.to_vec(), cutoff).unwrap();
        let (push, pop) = mask.pair(depth, false).unwrap();
        pushes.push(push);
        pops.push(pop);
    }
    assert!(CanvasMask::new(pieces.to_vec(), 0.05).unwrap().pair(8, false).is_none());
    let layer = |color| project(solid([0.0, 0.0, 48.0, 24.0], color));
    pushes.push(OrderedPrimitive::CanvasEffect(Arc::new(CanvasEffect {
        origin: [0.0; 2], size: [48, 24], paint_to_grid: Mat4::IDENTITY,
        source: vec![CanvasEffectSource { quad: solid([16.0, 0.0, 32.0, 16.0], [1.0; 4]), sectors: None }],
        shadow: Some(layer([1.0, 0.0, 0.0, 1.0])),
        outline: Some((layer([1.0, 1.0, 0.0, 1.0]), 1.0)),
    })).with_stencil_depth(8));
    pushes.push(OrderedPrimitive::Quad(solid([0.0, 8.0, 48.0, 8.0], [0.0, 1.0, 0.0, 1.0])).with_stencil_depth(8));
    pushes.extend(pops.into_iter().rev());
    let visible = CanvasMask::new(vec![project(sprite([48.0, 20.0, 8.0, 8.0], opaque, [1.0, 0.0, 0.0, 1.0]))], 0.05).unwrap();
    let (push, pop) = visible.pair(0, true).unwrap();
    pushes.extend([push, pop, OrderedPrimitive::Quad(solid([0.0, 36.0, 8.0, 8.0], [1.0; 4]))]);
    let canvas = || CanvasDraw { primitives: &pushes, glyph_atlas: None };
    let stencil_options = FrameDebugPreviewOptions { attachment: InspectAttachmentKind::Stencil, ..Default::default() };
    let mut frozen = renderer.capture_frame_debug(capture_input(&scene, canvas()), None).unwrap();
    let (live, stats) = renderer.render_headless_capture_with_draws(&scene, SIZE[0], SIZE[1], canvas()).unwrap();
    assert_eq!(stats.frame_2d.canvas_effects.color_layers, 2);
    assert_eq!(max_diff(&live, &frozen.preview().read_rgba8(&gpu).unwrap()), 0);
    let report = frozen.report();
    let pass = report.passes.last().unwrap();
    let stencil = report.canvas_mask_stencil().unwrap();
    assert_eq!((stencil.name.as_str(), stencil.format.as_str(), stencil.size, stencil.clear, stencil.stored, stencil.inspectable),
        (CanvasMaskStencil::NAME, "Stencil8", SIZE, Some(0), true, true));
    let start = pass.event_range.0 as usize;
    let events = &report.events[start..pass.event_range.1 as usize];
    assert_eq!(events.iter().map(|e| e.stage_tag.as_str()).collect::<Vec<_>>(), [
        "canvas_quad_batch", "canvas_mask_push", "canvas_mask_push", "canvas_mask_push", "canvas_mask_push", "canvas_mask_push", "canvas_mask_push",
        "canvas_mask_push", "canvas_mask_push", "canvas_masked_draw", "canvas_masked_draw",
        "canvas_mask_pop", "canvas_mask_pop", "canvas_mask_pop", "canvas_mask_pop", "canvas_mask_pop", "canvas_mask_pop", "canvas_mask_pop", "canvas_mask_pop",
        "canvas_mask_push", "canvas_mask_pop", "canvas_quad_batch",
    ]);
    let mask_event = &events[1];
    assert_eq!(mask_event.kind, FrameEventKind::Draw { vertices: (0, 3), instances: (0, 4) });
    assert!(mask_event.inspectable_attachments.contains(&InspectAttachmentKind::Stencil));
    assert_eq!(mask_event.quad_sources.iter().map(|span| span.instances).collect::<Vec<_>>(), [(0, 2), (2, 4)]);
    assert_eq!(events[9].state.stencil_reference, Some(8));
    assert_eq!(events[9].state.stencil_write_mask, Some(0));
    assert_eq!(events[10].state.stencil_reference, Some(8));
    let before_canvas = renderer.replay_frame_debug(&mut frozen, None, (start - 1) as u32, stencil_options).unwrap().read_rgba8(&gpu).unwrap();
    assert!(before_canvas.as_chunks::<4>().0.iter().all(|&sample| sample == stencil_pixel(0)));
    let mut replay = |offset, options| renderer.replay_frame_debug(&mut frozen, None, (start + offset) as u32, options).unwrap().read_rgba8(&gpu).unwrap();
    let before = replay(0, Default::default());
    for depth in 1..=8 {
        let at_push = replay(depth, stencil_options);
        assert_eq!(pixel(&at_push, 4, 4), stencil_pixel(0));
        assert_eq!(pixel(&at_push, 12, 4), stencil_pixel(1));
        assert_eq!(pixel(&at_push, 20, 4), stencil_pixel(if depth == 8 { 7 } else { depth }));
        assert_eq!(pixel(&at_push, 28, 4), stencil_pixel(depth));
        assert_eq!(pixel(&at_push, 36, 4), stencil_pixel(depth));
        assert_eq!(max_diff(&before, &replay(depth, Default::default())), 0);
    }
    assert_eq!(max_diff(&replay(8, stencil_options), &replay(9, stencil_options)), 0);
    assert_eq!(max_diff(&replay(9, stencil_options), &replay(10, stencil_options)), 0);
    let effect_color = replay(9, Default::default());
    assert_eq!(pixel(&effect_color, 28, 4), [255, 0, 0, 255]);
    assert_eq!(pixel(&effect_color, 20, 4), background);
    assert_eq!(pixel(&effect_color, 44, 4), background);
    let last_child = replay(10, Default::default());
    assert_eq!(pixel(&last_child, 36, 12), [0, 255, 0, 255]);
    for offset in 11..=18 {
        let at_pop = replay(offset, stencil_options);
        assert_eq!(pixel(&at_pop, 28, 4), stencil_pixel(18 - offset));
        assert_eq!(max_diff(&last_child, &replay(offset, Default::default())), 0);
    }
    assert!(replay(18, stencil_options).as_chunks::<4>().0.iter().all(|&sample| sample == stencil_pixel(0)));
    assert_eq!(pixel(&replay(19, Default::default()), 52, 24), [255, 0, 0, 255]);
    assert_eq!(pixel(&replay(19, stencil_options), 52, 24), stencil_pixel(1));
    assert_eq!(pixel(&replay(20, stencil_options), 52, 24), stencil_pixel(0));
    assert_eq!(pixel(&live, 4, 40), [255; 4]);

    let plain = CanvasDraw { primitives: &pushes[..1], glyph_atlas: None };
    let plain = renderer.capture_frame_debug(capture_input(&scene, plain), None).unwrap();
    assert!(plain.report().passes.iter().all(|pass| pass.stencil_target.is_none()));
    let plain_draw = &plain.report().events[plain.last_step() as usize];
    assert_eq!(plain_draw.pipeline_label, "me-gpu-ordered-quad-pipeline");
    assert_eq!(plain_draw.inspectable_attachments, [InspectAttachmentKind::Color0]);
    assert_projected_canvas(&gpu, &mut renderer, opaque);
    eprintln!("{} {:?}: 2D and projected Canvas, eight levels, atomic Push/Pop, effect read-only, full reset, no unmasked stencil", gpu.caps.adapter_name, gpu.caps.backend);
}

fn assert_projected_canvas(gpu: &GpuDevice, renderer: &mut SceneRenderer, opaque: u16) {
    let scene = ExtractedScene::material_preview(None, SIZE[0] as f32 / SIZE[1] as f32);
    let camera = scene.frame_camera(SIZE, gpu.device.limits().max_texture_dimension_2d).unwrap();
    let target_projection = camera.target_view_proj();
    let inverse = target_projection.inverse();
    let unproject = |x: f32, y: f32| {
        let point = inverse * Vec4::new(2.0 * x / SIZE[0] as f32 - 1.0, 1.0 - 2.0 * y / SIZE[1] as f32, 0.5, 1.0);
        point.truncate() / point.w
    };
    let origin = unproject(0.0, 0.0);
    let camera_plane = Mat4::from_cols((unproject(1.0, 0.0) - origin).extend(0.0), (unproject(0.0, 1.0) - origin).extend(0.0),
        camera.forward.extend(0.0), origin.extend(1.0));
    let world_plane = camera_plane * Mat4::from_translation(Vec3::new(16.0, 0.0, 0.0)) * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2);
    for plane in [camera_plane, world_plane] {
        let project = |quad| ProjectedQuad::new(quad, plane, target_projection, &[], Some(camera.target_clip())).unwrap();
        let mask = CanvasMask::new(vec![project(sprite([0.0, 0.0, 16.0, 16.0], opaque, [0.0; 4]))], 0.05).unwrap();
        let (push, pop) = mask.pair(0, false).unwrap();
        let draw = OrderedPrimitive::Projected(project(solid([0.0, 0.0, 24.0, 24.0], [0.0, 1.0, 0.0, 1.0]))).with_stencil_depth(1);
        let primitives = [push, draw, pop];
        let canvas = || CanvasDraw { primitives: &primitives, glyph_atlas: None };
        let (live, _) = renderer.render_headless_capture_with_draws(&scene, SIZE[0], SIZE[1], canvas()).unwrap();
        let mut capture = renderer.capture_frame_debug(capture_input(&scene, canvas()), None).unwrap();
        assert_eq!(capture.report().submits, ["me-render-frame-encoder", "me-render-2d-frame"]);
        assert_eq!(max_diff(&live, &capture.preview().read_rgba8(gpu).unwrap()), 0);
        assert_eq!(pixel(&live, 8, 8), [0, 255, 0, 255]);
        let push = capture.report().passes.last().unwrap().event_range.0;
        let options = FrameDebugPreviewOptions { attachment: InspectAttachmentKind::Stencil, ..Default::default() };
        let at_push = renderer.replay_frame_debug(&mut capture, None, push, options).unwrap().read_rgba8(gpu).unwrap();
        assert_eq!(pixel(&at_push, 8, 8), stencil_pixel(1));
        assert_eq!(pixel(&at_push, 20, 8), stencil_pixel(0));
        let at_pop = renderer.replay_frame_debug(&mut capture, None, push + 2, options).unwrap().read_rgba8(gpu).unwrap();
        assert!(at_pop.as_chunks::<4>().0.iter().all(|&pixel| pixel == stencil_pixel(0)));
    }
}
