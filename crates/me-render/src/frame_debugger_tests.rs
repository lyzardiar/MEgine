use super::*;
use super::graph_tests::assert_graph_partition;
use crate::{CameraClearFlags, CameraProjection, CanvasOverlay, ExtractedSprite, SpriteTexture};
use me_base::Vec3;
use me_gpu::{BindlessTextureTable, GpuDeviceConfig, OffscreenCaptureTarget, OrderedQuad, OrderedQuadSource, OrderedQuadSpace, ProjectedQuad, QuadFilter, MAX_TIMESTAMP_PASSES};

#[path = "frame_debugger/canvas_mask_tests.rs"]
mod canvas_mask_tests;
#[path = "frame_debugger/lod_tests.rs"]
mod lod_tests;
#[path = "sprite_mask/tests.rs"]
mod sprite_mask_tests;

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

fn inspect_cut(report: &FrameCaptureReport, label: &str) -> u32 {
    report.passes.iter().find(|pass| pass.pass_label == label).unwrap().event_range.1 - 1
}

fn assert_contiguous(report: &FrameCaptureReport) {
    let mut next = 0;
    for (index, pass) in report.passes.iter().enumerate() {
        assert_eq!(pass.pass_index, index as u32);
        assert_eq!(pass.event_range.0, next);
        assert!(next < pass.event_range.1);
        for event_id in next..pass.event_range.1 {
            let event = &report.events[event_id as usize];
            assert_eq!((event.event_id, event.pass_index, event.submit_index), (event_id, pass.pass_index, pass.submit_index));
        }
        next = pass.event_range.1;
    }
    assert_eq!(next as usize, report.events.len());
}

fn sprite(world: &mut me_ecs::World, translation: Vec3, guid: Option<AssetGuid>, slice: u32, order: i32) -> ExtractedSprite {
    ExtractedSprite {
        entity: world.spawn_empty().id(), model: Mat4::from_translation(translation), sprite_guid: guid,
        sprite_slice_id: slice, sprite_path: String::new(), missing_texture: false, light_mode: crate::LightMode2D::Lit, normal_scale: 1.0, size: None,
        color: [1.0; 4], flip_x: false, flip_y: false, draw_mode: me_base::SpriteDrawMode::Simple, tile_mode: Default::default(), adaptive_threshold: 0.5, sort_key: (100, order, 0, 0), skin: None,
    }
}

fn ortho_scene(world: &mut me_ecs::World) -> ExtractedScene {
    let mut scene = ExtractedScene { active_camera: Some(world.spawn_empty().id()), ..Default::default() };
    scene.camera.projection = CameraProjection::Orthographic;
    scene.camera.clear_flags = CameraClearFlags::SolidColor;
    scene.camera.clear_color = [32.0 / 255.0, 64.0 / 255.0, 128.0 / 255.0, 1.0];
    scene.camera.proj = glam::camera::rh::proj::directx::orthographic(-2.0, 2.0, -1.5, 1.5, 0.1, 50.0);
    scene.camera.view = Mat4::from_translation(-Vec3::Z * 10.0);
    scene.camera.position = Vec3::Z * 10.0;
    scene
}

#[test]
fn frame_debug_source_span_lightmap_slice_ron_is_backward_compatible() {
    let mut span: QuadSourceSpan = ron::from_str(r#"(instances:(0,1),kind:"Sprite",entity_bits:42,sprite_guid:None,sprite_slice_id:5,sprite_sort_key:Some((100,3,0,0)))"#).unwrap();
    assert_eq!(span.lightmap_slice, None);
    assert_eq!(span.sprite_sort_key, Some((100, 3, 0, 0)));
    assert!(!ron::to_string(&span).unwrap().contains("lightmap_slice"));
    span.lightmap_slice = Some(0);
    assert_eq!(span, ron::from_str(&ron::to_string(&span).unwrap()).unwrap());
}

#[test]
fn frame_debug_2d_tracks_real_single_slot_and_array_draws_and_sources() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() }).unwrap();
    for slots in [1, 8] {
        let mut table = BindlessTextureTable::new(&gpu, slots);
        if slots > 1 && table.slots_per_page() < 3 {
            eprintln!("array test unavailable on {}: {} slots/page", gpu.caps.adapter_name, table.slots_per_page());
            continue;
        }
        let mut renderer = SceneRenderer::new(gpu.clone(), FORMAT);
        let guid_a = AssetGuid::from_hash(b"FrameDebug-red");
        let guid_b = AssetGuid::from_hash(b"FrameDebug-blue");
        let slot_a = table.upload_rgba8(&gpu, 1, 1, &[255, 0, 0, 255], true);
        let slot_b = table.upload_rgba8(&gpu, 1, 1, &[0, 0, 255, 255], true);
        for (guid, slot) in [(guid_a, slot_a), (guid_b, slot_b)] {
            renderer.frame_2d.sprites.insert((guid, 5), SpriteTexture { texture: slot, pixels_per_unit: 1.0,
                filter: QuadFilter::Nearest, ..Default::default() });
        }
        let pages = [usize::from(slot_a), usize::from(slot_b), usize::from(slot_a)];
        renderer.frame_2d.textures = Some(table);
        let mut world = me_ecs::World::new();
        let mut scene = ortho_scene(&mut world);
        scene.sprites = [(-1.25, guid_a), (0.0, guid_b), (1.25, guid_a)].into_iter().enumerate()
            .map(|(order, (x, guid))| sprite(&mut world, Vec3::new(x, 0.0, 0.0), Some(guid), 5, order as i32)).collect();
        let project = |quad| OrderedPrimitive::Projected(ProjectedQuad::new(quad, Mat4::IDENTITY,
            OrderedQuadSpace::Screen(SIZE).view_proj(), &[], None).unwrap());
        let mut source = |sprite_guid, sprite_slice_id| OrderedQuadSource {
            entity_bits: world.spawn_empty().id().to_bits(), sprite_guid, sprite_slice_id, sprite_sort_key: None,
        };
        let solid = source(None, 0);
        let sprite_tile = source(Some(guid_a), 5);
        let glyph = source(None, 0);
        let missing = source(Some(AssetGuid::from_hash(b"Missing")), 2);
        let mut atlas = GlyphAtlas::new(&gpu, 512);
        let region = atlas.allocate_and_upload(&gpu, 2, 2, &[255; 16]).unwrap();
        let [u0, v0] = region.uv_min;
        let [u1, v1] = region.uv_max;
        let quads = [
            project(OrderedQuad::solid([0.0, 0.0, 8.0, 8.0], [0.0, 1.0, 0.0, 1.0], 0.0, None).with_debug_source(solid)),
            project(OrderedQuad::sprite([8.0, 0.0, 8.0, 8.0], [0.0, 0.0, 1.0, 1.0], [1.0; 4], slot_a, QuadFilter::Nearest, None).with_debug_source(sprite_tile)),
            OrderedPrimitive::Quad(OrderedQuad::glyph([16.0, 0.0, 8.0, 8.0], [u0, v0, u1, v1], [1.0; 4], None).with_debug_source(glyph)),
            OrderedPrimitive::Quad(OrderedQuad::missing_sprite([24.0, 0.0, 8.0, 8.0], None).with_debug_source(missing)),
        ];
        let canvas = || CanvasDraw { primitives: &quads, glyph_atlas: Some(&atlas) };
        let (live, _) = renderer.render_headless_capture_with_draws(&scene, SIZE[0], SIZE[1], canvas()).unwrap();
        let mut frozen = renderer.capture_frame_debug(capture_input(&scene, canvas()), None).unwrap();
        assert_eq!(max_diff(&live, &frozen.preview().read_rgba8(&gpu).unwrap()), 0);
        let report = frozen.report();
        assert_contiguous(report);
        assert_eq!(report.schema_version, 2);
        assert_eq!(report.render_graph, RenderGraphCaptureState::NotApplicable { reason: NoGraphReason::PureOrtho2DBypass });
        assert_graph_partition(report);
        assert_eq!(report.submits, ["me-render-2d-frame"]);
        assert_eq!(report.passes.iter().map(|pass| pass.pass_label.as_str()).collect::<Vec<_>>(),
            ["clear_2d_target", "world_sprites_2d", "canvas_overlay_2d"]);
        let world_last = inspect_cut(report, "world_sprites_2d");
        let world_draws = &report.events[1..=world_last as usize];
        let expected_ranges = if slots == 1 { vec![(0, 1, pages[0]), (1, 2, pages[1]), (2, 3, pages[2])] } else { vec![(0, 3, 0)] };
        let recorded: Vec<_> = world_draws.iter().map(|event| {
            let FrameEventKind::Draw { vertices: (0, 4), instances: (start, end) } = event.kind else { panic!("unexpected world draw") };
            let EventSourceSummary::QuadBatch { texture_page, sprite_quads, .. } = event.source else { panic!("missing world quad summary") };
            assert_eq!(sprite_quads, end - start);
            (start, end, texture_page)
        }).collect();
        assert_eq!(recorded, expected_ranges);
        let world_sources: Vec<_> = world_draws.iter().flat_map(|draw| &draw.quad_sources).collect();
        assert_eq!(world_sources.len(), scene.sprites.len());
        for (i, (data, sprite)) in world_sources.into_iter().zip(&scene.sprites).enumerate() {
            assert_eq!((data.instances, data.entity_bits, data.sprite_guid, data.sprite_slice_id, data.sprite_sort_key),
                ((i as u32, i as u32 + 1), sprite.entity.to_bits(), sprite.sprite_guid, 5, Some(sprite.sort_key)));
        }
        let draws = &report.events[world_last as usize + 1..];
        assert_eq!(draws.len(), 2);
        assert_eq!(draws[0].kind, FrameEventKind::Draw { vertices: (0, 3), instances: (0, 4) });
        assert!(matches!(draws[0].source, EventSourceSummary::QuadBatch { instance_count: 4, solid_quads: 1, sprite_quads: 1, .. }));
        assert_eq!(draws[1].kind, FrameEventKind::Draw { vertices: (0, 4), instances: (0, 2) });
        assert!(matches!(draws[1].source, EventSourceSummary::QuadBatch { instance_count: 2, glyph_quads: 1, missing_quads: 1, .. }));
        assert_eq!(draws.iter().flat_map(|draw| &draw.quad_sources).map(|q| (q.kind.as_str(), q.entity_bits, q.instances)).collect::<Vec<_>>(),
            [("Solid", solid.entity_bits, (0, 2)), ("Sprite", sprite_tile.entity_bits, (2, 4)), ("Glyph", glyph.entity_bits, (0, 1)), ("Missing", missing.entity_bits, (1, 2))]);
        assert_eq!(draws[1].quad_sources[1].sprite_guid, missing.sprite_guid);
        let partial = renderer.replay_frame_debug(&mut frozen, None, world_last, Default::default()).unwrap().read_rgba8(&gpu).unwrap();
        assert_eq!(pixel(&partial, 1, 1), [32, 64, 128, 255]);
        assert_eq!(pixel(&partial, 12, 24), [255, 0, 0, 255]);
        assert_eq!(pixel(&partial, 32, 24), [0, 0, 255, 255]);
        assert_eq!(pixel(&partial, 52, 24), [255, 0, 0, 255]);
        if slots == 1 {
            let first = renderer.replay_frame_debug(&mut frozen, None, 1, Default::default()).unwrap().read_rgba8(&gpu).unwrap();
            assert_eq!(pixel(&first, 12, 24), [255, 0, 0, 255]);
            assert_eq!(pixel(&first, 32, 24), [32, 64, 128, 255]);
            assert_eq!(pixel(&first, 52, 24), [32, 64, 128, 255]);
        }
        let projected = renderer.replay_frame_debug(&mut frozen, None, world_last + 1, Default::default()).unwrap().read_rgba8(&gpu).unwrap();
        assert_eq!(pixel(&projected, 1, 1), [0, 255, 0, 255]);
        assert_eq!(pixel(&projected, 10, 1), [255, 0, 0, 255]);
        assert_eq!(pixel(&projected, 17, 1), [32, 64, 128, 255]);
        assert_eq!(pixel(&live, 1, 1), [0, 255, 0, 255]);
        eprintln!("{} {:?}: {slots} slots requested, {} real world draws, 2 Canvas draws, max final delta 0", gpu.caps.adapter_name, gpu.caps.backend, recorded.len());
    }
}

#[test]
fn frame_debug_2d_legacy_overlay_preserves_mixed_depth_and_stops_at_submit_boundary() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, disable_timestamp_query: true, ..Default::default() }).unwrap();
    let mut renderer = SceneRenderer::new(gpu.clone(), FORMAT);
    let mut world = me_ecs::World::new();
    let mut scene = ExtractedScene::material_preview(None, SIZE[0] as f32 / SIZE[1] as f32);
    // The sprite is behind the mesh. The existing 2D paint order still draws it after URP.
    scene.camera = ortho_scene(&mut world).camera;
    scene.sprites.push(sprite(&mut world, -Vec3::Z * 3.0, None, 0, 0));
    scene.sprites[0].color = [1.0, 0.0, 1.0, 1.0];
    let source = OrderedQuadSource { entity_bits: world.spawn_empty().id().to_bits(), sprite_guid: None, sprite_slice_id: 0, sprite_sort_key: None };
    let hud = [OrderedQuad::solid([0.0, 0.0, 8.0, 8.0], [0.0, 1.0, 0.0, 1.0], 0.0, None).with_debug_source(source)];
    let ordered = hud.map(OrderedPrimitive::Quad);
    let canvas = || CanvasDraw { primitives: &ordered, glyph_atlas: None };
    let capture = renderer.capture_frame_debug(capture_input(&scene, canvas()), None).unwrap();
    let mut report = capture.report().clone();
    let resolve = inspect_cut(&report, "resolve_cas_fxaa_pass");
    let sprite_end = inspect_cut(&report, "world_sprites_2d");
    assert_eq!(report.submits, ["me-render-frame-encoder", "me-render-2d-frame"]);
    assert_eq!(sprite_end, resolve + 1);
    assert_eq!(report.events[resolve as usize].submit_index, 0);
    assert_eq!(report.events[sprite_end as usize].submit_index, 1);
    assert!(report.passes.iter().find(|pass| pass.pass_label == "forward_pbr_pass").unwrap().depth_target.is_some());
    assert!(report.passes.iter().filter(|pass| pass.submit_index == 1).all(|pass| pass.depth_target.is_none()));
    assert_contiguous(&report);
    assert_graph_partition(&report);
    assert_eq!(report.gpu_timing_mode, GpuTimingMode::Unsupported { reason: TimestampUnavailable::DisabledByFlag });
    let graph = report.graph_for_submit(0).unwrap();
    assert!(graph.nodes.iter().all(|node| node.gpu_time_ms.is_none()));
    assert_eq!(report.unmapped_pass_indices.len(), 2);
    assert!(report.graph_node_for_event(sprite_end).is_none());
    let (live, _) = renderer.render_headless_capture_with_canvas(&scene, SIZE[0], SIZE[1], CanvasOverlay { quads: &hud, glyph_atlas: None }).unwrap();
    assert_eq!(max_diff(&live, &capture.preview().read_rgba8(&gpu).unwrap()), 0);
    assert_eq!(pixel(&live, 32, 24), [255, 0, 255, 255]);
    assert_eq!(pixel(&live, 1, 1), [0, 255, 0, 255]);

    let mut probe = |limit: u32| {
        let target = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
        report.submits.clear();
        report.passes.clear();
        report.events.clear();
        let mut collector = None;
        let mut timing = PassTiming::begin(&gpu, &mut collector).unwrap();
        let mut graphs = Vec::new();
        let mut debug = FrameTrace::new(CaptureRun::Capture { report: &mut report, timing: &mut timing, graphs: &mut graphs, pixel_history: None }, DrawTruncateCursor::through(limit), scene.camera.proj);
        let stats = renderer.render_composed_frame_with_debug(&scene, FrameTarget { color: &target.view, depth: None, size: SIZE, format: target.format },
            CanvasPaint::Overlay(CanvasOverlay { quads: &hud, glyph_atlas: None }), Some(&mut debug));
        assert_contiguous(&report);
        assert_eq!(report.events.last().unwrap().event_id, limit);
        (target.readback_rgba8(&gpu).unwrap(), report.submits.len(), stats)
    };
    let (before, submits, stats) = probe(resolve);
    assert_eq!((submits, stats.overlay.batches, stats.world.batches), (1, 0, 0));
    assert_ne!(pixel(&before, 32, 24), [255, 0, 255, 255]);
    let (world_only, submits, stats) = probe(sprite_end);
    assert_eq!((submits, stats.overlay.batches, stats.world.batches), (2, 0, 1));
    assert_eq!(pixel(&world_only, 32, 24), [255, 0, 255, 255]);
    assert_eq!(pixel(&world_only, 1, 1), pixel(&before, 1, 1));
    let (complete, submits, stats) = probe(sprite_end + 1);
    assert_eq!((submits, stats.overlay.batches, stats.world.batches), (2, 1, 1));
    assert_eq!(max_diff(&complete, &live), 0);
    assert_eq!(report.events.last().unwrap().quad_sources[0].entity_bits, source.entity_bits);
    eprintln!("mixed URP+2D: legacy path stops with 1 / 2 submits, final max delta 0");
}

#[test]
fn frame_debug_2d_pixel_camera_records_reference_then_output_without_canvas() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, disable_timestamp_query: true, ..Default::default() }).unwrap();
    let mut renderer = SceneRenderer::new(gpu.clone(), FORMAT);
    let mut world = me_ecs::World::new();
    let mut scene = ortho_scene(&mut world);
    scene.camera.pixel_perfect_2d = Some(crate::PixelPerfectCamera2D { reference_resolution: [30, 20], assets_pixels_per_unit: 10 });
    scene.sprites.push(sprite(&mut world, Vec3::ZERO, None, 0, 0));
    let quads = [OrderedPrimitive::Quad(OrderedQuad::solid([0.0, 0.0, 8.0, 8.0], [0.0, 1.0, 0.0, 1.0], 0.0, None))];
    let canvas = || CanvasDraw { primitives: &quads, glyph_atlas: None };
    let mut capture = renderer.capture_frame_debug(capture_input(&scene, canvas()), None).unwrap();
    let report = capture.report();
    assert_contiguous(report);
    assert_eq!(report.submits, ["me-render-2d-frame"]);
    let attachments: Vec<_> = report.passes.iter().map(|pass| {
        assert!(pass.depth_target.is_none());
        let color = pass.color_target.as_ref().unwrap();
        assert!(color.stored && color.inspectable);
        (pass.pass_label.as_str(), color.name.as_str(), color.size)
    }).collect();
    assert_eq!(attachments, [
        ("clear_pixel_perfect_ref", "pixel-perfect reference color", [30, 20]), ("world_sprites_2d", "pixel-perfect reference color", [30, 20]),
        ("pixel_perfect_upscale", "target_color", SIZE), ("canvas_overlay_2d", "target_color", SIZE),
    ]);
    assert_eq!(report.events[0].kind, FrameEventKind::ClearPass);
    assert_eq!(report.events[2].kind, FrameEventKind::Draw { vertices: (0, 3), instances: (0, 1) });
    assert_eq!(report.events[2].state.bindings[1], "pixel-perfect reference color");
    assert_eq!(report.gpu_timing_mode, GpuTimingMode::Unsupported { reason: TimestampUnavailable::DisabledByFlag });
    assert!(report.passes.iter().all(|pass| pass.gpu_time_ms.is_none()));
    let preview = |renderer: &mut SceneRenderer, capture: &mut FrozenFrameSession, step| {
        renderer.replay_frame_debug(capture, None, step, Default::default()).unwrap().read_rgba8(&gpu).unwrap()
    };
    let reference = preview(&mut renderer, &mut capture, 1);
    let upscaled = preview(&mut renderer, &mut capture, 2);
    let last = preview(&mut renderer, &mut capture, 3);
    assert_eq!(pixel(&reference, 0, 0), [32, 64, 128, 255]);
    assert_eq!(pixel(&upscaled, 0, 0), [0, 0, 0, 255]);
    assert_eq!(pixel(&last, 0, 0), [0, 255, 0, 255]);
    assert_eq!(pixel(&reference, 32, 24), [255; 4]);
    assert_eq!(pixel(&upscaled, 32, 24), [255; 4]);
    let (live, _) = renderer.render_headless_capture_with_draws(&scene, SIZE[0], SIZE[1], canvas()).unwrap();
    assert_eq!(max_diff(&last, &live), 0);
    eprintln!("pixel camera: four events, 30x20 reference to 64x48 output, no timestamp queries, final max delta 0");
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
        sprite_slice_id: 0, sprite_path: String::new(), missing_texture: false, light_mode: crate::LightMode2D::Lit, normal_scale: 1.0,
        size: Some([1.0, 1.0]), color: [1.0, 1.0, 1.0, 1.0], flip_x: false, flip_y: false,
        draw_mode: me_base::SpriteDrawMode::Simple, tile_mode: Default::default(), adaptive_threshold: 0.5, sort_key: (0, 0, 0, 0), skin: None });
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
    let mut scene = ExtractedScene::material_preview(None, SIZE[0] as f32 / SIZE[1] as f32);
    scene.env.bloom_enabled = true;
    let (live, _) = renderer.render_headless_capture_with_draws(&scene, SIZE[0], SIZE[1], CanvasDraw::default()).unwrap();
    let mut frozen = renderer.capture_frame_debug(capture_input(&scene, CanvasDraw::default()), None).unwrap();
    assert_eq!(max_diff(&live, &frozen.preview().read_rgba8(&gpu).unwrap()), 0);
    let report = frozen.report();
    assert_graph_partition(report);
    let graph = report.graph_for_submit(0).unwrap();
    assert_eq!(graph.live_node_count, 7);
    let bloom_node = graph.nodes.iter().find(|node| node.name == "bloom_5mip_kawase").unwrap();
    assert_eq!(bloom_node.pass_indices.len(), 9);
    let snapshot = report.render_graph.clone();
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
    assert_eq!(frozen.report().render_graph, snapshot);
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
    let overlay = FrameDebugOverlay { desc: OverlayDrawDesc { show_grid: false, selection_model: Some(Mat4::IDENTITY), ..Default::default() },
        projection: Mat4::IDENTITY, depth: false };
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
fn physics_3d_frozen_outlines_preserve_pass_mapping() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let mut renderer = SceneRenderer::new(gpu.clone(), FORMAT);
    let overlay_renderer = EditorOverlayRenderer::new(&gpu, FORMAT);
    let scene = ExtractedScene::material_preview(None, SIZE[0] as f32 / SIZE[1] as f32);
    let desc = OverlayDrawDesc {
        show_grid: false, show_gizmos: false,
        physics_outlines: std::sync::Arc::new([crate::ColliderOutline3D {
            shape: crate::ColliderOutlineShape3D::Box(Vec3::splat(0.75)), center: Vec3::ZERO,
            rotation: me_base::Quat::IDENTITY, sensor: true, selected: true,
        }]),
        ..Default::default()
    };
    let overlay = FrameDebugOverlay { desc, projection: scene.camera.proj * scene.camera.view, depth: true };
    let mut session = renderer.capture_frame_debug(FrameDebugCaptureInput { target: FrameDebugTarget::SceneView,
        overlay: Some(overlay), ..capture_input(&scene, CanvasDraw::default()) }, Some(&overlay_renderer)).unwrap();
    let report = session.report();
    assert_graph_partition(report);
    let find = |name| report.events.iter().find(|event| matches!(&event.source, EventSourceSummary::FullscreenOrClear { label } if label == name)).unwrap();
    let visible = find("3D collider outlines");
    let ghost = find("occluded 3D collider outlines");
    assert_eq!(visible.pass_index, ghost.pass_index);
    assert!(report.unmapped_pass_indices.contains(&visible.pass_index));
    let snapshot = report.render_graph.clone();
    let unmapped = report.unmapped_pass_indices.clone();
    let before = session.preview().read_rgba8(&gpu).unwrap();
    renderer.replay_frame_debug(&mut session, Some(&overlay_renderer), 0, Default::default()).unwrap();
    let last = session.last_step();
    let after = renderer.replay_frame_debug(&mut session, Some(&overlay_renderer), last, Default::default()).unwrap().read_rgba8(&gpu).unwrap();
    assert_eq!(max_diff(&before, &after), 0);
    assert_eq!(session.report().render_graph, snapshot);
    assert_eq!(session.report().unmapped_pass_indices, unmapped);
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
    let mut collector = None;
    let mut timing = PassTiming::begin(&gpu, &mut collector).unwrap();
    let mut graphs = Vec::new();
    let mut trace = FrameTrace::new(CaptureRun::Capture { report: &mut report, timing: &mut timing, graphs: &mut graphs, pixel_history: None }, DrawTruncateCursor::default(), Mat4::IDENTITY);
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    trace.begin_submit("test-overflow");
    let info = crate::frame_2d::color_pass("test-pass", "test-target", &target.view, wgpu::LoadOp::Clear(wgpu::Color::BLACK));
    for _ in 0..MAX_TIMESTAMP_PASSES + 2 {
        let writes = trace.begin_pass(&info);
        me_gpu::OrderedQuadRenderer::clear_target_with_timing(&mut encoder, &target.view, wgpu::Color::BLACK, None, info.label, writes);
        trace.event(DebugEvent { kind: DebugEventKind::ClearPass, source_label: "test-pass", stage: "clear", mesh: None, pipeline: None, bindings: &[], cpu_encode_us: 1.0 });
        trace.end_pass(&gpu, &mut encoder, &info);
    }
    trace.end_submit(&mut encoder);
    gpu.queue.submit(Some(encoder.finish()));
    report.timestamp_pool_exhausted = timing.pool_exhausted();
    let durations = timing.finish(&gpu).unwrap();
    for pass in &mut report.passes { pass.gpu_time_ms = durations.gpu_time_ms(pass.pass_index); }
    assert_eq!(report.events.len(), MAX_TIMESTAMP_PASSES as usize + 2);
    assert_eq!(report.passes.len(), MAX_TIMESTAMP_PASSES as usize + 2);
    assert!(report.passes[MAX_TIMESTAMP_PASSES as usize..].iter().all(|p| p.gpu_time_ms.is_none()));
    assert_eq!(report.timestamp_pool_exhausted, gpu.caps.supports_timestamp_query);
    assert_eq!(report.passes.iter().filter(|p| p.gpu_time_ms.is_some()).count(), if gpu.caps.supports_timestamp_query { MAX_TIMESTAMP_PASSES as usize } else { 0 });
    eprintln!("timestamp overflow: {} pass reports, {} timed", report.passes.len(), report.passes.iter().filter(|p| p.gpu_time_ms.is_some()).count());
}

#[test]
fn frame_debug_core_replays_without_adapter_timestamp_feature() {
    let mut gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: true, ..Default::default() }).unwrap();
    assert!(!gpu.device.features().contains(wgpu::Features::TIMESTAMP_QUERY));
    // Use an actual device without the feature and model adapter omission instead of the CLI flag.
    Arc::get_mut(&mut gpu).unwrap().caps.timestamp_query_disabled_by_config = false;
    let mut renderer = SceneRenderer::new(gpu.clone(), FORMAT);
    let mut world = me_ecs::World::new();
    let scenes = [ortho_scene(&mut world), ExtractedScene::material_preview(None, SIZE[0] as f32 / SIZE[1] as f32)];
    for (scene, first_pass) in scenes.iter().zip(["clear_2d_target", "shadow_csm_pass"]) {
        let (live, _) = renderer.render_headless_capture_with_draws(scene, SIZE[0], SIZE[1], CanvasDraw::default()).unwrap();
        let mut frozen = renderer.capture_frame_debug(capture_input(scene, CanvasDraw::default()), None).unwrap();
        let report = frozen.report();
        assert_eq!(report.gpu_timing_mode, GpuTimingMode::Unsupported { reason: TimestampUnavailable::AdapterFeatureMissing });
        assert_eq!(report.passes[0].pass_label, first_pass);
        assert!(report.total_gpu_time_ms.is_none() && report.passes.iter().all(|pass| pass.gpu_time_ms.is_none()));
        assert_contiguous(report);
        let first = renderer.replay_frame_debug(&mut frozen, None, 0, Default::default()).unwrap();
        assert!(first.attachment().is_some());
        let last = frozen.last_step();
        let final_preview = renderer.replay_frame_debug(&mut frozen, None, last, Default::default()).unwrap().read_rgba8(&gpu).unwrap();
        assert_eq!(max_diff(&live, &final_preview), 0);
    }
}
