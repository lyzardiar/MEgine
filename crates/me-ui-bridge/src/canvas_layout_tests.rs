use crate::{CanvasFrame, CanvasRuntime, CanvasView, CanvasViewport, LayoutDriver, PointerAction, layout_frame};
use bevy_ecs::prelude::*;
use me_app::{App, CorePlugin};
use me_ecs::{LocalTransform, ParentEntity, SceneActive, SiblingIndex, WorldTransform};
use me_gpu::{GlyphAtlas, GpuDevice, GpuDeviceConfig, wgpu};
use me_platform::MouseButton::Left;
use me_render::{Camera3D, CanvasDraw, ExtractedScene, RenderPlugin, SceneRenderer};
use me_scene::{ButtonClickBinding, CanvasRenderMode, CanvasScaleMode, CanvasScaler, GridConstraint, GridLayout, LayoutAlignment, LayoutGroupKind, LayoutPadding, LinearLayout, RectTransform, RuntimeCanvasCameraBinding, SceneName, UiButton, UiCanvas, UiImage, UiLayoutElement, UiLayoutGroup};
use me_ui::{TextEngine, UiRect};
use me_ui::rect_layout::CanvasRect;

fn canvas(world: &mut World) -> Entity {
    world.spawn((UiCanvas { pixel_perfect: true, ..Default::default() }, CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id()
}

fn top_left(size_delta: [f32; 2]) -> RectTransform {
    RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], size_delta, ..Default::default() }
}

fn padding(x: f32, y: f32) -> LayoutPadding { LayoutPadding { left: x, right: x, top: y, bottom: y } }

fn rectangle(frame: &CanvasFrame, entity: Entity, [x, y, width, height]: [f32; 4]) {
    assert_eq!(frame.node(entity).unwrap().target_rect, UiRect { x, y, width, height }, "{entity}");
}

fn hit(frame: &CanvasFrame, point: [f32; 2]) -> Option<Entity> { frame.hit_test_detail(point).map(|hit| hit.entity) }

struct Nested {
    world: World,
    column: Entity,
    header: Entity,
    badge: Entity,
    first: Entity,
    hidden: Entity,
    spacer: Entity,
    last: Entity,
    grid: Entity,
    cards: [Entity; 5],
}

fn nested() -> Nested {
    let mut world = World::new();
    let canvas = canvas(&mut world);
    let column = world.spawn((ParentEntity(canvas), RectTransform { anchor_min: [0.0; 2], anchor_max: [1.0; 2], size_delta: [-40.0; 2], ..Default::default() }, UiLayoutGroup {
        padding: padding(10.0, 10.0),
        kind: LayoutGroupKind::Vertical(LinearLayout { spacing: 10.0, child_force_expand_width: true, ..Default::default() }),
        ..Default::default()
    })).id();
    let header = world.spawn((ParentEntity(column), SiblingIndex(0), UiLayoutElement { min_height: Some(40.0), preferred_height: Some(40.0), ..Default::default() }, UiLayoutGroup {
        padding: padding(8.0, 4.0), child_alignment: LayoutAlignment::MiddleLeft,
        kind: LayoutGroupKind::Horizontal(LinearLayout { spacing: 8.0, child_force_expand_height: true, ..Default::default() }),
        ..Default::default()
    })).id();
    let badge = world.spawn((ParentEntity(column), SiblingIndex(1), RectTransform {
        anchor_min: [1.0; 2], anchor_max: [1.0; 2], pivot: [1.0; 2], anchored_position: [-4.0; 2], size_delta: [24.0; 2], ..Default::default()
    }, UiLayoutElement { ignore_layout: true, ..Default::default() })).id();
    let grid = world.spawn((ParentEntity(column), SiblingIndex(2), UiImage { clip_children: true, raycast_target: false, ..Default::default() },
        UiLayoutElement { min_height: Some(80.0), preferred_height: Some(180.0), flexible_height: Some(1.0), ..Default::default() },
        UiLayoutGroup { padding: padding(10.0, 10.0), kind: LayoutGroupKind::Grid(GridLayout { cell_size: [100.0, 60.0], spacing: [10.0; 2], ..Default::default() }), ..Default::default() },
    )).id();
    let mut button = |index, min, width, flex, color| world.spawn((ParentEntity(header), SiblingIndex(index),
        RectTransform { anchored_position: [5.0, -3.0], ..top_left([width, 16.0]) },
        UiLayoutElement { min_width: Some(min), preferred_width: Some(width), flexible_width: Some(flex), ..Default::default() },
        UiImage { color, raycast_target: index == 0, ..Default::default() },
    )).id();
    // Spawn out of sibling order to exercise the existing hierarchy's sort key.
    let last = button(3, 80.0, 80.0, 0.0, [0.0, 0.0, 1.0, 1.0]);
    let hidden = button(1, 80.0, 100.0, 0.0, [1.0, 0.0, 1.0, 1.0]);
    let first = button(0, 80.0, 100.0, 0.0, [1.0, 0.0, 0.0, 1.0]);
    let spacer = button(2, 40.0, 40.0, 1.0, [0.0, 1.0, 0.0, 1.0]);
    world.entity_mut(hidden).insert((SceneActive(false), SceneName("BtnHidden".into())));
    world.entity_mut(first).insert(UiButton { on_click: ButtonClickBinding::ToggleEntityActive { target_name: "BtnHidden".into() }, ..Default::default() });
    let cards = std::array::from_fn(|index| world.spawn((ParentEntity(grid), SiblingIndex(index as u32), UiImage {
        raycast_target: index == 4, color: [0.0, 1.0, 1.0, 1.0], ..Default::default()
    })).id());
    Nested { world, column, header, badge, first, hidden, spacer, last, grid, cards }
}

#[test]
fn nested_layout_reflows_on_click_and_resize_without_authoring_changes() {
    let Nested { mut world, column, header, badge, first, hidden, spacer, last, grid, cards } = nested();
    let authors: Vec<_> = [column, header, badge, first, hidden, spacer, last, grid].into_iter().chain(cards)
        .map(|entity| (entity, *world.get::<RectTransform>(entity).unwrap())).collect();
    let mut runtime = CanvasRuntime::default();
    let viewport = CanvasViewport::from_target(640, 360, 1.0);
    let frame = runtime.layout_frame(&mut world, viewport);
    for (entity, rect) in [
        (column, [20.0, 20.0, 600.0, 320.0]), (badge, [592.0, 24.0, 24.0, 24.0]), (header, [30.0, 30.0, 580.0, 40.0]),
        (first, [38.0, 34.0, 100.0, 32.0]), (spacer, [146.0, 34.0, 368.0, 32.0]), (last, [522.0, 34.0, 80.0, 32.0]),
        (grid, [30.0, 80.0, 580.0, 250.0]), (cards[0], [40.0, 90.0, 100.0, 60.0]),
        (cards[3], [370.0, 90.0, 100.0, 60.0]), (cards[4], [480.0, 90.0, 100.0, 60.0]),
    ] { rectangle(frame, entity, rect); }
    assert!(frame.node(hidden).is_none());
    assert_eq!(hit(frame, [530.0, 120.0]), Some(cards[4]));
    assert_eq!(frame.layout_driver(spacer), Some(LayoutDriver { parent: header, control_axes: [true; 2], slot_index: 1, slot_count: 3 }));
    assert_eq!(frame.layout_slot(first), Some(CanvasRect { min: [-282.0, -16.0], max: [-182.0, 16.0] }));
    let summary = frame.layout_group_info(header).unwrap();
    assert_eq!(summary.inner.size().to_array(), [564.0, 32.0]);
    assert_eq!((summary.participating, summary.skipped, summary.inactive, summary.ignored), (3, 1, 1, 0));
    assert_eq!(frame.layout_group_info(column).unwrap().ignored, 1);
    assert_eq!(frame.layout_group_info(grid).unwrap().grid, Some([5, 1]));
    let fallback = frame.layout_element_fallback(header).unwrap();
    assert!(fallback.measured);
    assert_eq!(fallback.min, [232.0, 8.0]);
    assert_eq!(fallback.preferred, [252.0, 24.0]);
    assert_eq!(fallback.flexible, [1.0, 0.0]);

    assert!(runtime.handle_pointer(&mut world, Some([88.0, 50.0]), PointerAction::Press(Left)).is_none());
    assert_eq!(runtime.handle_pointer(&mut world, Some([88.0, 50.0]), PointerAction::Release(Left)).unwrap().button, first);
    let frame = runtime.frame();
    rectangle(frame, hidden, [146.0, 34.0, 100.0, 32.0]);
    rectangle(frame, spacer, [254.0, 34.0, 260.0, 32.0]);
    rectangle(frame, last, [522.0, 34.0, 80.0, 32.0]);
    world.get_mut::<SceneActive>(hidden).unwrap().0 = false;

    let frame = runtime.layout_frame(&mut world, CanvasViewport::from_target(400, 300, 1.0));
    for (entity, rect) in [
        (column, [20.0, 20.0, 360.0, 260.0]), (badge, [352.0, 24.0, 24.0, 24.0]), (header, [30.0, 30.0, 340.0, 40.0]),
        (first, [38.0, 34.0, 100.0, 32.0]), (spacer, [146.0, 34.0, 128.0, 32.0]), (last, [282.0, 34.0, 80.0, 32.0]),
        (grid, [30.0, 80.0, 340.0, 190.0]), (cards[0], [40.0, 90.0, 100.0, 60.0]),
        (cards[3], [40.0, 160.0, 100.0, 60.0]), (cards[4], [150.0, 160.0, 100.0, 60.0]),
    ] { rectangle(frame, entity, rect); }
    assert_eq!(frame.layout_group_info(grid).unwrap().grid, Some([3, 2]));
    assert_eq!(hit(frame, [200.0, 190.0]), Some(cards[4]));

    let frame = runtime.layout_frame(&mut world, CanvasViewport::from_target(400, 210, 1.0));
    rectangle(frame, grid, [30.0, 80.0, 340.0, 100.0]);
    rectangle(frame, cards[4], [150.0, 160.0, 100.0, 60.0]);
    let summary = frame.layout_group_info(grid).unwrap();
    assert!(summary.overflow && summary.clipped);
    assert_eq!(frame.node(cards[4]).unwrap().clip, Some(frame.node(grid).unwrap().target_rect));
    assert_eq!(hit(frame, [200.0, 170.0]), Some(cards[4]));
    assert_eq!(hit(frame, [200.0, 195.0]), None);
    let draws = runtime.draw_commands(&world, |_, _, _| None);
    let card = draws.iter().find(|draw| draw.entity == cards[4]).unwrap();
    assert_eq!(card.clip, runtime.frame().node(grid).unwrap().target_rect);

    world.get_mut::<UiLayoutGroup>(header).unwrap().enabled = false;
    let frame = runtime.layout_frame(&mut world, viewport);
    rectangle(frame, first, [35.0, 33.0, 100.0, 16.0]);
    assert_eq!(frame.layout_driver(first), None);
    assert_eq!(frame.layout_group_info(header), None);
    world.get_mut::<UiLayoutGroup>(header).unwrap().enabled = true;
    world.get_mut::<UiLayoutElement>(first).unwrap().ignore_layout = true;
    let frame = runtime.layout_frame(&mut world, viewport);
    rectangle(frame, first, [35.0, 33.0, 100.0, 16.0]);
    rectangle(frame, spacer, [38.0, 34.0, 476.0, 32.0]);
    assert_eq!(frame.layout_slot(first), None);
    assert_eq!(frame.layout_group_info(header).unwrap().ignored, 1);
    world.entity_mut(header).remove::<UiLayoutGroup>();
    let frame = runtime.layout_frame(&mut world, viewport);
    rectangle(frame, first, [35.0, 33.0, 100.0, 16.0]);
    assert_eq!(frame.layout_slot(spacer), None);
    for (entity, before) in authors { assert_eq!(world.get::<RectTransform>(entity), Some(&before)); }
}

#[test]
fn only_direct_rect_children_get_slots_and_uncontrolled_sizes_follow_anchors() {
    let mut world = World::new();
    let root = canvas(&mut world);
    world.entity_mut(root).insert(UiLayoutGroup {
        kind: LayoutGroupKind::Horizontal(LinearLayout { spacing: 10.0, child_control_width: false, ..Default::default() }), ..Default::default()
    });
    let branch = world.spawn(ParentEntity(root)).id();
    let descendant = world.spawn((ParentEntity(branch), top_left([47.0, 20.0]))).id();
    let nested_root = world.spawn((ParentEntity(root), UiCanvas::default())).id();
    let child = world.spawn((ParentEntity(root), SiblingIndex(0), RectTransform { anchor_max: [0.5, 1.0], ..top_left([-20.0, 20.0]) })).id();
    let next = world.spawn((ParentEntity(root), SiblingIndex(1), top_left([30.0, 20.0]))).id();
    for (width, expected) in [(400, 180.0), (640, 300.0)] {
        let frame = layout_frame(&mut world, CanvasViewport::from_target(width, 300, 1.0).into());
        rectangle(&frame, child, [0.0, 0.0, expected, 20.0]);
        rectangle(&frame, next, [expected + 10.0, 0.0, 30.0, 20.0]);
        rectangle(&frame, descendant, [0.0, 0.0, 47.0, 20.0]);
        assert_eq!(frame.node(nested_root).unwrap().canvas, nested_root);
        for excluded in [branch, descendant, nested_root] { assert_eq!(frame.layout_slot(excluded), None); }
        assert_eq!(frame.layout_driver(child).unwrap().control_axes, [false, true]);
        let info = frame.layout_group_info(root).unwrap();
        assert_eq!((info.participating, info.skipped), (2, 2));
    }
}

#[test]
fn reverse_moves_rotated_siblings_without_reversing_paint_or_hit_order() {
    let mut world = World::new();
    let root = canvas(&mut world);
    let row = world.spawn((ParentEntity(root), top_left([120.0, 60.0]), UiLayoutGroup::default())).id();
    let rect = RectTransform { rotation_degrees: 45.0, size_delta: [60.0; 2], ..Default::default() };
    let mut item = |order, color| world.spawn((ParentEntity(row), SiblingIndex(order), rect, UiImage { color, ..Default::default() })).id();
    let red = item(1, [1.0, 0.0, 0.0, 1.0]);
    let blue = item(0, [0.0, 0.0, 1.0, 1.0]);
    let mut runtime = CanvasRuntime::default();
    let viewport = CanvasViewport::from_target(400, 300, 1.0);
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let mut renderer = SceneRenderer::new(gpu.clone(), wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut atlas = GlyphAtlas::new(&gpu, 256);
    let mut text = TextEngine::new();
    let scene = ExtractedScene::default();
    for (reverse, reorder, order, centers) in [
        (false, false, [blue, red], [[30.0, 30.0], [90.0, 30.0]]),
        (true, false, [blue, red], [[90.0, 30.0], [30.0, 30.0]]),
        (true, true, [red, blue], [[90.0, 30.0], [30.0, 30.0]]),
    ] {
        world.get_mut::<UiLayoutGroup>(row).unwrap().kind = LayoutGroupKind::Horizontal(LinearLayout { reverse_arrangement: reverse, ..Default::default() });
        world.get_mut::<SiblingIndex>(blue).unwrap().0 = if reorder { 2 } else { 0 };
        let frame = runtime.layout_frame(&mut world, viewport);
        for (index, (entity, center)) in order.into_iter().zip(centers).enumerate() {
            let actual = frame.project_local(entity, [0.0; 2]).unwrap();
            assert!((actual[0] - center[0]).abs() < 0.0001 && (actual[1] - center[1]).abs() < 0.0001);
            assert_eq!(frame.layout_driver(entity).unwrap().slot_index, index);
        }
        assert_eq!(hit(frame, [60.0, 30.0]), Some(order[1]));
        let draws = runtime.draw_commands(&world, |_, _, _| None);
        assert_eq!(draws.iter().map(|draw| draw.entity).collect::<Vec<_>>(), order);
        assert!(draws.iter().all(|draw| draw.projected));
        let mut primitives = Vec::new();
        runtime.append_primitives(&world, &gpu, &mut atlas, &mut text, |_, _, _| None, &mut primitives);
        let (rgba, _) = renderer.render_headless_capture_with_draws(&scene, 400, 300, CanvasDraw { primitives: &primitives, glyph_atlas: Some(&atlas) }).unwrap();
        let pixel = (30 * 400 + 60) * 4;
        assert_eq!(&rgba[pixel..pixel + 3], if reorder { &[0, 0, 255] } else { &[255, 0, 0] });
    }

    let Nested { mut world, grid, cards, .. } = nested();
    runtime.layout_frame(&mut world, CanvasViewport::from_target(400, 210, 1.0));
    let mut primitives = Vec::new();
    runtime.append_primitives(&world, &gpu, &mut atlas, &mut text, |_, _, _| None, &mut primitives);
    let (rgba, _) = renderer.render_headless_capture_with_draws(&scene, 400, 210, CanvasDraw { primitives: &primitives, glyph_atlas: Some(&atlas) }).unwrap();
    let sample = |x: usize, y: usize| {
        let offset = (y * 400 + x) * 4;
        &rgba[offset..offset + 3]
    };
    assert_eq!(sample(200, 170), &[0, 255, 255]);
    assert_eq!(sample(200, 195), sample(0, 195));
    assert_eq!(hit(runtime.frame(), [200.0, 170.0]), Some(cards[4]));
    assert_eq!(hit(runtime.frame(), [200.0, 195.0]), None);
    world.get_mut::<UiImage>(grid).unwrap().clip_children = false;
    let frame = runtime.layout_frame(&mut world, CanvasViewport::from_target(400, 210, 1.0));
    assert_eq!(hit(frame, [200.0, 195.0]), Some(cards[4]));
}

#[test]
fn placed_slots_flow_through_all_three_projections_with_shared_screen_edges() {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    let camera = app.world.spawn((Camera3D::default(), LocalTransform { translation: [0.0, 0.0, 10.0], ..Default::default() }, WorldTransform::default())).id();
    let root = canvas(&mut app.world);
    app.world.entity_mut(root).insert(RectTransform { size_delta: [120.0, 80.0], ..Default::default() });
    let parent = app.world.spawn((ParentEntity(root), RectTransform { anchored_position: [0.3, -0.2], size_delta: [100.0, 60.0], ..Default::default() },
        UiLayoutGroup { padding: padding(1.25, 1.25), ..Default::default() })).id();
    let [first, next] = [0, 1].map(|index| app.world.spawn((ParentEntity(parent), SiblingIndex(index), top_left([39.5, 38.75]), UiImage::default())).id());
    let viewport = CanvasViewport::from_target(400, 300, 1.0);
    for mode in [CanvasRenderMode::ScreenSpaceOverlay, CanvasRenderMode::ScreenSpaceCamera, CanvasRenderMode::WorldSpace] {
        {
            let mut canvas = app.world.get_mut::<UiCanvas>(root).unwrap();
            canvas.render_mode = mode;
            canvas.camera_binding = RuntimeCanvasCameraBinding::bind(camera);
        }
        app.tick(0.0);
        let view = CanvasView::from_extracted(2, viewport, app.world.resource::<ExtractedScene>(), 4096);
        let frame = layout_frame(&mut app.world, view);
        assert!(frame.diagnostics().is_empty(), "{:?}", frame.diagnostics());
        assert_eq!(frame.layout_slot(first), Some(CanvasRect { min: [-48.75, -10.0], max: [-9.25, 28.75] }));
        let a = frame.node(first).unwrap();
        let b = frame.node(next).unwrap();
        let right = frame.project_local(first, a.local_rect.max).unwrap();
        let left = frame.project_local(next, [b.local_rect.min[0], b.local_rect.max[1]]).unwrap();
        assert!((right[0] - left[0]).abs() < 0.001 && (right[1] - left[1]).abs() < 0.001, "{mode:?}");
        if mode != CanvasRenderMode::WorldSpace {
            assert!((right[0] - right[0].round()).abs() < 0.001);
        }
        let [x, y] = a.local_rect.size().to_array();
        let center = frame.project_local(first, [x * 0.5, -y * 0.5]).unwrap();
        assert_eq!(hit(&frame, center), Some(first), "{mode:?}");
    }
}

#[test]
fn invalid_values_are_clamped_in_frame_with_field_specific_diagnostics() {
    let mut world = World::new();
    let root = canvas(&mut world);
    world.entity_mut(root).insert(UiLayoutGroup {
        padding: LayoutPadding { left: f32::NAN, ..Default::default() },
        kind: LayoutGroupKind::Grid(GridLayout { cell_size: [0.0, -5.0], spacing: [f32::INFINITY, 0.0], constraint: GridConstraint::FixedColumnCount(0), ..Default::default() }),
        ..Default::default()
    });
    let child = world.spawn((ParentEntity(root), UiLayoutElement { preferred_width: Some(-50.0), ..Default::default() })).id();
    let mut runtime = CanvasRuntime::default();
    let viewport = CanvasViewport::from_target(400, 300, 1.0);
    for _ in 0..2 {
        let frame = runtime.layout_frame(&mut world, CanvasView::new(7, viewport, None));
        rectangle(frame, child, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(frame.layout_group_info(root).unwrap().grid, Some([1, 1]));
        assert!(frame.diagnostics().is_empty());
        let warnings = frame.layout_diagnostics();
        assert_eq!(warnings.len(), 6);
        for (entity, field, clamped_to) in [(root, "padding.left", 0), (root, "cell_size.x", 1), (root, "cell_size.y", 1), (root, "spacing.x", 0),
            (root, "constraint.count", 1), (child, "preferred_width", 0)] {
            assert_eq!(warnings.iter().filter(|warning| (warning.view_id, warning.canvas, warning.entity, warning.field, warning.clamped_to)
                == (7, root, entity, field, clamped_to)).count(), 1);
        }
    }
    assert!(world.get::<UiLayoutGroup>(root).unwrap().padding.left.is_nan());
    assert_eq!(world.get::<UiLayoutElement>(child).unwrap().preferred_width, Some(-50.0));
}
