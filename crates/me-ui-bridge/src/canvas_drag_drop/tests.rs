use super::*;
use crate::{CanvasNavInput, CanvasRuntime, CanvasView, CanvasViewport, CanvasWheelDelta, CanvasWheelSample, PointerAction};
use me_ecs::{SceneRecordId, SiblingIndex};
use me_platform::{KeyCode, MouseButton::{Left, Right}};
use me_scene::{CanvasScaleMode, CanvasScaler, DropZoneBindingData, RectTransform, RuntimeCanvasEntityBinding, UiButton, UiCanvas, UiImage, UiSlider, UiText};

struct Fixture { world: World, runtime: CanvasRuntime, root: Entity, source: Entity }

impl Fixture {
    fn new(threshold: f32) -> Self {
        let mut world = World::new();
        let root = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
        let source = world.spawn((ParentEntity(root), SiblingIndex(1), rect([10.0, 10.0]), SceneName("Source".into()),
            UiImage::default(), UiButton::default(), UiDragSource { drag_threshold_px: Some(threshold), ..Default::default() })).id();
        let mut runtime = CanvasRuntime::default();
        runtime.begin_play(&mut world);
        let mut fixture = Self { world, runtime, root, source };
        fixture.layout();
        fixture
    }

    fn layout(&mut self) { self.runtime.layout_frame(&mut self.world, CanvasView::new(1, CanvasViewport::from_target(400, 300, 1.0), None)); }
    fn pointer(&mut self, action: PointerAction, position: [f32; 2]) -> crate::CanvasPointerEvent {
        self.runtime.route_pointer(&mut self.world, CanvasPointerSample { pointer_id: 0, action, position: Some(position), time: 0 })
    }
    fn status(&self) -> CanvasDragStatus { self.runtime.canvas_drag_status(0) }
    fn counts(&self, entity: Entity) -> CanvasDragCounters { self.runtime.canvas_drag_counters(entity) }
    fn zone(&mut self, order: u32, name: &str, position: [f32; 2], zone: UiDropZone) -> Entity {
        self.world.spawn((ParentEntity(self.root), SiblingIndex(order), rect(position), SceneName(name.into()), UiImage::default(), zone)).id()
    }
}

fn rect([x, y]: [f32; 2]) -> RectTransform {
    RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], size_delta: [70.0, 40.0], anchored_position: [x, -y], ..Default::default() }
}

#[test]
fn drag_threshold_keeps_click_and_zero_needs_external_move() {
    let mut f = Fixture::new(6.0);
    f.pointer(PointerAction::Press(Left), [20.0, 20.0]);
    assert_eq!(f.status().capture, CanvasDragCapture::ButtonPending);
    assert!(f.runtime.tooltip_input_boundary().suppressed_by_capture);
    f.pointer(PointerAction::Move, [24.0, 20.0]);
    assert!(f.pointer(PointerAction::Release(Left), [24.0, 20.0]).click.is_some());
    assert!(f.runtime.tooltip_input_boundary().requires_external_move);
    assert_eq!(f.counts(f.source).begins, 0);
    f.world.get_mut::<UiDragSource>(f.source).unwrap().drag_threshold_px = Some(0.0);
    f.pointer(PointerAction::Press(Left), [20.0, 20.0]);
    f.layout();
    assert_eq!(f.status().capture, CanvasDragCapture::ButtonPending);
    assert!(f.pointer(PointerAction::Release(Left), [20.0, 20.0]).click.is_some());
    f.pointer(PointerAction::Press(Left), [20.0, 20.0]);
    assert!(f.pointer(PointerAction::Move, [20.0, 20.0]).consumed);
    assert_eq!(f.status().capture, CanvasDragCapture::DragCapture);
    assert!(f.status().ghost_visible);
    assert!(f.pointer(PointerAction::Release(Left), [20.0, 20.0]).click.is_none());
    assert_eq!((f.counts(f.source).begins, f.counts(f.source).ends), (1, 1));
}

#[test]
fn drag_top_candidate_passes_through_inactive_and_cancel_balances() {
    let mut f = Fixture::new(6.0);
    let bottom = f.zone(2, "Bag", [110.0, 10.0], UiDropZone::default());
    let top = f.zone(3, "Equip", [110.0, 10.0], UiDropZone::default());
    f.layout();
    let entities = f.world.entities().len();
    f.pointer(PointerAction::Press(Left), [20.0, 20.0]);
    f.pointer(PointerAction::Move, [120.0, 20.0]);
    assert_eq!(f.status().hover_target, Some(top));
    assert_eq!(f.counts(bottom).enters, 0);
    assert_eq!(f.world.entities().len(), entities);
    assert_eq!(f.runtime.canvas_drop_zone_visual(&f.world, top), Some(DropZoneVisualOverride::Accepted));
    assert_eq!(f.world.get::<UiImage>(top).unwrap().color, [1.0; 4]);
    f.world.entity_mut(top).insert(SceneActive(false));
    f.layout();
    assert_eq!(f.status().hover_target, Some(bottom));
    assert_eq!((f.counts(top).exits, f.counts(bottom).enters, f.counts(bottom).overs), (1, 1, 1));
    f.runtime.route_wheel(&mut f.world, CanvasWheelSample { pointer_id: 0, position: [120.0, 20.0], delta: CanvasWheelDelta::Lines([0.0, 1.0]), shift: false, time: 0 });
    assert_eq!(f.counts(bottom).overs, 2);
    assert_eq!(f.counts(f.source).drags, 1);
    let cancellation = f.runtime.route_nav_input(&mut f.world, &CanvasNavInput { keys_just_pressed: vec![KeyCode::Escape], ..Default::default() });
    assert!(cancellation.cancel_consumed);
    assert_eq!(f.status().capture, CanvasDragCapture::SuppressedUntilRelease);
    assert!(f.runtime.tooltip_input_boundary().suppressed_by_capture);
    assert!(f.pointer(PointerAction::Move, [20.0, 20.0]).consumed);
    assert!(f.pointer(PointerAction::Release(Left), [20.0, 20.0]).consumed);
    assert_eq!(f.status().capture, CanvasDragCapture::Idle);
    assert!(!f.runtime.tooltip_input_boundary().suppressed_by_capture);
    assert!(f.runtime.tooltip_input_boundary().requires_external_move);
    f.pointer(PointerAction::Move, [20.0, 20.0]);
    assert!(!f.runtime.tooltip_input_boundary().requires_external_move);
    assert_eq!(f.counts(bottom).enters, f.counts(bottom).exits + f.counts(bottom).drops);
    let source = f.counts(f.source);
    assert_eq!(source.begins, source.ends + source.cancels);
}

#[test]
fn drag_escape_respects_ime_then_text_editing() {
    let mut f = Fixture::new(6.0);
    let field = f.world.spawn((ParentEntity(f.root), rect([220.0, 10.0]), me_scene::UiInputField::default())).id();
    f.layout();
    f.pointer(PointerAction::Press(Left), [20.0, 20.0]);
    f.pointer(PointerAction::Move, [120.0, 20.0]);
    assert_eq!(f.status().capture, CanvasDragCapture::DragCapture);
    assert!(f.runtime.set_input_focus(&mut f.world, Some(field)));
    f.runtime.route_nav_input(&mut f.world, &CanvasNavInput { ime_preedit: Some(("预编辑".into(), None)), ..Default::default() });
    assert!(f.runtime.input_is_composing());

    let escape = CanvasNavInput { keys_just_pressed: vec![KeyCode::Escape], ..Default::default() };
    assert!(f.runtime.route_nav_input(&mut f.world, &escape).cancel_consumed);
    assert!(!f.runtime.input_is_composing());
    assert_eq!(f.runtime.focused_input(), Some(field));
    assert_eq!(f.status().capture, CanvasDragCapture::DragCapture);
    assert!(f.runtime.route_nav_input(&mut f.world, &escape).cancel_consumed);
    assert_eq!(f.runtime.focused_input(), None);
    assert_eq!(f.status().capture, CanvasDragCapture::DragCapture);
    assert!(f.runtime.route_nav_input(&mut f.world, &escape).cancel_consumed);
    assert_eq!(f.status().capture, CanvasDragCapture::SuppressedUntilRelease);
}

#[test]
fn drag_veto_preserves_commits_and_binding_then_accept_applies_once() {
    let mut f = Fixture::new(1.0);
    let label = f.world.spawn((UiText { text: "initial".into(), ..Default::default() }, SceneRecordId(91))).id();
    let zone = f.zone(2, "Zone", [110.0, 10.0], UiDropZone { on_drop_event: DropZoneBindingData::SyncPayloadText {
        target: RuntimeCanvasEntityBinding::Entity { entity: label, stable_id: 91 }, template: "{phase}:{channel}:{dropCount}".into(),
    }, ..Default::default() });
    f.layout();
    f.runtime.set_canvas_drag_dispatch(Some(|_, event| event.phase != CanvasDragPhase::Drop));
    for expected in [0, 1] {
        f.pointer(PointerAction::Press(Left), [20.0, 20.0]);
        f.pointer(PointerAction::Move, [120.0, 20.0]);
        f.pointer(PointerAction::Release(Left), [120.0, 20.0]);
        assert_eq!(f.counts(zone).commits, expected);
        assert_eq!(f.counts(zone).drops, expected + 1);
        assert_eq!(f.counts(zone).enters, f.counts(zone).drops + f.counts(zone).exits);
        assert_eq!(f.world.get::<UiText>(label).unwrap().text, if expected == 0 { "initial" } else { "Drop:default:1" });
        f.runtime.set_canvas_drag_dispatch(Some(|_, _| true));
    }
    let trace = f.runtime.take_canvas_drag_trace();
    assert!(trace.iter().any(|row| row.contains("outcome=RejectedByScript")));
    assert!(trace.iter().any(|row| row.contains("outcome=Committed")));
}

#[test]
fn drag_defers_to_slider_and_right_cancel_swallows_release() {
    let mut f = Fixture::new(0.0);
    f.world.entity_mut(f.source).insert(UiSlider::default());
    f.layout();
    f.pointer(PointerAction::Press(Left), [20.0, 20.0]);
    f.pointer(PointerAction::Move, [25.0, 20.0]);
    assert_eq!(f.status().capture, CanvasDragCapture::Idle);
    assert_eq!(f.counts(f.source).begins, 0);
    f.pointer(PointerAction::Release(Left), [25.0, 20.0]);
    f.world.get_mut::<UiSlider>(f.source).unwrap().interactable = false;
    f.layout();
    f.pointer(PointerAction::Press(Left), [20.0, 20.0]);
    f.pointer(PointerAction::Move, [25.0, 20.0]);
    assert_eq!(f.status().capture, CanvasDragCapture::DragCapture);
    assert!(f.pointer(PointerAction::Press(Right), [25.0, 20.0]).consumed);
    assert!(f.pointer(PointerAction::Release(Left), [25.0, 20.0]).click.is_none());
    assert_eq!(f.counts(f.source).cancels, 1);
}

#[test]
fn drag_scroll_policy_locks_axis_and_wheel_refreshes_target() {
    let mut f = Fixture::new(6.0);
    let viewport = f.world.spawn((ParentEntity(f.root), rect([0.0, 0.0]), me_scene::RectMask2D::default())).id();
    let mut content_rect = rect([0.0, 0.0]);
    content_rect.size_delta = [70.0, 130.0];
    let content = f.world.spawn((ParentEntity(viewport), content_rect)).id();
    f.world.entity_mut(viewport).insert(me_scene::ScrollRect {
        content: RuntimeCanvasEntityBinding::bind(content), horizontal: false, vertical: true, ..Default::default()
    });
    f.world.entity_mut(f.source).insert(ParentEntity(content));
    f.runtime.begin_play(&mut f.world);
    f.layout();

    f.pointer(PointerAction::Press(Left), [20.0, 20.0]);
    f.pointer(PointerAction::Move, [20.0, 10.0]);
    assert_eq!(f.status().capture, CanvasDragCapture::DragCapture);
    assert_eq!(f.runtime.scroll_status(&f.world, viewport).unwrap().normalized_position[1], 1.0);
    f.pointer(PointerAction::Release(Left), [20.0, 10.0]);

    f.world.get_mut::<UiDragSource>(f.source).unwrap().scroll_conflict_policy = DragScrollConflictPolicy::AxisSplit;
    f.pointer(PointerAction::Press(Left), [20.0, 20.0]);
    f.pointer(PointerAction::Move, [20.0, 10.0]);
    assert_eq!(f.status().capture, CanvasDragCapture::ScrollCapture);
    assert!(f.runtime.scroll_status(&f.world, viewport).unwrap().normalized_position[1] < 1.0);
    f.pointer(PointerAction::Release(Left), [20.0, 10.0]);
    assert_eq!(f.counts(f.source).begins, 1);

    f.world.entity_mut(f.source).insert((ParentEntity(f.root), rect([160.0, 10.0])));
    f.world.get_mut::<me_scene::ScrollRect>(viewport).unwrap().normalized_position = [0.0, 1.0];
    let first = f.zone(3, "First", [0.0, 0.0], UiDropZone::default());
    f.world.entity_mut(first).insert(ParentEntity(content));
    let second = f.zone(4, "Second", [0.0, 40.0], UiDropZone::default());
    f.world.entity_mut(second).insert(ParentEntity(content));
    f.runtime.begin_play(&mut f.world);
    f.layout();
    f.pointer(PointerAction::Press(Left), [170.0, 20.0]);
    f.pointer(PointerAction::Move, [20.0, 20.0]);
    assert_eq!(f.status().hover_target, Some(first));
    let wheel = f.runtime.route_wheel(&mut f.world, CanvasWheelSample {
        pointer_id: 0, position: [20.0, 20.0], delta: CanvasWheelDelta::Lines([0.0, -2.0]), shift: false, time: 0,
    });
    assert!(wheel.layout_changed);
    assert_eq!(f.status().hover_target, Some(second));
    assert_eq!((f.counts(first).exits, f.counts(second).enters, f.counts(second).overs, f.counts(f.source).drags), (1, 1, 1, 1));
}
