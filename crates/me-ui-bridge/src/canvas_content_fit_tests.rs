use crate::*;
use me_app::{App, CorePlugin};
use me_ecs::{ParentEntity, SceneActive, SiblingIndex};
use me_platform::MouseButton::Left;
use me_render::{Camera3D, ExtractedScene, RenderPlugin};
use me_scene::{ButtonClickBinding, CanvasRenderMode, CanvasScaleMode, CanvasScaler, ContentFitMode, ContentSizeFitter, GridLayout, GridStartAxis,
    LayoutGroupKind, LayoutPadding, LinearLayout, RectMask2D, RectTransform, RuntimeCanvasEntityBinding, SceneName, ScrollMovementType,
    ScrollRect, UiButton, UiCanvas, UiImage, UiLayoutElement, UiLayoutGroup, UiText};
use me_ui::{TextEngine, UiRect};

fn viewport(width: u32) -> CanvasViewport { CanvasViewport::from_target(width, 240, 1.0) }

fn canvas(world: &mut World) -> Entity {
    world.spawn((UiCanvas { pixel_perfect: true, ..Default::default() }, CanvasScaler {
        scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default()
    })).id()
}

fn top_left(size_delta: [f32; 2]) -> RectTransform {
    RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], size_delta, ..Default::default() }
}

fn fit(horizontal_fit: ContentFitMode, vertical_fit: ContentFitMode) -> ContentSizeFitter {
    ContentSizeFitter { enabled: true, horizontal_fit, vertical_fit }
}

fn rectangle(frame: &CanvasFrame, entity: Entity, [x, y, width, height]: [f32; 4]) {
    assert_eq!(frame.node(entity).unwrap().target_rect, UiRect { x, y, width, height });
}

fn hit(frame: &CanvasFrame, xy: [f32; 2]) -> Option<Entity> { frame.hit_test(xy).and_then(|hit| hit.button) }

#[test]
fn fitter_resolves_each_axis_and_reissues_only_after_conflict_clears() {
    let mut world = World::new();
    let root = canvas(&mut world);
    let parent = world.spawn((ParentEntity(root), top_left([100.0, 100.0]), UiLayoutGroup {
        kind: LayoutGroupKind::Vertical(LinearLayout { child_control_height: false, child_force_expand_width: true, ..Default::default() }),
        ..Default::default()
    })).id();
    let authored = top_left([70.0, 80.0]);
    let child = world.spawn((ParentEntity(parent), authored, fit(ContentFitMode::PreferredSize, ContentFitMode::MinSize),
        UiLayoutElement { min_height: Some(26.0), preferred_height: Some(39.0), preferred_width: Some(42.0), ..Default::default() },
    )).id();
    let nested = world.spawn((ParentEntity(parent), UiCanvas::default())).id();
    let mut runtime = CanvasRuntime::default();
    let frame = runtime.layout_frame(&mut world, viewport(320));
    assert_eq!(frame.layout_axis(child, 0).unwrap(), CanvasLayoutAxis {
        source: CanvasLayoutAxisSource::ParentGroup, min_size: 0.0, preferred_size: 42.0, flexible_weight: Some(1.0), final_size: 100.0, parent: Some(parent)
    });
    assert_eq!(frame.layout_axis(child, 1).unwrap(), CanvasLayoutAxis {
        source: CanvasLayoutAxisSource::SelfFitter, min_size: 26.0, preferred_size: 39.0, flexible_weight: None, final_size: 26.0, parent: Some(parent)
    });
    assert_eq!(frame.layout_axis(child, 2), None);
    assert_eq!(frame.layout_group_info(parent).unwrap().participating, 1);
    assert_eq!(frame.layout_axis(nested, 0).unwrap().source, CanvasLayoutAxisSource::ScreenCanvasRoot);
    let issue = ContentFitIssue { canvas: root, entity: child, kind: ContentFitIssueKind::LayoutAxisConflict, axis: 0, parent: Some(parent) };
    assert_eq!(frame.content_fit_issues(), [issue]);
    assert_eq!(runtime.take_content_fit_diagnostics(), [(0, issue)]);
    let mut subpass = CanvasRuntime::default();
    subpass.prepare_visual_subpass(runtime.frame());
    assert_eq!(subpass.layout_frame(&mut world, viewport(320)).content_fit_issues(), [issue]);
    assert!(subpass.take_content_fit_diagnostics().is_empty());
    runtime.layout_frame(&mut world, viewport(320));
    assert!(runtime.take_content_fit_diagnostics().is_empty());

    world.get_mut::<UiLayoutElement>(child).unwrap().ignore_layout = true;
    let frame = runtime.layout_frame(&mut world, viewport(320));
    assert!(frame.content_fit_issues().is_empty());
    assert_eq!(frame.layout_driver(child), None);
    assert_eq!(frame.layout_axis(child, 0).unwrap().flexible_weight, None);
    rectangle(frame, child, [0.0, 0.0, 42.0, 26.0]);
    world.get_mut::<UiLayoutElement>(child).unwrap().ignore_layout = false;
    runtime.layout_frame(&mut world, viewport(320));
    assert_eq!(runtime.take_content_fit_diagnostics(), [(0, issue)]);

    world.get_mut::<ContentSizeFitter>(child).unwrap().enabled = false;
    let frame = runtime.layout_frame(&mut world, viewport(320));
    assert!(frame.content_fit_issues().is_empty());
    assert_eq!(frame.layout_axis(child, 1).unwrap().source, CanvasLayoutAxisSource::AuthoredRect);
    rectangle(frame, child, [0.0, 0.0, 100.0, 80.0]);
    assert_eq!(world.get::<RectTransform>(child), Some(&authored));
}

#[test]
fn stretch_cycle_uses_the_safe_extent_and_keeps_pivot_and_author_values() {
    let mut world = World::new();
    let root = canvas(&mut world);
    let authored = RectTransform { pivot: [0.0, 1.0], anchored_position: [18.0, -11.0], ..top_left([100.0, 70.0]) };
    let parent = world.spawn((ParentEntity(root), authored, fit(ContentFitMode::Unconstrained, ContentFitMode::PreferredSize))).id();
    let child_rect = RectTransform { anchor_min: [0.0, 0.0], anchor_max: [0.0, 1.0], ..top_left([80.0, 30.0]) };
    let child = world.spawn((ParentEntity(parent), child_rect)).id();
    let mut runtime = CanvasRuntime::default();
    for _ in 0..2 {
        let frame = runtime.layout_frame(&mut world, viewport(320));
        rectangle(frame, parent, [18.0, 11.0, 100.0, 30.0]);
        assert_eq!(frame.layout_axis(child, 1).unwrap().final_size, 30.0);
        assert_eq!(frame.content_fit_issues(), [ContentFitIssue {
            canvas: root, entity: child, kind: ContentFitIssueKind::LayoutCycleDetected, axis: 1, parent: Some(parent)
        }]);
    }
    world.entity_mut(child).insert(UiLayoutElement { preferred_height: Some(50.0), ..Default::default() });
    let frame = runtime.layout_frame(&mut world, viewport(320));
    assert!(frame.content_fit_issues().is_empty());
    rectangle(frame, parent, [18.0, 11.0, 100.0, 50.0]);
    world.entity_mut(parent).remove::<ContentSizeFitter>();
    rectangle(runtime.layout_frame(&mut world, viewport(320)), parent, [18.0, 11.0, 100.0, 70.0]);
    assert_eq!(world.get::<RectTransform>(parent), Some(&authored));
    assert_eq!(world.get::<RectTransform>(child), Some(&child_rect));
}

#[test]
fn screen_root_rejects_fitting_and_world_root_grows_from_pivot() {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    app.world.spawn((Camera3D::default(), me_ecs::WorldTransform::default(), me_ecs::LocalTransform { translation: [0.0, 0.0, 10.0], ..Default::default() }));
    let root = canvas(&mut app.world);
    let authored = RectTransform { size_delta: [100.0, 100.0], pivot: [0.25, 1.0], ..Default::default() };
    app.world.entity_mut(root).insert((authored, fit(ContentFitMode::PreferredSize, ContentFitMode::PreferredSize)));
    app.world.spawn((ParentEntity(root), top_left([200.0, 80.0])));
    app.tick(0.0);
    let mut runtime = CanvasRuntime::default();
    let frame = runtime.layout_frame(&mut app.world, viewport(320));
    assert_eq!(frame.layout(root).unwrap().logical_size, [320.0, 240.0]);
    assert_eq!(frame.layout_axis(root, 0).unwrap().source, CanvasLayoutAxisSource::ScreenCanvasRoot);
    assert_eq!(frame.content_fit_issues().len(), 2);
    assert!(frame.content_fit_issues().iter().all(|issue| issue.kind == ContentFitIssueKind::UnsupportedCanvasRootFitter));

    app.world.get_mut::<UiCanvas>(root).unwrap().render_mode = CanvasRenderMode::WorldSpace;
    let view = CanvasView::from_extracted(0, viewport(320), app.world.resource::<ExtractedScene>(), 4096);
    let frame = runtime.layout_frame(&mut app.world, view);
    assert!(frame.content_fit_issues().is_empty());
    assert_eq!(frame.layout(root).unwrap_or_else(|| panic!("{:?}", frame.diagnostics())).logical_size, [200.0, 80.0]);
    assert_eq!(frame.layout_axis(root, 0).unwrap().source, CanvasLayoutAxisSource::SelfFitter);
    let rect = frame.node(root).unwrap().local_rect;
    assert_eq!((rect.min, rect.max), ([-50.0, -80.0], [150.0, 0.0]));
    assert_eq!(app.world.get::<RectTransform>(root), Some(&authored));
}

#[test]
fn auto_size_measures_fitter_at_max_before_resolving_the_final_rect() {
    let mut world = World::new();
    let root = canvas(&mut world);
    let label = world.spawn((ParentEntity(root), top_left([2.0, 2.0]),
        fit(ContentFitMode::PreferredSize, ContentFitMode::PreferredSize),
        UiText { text: "A".into(), font_size: 8.0, line_height_scale: 1.25, wrap: false,
            auto_size: me_scene::UiTextAutoSize { enabled: true, min: 6.0, max: 32.0 }, ..Default::default() })).id();
    let mut runtime = CanvasRuntime::default();
    for _ in 0..2 {
        let frame = runtime.layout_frame(&mut world, viewport(300));
        assert_eq!(frame.text_intrinsic(label).unwrap().preferred_height, 40.0);
        assert_eq!(frame.auto_sized_font_size(label), Some(32.0));
    }
}

#[test]
fn auto_size_reacts_to_plain_text_wrap_resize_and_minimum_without_mutating_authored_size() {
    let mut world = World::new();
    let root = canvas(&mut world);
    let label = world.spawn((ParentEntity(root), top_left([230.0, 60.0]), UiText {
        text: "A".into(), font_size: 19.0, line_height_scale: 1.25, wrap: true,
        auto_size: me_scene::UiTextAutoSize { enabled: true, min: 7.5, max: 32.0 },
        ..Default::default()
    })).id();
    let mut runtime = CanvasRuntime::default();
    let frame = runtime.layout_frame(&mut world, viewport(300));
    assert_eq!(frame.auto_sized_font_size(label), Some(32.0));
    world.get_mut::<UiText>(label).unwrap().text = "Wide words wrapping across the available space".into();
    let frame = runtime.layout_frame(&mut world, viewport(300));
    let size = frame.auto_sized_font_size(label).unwrap();
    assert!(size > 7.5 && size < 32.0);
    let row = runtime.draw_commands(&world, |_, _, _| None).into_iter().find(|row| row.entity == label).unwrap();
    let metrics = runtime.frame().shape_command_text(&row).unwrap().metrics();
    assert!(metrics.line_count > 1 && metrics.width <= 230.0 && metrics.height <= 60.0);
    let shapes = runtime.frame().with_layout_text(|engine| engine.canvas_layout_counts()[1]);
    runtime.layout_frame(&mut world, viewport(300));
    assert_eq!(runtime.frame().with_layout_text(|engine| engine.canvas_layout_counts()[1]), shapes);
    world.get_mut::<RectTransform>(label).unwrap().size_delta = [30.0, 5.0];
    let frame = runtime.layout_frame(&mut world, viewport(300));
    assert_eq!(frame.auto_sized_font_size(label), Some(7.5));
    let mut text = world.get_mut::<UiText>(label).unwrap();
    assert_eq!(text.font_size, 19.0);
    text.auto_size.enabled = false;
    let frame = runtime.layout_frame(&mut world, viewport(300));
    assert_eq!(frame.auto_sized_font_size(label), None);
}

#[test]
fn text_uses_arranged_width_and_element_overrides_are_axis_local() {
    let mut world = World::new();
    let root = canvas(&mut world);
    let parent = world.spawn((ParentEntity(root), RectTransform {
        anchor_max: [1.0, 1.0], ..top_left([-20.0, 100.0])
    }, fit(ContentFitMode::Unconstrained, ContentFitMode::PreferredSize), UiLayoutGroup {
        padding: LayoutPadding { left: 10.0, right: 10.0, top: 5.0, bottom: 5.0 },
        kind: LayoutGroupKind::Vertical(LinearLayout { child_force_expand_width: true, ..Default::default() }),
        ..Default::default()
    })).id();
    let label = world.spawn((ParentEntity(parent), UiText {
        text: "Calm waves roll past quiet shores as ocean winds chase white clouds.".into(), font_size: 16.0,
        line_height_scale: 1.25, wrap: true, ..Default::default()
    })).id();
    let mut runtime = CanvasRuntime::default();
    let mut text = TextEngine::new();
    let wide = runtime.layout_frame_with_text(&mut world, viewport(300), &mut text).text_intrinsic(label).unwrap();
    let frame = runtime.layout_frame_with_text(&mut world, viewport(180), &mut text);
    let narrow = frame.text_intrinsic(label).unwrap();
    assert_eq!(frame.layout_axis(label, 0).unwrap().final_size, 140.0);
    assert_eq!(narrow.preferred_width, wide.preferred_width);
    assert_eq!((wide.line_count, narrow.line_count), (2, 4));
    assert_eq!(narrow.line_height, 20.0);
    assert_eq!(frame.layout_axis(parent, 1).unwrap().final_size, narrow.line_count as f32 * 20.0 + 10.0);

    world.entity_mut(label).insert(UiLayoutElement { min_height: Some(32.0), preferred_height: Some(44.0), ..Default::default() });
    let frame = runtime.layout_frame_with_text(&mut world, viewport(180), &mut text);
    assert_eq!(frame.text_intrinsic(label), Some(narrow));
    assert_eq!(frame.layout_axis(label, 1).unwrap().preferred_size, 44.0);
    assert_eq!(frame.layout_axis(parent, 1).unwrap().final_size, 54.0);
    world.get_mut::<UiText>(label).unwrap().text.clear();
    assert_eq!(runtime.layout_frame_with_text(&mut world, viewport(180), &mut text).text_intrinsic(label), Some(CanvasTextIntrinsic::default()));
}

#[test]
fn flexible_grid_measures_rows_at_final_width_and_columns_at_authored_height() {
    let mut world = World::new();
    let root = canvas(&mut world);
    let grid = world.spawn((ParentEntity(root), top_left([130.0, 55.0]), fit(ContentFitMode::Unconstrained, ContentFitMode::PreferredSize),
        UiLayoutGroup { padding: LayoutPadding { left: 10.0, right: 10.0, top: 5.0, bottom: 5.0 },
        kind: LayoutGroupKind::Grid(GridLayout { cell_size: [50.0, 20.0], spacing: [10.0, 5.0], ..Default::default() }),
        ..Default::default() })).id();
    let cells: Vec<_> = (0..5).map(|index| world.spawn((ParentEntity(grid), SiblingIndex(index), top_left([10.0; 2]))).id()).collect();
    let mut runtime = CanvasRuntime::default();
    let frame = runtime.layout_frame(&mut world, viewport(320));
    assert_eq!(frame.layout_group_info(grid).unwrap().grid, Some([2, 3]));
    rectangle(frame, grid, [0.0, 0.0, 130.0, 80.0]);

    world.get_mut::<RectTransform>(grid).unwrap().size_delta[0] = 190.0;
    let frame = runtime.layout_frame(&mut world, viewport(320));
    assert_eq!(frame.layout_group_info(grid).unwrap().grid, Some([3, 2]));
    rectangle(frame, grid, [0.0, 0.0, 190.0, 55.0]);

    let mut group = world.get_mut::<UiLayoutGroup>(grid).unwrap();
    let LayoutGroupKind::Grid(config) = &mut group.kind else { unreachable!() };
    config.start_axis = GridStartAxis::Vertical;
    world.entity_mut(grid).insert((fit(ContentFitMode::PreferredSize, ContentFitMode::PreferredSize), UiLayoutElement {
        preferred_height: Some(80.0), ..Default::default()
    }));
    let frame = runtime.layout_frame(&mut world, viewport(320));
    assert_eq!(frame.layout_group_info(grid).unwrap().grid, Some([2, 3]));
    rectangle(frame, grid, [0.0, 0.0, 190.0, 80.0]);
    rectangle(frame, cells[3], [70.0, 5.0, 50.0, 20.0]);
    assert_eq!(frame.layout_axis(cells[3], 0).unwrap().final_size, 50.0);
}

struct ScrollFixture {
    scroll: Entity,
    content: Entity,
    authored: RectTransform,
    story: Entity,
    items: [Entity; 4],
    shorten_button: Entity,
}

fn scroll_fixture(world: &mut World, movement_type: ScrollMovementType, normalized_y: f32) -> ScrollFixture {
    let root = canvas(world);
    let stretch = |size_delta, y| RectTransform {
        anchor_min: [0.0, 1.0], anchor_max: [1.0, 1.0], pivot: [0.5, 1.0],
        size_delta, anchored_position: [0.0, y], ..Default::default()
    };
    let scroll = world.spawn((ParentEntity(root), stretch([-40.0, 160.0], -50.0), RectMask2D::default())).id();
    let authored = stretch([0.0, 300.0], 0.0);
    let content = world.spawn((ParentEntity(scroll), authored, fit(ContentFitMode::Unconstrained, ContentFitMode::PreferredSize), UiLayoutGroup {
        padding: LayoutPadding { left: 10.0, right: 10.0, top: 10.0, bottom: 10.0 },
        kind: LayoutGroupKind::Vertical(LinearLayout { spacing: 10.0, child_force_expand_width: true, ..Default::default() }),
        ..Default::default()
    })).id();
    let story = world.spawn((ParentEntity(content), SiblingIndex(0), UiText { text: "Line one
Line two".into(), font_size: 16.0, line_height_scale: 1.25, ..Default::default() })).id();
    let items = std::array::from_fn(|index| world.spawn((ParentEntity(content), SiblingIndex(index as u32 + 1),
        top_left([20.0, 60.0]), UiImage::default(), UiButton::default(), SceneName(format!("Item_{index}")), SceneActive(index < 3)
    )).id());
    world.entity_mut(scroll).insert(ScrollRect { content: RuntimeCanvasEntityBinding::bind(content),
        normalized_position: [0.0, normalized_y], movement_type, ..Default::default() });
    let shorten_button = world.spawn((ParentEntity(root), top_left([80.0, 30.0]), UiImage::default(), UiButton {
        on_click: ButtonClickBinding::ToggleEntityActive { target_name: "Item_2".into() }, ..Default::default()
    })).id();
    ScrollFixture { scroll, content, authored, story, items, shorten_button }
}

fn wheel(runtime: &mut CanvasRuntime, world: &mut World, y: f32) -> CanvasScrollStatus {
    runtime.route_wheel(world, CanvasWheelSample { pointer_id: 0, position: [160.0, 160.0],
        delta: CanvasWheelDelta::Lines([0.0, y]), shift: false, time: 1 }).scroll.unwrap()
}

#[test]
fn fitted_scroll_clamps_110_to_40_and_updates_hit_clip_and_draw_on_click() {
    let mut world = World::new();
    let fixture = scroll_fixture(&mut world, ScrollMovementType::Clamped, 1.0);
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    runtime.layout_frame(&mut world, viewport(320));
    assert_eq!(wheel(&mut runtime, &mut world, -10.0).offset, [0.0, 110.0]);
    assert_eq!(hit(runtime.frame(), [160.0, 170.0]), Some(fixture.items[2]));
    let button = Some([20.0, 10.0]);
    runtime.handle_pointer(&mut world, button, PointerAction::Press(Left));
    assert_eq!(runtime.handle_pointer(&mut world, button, PointerAction::Release(Left)).unwrap().button, fixture.shorten_button);
    let status = runtime.scroll_status(&world, fixture.scroll).unwrap();
    assert!(status.fitted);
    assert_eq!(status.viewport_size, [280.0, 160.0]);
    assert_eq!(status.content_size, [280.0, 200.0]);
    assert_eq!((status.overflow, status.offset, status.normalized_position), ([0.0, 40.0], [0.0, 40.0], [0.0, 0.0]));
    assert_eq!(hit(runtime.frame(), [160.0, 170.0]), Some(fixture.items[1]));
    rectangle(runtime.frame(), fixture.items[1], [30.0, 140.0, 260.0, 60.0]);
    assert_eq!(runtime.frame().node(fixture.items[1]).unwrap().clip, Some(runtime.frame().node(fixture.scroll).unwrap().target_rect));
    let draws = runtime.draw_commands(&world, |_, _, _| None);
    assert_eq!(draws.iter().find(|draw| draw.entity == fixture.items[1]).unwrap().rect, runtime.frame().node(fixture.items[1]).unwrap().target_rect);
    assert_eq!(world.get::<RectTransform>(fixture.content), Some(&fixture.authored));
    assert_eq!(world.get::<ScrollRect>(fixture.scroll).unwrap().normalized_position, [0.0, 1.0]);

    world.get_mut::<ContentSizeFitter>(fixture.content).unwrap().enabled = false;
    runtime.layout_frame(&mut world, viewport(320));
    assert_eq!(runtime.frame().layout_axis(fixture.content, 1).unwrap().source, CanvasLayoutAxisSource::AuthoredRect);
    let status = runtime.scroll_status(&world, fixture.scroll).unwrap();
    assert_eq!((status.content_size[1], status.overflow[1], status.offset[1]), (300.0, 140.0, 40.0));
}

#[test]
fn fitted_scroll_clamps_110_to_zero_after_script_callback() {
    let mut world = World::new();
    let fixture = scroll_fixture(&mut world, ScrollMovementType::Clamped, 0.0);
    let mut runtime = CanvasRuntime::default();
    runtime.layout_frame(&mut world, viewport(320));
    assert_eq!(runtime.scroll_status(&world, fixture.scroll).unwrap().offset[1], 110.0);
    let options = me_script::ScriptSessionOptions::editor(env!("CARGO_MANIFEST_DIR"), None).with_adapter(me_scene::SceneScriptHost);
    me_script::begin_play_session(&mut world, options).unwrap();
    let handle = |entity: Entity| format!("{{lo: {}, hi: {}}}", entity.to_bits() as u32, entity.to_bits() >> 32);
    let script = format!("globalThis.shorten = () => {{ ME.setText({}, 'Short note'); ME.setActive({}, false); ME.setActive({}, false); }};",
        handle(fixture.story), handle(fixture.items[1]), handle(fixture.items[2]));
    world.non_send_mut::<me_script::ScriptHost>().load_module(&script).unwrap();
    world.get_mut::<UiButton>(fixture.shorten_button).unwrap().on_click = ButtonClickBinding::ScriptCallback { fn_name: "shorten".into() };
    let button = Some([20.0, 10.0]);
    runtime.handle_pointer(&mut world, button, PointerAction::Press(Left));
    assert_eq!(runtime.handle_pointer(&mut world, button, PointerAction::Release(Left)).unwrap().button, fixture.shorten_button);
    let status = runtime.scroll_status(&world, fixture.scroll).unwrap();
    assert_eq!(status.content_size[1], 110.0);
    assert_eq!((status.overflow[1], status.offset[1], status.normalized_position[1]), (0.0, 0.0, 1.0));
    rectangle(runtime.frame(), fixture.items[0], [30.0, 90.0, 260.0, 60.0]);
    assert_eq!(hit(runtime.frame(), [160.0, 120.0]), Some(fixture.items[0]));
    assert_eq!(hit(runtime.frame(), [160.0, 170.0]), None);
}

#[test]
fn fitted_scroll_holds_top_and_midpoint_on_growth_and_unrestricted_offsets_on_shrink() {
    for (movement, start, scroll, expected) in [
        (ScrollMovementType::Clamped, 1.0, 0.0, 0.0),
        (ScrollMovementType::Clamped, 1.0, -2.0, 48.0),
        (ScrollMovementType::Unrestricted, 0.0, -1.0, 134.0),
    ] {
        let mut world = World::new();
        let fixture = scroll_fixture(&mut world, movement, start);
        let mut runtime = CanvasRuntime::default();
        runtime.layout_frame(&mut world, viewport(320));
        if scroll != 0.0 { assert_eq!(wheel(&mut runtime, &mut world, scroll).offset[1], expected); }
        let before = runtime.frame().node(fixture.items[0]).unwrap().target_rect;
        world.get_mut::<SceneActive>(fixture.items[3]).unwrap().0 = true;
        runtime.layout_frame(&mut world, viewport(320));
        let status = runtime.scroll_status(&world, fixture.scroll).unwrap();
        assert_eq!((status.overflow[1], status.offset[1]), (180.0, expected));
        let mut subpass = CanvasRuntime::default();
        subpass.prepare_visual_subpass(runtime.frame());
        subpass.layout_frame(&mut world, viewport(320));
        assert_eq!(subpass.scroll_status(&world, fixture.scroll).unwrap(), status);
        assert_eq!(runtime.frame().node(fixture.items[0]).unwrap().target_rect, before);
        if movement == ScrollMovementType::Unrestricted {
            for item in &fixture.items[1..] { world.get_mut::<SceneActive>(*item).unwrap().0 = false; }
            runtime.layout_frame(&mut world, viewport(320));
            let status = runtime.scroll_status(&world, fixture.scroll).unwrap();
            assert_eq!((status.overflow[1], status.offset[1], status.normalized_position[1]), (0.0, 134.0, 1.0));
        }
        assert_eq!(world.get::<RectTransform>(fixture.content), Some(&fixture.authored));
    }
}

#[test]
fn canvas_layout_properties_grid_has_no_flexible_weight_even_with_an_override() {
    let mut world = World::new();
    let root = canvas(&mut world);
    let parent = world.spawn((ParentEntity(root), top_left([100.0, 100.0]), UiLayoutGroup {
        kind: LayoutGroupKind::Grid(GridLayout { cell_size: [20.0, 30.0], ..Default::default() }),
        ..Default::default()
    })).id();
    let image = world.spawn((ParentEntity(parent), top_left([12.0, 12.0]), UiImage::default(),
        UiLayoutElement { flexible_width: Some(2.0), ..Default::default() })).id();
    let mut runtime = CanvasRuntime::default();
    let frame = runtime.layout_frame(&mut world, viewport(320));
    let x = frame.layout_axis(image, 0).unwrap();
    assert_eq!(x.source, CanvasLayoutAxisSource::ParentGroup);
    assert_eq!(x.preferred_size, 12.0);
    assert_eq!(x.final_size, 20.0);
    assert_eq!(x.flexible_weight, None);
}

#[test]
fn self_fitted_label_measures_its_text_even_with_decorative_children() {
    let mut world = World::new();
    let root = canvas(&mut world);
    let label = world.spawn((
        ParentEntity(root), top_left([152.0, 54.4]),
        fit(ContentFitMode::PreferredSize, ContentFitMode::PreferredSize),
        UiText { text: "Chapter guide".into(), font_size: 28.0, wrap: false, ..Default::default() },
    )).id();
    let mut runtime = CanvasRuntime::default();
    let mut text = TextEngine::new();
    let before = runtime.layout_frame_with_text(&mut world, viewport(640), &mut text);
    let intrinsic = before.text_intrinsic(label).unwrap();
    let size = [0, 1].map(|axis| before.layout_axis(label, axis).unwrap().final_size);
    assert!(size[0] > 40.0 && size[1] > 4.0);
    for index in 0..2 {
        world.spawn((ParentEntity(label), SiblingIndex(index), top_left([40.0, 4.0]), UiImage::default()));
    }
    let decorated = runtime.layout_frame_with_text(&mut world, viewport(640), &mut text);
    assert_eq!(decorated.text_intrinsic(label), Some(intrinsic));
    assert_eq!([0, 1].map(|axis| decorated.layout_axis(label, axis).unwrap().final_size), size);
    world.get_mut::<UiText>(label).unwrap().text = "More about this chapter".into();
    let updated = runtime.layout_frame_with_text(&mut world, viewport(640), &mut text);
    assert!(updated.layout_axis(label, 0).unwrap().final_size > size[0]);
}
