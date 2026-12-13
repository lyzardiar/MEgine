use super::*;
use crate::CanvasRuntime;
use me_ecs::LocalTransform;
use me_scene::{RectMask2D, UiImage};

fn scale(x: f32, y: f32) -> LocalTransform {
    LocalTransform { scale: [x, y, 1.0], ..Default::default() }
}

fn viewport() -> CanvasViewport { CanvasViewport::from_target(400, 300, 1.0) }

fn root(world: &mut World, factor: f32) -> Entity {
    world.spawn((UiCanvas::default(), scale(2.0, 1.0),
        CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, scale_factor: factor, ..Default::default() })).id()
}

fn near(actual: [f32; 2], expected: [f32; 2]) {
    assert!(Vec2::from_array(actual).distance(Vec2::from_array(expected)) < 0.001, "{actual:?} != {expected:?}");
}

#[test]
fn rect_scale_nested_pivots_preserve_layout_and_clip_in_plane_space() {
    let mut world = World::new();
    let canvas = root(&mut world, 2.0);
    world.get_mut::<UiCanvas>(canvas).unwrap().pixel_perfect = false;
    let parent = world.spawn((ParentEntity(canvas), scale(2.0, -0.5), RectTransform {
        size_delta: [80.0, 40.0], pivot: [0.25, 0.75], rotation_degrees: 90.0, ..Default::default()
    }, RectMask2D { padding: [0.0, 12.0, 0.0, 0.0], ..Default::default() })).id();
    let child = world.spawn((ParentEntity(parent), scale(1.5, 2.0), RectTransform {
        anchor_min: [0.0; 2], anchor_max: [0.0; 2], pivot: [0.25, 0.5], anchored_position: [16.0, 24.0],
        size_delta: [20.0, 10.0], rotation_degrees: -90.0,
    }, UiImage::default())).id();
    let mut runtime = CanvasRuntime::default();
    let frame = runtime.layout_frame(&mut world, viewport());
    assert_eq!(frame.layout(canvas).unwrap().logical_size, [200.0, 150.0]);
    let node = frame.node(child).unwrap();
    assert_eq!(node.effective_parent_rect, CanvasRect { min: [-9.0, -11.0], max: [11.0, -1.0] });
    assert_eq!(node.local_rect.size(), Vec2::new(20.0, 10.0));
    assert_eq!(node.plane_from_local.transform_point2(Vec2::ZERO), Vec2::new(97.0, 67.0));
    assert_eq!(node.plane_from_local.transform_vector2(Vec2::X), Vec2::new(-0.75, 0.0));
    assert_eq!(node.plane_from_local.transform_vector2(Vec2::Y), Vec2::new(0.0, 4.0));
    near(frame.project_local(child, [4.0, 1.0]).unwrap(), [188.0, 158.0]);
    let hit = frame.hit_test_detail([188.0, 158.0]).unwrap();
    assert_eq!(hit.entity, child);
    near(hit.point.local, [4.0, 1.0]);
    near(frame.window_to_parent(child, hit.point.target).unwrap(), [-2.0, -12.0]);
    let outside = frame.window_to_local(child, [176.0, 158.0]).unwrap();
    assert!(outside.in_rect && !outside.in_clip);
    assert!(frame.hit_test(outside.target).is_none());
    let draws = runtime.draw_commands(&world, |_, _, _| None);
    assert_eq!(draws.len(), 1);
    assert!(draws[0].projected);
    assert_eq!(draws[0].rect, runtime.frame().node(child).unwrap().local_rect.top_down());
}

#[test]
fn rect_scale_legacy_overlay_and_script_cache_track_xy_only() {
    let mut world = World::new();
    let canvas = root(&mut world, 1.0);
    let parent = world.spawn((ParentEntity(canvas), RectTransform { anchored_position: [5.25, 0.0], ..Default::default() })).id();
    let child = world.spawn((ParentEntity(parent), UiImage::default(), RectTransform {
        size_delta: [20.0, 40.0], ..Default::default()
    })).id();
    let view = CanvasView::new(7, viewport(), None);
    let before = layout_frame(&mut world, view);
    let original = before.node(child).unwrap();
    assert!(original.legacy);
    let source = crate::canvas_script_layout::layout_source(&before, view, None, &CanvasInputFields::default());
    let baseline = source.solve(&world, &[], None).unwrap().unwrap();
    world.get_mut::<LocalTransform>(parent).unwrap().scale[2] = 5.0;
    world.get_mut::<LocalTransform>(canvas).unwrap().scale[0] = 42.0;
    assert!(source.solve(&world, &[], Some(&baseline)).unwrap().is_none());
    world.get_mut::<LocalTransform>(parent).unwrap().scale[0] = -2.0;
    let changed = source.solve(&world, &[], Some(&baseline)).unwrap().unwrap();
    assert_eq!(baseline.rect(child), changed.rect(child));
    let frame = layout_frame(&mut world, view);
    let transformed = frame.node(child).unwrap();
    assert!(!transformed.legacy && transformed.target_aligned);
    assert_eq!(transformed.logical_rect, original.logical_rect);
    assert_eq!(transformed.target_rect, UiRect { x: 185.0, y: 130.0, width: 40.0, height: 40.0 });
    assert_eq!(frame.hit_test([185.0, 150.0]).unwrap().entity, child);
    assert!(frame.hit_test([225.0, 150.0]).is_none());
    world.get_mut::<LocalTransform>(parent).unwrap().scale[1] = 0.5;
    assert!(source.solve(&world, &[], Some(&changed)).unwrap().is_some());
    world.entity_mut(parent).insert(LocalTransform::IDENTITY);
    assert!(layout_frame(&mut world, view).node(child).unwrap().legacy);
}

#[test]
fn rect_scale_zero_retains_layout_without_paint_or_raycast_and_recovers() {
    let mut world = World::new();
    let canvas = root(&mut world, 1.0);
    let parent = world.spawn((ParentEntity(canvas), RectTransform { rotation_degrees: 37.0, ..Default::default() }, UiImage::default())).id();
    let child = world.spawn((ParentEntity(parent), RectTransform { rotation_degrees: -15.0, ..Default::default() }, UiImage::default())).id();
    let mut runtime = CanvasRuntime::default();
    for transform in [scale(0.0, 1.0), scale(-2.0, 0.0)] {
        world.entity_mut(parent).insert(transform);
        let frame = runtime.layout_frame(&mut world, viewport());
        for entity in [parent, child] {
            let node = frame.node(entity).unwrap();
            assert_eq!(node.local_rect.size(), Vec2::splat(100.0));
            assert!(node.clipped_out && node.local_from_plane.is_none());
            assert!(frame.window_to_local(entity, [200.0, 150.0]).is_none());
            assert!(frame.clipped_screen_rect(entity).is_none());
        }
        assert!(frame.hit_test([200.0, 150.0]).is_none());
        assert!(runtime.draw_commands(&world, |_, _, _| None).is_empty());
    }
    world.entity_mut(parent).insert(scale(f32::NAN, 1.0));
    let frame = runtime.layout_frame(&mut world, viewport());
    assert!(frame.node(child).is_none());
    assert!(frame.diagnostics().iter().any(|d| d.entity == parent && d.reason == CanvasIssue::InvalidCanvasTransform));
    world.entity_mut(parent).insert(scale(-1.0, 2.0));
    assert_eq!(runtime.layout_frame(&mut world, viewport()).hit_test([200.0, 150.0]).unwrap().entity, child);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn rect_scale_mirrored_mask_gpu_pixels_match_hits_in_three_modes() {
    use me_app::{App, CorePlugin};
    use me_gpu::{GlyphAtlas, GpuDevice, GpuDeviceConfig, wgpu};
    use me_render::{CameraClearFlags, CameraProjection, CanvasDraw, RenderPlugin, SceneRenderer};

    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    let camera = app.world.spawn((Camera3D {
        projection: CameraProjection::Orthographic, orthographic_size: 1.5, clear_flags: CameraClearFlags::SolidColor,
        clear_color: [0.0, 0.0, 0.0, 1.0], ..Default::default()
    }, LocalTransform::from_translation(Vec3::Z * 10.0), WorldTransform::default())).id();
    let canvas = root(&mut app.world, 1.0);
    let mask = app.world.spawn((ParentEntity(canvas), scale(-2.0, 0.5), RectTransform { size_delta: [40.0; 2], ..Default::default() },
        RectMask2D { padding: [10.0, 0.0, 0.0, 0.0], ..Default::default() })).id();
    let child = app.world.spawn((ParentEntity(mask), RectTransform { size_delta: [60.0, 80.0], ..Default::default() },
        UiImage { color: [0.0, 1.0, 0.0, 1.0], ..Default::default() })).id();
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let mut renderer = SceneRenderer::new(gpu.clone(), wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut atlas = GlyphAtlas::new(&gpu, 256);
    let mut text = TextEngine::new();
    let mut runtime = CanvasRuntime::default();
    for mode in [CanvasRenderMode::ScreenSpaceOverlay, CanvasRenderMode::ScreenSpaceCamera, CanvasRenderMode::WorldSpace] {
        {
            let mut root = app.world.get_mut::<UiCanvas>(canvas).unwrap();
            root.render_mode = mode;
            root.camera_binding = RuntimeCanvasCameraBinding::bind(camera);
        }
        app.tick(0.0);
        let view = CanvasView::from_extracted(2, viewport(), app.world.resource::<ExtractedScene>(), 4096);
        let frame = runtime.layout_frame(&mut app.world, view);
        assert!(frame.diagnostics().is_empty(), "{:?}", frame.diagnostics());
        assert_eq!(frame.node(canvas).unwrap().plane_from_local, Mat3::IDENTITY);
        // The World projection already includes the root's X scale. Screen roots ignore it.
        let dx = if mode == CanvasRenderMode::WorldSpace { 60 } else { 30 };
        near(frame.project_local(child, [15.0, 0.0]).unwrap(), [(200 - dx) as f32, 150.0]);
        let mut stream = Vec::new();
        runtime.append_primitives(&app.world, &gpu, &mut atlas, &mut text, |_, _, _| None, &mut stream);
        let (rgba, _) = renderer.render_headless_capture_with_draws(app.world.resource::<ExtractedScene>(), 400, 300,
            CanvasDraw { primitives: &stream, glyph_atlas: Some(&atlas) }).unwrap();
        for (x, y, inside) in [(200 - dx, 150, true), (200 + dx, 150, false), (200, 165, false)] {
            let hit = runtime.frame().hit_test([x as f32, y as f32]).map(|hit| hit.entity);
            assert_eq!(hit, inside.then_some(child), "{mode:?} at {x},{y}");
            let offset = ((y * 400 + x) * 4) as usize;
            let green = rgba[offset..offset + 3] == [0, 255, 0];
            assert_eq!(green, inside, "{mode:?} at {x},{y}");
        }
    }
}
