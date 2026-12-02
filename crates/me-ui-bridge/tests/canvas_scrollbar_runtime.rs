use accesskit::{Action, ActionData, ActionRequest, Node, NodeId, Orientation, Role, TreeId};
use bevy_ecs::prelude::*;
use me_ecs::{ParentEntity, SceneActive, SiblingIndex};
use me_platform::{GamepadButton, GamepadId, GamepadState, KeyCode, MouseButton::Left};
use me_project::Project;
use me_scene::{
    CanvasBindingError, ContentFitMode, ContentSizeFitter, NavigationMode, RectMask2D, RectTransform, RuntimeCanvasEntityBinding as Binding, SceneName,
    SceneOp, ScrollMovementType, ScrollRect,
    ScrollbarAxis::{Horizontal, Vertical},
    TransactionBatch, TransactionLog, UiButton, UiImage, UiLayoutElement, UiNavigation, UiScrollbar, load_scene_bin, load_scene_ron, restore_scene_snapshot,
};
use me_ui::UiRect;
use me_ui_bridge::{
    CanvasA11y, CanvasA11yDispatch, CanvasA11yHostState, CanvasCancelReason, CanvasLayoutAxisSource, CanvasNavInput, CanvasNavOutput, CanvasPointerEvent,
    CanvasPointerSample, CanvasRuntime, CanvasScrollStatus, CanvasScrollbarChangeSource as Source, CanvasScrollbarIssue, CanvasView, CanvasViewport,
    CanvasWheelDelta, CanvasWheelResult, CanvasWheelSample, MOUSE_POINTER_ID, PointerAction, SelectableVisualState,
};
use std::path::Path;

const HORIZONTAL: &str = "Horizontal Scrollbar";
const VERTICAL: &str = "Vertical Scrollbar";
const POSITION_TOLERANCE: f32 = 0.01;
const PROGRESS_TOLERANCE: f32 = 1e-5;

struct Fixture {
    world: World,
    runtime: CanvasRuntime,
    a11y: CanvasA11y,
    view: CanvasView,
    tick: u64,
    root: Entity,
    scroll: Entity,
    viewport: Entity,
    content: Entity,
    horizontal: Option<Entity>,
    vertical: Option<Entity>,
}

impl Fixture {
    fn new() -> Self {
        Self::open(None)
    }

    fn open(scene_override: Option<&str>) -> Self {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-scrollbar/meproject.ron");
        let project = Project::open(&manifest).unwrap();
        let location = project.scene(scene_override.map(Path::new), me_project::Role::Player, true).unwrap();
        let scene = if location.absolute.extension().is_some_and(|extension| extension == "bin") {
            load_scene_bin(&location.absolute)
        } else {
            load_scene_ron(&location.absolute)
        }
        .unwrap();
        let mut world = World::new();
        let map = restore_scene_snapshot(&mut world, &scene);
        let mut fixture = Self {
            world,
            runtime: CanvasRuntime::default(),
            a11y: CanvasA11y::default(),
            view: CanvasView::new(1, CanvasViewport::from_target(400, 300, 1.0), None),
            tick: 0,
            root: map[&10],
            scroll: map[&20],
            viewport: map[&21],
            content: map[&22],
            horizontal: map.get(&30).copied(),
            vertical: map.get(&40).copied(),
        };
        fixture.runtime.begin_play(&mut fixture.world);
        fixture.layout();
        fixture
    }

    fn layout(&mut self) {
        self.runtime.layout_frame(&mut self.world, self.view);
    }

    fn horizontal(&self) -> Entity {
        self.horizontal.unwrap()
    }

    fn vertical(&self) -> Entity {
        self.vertical.unwrap()
    }

    fn pointer(&mut self, action: PointerAction, position: [f32; 2]) -> CanvasPointerEvent {
        self.tick += 1;
        self.runtime.route_pointer(&mut self.world, CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position: Some(position), time: self.tick })
    }

    fn click_track(&mut self, position: [f32; 2]) {
        assert!(self.pointer(PointerAction::Press(Left), position).consumed);
        let release = self.pointer(PointerAction::Release(Left), position);
        assert!(release.consumed && release.click.is_none());
    }

    fn wheel(&mut self, position: [f32; 2], lines: [f32; 2]) -> CanvasWheelResult {
        self.tick += 1;
        self.runtime.route_wheel(
            &mut self.world,
            CanvasWheelSample { pointer_id: MOUSE_POINTER_ID, position, delta: CanvasWheelDelta::Lines(lines), shift: false, time: self.tick },
        )
    }

    fn nav(&mut self, key: KeyCode) -> CanvasNavOutput {
        self.runtime.route_nav_input(&mut self.world, &CanvasNavInput { keys_just_pressed: vec![key], ..Default::default() })
    }

    fn scroll(&self) -> CanvasScrollStatus {
        self.runtime.scroll_status(&self.world, self.scroll).unwrap()
    }

    fn sync_a11y(&mut self) {
        self.a11y.sync(&self.runtime, &self.world, CanvasA11yHostState::OPERABLE);
    }

    fn semantic_bar(&self, label: &str) -> (NodeId, &Node) {
        self.a11y.snapshot().nodes.iter().find_map(|(id, node)| (node.label() == Some(label)).then_some((*id, node))).unwrap()
    }

    fn expect_changes(&mut self, expected: usize) {
        let changes = self.runtime.take_scrollbar_changes();
        assert_eq!(changes.len(), expected, "{changes:?}");
    }

    fn expect_change(&mut self, stable_id: u64, axis: me_scene::ScrollbarAxis, progress: [f32; 2], source: Source) {
        let changes = self.runtime.take_scrollbar_changes();
        assert_eq!(changes.len(), 1, "{changes:?}");
        let change = &changes[0];
        assert_eq!((change.stable_id, change.axis, change.source), (stable_id, axis, source));
        near(change.old_progress, progress[0], PROGRESS_TOLERANCE);
        near(change.new_progress, progress[1], PROGRESS_TOLERANCE);
    }

    fn expect_cancel(&mut self, owner: Entity, reason: CanvasCancelReason) {
        assert!(self.runtime.active_scrollbar_drag(MOUSE_POINTER_ID).is_none());
        let cancels = self.runtime.take_pointer_cancels();
        assert_eq!(cancels.len(), 1, "{cancels:?}");
        assert_eq!(cancels[0].sample.action, PointerAction::Cancel);
        assert_eq!(cancels[0].receiver.unwrap().entity, owner);
        assert_eq!(cancels[0].cancel_reason, Some(reason));
    }

    fn assert_handle(&self, owner: Entity, expected: [f32; 4]) {
        let frame = self.runtime.frame();
        let status = frame.scrollbar_status(owner).unwrap();
        assert_eq!(status.receiver.entity, owner);
        assert_eq!(status.handle, self.world.get::<UiScrollbar>(owner).unwrap().handle_rect.resolve(&self.world));
        assert!(status.issue.is_none(), "{status:?}");
        let handle = status.handle_rect.unwrap();
        let [x, y] = frame.project_local(owner, [handle.min[0], handle.max[1]]).unwrap();
        let [right, bottom] = frame.project_local(owner, [handle.max[0], handle.min[1]]).unwrap();
        assert_rect(UiRect { x, y, width: right - x, height: bottom - y }, expected);
    }
}

fn near(actual: f32, expected: f32, tolerance: f32) {
    assert!((actual - expected).abs() <= tolerance, "{actual} differs from {expected} by more than {tolerance}");
}

fn assert_rect(rect: UiRect, expected: [f32; 4]) {
    for (actual, expected) in [rect.x, rect.y, rect.width, rect.height].into_iter().zip(expected) {
        near(actual, expected, POSITION_TOLERANCE);
    }
}

fn rect([x, y, width, height]: [f32; 4]) -> RectTransform {
    RectTransform {
        anchor_min: [0.0, 1.0],
        anchor_max: [0.0, 1.0],
        pivot: [0.0, 1.0],
        anchored_position: [x, -y],
        size_delta: [width, height],
        ..Default::default()
    }
}

fn spawn_scroll(world: &mut World, root: Entity, name: &str, frame: [f32; 4], content_size: [f32; 2], horizontal: bool) -> (Entity, Entity) {
    let owner = world.spawn((ParentEntity(root), SceneName(name.into()), rect(frame), RectMask2D::default(), UiImage::default(), SiblingIndex(3))).id();
    let content = world.spawn((ParentEntity(owner), rect([0.0, 0.0, content_size[0], content_size[1]]))).id();
    let binding = Binding::bind_in_world(world, content);
    world.entity_mut(owner).insert(ScrollRect { content: binding, horizontal, ..Default::default() });
    (owner, content)
}

#[test]
fn sb01_fixture_handle_is_a_quarter_and_each_track_midpoint_scrolls_only_its_axis() {
    for (vertical, pointer, initial_handle, midpoint_handle, axis, other_value) in [
        (false, [140.0, 172.0], [40.0, 160.0, 50.0, 24.0], [115.0, 160.0, 50.0, 24.0], 0, 1.0),
        (true, [272.0, 140.0], [260.0, 40.0, 24.0, 50.0], [260.0, 115.0, 24.0, 50.0], 1, 0.0),
    ] {
        let mut f = Fixture::new();
        let owner = if vertical { f.vertical() } else { f.horizontal() };
        assert_rect(f.runtime.frame().node(f.viewport).unwrap().target_rect, [40.0, 40.0, 100.0, 100.0]);
        let scroll = f.scroll();
        assert_eq!((scroll.viewport_size, scroll.content_size, scroll.overflow), ([100.0; 2], [400.0; 2], [300.0; 2]));
        assert_eq!(scroll.normalized_position, [0.0, 1.0]);
        f.assert_handle(owner, initial_handle);
        let status = f.runtime.frame().scrollbar_status(owner).unwrap();
        assert_eq!((status.progress, status.size, status.overflow), (0.0, 0.25, 300.0));
        let handle = f.world.get::<UiScrollbar>(owner).unwrap().handle_rect.target().unwrap();
        let authored = *f.world.get::<RectTransform>(handle).unwrap();

        f.click_track(pointer);
        let scroll = f.scroll();
        near(scroll.normalized_position[axis], 0.5, PROGRESS_TOLERANCE);
        near(scroll.offset[axis], 150.0, POSITION_TOLERANCE);
        assert_eq!(scroll.normalized_position[1 - axis], other_value);
        assert_eq!(scroll.offset[1 - axis], 0.0);
        f.assert_handle(owner, midpoint_handle);
        near(f.runtime.frame().scrollbar_status(owner).unwrap().progress, 0.5, PROGRESS_TOLERANCE);
        assert_eq!(*f.world.get::<RectTransform>(handle).unwrap(), authored);
        let bar = f.world.get::<UiScrollbar>(owner).unwrap();
        assert_eq!((bar.value, bar.size), (0.25, 0.4));
        f.expect_change(20, if vertical { Vertical } else { Horizontal }, [0.0, 0.5], Source::TrackClick);
    }
}

#[test]
fn sb02_viewport_wheel_handle_and_track_wheel_share_one_entry_per_sample_with_a_mirror() {
    let mut f = Fixture::new();
    let vertical = f.vertical();
    let mirror = f.world.spawn((ParentEntity(f.root), rect([320.0, 40.0, 24.0, 200.0]), UiImage::default(), SiblingIndex(3))).id();
    let handle = f.world.spawn((ParentEntity(mirror), rect([0.0, 0.0, 24.0, 50.0]), UiImage::default())).id();
    let control = *f.world.get::<UiScrollbar>(vertical).unwrap();
    f.world.entity_mut(mirror).insert(UiScrollbar { handle_rect: Binding::bind(handle), ..control });
    f.layout();

    assert!(f.wheel([80.0, 80.0], [0.0, -2.0]).consumed);
    near(f.scroll().offset[1], 48.0, POSITION_TOLERANCE);
    near(f.scroll().normalized_position[1], 0.84, PROGRESS_TOLERANCE);
    f.assert_handle(vertical, [260.0, 64.0, 24.0, 50.0]);
    f.assert_handle(mirror, [320.0, 64.0, 24.0, 50.0]);
    f.expect_change(20, Vertical, [0.0, 0.16], Source::ViewportWheel);

    let press = f.pointer(PointerAction::Press(Left), [272.0, 89.0]);
    assert!(press.consumed && f.runtime.active_scrollbar_drag(MOUSE_POINTER_ID).is_some());
    near(f.scroll().offset[1], 48.0, POSITION_TOLERANCE);
    f.expect_changes(0);
    assert!(f.pointer(PointerAction::Move, [272.0, 140.0]).consumed);
    near(f.scroll().offset[1], 150.0, POSITION_TOLERANCE);
    f.assert_handle(mirror, [320.0, 115.0, 24.0, 50.0]);
    f.expect_change(20, Vertical, [0.16, 0.5], Source::HandleDrag);
    assert!(f.pointer(PointerAction::Release(Left), [272.0, 140.0]).click.is_none());
    assert!(f.runtime.active_scrollbar_drag(MOUSE_POINTER_ID).is_none());
    f.expect_changes(0);

    assert!(f.wheel([272.0, 140.0], [0.0, -2.0]).consumed);
    near(f.scroll().offset[1], 198.0, POSITION_TOLERANCE);
    near(f.scroll().normalized_position[1], 0.34, PROGRESS_TOLERANCE);
    f.assert_handle(vertical, [260.0, 139.0, 24.0, 50.0]);
    f.assert_handle(mirror, [320.0, 139.0, 24.0, 50.0]);
    assert_eq!(f.scroll().normalized_position[0], 0.0);
    f.expect_change(20, Vertical, [0.5, 0.66], Source::TrackWheel);

    f.pointer(PointerAction::Press(Left), [272.0, 164.0]);
    assert!(f.pointer(PointerAction::Move, [399.0, 299.0]).consumed);
    assert!(f.runtime.active_scrollbar_drag(MOUSE_POINTER_ID).is_some());
    assert_eq!(f.scroll().normalized_position, [0.0, 0.0]);
    f.expect_change(20, Vertical, [0.66, 1.0], Source::HandleDrag);
    for _ in 0..2 {
        assert!(f.pointer(PointerAction::Release(Left), [399.0, 299.0]).click.is_none());
    }
    f.expect_changes(0);
}

#[test]
fn sb02_legacy_viewport_wheel_and_drag_keep_the_same_offsets_without_scrollbar_changes() {
    for baseline in [Some("assets/scenes/Legacy39.mscene.ron"), Some("assets/scenes/Legacy39.mscene.bin"), None] {
        let mut f = Fixture::open(baseline);
        f.sync_a11y();
        let bars = f.a11y.snapshot().nodes.iter().filter(|(_, node)| node.role() == Role::ScrollBar).count();
        assert_eq!(bars, if baseline.is_none() { 2 } else { 0 });
        assert!(f.wheel([80.0, 80.0], [0.0, -2.0]).consumed);
        near(f.scroll().offset[1], 48.0, POSITION_TOLERANCE);
        if baseline.is_none() {
            f.expect_change(20, Vertical, [0.0, 0.16], Source::ViewportWheel);
        } else {
            f.expect_changes(0);
        }
        f.pointer(PointerAction::Press(Left), [80.0, 95.0]);
        assert!(f.pointer(PointerAction::Move, [80.0, 75.0]).consumed);
        assert_eq!(f.runtime.active_scroll_drag(MOUSE_POINTER_ID).unwrap().entity, f.scroll);
        near(f.scroll().offset[1], 68.0, POSITION_TOLERANCE);
        assert_eq!(f.scroll().offset[0], 0.0);
        assert!(f.pointer(PointerAction::Release(Left), [80.0, 75.0]).click.is_none());
        if baseline.is_none() {
            f.expect_change(20, Vertical, [0.16, 68.0 / 300.0], Source::ViewportDrag);
        } else {
            f.expect_changes(0);
        }
    }
}

#[test]
fn sb02_orthogonal_parent_takes_pending_press_without_writing_the_horizontal_bar() {
    let mut f = Fixture::new();
    let horizontal = f.horizontal();
    let (parent, content) = spawn_scroll(&mut f.world, f.root, "Orthogonal ScrollRect", [20.0, 150.0, 240.0, 100.0], [240.0, 300.0], false);
    f.world.entity_mut(horizontal).insert((ParentEntity(content), rect([20.0, 10.0, 200.0, 24.0])));
    f.layout();
    assert!(f.pointer(PointerAction::Press(Left), [140.0, 172.0]).consumed);
    assert_eq!(f.scroll().normalized_position, [0.0, 1.0]);
    f.expect_changes(0);
    assert!(f.pointer(PointerAction::Move, [140.0, 170.0]).click.is_none());
    assert!(f.runtime.active_scroll_drag(MOUSE_POINTER_ID).is_none());
    f.expect_changes(0);

    let move_sample = f.pointer(PointerAction::Move, [140.0, 152.0]);
    assert!(move_sample.consumed && move_sample.click.is_none());
    f.expect_cancel(horizontal, CanvasCancelReason::ScrollCapture);
    assert_eq!(f.runtime.active_scroll_drag(MOUSE_POINTER_ID).unwrap().entity, parent);
    assert!(f.runtime.scroll_status(&f.world, parent).unwrap().offset[1] > 0.0);
    assert_eq!(f.scroll().normalized_position, [0.0, 1.0]);
    assert!(f.pointer(PointerAction::Release(Left), [140.0, 152.0]).click.is_none());
    f.expect_changes(0);
}

fn set_height(f: &mut Fixture, fitted: bool, height: f32) {
    if fitted {
        f.world.get_mut::<UiLayoutElement>(f.content).unwrap().preferred_height = Some(height);
    } else {
        f.world.get_mut::<RectTransform>(f.content).unwrap().size_delta[1] = height;
    }
    f.layout();
}

#[test]
fn scrollbar_replay_samples_resize_and_drains_only_delivered_events() {
    use me_ui_bridge::canvas_a11y::replay::scrollbar::{ScrollbarReplayEdit, ScrollbarReplayTrace};
    use serde_json::{Value, json};

    let mut f = Fixture::new();
    let sample = |f: &mut Fixture| -> Value {
        f.world.insert_resource(std::mem::take(&mut f.runtime));
        let sample = ScrollbarReplayTrace::sample(&mut f.world).unwrap();
        f.runtime = f.world.remove_resource::<CanvasRuntime>().unwrap();
        serde_json::to_value(sample).unwrap()
    };
    let assert_pixels = |value: &Value, expected: &[f32]| {
        let actual = value.as_array().unwrap();
        assert_eq!(actual.len(), expected.len());
        for (value, &expected) in actual.iter().zip(expected) {
            near(value.as_f64().unwrap() as f32, expected, POSITION_TOLERANCE);
        }
    };
    assert!(ScrollbarReplayTrace::sample(&mut f.world).is_none());
    f.world.init_resource::<ScrollbarReplayTrace>();
    let initial = sample(&mut f);
    assert_pixels(&initial["bars"][1]["track_rect"], &[260.0, 40.0, 24.0, 200.0]);
    assert_pixels(&initial["bars"][1]["handle_rect"], &[260.0, 40.0, 24.0, 50.0]);

    let press = f.pointer(PointerAction::Press(Left), [272.0, 140.0]);
    ScrollbarReplayTrace::record(&mut f.world, &press, false);
    let clicked = sample(&mut f);
    assert_eq!(clicked["scrollbar_capture"], 40);
    assert_eq!(clicked["pointers"][0]["hit"], 40);
    assert_eq!(clicked["changes"], json!([{"stable_id":20,"axis":"Vertical","old_progress":0.0,"new_progress":0.5,"source":"TrackClick"}]));
    f.pointer(PointerAction::Release(Left), [272.0, 140.0]);
    f.pointer(PointerAction::Press(Left), [272.0, 140.0]);

    ScrollbarReplayEdit::ContentHeight(22, 250.0).apply(&mut f.world).unwrap();
    f.layout();
    for event in f.runtime.take_pointer_cancels() { ScrollbarReplayTrace::record(&mut f.world, &event, true); }
    let resized = sample(&mut f);
    assert_eq!(resized["scrollbar_capture"], Value::Null);
    assert_pixels(&resized["scroll_rects"][0]["offset"], &[0.0, 75.0]);
    assert_pixels(&resized["bars"][1]["handle_rect"], &[260.0, 100.0, 24.0, 80.0]);
    assert_eq!(resized["changes"], json!([]));
    assert_eq!(resized["cancels"], json!([{"pointer":0,"action":"Cancel","hit":null,"receiver":40,"capture":40,
        "consumed":true,"clicked":false,"reason":"ReceiverInvalid"}]));
    let release = f.pointer(PointerAction::Release(Left), [272.0, 140.0]);
    ScrollbarReplayTrace::record(&mut f.world, &release, false);
    let released = sample(&mut f);
    assert_eq!(released["pointers"][0]["clicked"], false);
    assert_eq!(released["cancels"], json!([]));
    assert_eq!(released["changes"], json!([]));
}

#[test]
fn sb03_regular_and_fitted_resize_keep_progress_silently_then_reset_at_zero_overflow() {
    for fitted in [false, true] {
        let mut f = Fixture::new();
        let vertical = f.vertical();
        if fitted {
            f.world.entity_mut(f.content).insert((
                ContentSizeFitter { horizontal_fit: ContentFitMode::Unconstrained, vertical_fit: ContentFitMode::PreferredSize, ..Default::default() },
                UiLayoutElement { preferred_height: Some(400.0), ..Default::default() },
            ));
            f.layout();
            assert_eq!(f.runtime.frame().layout_axis(f.content, 1).unwrap().source, CanvasLayoutAxisSource::SelfFitter);
        }
        assert_eq!(f.scroll().fitted, fitted);
        f.click_track([272.0, 140.0]);
        f.expect_changes(1);
        f.pointer(PointerAction::Press(Left), [272.0, 140.0]);
        assert!(f.runtime.active_scrollbar_drag(MOUSE_POINTER_ID).is_some());
        set_height(&mut f, fitted, 250.0);
        near(f.scroll().offset[1], 75.0, POSITION_TOLERANCE);
        near(f.scroll().normalized_position[1], 0.5, PROGRESS_TOLERANCE);
        f.assert_handle(vertical, [260.0, 100.0, 24.0, 80.0]);
        let status = f.runtime.frame().scrollbar_status(vertical).unwrap();
        near(status.size, 0.4, PROGRESS_TOLERANCE);
        near(status.overflow, 150.0, POSITION_TOLERANCE);
        f.expect_cancel(vertical, CanvasCancelReason::ReceiverInvalid);
        assert!(f.pointer(PointerAction::Release(Left), [272.0, 140.0]).click.is_none());
        f.layout();
        assert!(f.runtime.take_pointer_cancels().is_empty());
        f.expect_changes(0);

        set_height(&mut f, fitted, 80.0);
        assert_eq!((f.scroll().normalized_position, f.scroll().offset), ([0.0, 1.0], [0.0, 0.0]));
        f.assert_handle(vertical, [260.0, 40.0, 24.0, 200.0]);
        let status = f.runtime.frame().scrollbar_status(vertical).unwrap();
        assert_eq!((status.progress, status.size, status.overflow, status.adjustable), (0.0, 1.0, 0.0, false));
        f.sync_a11y();
        let (_, node) = f.semantic_bar(VERTICAL);
        assert!(node.is_disabled() && !node.supports_action(Action::Increment));
        assert!(!f.wheel([272.0, 140.0], [0.0, -2.0]).layout_changed);
        f.pointer(PointerAction::Press(Left), [272.0, 140.0]);
        assert!(f.runtime.active_scrollbar_drag(MOUSE_POINTER_ID).is_none());
        assert!(f.pointer(PointerAction::Release(Left), [272.0, 140.0]).click.is_none());
        f.expect_changes(0);

        set_height(&mut f, fitted, 400.0);
        assert_eq!((f.scroll().normalized_position, f.scroll().offset), ([0.0, 1.0], [0.0, 0.0]));
        f.assert_handle(vertical, [260.0, 40.0, 24.0, 50.0]);
        if fitted {
            assert_eq!(f.world.get::<RectTransform>(f.content).unwrap().size_delta, [400.0, 400.0]);
        }
        f.expect_changes(0);
    }
}

#[test]
fn sb04_axis_disable_unrestricted_and_independent_keyboard_leave_the_other_axis_alone() {
    let mut f = Fixture::new();
    let vertical = f.vertical();
    assert!(f.wheel([140.0, 172.0], [2.0, 0.0]).consumed);
    near(f.scroll().normalized_position[0], 0.16, PROGRESS_TOLERANCE);
    near(f.scroll().offset[0], 48.0, POSITION_TOLERANCE);
    assert_eq!(f.scroll().normalized_position[1], 1.0);
    f.expect_change(20, Horizontal, [0.0, 0.16], Source::TrackWheel);
    let horizontal_progress = f.scroll().normalized_position[0];
    f.click_track([272.0, 140.0]);
    assert_eq!(f.scroll().normalized_position[0], horizontal_progress);
    f.expect_change(20, Vertical, [0.0, 0.5], Source::TrackClick);

    f.world.get_mut::<ScrollRect>(f.scroll).unwrap().horizontal = false;
    f.layout();
    f.sync_a11y();
    assert!(f.semantic_bar(HORIZONTAL).1.is_disabled());
    assert!(!f.semantic_bar(VERTICAL).1.is_disabled());
    f.pointer(PointerAction::Press(Left), [140.0, 172.0]);
    assert!(f.runtime.active_scrollbar_drag(MOUSE_POINTER_ID).is_none());
    assert!(f.pointer(PointerAction::Release(Left), [140.0, 172.0]).click.is_none());
    assert!(!f.wheel([140.0, 172.0], [2.0, 0.0]).layout_changed);
    f.expect_changes(0);

    f.world.get_mut::<ScrollRect>(f.scroll).unwrap().movement_type = ScrollMovementType::Unrestricted;
    f.layout();
    f.sync_a11y();
    assert!(f.semantic_bar(VERTICAL).1.is_disabled());
    let before = f.scroll().offset[1];
    assert!(!f.wheel([272.0, 140.0], [0.0, -2.0]).layout_changed);
    assert!(f.wheel([80.0, 80.0], [0.0, -2.0]).layout_changed);
    near(f.scroll().offset[1], before + 48.0, POSITION_TOLERANCE);

    let mut f = Fixture::new();
    let horizontal = f.horizontal();
    let vertical = f.vertical();
    f.world.get_mut::<UiScrollbar>(horizontal).unwrap().interactable = false;
    f.world.get_mut::<UiScrollbar>(vertical).unwrap().scroll_rect = Binding::Unassigned;
    f.layout();
    f.assert_handle(vertical, [260.0, 70.0, 24.0, 80.0]);
    let before = f.scroll();
    assert_eq!(f.nav(KeyCode::Tab).focused_entity, Some(vertical));
    assert!(f.nav(KeyCode::Home).consumption.consumes_key(KeyCode::Home));
    f.assert_handle(vertical, [260.0, 40.0, 24.0, 80.0]);
    assert_eq!(f.scroll(), before);
    f.expect_change(40, Vertical, [0.25, 0.0], Source::Keyboard);
    assert!(f.nav(KeyCode::End).consumption.consumes_key(KeyCode::End));
    f.assert_handle(vertical, [260.0, 160.0, 24.0, 80.0]);
    assert_eq!(f.scroll(), before);
    f.expect_change(40, Vertical, [0.0, 1.0], Source::Keyboard);
}

#[test]
fn sb05_disable_or_delete_cancels_capture_once_and_same_name_never_restores_it() {
    for delete in [false, true] {
        let mut f = Fixture::new();
        let vertical = f.vertical();
        f.click_track([272.0, 140.0]);
        f.expect_changes(1);
        f.pointer(PointerAction::Press(Left), [272.0, 140.0]);
        assert!(f.runtime.active_scrollbar_drag(MOUSE_POINTER_ID).is_some());
        let mut log = TransactionLog::default();
        if delete {
            log.apply(
                &mut f.world,
                TransactionBatch { label: "Delete scrollbar target".into(), ops: vec![SceneOp::Despawn { entity_bits: f.scroll.to_bits() }] },
            )
            .unwrap();
        } else {
            f.world.entity_mut(f.scroll).insert(SceneActive(false));
        }
        f.layout();
        f.expect_cancel(vertical, CanvasCancelReason::ReceiverInvalid);
        let broken = f.runtime.frame().scrollbar_status(vertical).unwrap();
        let expected = if delete { CanvasBindingError::Missing(20) } else { CanvasBindingError::InactiveHierarchy(f.scroll) };
        assert_eq!(broken.issue, Some(CanvasScrollbarIssue::TargetBinding(expected)));
        assert!(!broken.adjustable && broken.handle_rect.is_none());
        assert_rect(f.runtime.frame().node(vertical).unwrap().target_rect, [260.0, 40.0, 24.0, 200.0]);
        assert_ne!(f.runtime.focused_entity(), Some(vertical));
        f.sync_a11y();
        let (id, node) = f.semantic_bar(VERTICAL);
        assert!(node.is_disabled() && !node.supports_action(Action::SetValue));
        let request = ActionRequest { action: Action::SetValue, target_tree: TreeId::ROOT, target_node: id, data: Some(ActionData::NumericValue(50.0)) };
        assert!(f.a11y.gate().prepare(1, request).is_err());

        for _ in 0..2 {
            assert!(f.pointer(PointerAction::Release(Left), [272.0, 140.0]).click.is_none());
        }
        f.layout();
        assert!(f.runtime.take_pointer_cancels().is_empty());
        f.expect_changes(0);

        if delete {
            let (replacement, _) = spawn_scroll(&mut f.world, f.root, "ScrollRect", [40.0, 40.0, 100.0, 100.0], [400.0; 2], true);
            f.layout();
            f.sync_a11y();
            assert!(f.semantic_bar(VERTICAL).1.is_disabled());
            assert_eq!(f.world.get::<UiScrollbar>(vertical).unwrap().scroll_rect, Binding::Missing(20));
            assert_ne!(replacement, f.scroll);
            assert!(!f.wheel([272.0, 140.0], [0.0, -2.0]).layout_changed);
            assert_eq!(f.runtime.scroll_status(&f.world, replacement).unwrap().offset, [0.0; 2]);
            log.undo(&mut f.world).unwrap();
            f.scroll = f.world.get::<UiScrollbar>(vertical).unwrap().scroll_rect.resolve(&f.world).unwrap();
            assert_ne!(f.scroll, replacement);
        } else {
            f.world.entity_mut(f.scroll).insert(SceneActive(true));
        }
        f.layout();
        f.sync_a11y();
        assert!(!f.semantic_bar(VERTICAL).1.is_disabled());
        f.assert_handle(vertical, [260.0, 115.0, 24.0, 50.0]);
        assert_ne!(f.runtime.focused_entity(), Some(vertical));
        assert!(f.runtime.active_scrollbar_drag(MOUSE_POINTER_ID).is_none());
        assert!(f.runtime.take_pointer_cancels().is_empty());
        f.expect_changes(0);
    }
}

fn assert_percent(f: &Fixture, expected: f64, orientation: Orientation) {
    let (_, node) = f.semantic_bar(VERTICAL);
    assert_eq!(node.role(), Role::ScrollBar);
    assert_eq!(node.orientation(), Some(orientation));
    assert_eq!((node.min_numeric_value(), node.max_numeric_value()), (Some(0.0), Some(100.0)));
    assert!((node.numeric_value().unwrap() - expected).abs() <= f64::from(PROGRESS_TOLERANCE) * 100.0);
}

#[test]
fn sb06_tab_navigation_focus_and_accesskit_adjustment_report_the_same_frame() {
    let mut f = Fixture::new();
    let horizontal = f.horizontal();
    let vertical = f.vertical();
    f.world.entity_mut(vertical).insert(UiNavigation { mode: NavigationMode::Explicit, select_on_left: Binding::bind(horizontal), ..Default::default() });
    f.layout();
    f.sync_a11y();
    let bars: Vec<_> = f.a11y.snapshot().nodes.iter().filter(|(_, node)| node.role() == Role::ScrollBar).collect();
    assert_eq!(bars.len(), 2);
    assert!(f.a11y.snapshot().nodes.iter().all(|(_, node)| !matches!(node.label(), Some("Horizontal Handle" | "Vertical Handle"))));
    assert_eq!(f.semantic_bar(HORIZONTAL).1.orientation(), Some(Orientation::Horizontal));
    assert_percent(&f, 0.0, Orientation::Vertical);

    let first = f.nav(KeyCode::Tab).focused_entity;
    assert!(matches!(first, Some(entity) if entity == horizontal || entity == vertical));
    if first == Some(horizontal) {
        assert_eq!(f.nav(KeyCode::Tab).focused_entity, Some(vertical));
    }
    let step = f.nav(KeyCode::ArrowDown);
    assert!(step.consumption.consumes_key(KeyCode::ArrowDown));
    assert_eq!(step.focused_entity, Some(vertical));
    assert_eq!(f.runtime.selectable_visual_state(&f.world, vertical), SelectableVisualState::Focused);
    near(f.scroll().offset[1], 30.0, POSITION_TOLERANCE);
    f.assert_handle(vertical, [260.0, 55.0, 24.0, 50.0]);
    f.sync_a11y();
    assert_eq!(f.a11y.snapshot().focus, Some(f.semantic_bar(VERTICAL).0));
    assert_percent(&f, 10.0, Orientation::Vertical);
    f.expect_change(20, Vertical, [0.0, 0.1], Source::Keyboard);

    for (key, expected, progress) in [(KeyCode::Home, 1.0, [0.1, 0.0]), (KeyCode::End, 0.0, [0.0, 1.0])] {
        assert!(f.nav(key).consumption.consumes_key(key));
        assert_eq!(f.scroll().normalized_position, [0.0, expected]);
        f.expect_change(20, Vertical, progress, Source::Keyboard);
    }
    assert!(f.nav(KeyCode::ArrowDown).consumption.consumes_key(KeyCode::ArrowDown));
    f.expect_changes(0);

    f.sync_a11y();
    for (sample, (action, data, progress, offset, handle_y)) in [
        (Action::SetValue, Some(ActionData::NumericValue(50.0)), [1.0, 0.5], 150.0, 115.0),
        (Action::Increment, None, [0.5, 0.6], 180.0, 130.0),
        (Action::Decrement, None, [0.6, 0.5], 150.0, 115.0),
    ]
    .into_iter()
    .enumerate()
    {
        let (node_id, node) = f.semantic_bar(VERTICAL);
        assert!(node.supports_action(action));
        let request = f.a11y.gate().prepare(sample as u64 + 1, ActionRequest { action, target_tree: TreeId::ROOT, target_node: node_id, data }).unwrap();
        let a11y = &f.a11y;
        f.runtime.route_nav_input_with_a11y(&mut f.world, &CanvasNavInput::default(), |runtime, world, _| {
            assert_eq!(a11y.dispatch(runtime, world, request), CanvasA11yDispatch::Applied);
        });
        assert_eq!(f.scroll().normalized_position[0], 0.0);
        near(f.scroll().offset[1], offset, POSITION_TOLERANCE);
        f.assert_handle(vertical, [260.0, handle_y, 24.0, 50.0]);
        f.sync_a11y();
        assert_percent(&f, f64::from(progress[1]) * 100.0, Orientation::Vertical);
        assert_eq!(f.a11y.snapshot().focus, Some(node_id));
        f.expect_change(20, Vertical, progress, Source::Accessibility);
    }

    let pad = GamepadId(1);
    let dpad = GamepadState { connected: true, just_pressed: [GamepadButton::DPadUp].into_iter().collect(), ..Default::default() };
    let nav = f.runtime.route_nav_input(&mut f.world, &CanvasNavInput { gamepads: vec![(pad, dpad)], ..Default::default() });
    assert_eq!(nav.focused_entity, Some(vertical));
    assert!(nav.consumption.consumes_gamepad_button(pad, GamepadButton::DPadUp));
    f.assert_handle(vertical, [260.0, 100.0, 24.0, 50.0]);
    f.expect_change(20, Vertical, [0.5, 0.4], Source::Gamepad);

    assert_eq!(f.nav(KeyCode::ArrowLeft).focused_entity, Some(horizontal));
    f.expect_changes(0);
    f.world.entity_mut(f.scroll).insert(UiButton { interactable: false, ..Default::default() });
    f.layout();
    f.sync_a11y();
    let (target, target_node) = f.semantic_bar("ScrollRect");
    assert_eq!(target_node.role(), Role::Button);
    assert_eq!(f.semantic_bar(VERTICAL).1.controls(), &[target]);
    f.world.get_mut::<UiScrollbar>(vertical).unwrap().interactable = false;
    f.layout();
    f.assert_handle(vertical, [260.0, 100.0, 24.0, 50.0]);
    f.sync_a11y();
    assert!(f.semantic_bar(VERTICAL).1.is_disabled());
    assert!(!f.semantic_bar(VERTICAL).1.supports_action(Action::Increment));
    f.expect_changes(0);
}

#[test]
fn sb07_half_open_tail_and_clip_exclude_points_inside_only_the_mathematical_track() {
    for (vertical, point, accepted) in [
        (false, [40.1, 172.0], true),
        (false, [239.9, 172.0], true),
        (false, [240.0, 172.0], false),
        (true, [272.0, 40.1], true),
        (true, [272.0, 239.9], true),
        (true, [272.0, 240.0], false),
    ] {
        let mut f = Fixture::new();
        let owner = if vertical { f.vertical() } else { f.horizontal() };
        let event = f.pointer(PointerAction::Press(Left), point);
        assert_eq!(event.consumed, accepted, "{point:?}");
        assert_eq!(f.runtime.active_scrollbar_drag(MOUSE_POINTER_ID).is_some(), accepted, "{point:?}");
        if accepted {
            assert_eq!(event.receiver.unwrap().entity, owner);
        }
        assert!(f.pointer(PointerAction::Release(Left), point).click.is_none());
        if !accepted {
            f.expect_changes(0);
        }
    }

    let mut f = Fixture::new();
    let horizontal = f.horizontal();
    let clip = f.world.spawn((ParentEntity(f.root), rect([100.0, 150.0, 120.0, 44.0]), RectMask2D::default())).id();
    f.world.entity_mut(horizontal).insert((ParentEntity(clip), rect([-60.0, 10.0, 200.0, 24.0])));
    f.layout();
    assert_rect(f.runtime.frame().node(horizontal).unwrap().target_rect, [40.0, 160.0, 200.0, 24.0]);
    assert_rect(f.runtime.frame().clipped_screen_rect(horizontal).unwrap(), [100.0, 160.0, 120.0, 24.0]);
    let outside = f.pointer(PointerAction::Press(Left), [90.0, 172.0]);
    assert!(!outside.consumed && f.runtime.active_scrollbar_drag(MOUSE_POINTER_ID).is_none());
    f.pointer(PointerAction::Release(Left), [90.0, 172.0]);
    f.expect_changes(0);
    f.click_track([140.0, 172.0]);
    f.expect_changes(1);
}
