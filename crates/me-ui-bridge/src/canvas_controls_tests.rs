use crate::*;
use me_ecs::{ParentEntity, SceneActive, SiblingIndex};
use me_platform::{KeyCode, Modifiers, MouseButton::Left};
use me_scene::{CanvasBindingError, CanvasScaleMode, CanvasScaler, InputContentType, InputLineType, InputTextBinding, RectMask2D, RectTransform, RuntimeCanvasEntityBinding, SceneName, ScrollRect, UiButton, UiCanvas, UiImage, UiInputField, UiText};
use me_script::ScriptHost;

fn overlay(world: &mut World) -> Entity {
    world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id()
}

fn local(window: &CanvasRuntime, entity: Entity, point: [f32; 2]) -> [f32; 2] {
    let target = window.frame().project_local(entity, point).unwrap();
    window.frame().view().unwrap().viewport.target_to_window(target).unwrap()
}

fn route(runtime: &mut CanvasRuntime, world: &mut World, point: [f32; 2], action: PointerAction) -> CanvasPointerEvent {
    runtime.route_pointer(world, CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, position: Some(point), action, time: 1 })
}

fn click(runtime: &mut CanvasRuntime, world: &mut World, point: [f32; 2]) -> Option<CanvasClick> {
    route(runtime, world, point, PointerAction::Press(Left));
    route(runtime, world, point, PointerAction::Release(Left)).click
}

fn wheel(runtime: &mut CanvasRuntime, world: &mut World, position: [f32; 2], delta: CanvasWheelDelta, shift: bool) -> CanvasWheelResult {
    runtime.route_wheel(world, CanvasWheelSample { pointer_id: MOUSE_POINTER_ID, position, delta, shift, time: 1 })
}

struct NestedScroll {
    outer: Entity,
    outer_content: Entity,
    inner: Entity,
    button: Entity,
}

fn nested_scroll(world: &mut World) -> NestedScroll {
    let canvas = overlay(world);
    let outer = world.spawn((ParentEntity(canvas), RectTransform { size_delta: [160.0, 120.0], ..Default::default() }, RectMask2D::default())).id();
    let outer_content = world.spawn((ParentEntity(outer), RectTransform {
        anchor_min: [0.5, 1.0], anchor_max: [0.5, 1.0], pivot: [0.5, 1.0], size_delta: [160.0, 300.0], ..Default::default()
    })).id();
    let inner = world.spawn((ParentEntity(outer_content), RectTransform {
        anchor_min: [0.5, 1.0], anchor_max: [0.5, 1.0], anchored_position: [0.0, -50.0], size_delta: [120.0, 64.0], ..Default::default()
    }, RectMask2D::default())).id();
    let inner_content = world.spawn((ParentEntity(inner), RectTransform {
        anchor_min: [0.0, 0.5], anchor_max: [0.0, 0.5], pivot: [0.0, 0.5], size_delta: [260.0, 64.0], ..Default::default()
    })).id();
    let button = world.spawn((ParentEntity(inner_content), RectTransform {
        anchor_min: [0.0, 0.5], anchor_max: [0.0, 0.5], anchored_position: [55.0, 0.0], size_delta: [70.0, 45.0], ..Default::default()
    }, UiImage::default(), UiButton::default())).id();
    world.entity_mut(outer).insert(ScrollRect { content: RuntimeCanvasEntityBinding::bind(outer_content), ..Default::default() });
    world.entity_mut(inner).insert(ScrollRect { content: RuntimeCanvasEntityBinding::bind(inner_content), horizontal: true, vertical: false, ..Default::default() });
    NestedScroll { outer, outer_content, inner, button }
}

#[test]
fn canvas_controls_nested_wheel_uses_dominant_axis_pixel_dpi_and_shift_fallback() {
    let mut world = World::new();
    let NestedScroll { outer, inner, button, .. } = nested_scroll(&mut world);
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    runtime.layout_frame(&mut world, CanvasViewport { window_slot: me_ui::UiRect { x: 60.0, y: 90.0, width: 420.0, height: 360.0 }, target_size: [525, 450], dpi_scale: 1.5 });

    let point = local(&runtime, button, [0.0; 2]);
    let vertical = wheel(&mut runtime, &mut world, point, CanvasWheelDelta::Lines([0.5, -1.0]), false);
    let status = vertical.scroll.unwrap();
    assert!(vertical.consumed && vertical.layout_changed);
    assert_eq!(status.receiver.entity, outer);
    assert!((status.normalized_position[1] - (1.0 - 24.0 / 180.0)).abs() < 0.001);
    assert_eq!(runtime.scroll_status(&world, inner).unwrap().normalized_position[0], 0.0);

    let point = local(&runtime, button, [0.0; 2]);
    let horizontal = wheel(&mut runtime, &mut world, point, CanvasWheelDelta::PhysicalPixels([36.0, 0.0]), false).scroll.unwrap();
    assert_eq!(horizontal.receiver.entity, inner);
    assert!((horizontal.normalized_position[0] - 24.0 / 140.0).abs() < 0.001);
    let point = local(&runtime, button, [0.0; 2]);
    let horizontal = wheel(&mut runtime, &mut world, point, CanvasWheelDelta::Lines([-2.0, -1.0]), false).scroll.unwrap();
    assert_eq!(horizontal.receiver.entity, inner);
    assert_eq!(horizontal.normalized_position[0], 0.0);
    assert_eq!(runtime.scroll_status(&world, outer).unwrap().normalized_position, status.normalized_position);
    let point = local(&runtime, button, [0.0; 2]);
    world.get_mut::<ScrollRect>(outer).unwrap().vertical = false;
    assert!(!wheel(&mut runtime, &mut world, point, CanvasWheelDelta::Lines([0.0, 1.0]), false).consumed);
    assert_eq!(wheel(&mut runtime, &mut world, point, CanvasWheelDelta::Lines([0.0, 1.0]), true).scroll.unwrap().receiver.entity, inner);

    let point = local(&runtime, button, [0.0; 2]);
    route(&mut runtime, &mut world, point, PointerAction::Press(Left));
    assert!(wheel(&mut runtime, &mut world, point, CanvasWheelDelta::Lines([1.0, 0.0]), false).consumed);
    let cancels = runtime.take_pointer_cancels();
    assert_eq!(cancels[0].cancel_reason, Some(CanvasCancelReason::Wheel));
    assert_eq!(cancels[0].receiver.unwrap().entity, button);
    assert!(route(&mut runtime, &mut world, point, PointerAction::Release(Left)).click.is_none());
}

#[test]
fn canvas_controls_drag_threshold_is_physical_and_cancellation_survives_return_edge_and_outside_up() {
    let mut world = World::new();
    let NestedScroll { outer, button, inner, .. } = nested_scroll(&mut world);
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    runtime.layout_frame(&mut world, CanvasViewport { window_slot: me_ui::UiRect { x: 60.0, y: 90.0, width: 420.0, height: 360.0 }, target_size: [525, 450], dpi_scale: 1.5 });
    let [x, y] = local(&runtime, button, [0.0; 2]);
    route(&mut runtime, &mut world, [x, y], PointerAction::Press(Left));
    assert_eq!(runtime.button_state(button, true), ButtonState::Pressed);
    route(&mut runtime, &mut world, [x, y - 5.9], PointerAction::Move);
    assert_eq!(route(&mut runtime, &mut world, [x, y - 5.9], PointerAction::Release(Left)).click.unwrap().count, 1);

    route(&mut runtime, &mut world, [x, y], PointerAction::Press(Left));
    let moved = route(&mut runtime, &mut world, [x, y - 6.0], PointerAction::Move);
    assert!(moved.consumed && moved.layout_changed);
    assert_eq!(moved.capture.unwrap().entity, outer);
    assert_eq!(moved.scroll.unwrap().receiver.entity, outer);
    assert_eq!(runtime.active_scroll_drag(MOUSE_POINTER_ID).unwrap().entity, outer);
    assert_eq!(runtime.button_state(button, true), ButtonState::Normal);
    let cancels = runtime.take_pointer_cancels();
    assert_eq!(cancels.len(), 1);
    assert_eq!(cancels[0].receiver.unwrap().entity, button);
    assert_eq!(cancels[0].cancel_reason, Some(CanvasCancelReason::ScrollCapture));
    route(&mut runtime, &mut world, [x, y + 1.0], PointerAction::Move);
    assert!(runtime.active_scroll_drag(MOUSE_POINTER_ID).is_none());
    assert_eq!(runtime.scroll_status(&world, outer).unwrap().normalized_position[1], 1.0);
    let release = route(&mut runtime, &mut world, [x, y], PointerAction::Release(Left));
    assert!(release.consumed && release.click.is_none());
    assert_eq!(runtime.click_count(button), 1);

    route(&mut runtime, &mut world, [x, y], PointerAction::Press(Left));
    assert_eq!(route(&mut runtime, &mut world, [x - 10.0, y], PointerAction::Move).capture.unwrap().entity, inner);
    let release = runtime.route_pointer(&mut world, CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, position: None, action: PointerAction::Release(Left), time: 2 });
    assert!(release.click.is_none() && release.consumed);
    assert!(runtime.active_scroll_drag(MOUSE_POINTER_ID).is_none());
}

#[test]
fn canvas_standard_clicks_use_parent_drag_threshold_for_mouse_and_touch() {
    use me_scene::{DropdownOption, UiDropdown, UiToggle};

    for (pointer_id, scale) in [(MOUSE_POINTER_ID, 1.0), (1, 2.0)] {
        for dropdown in [false, true] {
            for (threshold, displacement, expected_click, expected_scroll) in [
                (Some(24.0), 8.0, true, false), (Some(24.0), 25.0, false, true),
                (Some(3.0), 2.0, true, false), (Some(3.0), 4.0, false, true),
                (Some(6.0), 5.0, true, false), (Some(6.0), 6.0, false, true),
                (None, 5.0 / scale, true, false), (None, 8.0 / scale, false, false),
            ] {
                let mut world = World::new();
                let NestedScroll { outer, inner, button: control, .. } = nested_scroll(&mut world);
                world.entity_mut(control).remove::<UiButton>();
                if dropdown {
                    world.entity_mut(control).insert(UiDropdown { options: vec![DropdownOption { text: "Choice".into(), ..Default::default() }], ..Default::default() });
                } else {
                    world.entity_mut(control).insert(UiToggle::default());
                }
                if let Some(threshold) = threshold {
                    world.get_mut::<ScrollRect>(outer).unwrap().drag_threshold_px = threshold;
                } else {
                    world.entity_mut(outer).remove::<ScrollRect>();
                    world.entity_mut(inner).remove::<ScrollRect>();
                }
                let mut runtime = CanvasRuntime::default();
                runtime.begin_play(&mut world);
                runtime.layout_frame(&mut world, CanvasViewport::from_target(420, 360, 2.0));
                let [x, y] = local(&runtime, control, [0.0; 2]);
                let pointer = |action, y| CanvasPointerSample { pointer_id, position: Some([x, y]), action, time: 1 };
                let target = y - displacement * scale;
                assert!(runtime.route_pointer(&mut world, pointer(PointerAction::Press(Left), y)).consumed);
                let move_event = runtime.route_pointer(&mut world, pointer(PointerAction::Move, target));
                assert_eq!(move_event.scroll.map(|scroll| scroll.receiver.entity), expected_scroll.then_some(outer), "pointer {pointer_id}, threshold {threshold:?}, distance {displacement}");
                assert!(runtime.route_pointer(&mut world, pointer(PointerAction::Release(Left), target)).consumed);
                let clicked = if dropdown { runtime.open_dropdown().is_some() } else { world.get::<UiToggle>(control).unwrap().is_on };
                assert_eq!(clicked, expected_click, "pointer {pointer_id}, dropdown {dropdown}, threshold {threshold:?}, distance {displacement}");
                assert!(runtime.active_scroll_drag(pointer_id).is_none());
            }
        }
    }
}

#[test]
fn canvas_controls_scroll_initialization_resize_lost_focus_and_missing_content() {
    let mut world = World::new();
    let NestedScroll { outer, outer_content, button, .. } = nested_scroll(&mut world);
    let mut runtime = CanvasRuntime::default();
    let viewport = CanvasViewport::from_target(420, 360, 1.0);
    world.get_mut::<ScrollRect>(outer).unwrap().normalized_position[1] = 0.75;
    runtime.layout_frame(&mut world, viewport);
    assert!(world.get::<RectTransform>(outer_content).unwrap().anchored_position[1].abs() < 0.001);
    runtime.begin_play(&mut world);
    runtime.layout_frame(&mut world, viewport);
    assert_eq!(world.get::<RectTransform>(outer_content).unwrap().anchored_position[1], 45.0);
    let point = local(&runtime, button, [0.0; 2]);
    assert!(wheel(&mut runtime, &mut world, point, CanvasWheelDelta::Lines([0.0, 3.0]), false).consumed);
    let [x, y] = local(&runtime, button, [0.0; 2]);

    route(&mut runtime, &mut world, [x, y], PointerAction::Press(Left));
    route(&mut runtime, &mut world, [x, y - 18.0], PointerAction::Move);
    assert!(runtime.active_scroll_drag(MOUSE_POINTER_ID).is_some());
    runtime.focus_lost(&mut world);
    assert!(runtime.active_scroll_drag(MOUSE_POINTER_ID).is_none());
    assert!(route(&mut runtime, &mut world, [x, y], PointerAction::Release(Left)).click.is_none());

    let [x, y] = local(&runtime, button, [0.0; 2]);
    route(&mut runtime, &mut world, [x, y], PointerAction::Press(Left));
    route(&mut runtime, &mut world, [x, y - 10.0], PointerAction::Move);
    assert!(runtime.active_scroll_drag(MOUSE_POINTER_ID).is_some());
    world.get_mut::<RectTransform>(outer_content).unwrap().size_delta[1] = 100.0;
    runtime.layout_frame(&mut world, viewport);
    assert_eq!(runtime.scroll_status(&world, outer).unwrap().overflow[1], 0.0);
    assert!(runtime.active_scroll_drag(MOUSE_POINTER_ID).is_none());
    assert!(world.get::<RectTransform>(outer_content).unwrap().anchored_position[1].abs() < 0.001);
    assert!(route(&mut runtime, &mut world, [x, y], PointerAction::Release(Left)).click.is_none());

    world.get_mut::<RectTransform>(outer_content).unwrap().size_delta[1] = 300.0;
    runtime.layout_frame(&mut world, viewport);
    let [x, y] = local(&runtime, button, [0.0; 2]);
    route(&mut runtime, &mut world, [x, y], PointerAction::Press(Left));
    route(&mut runtime, &mut world, [x, y - 10.0], PointerAction::Move);
    assert_eq!(runtime.active_scroll_drag(MOUSE_POINTER_ID).unwrap().entity, outer);
    runtime.take_pointer_cancels();

    world.despawn(outer_content);
    runtime.layout_frame(&mut world, viewport);
    assert!(runtime.active_scroll_drag(MOUSE_POINTER_ID).is_none());
    let cancels = runtime.take_pointer_cancels();
    assert_eq!(cancels.len(), 1);
    assert_eq!(cancels[0].receiver.unwrap().entity, outer);
    assert_eq!(cancels[0].cancel_reason, Some(CanvasCancelReason::ReceiverInvalid));
    assert!(route(&mut runtime, &mut world, [x, y], PointerAction::Release(Left)).click.is_none());
    assert_eq!(runtime.take_control_diagnostics().iter().filter(|diag| diag.entity == outer).map(|diag| diag.issue).collect::<Vec<_>>(),
        [CanvasControlIssue::InvalidScrollContent(CanvasBindingError::Missing(outer_content.to_bits()))]);
    runtime.layout_frame(&mut world, viewport);
    assert!(runtime.take_control_diagnostics().is_empty());
}

#[test]
fn canvas_controls_layout_driven_content_scrolls_and_reclamps_before_draw_and_hit() {
    use me_scene::{GridLayout, LayoutGroupKind, UiLayoutGroup};

    let mut world = World::new();
    let canvas = overlay(&mut world);
    let viewport = world.spawn((ParentEntity(canvas), RectTransform { anchor_min: [0.0; 2], anchor_max: [1.0; 2], size_delta: [0.0; 2], ..Default::default() },
        RectMask2D::default(), UiLayoutGroup { kind: LayoutGroupKind::Grid(GridLayout { cell_size: [120.0, 300.0], ..Default::default() }), ..Default::default() })).id();
    let content = world.spawn((ParentEntity(viewport), RectTransform { size_delta: [5.0; 2], ..Default::default() })).id();
    let button = world.spawn((ParentEntity(content),
        RectTransform { anchor_min: [0.5, 1.0], anchor_max: [0.5, 1.0], anchored_position: [0.0, -80.0], size_delta: [60.0, 20.0], ..Default::default() },
        UiImage::default(), UiButton::default())).id();
    world.entity_mut(viewport).insert(ScrollRect { content: RuntimeCanvasEntityBinding::bind(content), normalized_position: [0.0, 0.75], ..Default::default() });

    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    runtime.layout_frame(&mut world, CanvasViewport::from_target(120, 120, 1.0));
    assert_eq!(runtime.frame().layout_slot(content).unwrap().size().to_array(), [120.0, 300.0]);
    assert_eq!(runtime.scroll_status(&world, viewport).unwrap().overflow, [0.0, 180.0]);
    assert_eq!(world.get::<RectTransform>(content).unwrap().anchored_position[1], 45.0);
    let point = local(&runtime, button, [0.0; 2]);
    let moved = wheel(&mut runtime, &mut world, point, CanvasWheelDelta::Lines([0.0, -1.0]), false);
    assert!(moved.consumed && moved.layout_changed);
    assert_eq!(local(&runtime, button, [0.0; 2]), [point[0], point[1] - 24.0]);
    let position = moved.scroll.unwrap().normalized_position[1];

    runtime.layout_frame(&mut world, CanvasViewport::from_target(120, 160, 1.0));
    let status = runtime.scroll_status(&world, viewport).unwrap();
    assert_eq!(status.overflow, [0.0, 140.0]);
    assert!((status.normalized_position[1] - position).abs() < 0.0001);
    let point = local(&runtime, button, [0.0; 2]);
    assert_eq!(runtime.frame().hit_test_detail(point).unwrap().entity, button);
    let draw = runtime.draw_commands(&world, |_, _, _| None).into_iter().find(|draw| draw.entity == button).unwrap();
    assert_eq!(draw.rect, runtime.frame().node(button).unwrap().target_rect);

    runtime.layout_frame(&mut world, CanvasViewport::from_target(120, 340, 1.0));
    assert!(world.get::<RectTransform>(content).unwrap().anchored_position[1].abs() < 0.0001);
    assert_eq!(runtime.scroll_status(&world, viewport).unwrap().normalized_position, [0.0, 1.0]);
}

#[test]
fn canvas_controls_scroll_pending_input_focus_is_cancelled_by_drag() {
    let mut world = World::new();
    let NestedScroll { outer, button: input, .. } = nested_scroll(&mut world);
    world.entity_mut(input).remove::<UiButton>().insert(UiInputField::default());
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    runtime.layout_frame(&mut world, CanvasViewport::from_target(420, 360, 1.0));
    let [x, y] = local(&runtime, input, [0.0; 2]);
    route(&mut runtime, &mut world, [x, y], PointerAction::Press(Left));
    assert_eq!(runtime.focused_input(), None);
    route(&mut runtime, &mut world, [x, y - 5.9], PointerAction::Release(Left));
    assert_eq!(runtime.focused_input(), Some(input));
    runtime.focus_lost(&mut world);

    route(&mut runtime, &mut world, [x, y], PointerAction::Press(Left));
    assert_eq!(route(&mut runtime, &mut world, [x, y - 6.0], PointerAction::Move).scroll.unwrap().receiver.entity, outer);
    route(&mut runtime, &mut world, [x, y], PointerAction::Release(Left));
    assert_eq!(runtime.focused_input(), None);
    assert_eq!(runtime.take_pointer_cancels()[0].receiver.unwrap().entity, input);
}

struct TextFixture {
    field: Entity,
    text: Entity,
    placeholder: Entity,
    echo: Entity,
    confirm: Entity,
}

fn text_fixture(world: &mut World) -> TextFixture {
    let canvas = overlay(world);
    let field = world.spawn((ParentEntity(canvas), RectTransform { size_delta: [170.0, 44.0], ..Default::default() }, UiImage::default(), UiInputField {
        character_limit: 8,
        on_value_changed: InputTextBinding::SyncText { target_name: "Echo".into(), prefix: "Val:".into() },
        on_submit: InputTextBinding::ScriptCallback { fn_name: "submit".into() },
        ..Default::default()
    })).id();
    let area = world.spawn((ParentEntity(field), RectTransform { size_delta: [150.0, 32.0], ..Default::default() }, RectMask2D::default())).id();
    let placeholder = world.spawn((ParentEntity(area), SiblingIndex(0), UiText { text: "Name".into(), ..Default::default() })).id();
    let text = world.spawn((ParentEntity(area), SiblingIndex(1), RectTransform { size_delta: [150.0, 32.0], ..Default::default() }, UiText::default())).id();
    let mut component = world.get_mut::<UiInputField>(field).unwrap();
    component.text_entity = RuntimeCanvasEntityBinding::bind(text);
    component.placeholder_entity = RuntimeCanvasEntityBinding::bind(placeholder);
    let echo = world.spawn((ParentEntity(canvas), SceneName("Echo".into()), RectTransform { anchored_position: [0.0, -120.0], ..Default::default() }, UiText::default())).id();
    let confirm = world.spawn((ParentEntity(canvas), RectTransform { anchored_position: [0.0, 80.0], size_delta: [80.0, 36.0], ..Default::default() }, UiImage::default(), UiButton::default())).id();
    TextFixture { field, text, placeholder, echo, confirm }
}

fn key(runtime: &mut CanvasRuntime, world: &mut World, key: KeyCode, time: u64) -> CanvasTextResult {
    runtime.route_key(world, CanvasKeySample { key, time, modifiers: Modifiers::default() }, None)
}

#[test]
fn input_state_tints_keep_the_authored_background_and_animated_text_encoding() {
    use me_render::{QuadChannel2D, QuadVisualOverrides2D};

    let mut world = World::new();
    let TextFixture { field, text, placeholder, .. } = text_fixture(&mut world);
    let normal = [0.1, 0.2, 0.3, 0.9];
    let focused = [0.2, 0.3, 0.4, 1.0];
    world.get_mut::<UiInputField>(field).unwrap().normal_color = normal;
    world.get_mut::<UiInputField>(field).unwrap().focused_color = focused;
    world.get_mut::<UiImage>(field).unwrap().raycast_target = false;
    let mut visuals = QuadVisualOverrides2D::default();
    let linear = [0.1, 0.25, 0.5, 0.8];
    for entity in [text, placeholder] {
        let mut label = world.get_mut::<UiText>(entity).unwrap();
        label.color = linear;
        label.raycast_target = false;
        visuals.mark_linear_rgb(entity, QuadChannel2D::Text);
    }
    let encoded = visuals.tint(text, QuadChannel2D::Text, linear);
    assert_ne!(encoded, linear);
    world.insert_resource(visuals);
    let mut runtime = CanvasRuntime::default();
    let label_color = |runtime: &CanvasRuntime, world: &World, entity| {
        runtime.draw_commands(world, |_, _, _| None).into_iter().find(|draw| {
            draw.entity == entity && matches!(draw.primitive, CanvasPrimitive::Text { .. })
        }).map(|draw| draw.color)
    };
    runtime.layout_frame(&mut world, CanvasViewport::from_target(420, 360, 1.0));
    assert_eq!(label_color(&runtime, &world, placeholder), Some(encoded));
    assert_eq!(runtime.effective_image_tint(&world, field), Some(normal));
    runtime.begin_play(&mut world);
    runtime.layout_frame(&mut world, CanvasViewport::from_target(420, 360, 1.0));
    assert_eq!(label_color(&runtime, &world, placeholder), Some(encoded));
    let point = local(&runtime, text, [60.0, 0.0]);
    route(&mut runtime, &mut world, point, PointerAction::Move);
    assert_eq!(runtime.effective_image_tint(&world, field), Some([0.1 * 0.92, 0.2 * 0.95, 0.3, 0.9]));
    route(&mut runtime, &mut world, point, PointerAction::Press(Left));
    assert_eq!(runtime.effective_image_tint(&world, field), Some([0.1 * 0.78, 0.2 * 0.82, 0.3 * 0.90, 0.9]));
    route(&mut runtime, &mut world, point, PointerAction::Release(Left));
    assert_eq!(runtime.focused_input(), Some(field));
    assert_eq!(runtime.effective_image_tint(&world, field), Some(focused));
    assert!(runtime.route_text(&mut world, "A", 2).value_changed);
    assert_eq!(label_color(&runtime, &world, placeholder), None);
    assert_eq!(label_color(&runtime, &world, text), Some(encoded));

    let mut disabled = encoded;
    disabled[3] *= 0.5;
    world.get_mut::<UiInputField>(field).unwrap().disabled_color[3] = 0.5;
    world.get_mut::<UiInputField>(field).unwrap().interactable = false;
    runtime.layout_frame(&mut world, CanvasViewport::from_target(420, 360, 1.0));
    assert_eq!(label_color(&runtime, &world, text), Some(disabled));
    world.get_mut::<UiInputField>(field).unwrap().text.clear();
    runtime.layout_frame(&mut world, CanvasViewport::from_target(420, 360, 1.0));
    assert_eq!(label_color(&runtime, &world, placeholder), Some(disabled));
}


#[test]
fn input_field_edit_style_draws_only_for_focused_caret_and_selection() {
    let mut world = World::new();
    let TextFixture { field, text, .. } = text_fixture(&mut world);
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    let style = me_scene::InputFieldEditStyle {
        caret_color: [0.73, 0.18, 0.55, 1.0],
        selection_color: [0.41, 0.15, 0.92, 0.44],
        caret_blink_interval_ms: 0,
        ..Default::default()
    };
    world.get_mut::<UiInputField>(field).unwrap().set_edit_style(style);
    let viewport = CanvasViewport::from_target(420, 360, 1.0);
    runtime.layout_frame(&mut world, viewport);
    let visible = |rt: &CanvasRuntime, world: &World, color| {
        rt.draw_commands(world, |_, _, _| None).into_iter().any(|draw| {
            draw.entity == text && draw.color == color && matches!(draw.primitive, CanvasPrimitive::Solid { .. })
        })
    };
    assert!(!visible(&runtime, &world, style.caret_color));
    let point = local(&runtime, text, [60.0, 0.0]);
    route(&mut runtime, &mut world, point, PointerAction::Press(Left));
    route(&mut runtime, &mut world, point, PointerAction::Release(Left));
    assert_eq!(runtime.focused_input(), Some(field));
    assert!(runtime.route_text(&mut world, "abc", 2).value_changed);
    assert!(visible(&runtime, &world, style.caret_color));
    assert!(!visible(&runtime, &world, style.selection_color));
    runtime.route_key(&mut world, CanvasKeySample {
        key: KeyCode::ArrowLeft, time: 3, modifiers: Modifiers { shift: true, ..Default::default() },
    }, None);
    assert!(visible(&runtime, &world, style.selection_color));
    world.get_mut::<UiInputField>(field).unwrap().interactable = false;
    runtime.layout_frame(&mut world, viewport);
    assert!(!visible(&runtime, &world, style.caret_color));
    assert!(!visible(&runtime, &world, style.selection_color));
}

#[test]
fn input_field_caret_width_tracks_masked_scrolling_draw_and_ime_at_scale() {
    let mut world = World::new();
    let TextFixture { field, text, .. } = text_fixture(&mut world);
    world.get_mut::<RectTransform>(text).unwrap().size_delta[0] = 220.0;
    world.get_mut::<UiInputField>(field).unwrap().character_limit = 0;
    let viewport = CanvasViewport {
        window_slot: me_ui::UiRect { x: 23.0, y: 31.0, width: 420.0, height: 360.0 },
        target_size: [525, 450],
        dpi_scale: 1.5,
    };
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    runtime.layout_frame(&mut world, viewport);
    let point = local(&runtime, text, [0.0; 2]);
    click(&mut runtime, &mut world, point);
    assert!(runtime.route_text(&mut world, &"W".repeat(80), 2).value_changed);

    for width in [1, 5] {
        let style = me_scene::InputFieldEditStyle { caret_width: width, caret_blink_interval_ms: 0, ..Default::default() };
        world.get_mut::<UiInputField>(field).unwrap().set_edit_style(style);
        for edge in [KeyCode::Home, KeyCode::End] {
            assert!(key(&mut runtime, &mut world, edge, 3).consumed);
            let state = runtime.input_state(&world, field).unwrap();
            let caret = state.caret.expect("caret inside the narrower parent mask");
            assert_eq!(state.caret_index, Some(if edge == KeyCode::Home { 0 } else { 80 }));
            assert!((caret.width - width as f32 * viewport.dpi_scale).abs() < 0.001);
            assert_eq!(runtime.ime_cursor_area(&world), Some(caret));
            let draws = runtime.draw_commands(&world, |_, _, _| None);
            let draw = draws.iter().find(|draw| draw.entity == text && draw.color == style.caret_color
                && matches!(draw.primitive, CanvasPrimitive::Solid { .. })).unwrap();
            assert!(draw.rect.x >= draw.clip.x - 0.001 && draw.rect.x + draw.rect.width <= draw.clip.x + draw.clip.width + 0.001);
            assert!((draw.rect.width * viewport.window_slot.width / viewport.target_size[0] as f32 - caret.width).abs() < 0.001);
            runtime.layout_frame(&mut world, viewport);
            let next = runtime.input_state(&world, field).unwrap();
            assert_eq!(next.caret, Some(caret));
            assert_eq!(next.scroll_x, state.scroll_x);
        }
    }
}

#[test]
fn end_edit_submit_cancel_and_pointer_blur_dispatch_once_in_order() {
    let mut world = World::new();
    let TextFixture { field, confirm, .. } = text_fixture(&mut world);
    {
        let mut input = world.get_mut::<UiInputField>(field).unwrap();
        input.on_value_changed = InputTextBinding::ScriptCallback { fn_name: "change".into() };
        input.on_end_edit = InputTextBinding::ScriptCallback { fn_name: "endEdit".into() };
    }
    let mut host = ScriptHost::new().unwrap();
    host.load_module(r#"
        globalThis.events = [];
        for (const name of ["change", "submit", "endEdit"]) {
            globalThis[name] = (_, __, text, count) => events.push([name, text, count]);
        }
    "#).unwrap();
    world.insert_non_send(host);
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    runtime.layout_frame(&mut world, CanvasViewport::from_target(420, 360, 1.0));
    assert!(runtime.set_input_focus(&mut world, Some(field)));
    assert!(runtime.route_text(&mut world, "A", 1).value_changed);
    assert!(runtime.set_input_focus(&mut world, Some(field)));
    assert!(!runtime.set_input_focus(&mut world, Some(confirm)));
    assert_eq!(runtime.input_history(&world, field).end_edit, 0);
    let submit = key(&mut runtime, &mut world, KeyCode::Enter, 2);
    assert!(submit.ended && submit.submitted && !submit.value_changed);
    assert!(!key(&mut runtime, &mut world, KeyCode::Enter, 3).consumed);
    assert!(runtime.set_input_focus(&mut world, Some(field)));
    assert!(runtime.route_text(&mut world, "B", 4).value_changed);
    let cancel = key(&mut runtime, &mut world, KeyCode::Escape, 5);
    assert!(cancel.ended && cancel.value_changed && !cancel.submitted);
    assert!(runtime.set_input_focus(&mut world, Some(field)));
    assert!(runtime.route_text(&mut world, "C", 6).value_changed);
    runtime.route_ime(&mut world, CanvasImeEvent::Preedit("draft", None), 7);
    let point = local(&runtime, confirm, [0.0; 2]);
    assert!(route(&mut runtime, &mut world, point, PointerAction::Press(Left)).layout_changed);
    route(&mut runtime, &mut world, point, PointerAction::Release(Left));
    runtime.focus_lost(&mut world);
    let h = runtime.input_history(&world, field);
    assert_eq!((h.value_changed, h.submitted, h.end_edit), (4, 1, 3));
    assert_eq!(h.last_submitted.as_deref(), Some("A"));
    assert_eq!(h.last_end_edit.as_deref(), Some("AC"));
    world.non_send_mut::<ScriptHost>().load_module(r#"
        const expected = [["change","A",1],["submit","A",1],["endEdit","A",1],
            ["change","AB",2],["change","A",3],["endEdit","A",2],["change","AC",4],["endEdit","AC",3]];
        if (JSON.stringify(events) !== JSON.stringify(expected)) throw new Error(JSON.stringify(events));
    "#).unwrap();
}

#[test]
fn end_edit_ime_confirmation_newline_and_tab_are_distinct() {
    let mut world = World::new();
    let TextFixture { field, echo, .. } = text_fixture(&mut world);
    world.get_mut::<UiInputField>(field).unwrap().on_end_edit =
        InputTextBinding::SyncText { target_name: "Echo".into(), prefix: "End:".into() };
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    runtime.layout_frame(&mut world, CanvasViewport::from_target(420, 360, 1.0));
    assert!(runtime.set_input_focus(&mut world, Some(field)));
    runtime.route_nav_input(&mut world, &CanvasNavInput {
        keys_just_pressed: vec![KeyCode::Enter], ime_committed: "山".into(), ..Default::default()
    });
    assert_eq!(runtime.focused_input(), Some(field));
    assert_eq!(world.get::<UiText>(echo).unwrap().text, "Val:山");
    world.get_mut::<UiInputField>(field).unwrap().line_type = InputLineType::MultiLineNewline;
    let newline = key(&mut runtime, &mut world, KeyCode::Enter, 20);
    assert!(newline.value_changed && !newline.submitted && !newline.ended);
    runtime.route_nav_input(&mut world, &CanvasNavInput { ime_preedit: Some(("ni".into(), None)), ..Default::default() });
    runtime.route_nav_input(&mut world, &CanvasNavInput { keys_just_pressed: vec![KeyCode::Escape], ..Default::default() });
    assert_eq!(runtime.focused_input(), Some(field));
    assert!(!runtime.input_is_composing());
    assert_eq!(runtime.input_history(&world, field).end_edit, 0);
    let result = runtime.route_nav_input(&mut world, &CanvasNavInput { keys_just_pressed: vec![KeyCode::Tab], ..Default::default() });
    assert!(result.layout_changed);
    assert_eq!(world.get::<UiText>(echo).unwrap().text, "End:山\n");
    let h = runtime.input_history(&world, field);
    assert_eq!((h.value_changed, h.submitted, h.end_edit), (2, 0, 1));
}

#[test]
fn end_edit_focus_transfer_rejects_late_composition_and_confirm() {
    let mut world = World::new();
    let TextFixture { field, confirm, .. } = text_fixture(&mut world);
    world.entity_mut(confirm).remove::<UiButton>().insert(UiInputField::default());
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    runtime.layout_frame(&mut world, CanvasViewport::from_target(420, 360, 1.0));
    assert!(runtime.set_input_focus(&mut world, Some(field)));
    runtime.route_ime(&mut world, CanvasImeEvent::Preedit("ni", None), 1);
    assert!(runtime.set_input_focus(&mut world, Some(confirm)));
    let output = runtime.route_nav_input(&mut world, &CanvasNavInput {
        ime_committed: "你".into(), typed_chars: "你".into(), keys_just_pressed: vec![KeyCode::Enter], ..Default::default()
    });
    assert!(output.consumption.ime && output.consumption.typed_chars && output.consumption.consumes_key(KeyCode::Enter));
    assert_eq!(runtime.focused_input(), Some(confirm));
    assert!(world.get::<UiInputField>(confirm).unwrap().text.is_empty());
    assert_eq!(runtime.input_history(&world, field).end_edit, 1);
    assert_eq!(runtime.input_history(&world, confirm).end_edit, 0);
    runtime.end_nav_editing(&mut world);
    runtime.end_nav_editing(&mut world);
    assert_eq!(runtime.input_history(&world, confirm).end_edit, 1);
}

#[test]
fn end_edit_redacts_password_and_skips_ambiguous_mirrors() {
    let mut world = World::new();
    let TextFixture { field, echo, .. } = text_fixture(&mut world);
    let second = world.spawn((SceneName("Echo".into()), UiText::default())).id();
    let before = world.get::<UiText>(echo).unwrap().text.clone();
    world.get_mut::<UiInputField>(field).unwrap().content_type = InputContentType::Password;
    world.get_mut::<UiInputField>(field).unwrap().on_end_edit =
        InputTextBinding::SyncText { target_name: "Echo".into(), prefix: "End:".into() };
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    let viewport = CanvasViewport::from_target(420, 360, 1.0);
    runtime.layout_frame(&mut world, viewport);
    assert!(runtime.set_input_focus(&mut world, Some(field)));
    runtime.route_text(&mut world, "abc", 10);
    runtime.focus_lost(&mut world);
    runtime.focus_lost(&mut world);
    for target in [echo, second] { assert_eq!(world.get::<UiText>(target).unwrap().text, before); }
    assert_eq!(runtime.input_history(&world, field).end_edit, 1);
    world.get_mut::<SceneName>(second).unwrap().0 = "Other".into();
    assert!(runtime.set_input_focus(&mut world, Some(field)));
    runtime.route_ime(&mut world, CanvasImeEvent::Preedit("leak", None), 11);
    world.get_mut::<UiInputField>(field).unwrap().interactable = false;
    runtime.layout_frame(&mut world, viewport);
    runtime.layout_frame(&mut world, viewport);
    assert_eq!(world.get::<UiText>(echo).unwrap().text, "End:•••");
    let h = runtime.input_history(&world, field);
    assert_eq!((h.value_changed, h.submitted, h.end_edit), (1, 0, 2));
    assert_eq!((h.last_value, h.last_changed, h.last_submitted, h.last_end_edit), (None, None, None, None));
}

#[test]
fn canvas_controls_text_ime_quota_cancel_callback_dedup_two_esc_and_confirm() {
    let mut world = World::new();
    let TextFixture { field, text, placeholder, echo, confirm } = text_fixture(&mut world);
    let mut host = ScriptHost::new().unwrap();
    host.load_module("globalThis.submits = []; globalThis.submit = function (...args) { if (this === globalThis) submits.push(args); };").unwrap();
    world.insert_non_send(host);
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    runtime.layout_frame(&mut world, CanvasViewport::from_target(420, 360, 1.0));

    let draws = |runtime: &CanvasRuntime, world: &World, entity| runtime.draw_commands(world, |_, _, _| None).into_iter().any(|draw| draw.entity == entity);
    let point = local(&runtime, text, [60.0, 0.0]);
    assert!(draws(&runtime, &world, placeholder));
    route(&mut runtime, &mut world, point, PointerAction::Press(Left));
    assert!(runtime.focused_input().is_none());
    route(&mut runtime, &mut world, point, PointerAction::Release(Left));
    assert_eq!(runtime.focused_input(), Some(field));
    assert!(runtime.ime_cursor_area(&world).is_some());

    runtime.route_ime(&mut world, CanvasImeEvent::Preedit("ce'shi", Some((0, 6))), 10);
    assert!(runtime.input_is_composing() && !draws(&runtime, &world, placeholder));
    let text_draws: Vec<_> = runtime.draw_commands(&world, |_, _, _| None).into_iter().filter(|draw| draw.entity == text).collect();
    assert!(matches!(text_draws[0].primitive, CanvasPrimitive::Text { .. }));
    assert!(matches!(text_draws[1].primitive, CanvasPrimitive::Solid { corner_radius: 0.0 }));
    assert_eq!(text_draws[1].rect.height, 1.5);
    assert_eq!(text_draws[1].color, [56_u8, 189, 248, 255].map(|value| f32::from(value) / 255.0));
    assert!(matches!(text_draws[2].primitive, CanvasPrimitive::Solid { corner_radius: 0.0 }));
    assert_eq!(text_draws[2].rect.width, 2.0);
    assert!(key(&mut runtime, &mut world, KeyCode::Escape, 10).consumed);
    runtime.route_ime(&mut world, CanvasImeEvent::Preedit("", None), 10);
    assert!(key(&mut runtime, &mut world, KeyCode::Escape, 10).consumed);
    assert_eq!(runtime.focused_input(), Some(field));
    assert!(draws(&runtime, &world, placeholder));
    assert_eq!(runtime.input_history(&world, field).value_changed, 0);

    assert!(runtime.route_text(&mut world, "Hero", 11).value_changed);
    runtime.route_ime(&mut world, CanvasImeEvent::Preedit("zhang", Some((0, 5))), 12);
    assert!(!runtime.route_text(&mut world, "a", 12).value_changed);
    assert!(runtime.route_ime(&mut world, CanvasImeEvent::Commit("张三丰李四王五"), 12).value_changed);
    assert!(!runtime.route_text(&mut world, "e", 12).value_changed);
    assert!(!runtime.route_ime(&mut world, CanvasImeEvent::Commit("甲"), 13).value_changed);
    assert_eq!(world.get::<UiInputField>(field).unwrap().text, "Hero张三丰李");
    assert_eq!(world.get::<UiText>(echo).unwrap().text, "Val:Hero张三丰李");
    assert_eq!(runtime.input_history(&world, field).value_changed, 2);
    assert!(key(&mut runtime, &mut world, KeyCode::Enter, 14).submitted);
    assert!(!key(&mut runtime, &mut world, KeyCode::Enter, 15).consumed);
    assert_eq!(runtime.input_history(&world, field).submitted, 1);
    let bits = field.to_bits();
    let verify = format!("if (JSON.stringify(submits) !== '[[{},{},\"Hero张三丰李\",1]]') throw new Error('unexpected callback');", bits as u32, (bits >> 32) as u32);
    world.non_send_mut::<ScriptHost>().load_module(&verify).unwrap();

    click(&mut runtime, &mut world, point);
    assert!(key(&mut runtime, &mut world, KeyCode::End, 16).consumed);
    assert!(key(&mut runtime, &mut world, KeyCode::Backspace, 16).value_changed);
    assert!(key(&mut runtime, &mut world, KeyCode::Escape, 17).value_changed);
    assert!(!key(&mut runtime, &mut world, KeyCode::Escape, 18).consumed);
    assert_eq!(world.get::<UiInputField>(field).unwrap().text, "Hero张三丰李");
    assert_eq!(runtime.input_history(&world, field).submitted, 1);

    click(&mut runtime, &mut world, point);
    assert!(key(&mut runtime, &mut world, KeyCode::End, 19).consumed);
    assert!(key(&mut runtime, &mut world, KeyCode::Backspace, 19).value_changed);
    runtime.route_ime(&mut world, CanvasImeEvent::Preedit("a", None), 20);
    let confirm_point = local(&runtime, confirm, [0.0; 2]);
    route(&mut runtime, &mut world, confirm_point, PointerAction::Press(Left));
    assert!(!runtime.input_is_composing() && runtime.focused_input().is_none());
    assert_eq!(route(&mut runtime, &mut world, confirm_point, PointerAction::Release(Left)).click.unwrap().button, confirm);
    assert_eq!(runtime.click_count(confirm), 1);
    assert_eq!(world.get::<UiInputField>(field).unwrap().text, "Hero张三丰");
    assert_eq!(runtime.input_history(&world, field).value_changed, 5);
}

#[test]
fn canvas_controls_password_masks_every_runtime_export_and_disabled_focus_is_released() {
    let mut world = World::new();
    let TextFixture { field, text, echo, .. } = text_fixture(&mut world);
    world.get_mut::<UiInputField>(field).unwrap().content_type = InputContentType::Password;
    world.get_mut::<UiText>(text).unwrap().text = "authored fallback plaintext".into();
    let mut runtime = CanvasRuntime::default();
    let viewport = CanvasViewport::from_target(420, 360, 1.0);
    runtime.layout_frame(&mut world, viewport);
    let point = local(&runtime, field, [0.0; 2]);
    click(&mut runtime, &mut world, point);
    runtime.route_text(&mut world, "私密", 2);
    for key in [KeyCode::A, KeyCode::C, KeyCode::X] {
        let result = runtime.route_key(&mut world, CanvasKeySample { key, modifiers: Modifiers { ctrl: true, ..Default::default() }, time: 3 }, None);
        assert!(result.consumed && result.clipboard.is_none() && !result.value_changed);
    }
    let text_draws: Vec<_> = runtime.draw_commands(&world, |_, _, _| None).into_iter().filter(|draw| draw.entity == text).collect();
    assert!(matches!(text_draws[0].primitive, CanvasPrimitive::Solid { corner_radius: 0.0 }));
    assert_eq!(text_draws[0].color, [0.24, 0.52, 0.96, 0.38]);
    assert!(matches!(text_draws[1].primitive, CanvasPrimitive::Text { .. }));
    assert_eq!(world.get::<UiInputField>(field).unwrap().text, "私密");
    assert_eq!(world.get::<UiText>(echo).unwrap().text, "Val:••");
    assert_eq!(runtime.input_history(&world, field).last_value, None);
    runtime.route_ime(&mut world, CanvasImeEvent::Preedit("mi", None), 4);
    runtime.cancel_pointer();
    assert!(runtime.input_is_composing(), "cursor cancellation alone does not release keyboard focus");
    runtime.focus_lost(&mut world);
    assert!(runtime.draw_commands(&world, |_, _, _| None).iter().all(|draw|
        !matches!(draw.primitive, CanvasPrimitive::Text { text, .. } if text.contains("私密") || text.contains("plaintext") || text.contains("mi"))));
    world.get_mut::<UiInputField>(field).unwrap().interactable = false;
    runtime.layout_frame(&mut world, viewport);
    click(&mut runtime, &mut world, point);
    assert!(runtime.focused_input().is_none());
    let disabled_draw = runtime.draw_commands(&world, |_, _, _| None).into_iter().find(|draw| draw.entity == text).unwrap();
    let field_state = world.get::<UiInputField>(field).unwrap();
    assert_eq!(disabled_draw.color[3], world.get::<UiText>(text).unwrap().color[3] * field_state.disabled_color[3]);

    world.get_mut::<UiInputField>(field).unwrap().interactable = true;
    runtime.layout_frame(&mut world, viewport);
    click(&mut runtime, &mut world, point);
    world.entity_mut(field).insert(SceneActive(false));
    runtime.layout_frame(&mut world, viewport);
    assert!(runtime.focused_input().is_none() && runtime.ime_cursor_area(&world).is_none());
}

#[test]
fn canvas_controls_multiline_readonly_and_ime_window_mapping() {
    let mut world = World::new();
    let TextFixture { field, text, .. } = text_fixture(&mut world);
    let mut runtime = CanvasRuntime::default();
    let viewport = CanvasViewport::from_target(420, 360, 1.0);
    world.get_mut::<UiInputField>(field).unwrap().line_type = InputLineType::MultiLineNewline;
    runtime.layout_frame(&mut world, viewport);
    let point = local(&runtime, text, [0.0; 2]);
    click(&mut runtime, &mut world, point);
    let first = runtime.ime_cursor_area(&world).unwrap();
    assert!(runtime.route_text(&mut world, "A", 2).value_changed);
    assert!(key(&mut runtime, &mut world, KeyCode::Enter, 3).value_changed);
    assert_eq!(world.get::<UiInputField>(field).unwrap().text, "A\n");
    let second = runtime.ime_cursor_area(&world).unwrap();
    assert!(second.y > first.y);
    assert!(key(&mut runtime, &mut world, KeyCode::ArrowUp, 4).consumed);
    assert!(runtime.ime_cursor_area(&world).unwrap().y < second.y);
    assert!(key(&mut runtime, &mut world, KeyCode::ArrowDown, 4).consumed);
    assert_eq!(runtime.ime_cursor_area(&world).unwrap().y, second.y);
    let view = CanvasViewport { window_slot: me_ui::UiRect { x: 41.0, y: 73.0, ..viewport.window_slot }, dpi_scale: 1.5, target_size: [525, 450] };
    runtime.layout_frame(&mut world, view);
    let mapped = runtime.ime_cursor_area(&world).unwrap();
    assert!(mapped.x > second.x && mapped.y > second.y);
    assert!(mapped.width >= 1.9 && mapped.height > 0.0);

    world.get_mut::<UiInputField>(field).unwrap().read_only = true;
    let select = CanvasKeySample { key: KeyCode::A, modifiers: Modifiers { ctrl: true, ..Default::default() }, time: 4 };
    runtime.route_key(&mut world, select, None);
    assert_eq!(runtime.route_key(&mut world, CanvasKeySample { key: KeyCode::C, ..select }, None).clipboard.as_deref(), Some("A\n"));
    assert!(!runtime.route_key(&mut world, CanvasKeySample { key: KeyCode::V, ..select }, Some("overwritten")).value_changed);
    assert!(!runtime.route_ime(&mut world, CanvasImeEvent::Commit("输入"), 5).value_changed);
    assert_eq!(world.get::<UiInputField>(field).unwrap().text, "A\n");
}

#[test]
fn canvas_controls_nav_text_has_three_substates_ime_consumption_and_three_escapes() {
    let mut world = World::new();
    let TextFixture { field, text, placeholder, echo, confirm } = text_fixture(&mut world);
    let canvas = world.get::<ParentEntity>(field).unwrap().0;
    world.get_mut::<UiCanvas>(canvas).unwrap().first_selected = RuntimeCanvasEntityBinding::bind(confirm);
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    let viewport = CanvasViewport { window_slot: me_ui::UiRect { x: 120.0, y: 60.0, width: 315.0, height: 270.0 },
        target_size: [420, 360], dpi_scale: 1.5 };
    runtime.layout_frame(&mut world, viewport);
    let pulse = |runtime: &mut CanvasRuntime, world: &mut World, key| runtime.route_nav_input(world, &CanvasNavInput {
        keys_just_pressed: vec![key], keys_just_released: vec![key], ..Default::default()
    });
    let down = pulse(&mut runtime, &mut world, KeyCode::ArrowDown);
    assert_eq!(down.focused_entity, Some(field));
    assert_eq!(down.focus_state, CanvasFocusState::Selected);
    assert!(!down.ime_request.allowed);
    let draws = runtime.draw_commands(&world, |_, _, _| None);
    assert!(draws.iter().any(|draw| draw.entity == placeholder));
    assert!(!draws.iter().any(|draw| draw.entity == text));
    assert_eq!(draws.iter().find(|draw| draw.entity == field).unwrap().color, [0.88, 0.94, 1.0, 1.0]);
    let authored_focus = [0.12, 0.16, 0.24, 1.0];
    world.get_mut::<UiInputField>(field).unwrap().focused_color = authored_focus;
    assert_eq!(runtime.effective_image_tint(&world, field), Some(authored_focus));
    let draws = runtime.draw_commands(&world, |_, _, _| None);
    assert_eq!(draws.iter().find(|draw| draw.entity == field).unwrap().color, authored_focus);

    assert_eq!(pulse(&mut runtime, &mut world, KeyCode::ArrowUp).focused_entity, Some(confirm));
    let tab = pulse(&mut runtime, &mut world, KeyCode::Tab);
    assert_eq!(tab.focused_entity, Some(field));
    assert_eq!(tab.focus_state, CanvasFocusState::Editing);
    let [x, y, w, h] = tab.ime_request.cursor_area_px.unwrap();
    assert!(tab.ime_request.allowed && x > 120.0 && y > 60.0 && w > 0.0 && h > 0.0);
    let editing = runtime.route_nav_input(&mut world, &CanvasNavInput { typed_chars: "Hero".into(), keys_down: vec![KeyCode::W], ..Default::default() });
    assert!(editing.consumption.typed_chars && editing.consumption.consumes_key(KeyCode::W));
    assert_eq!(world.get::<UiText>(echo).unwrap().text, "Val:Hero");
    let submit = pulse(&mut runtime, &mut world, KeyCode::NumpadEnter);
    assert_eq!(submit.focus_state, CanvasFocusState::Selected);
    assert!(!submit.ime_request.allowed);
    assert_eq!(runtime.input_history(&world, field).submitted, 1);

    let activate = pulse(&mut runtime, &mut world, KeyCode::Enter);
    assert_eq!(activate.focus_state, CanvasFocusState::Editing);
    let left = pulse(&mut runtime, &mut world, KeyCode::ArrowLeft);
    assert_eq!(left.focused_entity, Some(field));
    assert!(left.consumption.consumes_key(KeyCode::ArrowLeft));
    let preedit = |runtime: &mut CanvasRuntime, world: &mut World| runtime.route_nav_input(world, &CanvasNavInput {
        ime_preedit: Some(("zhang".into(), Some((0, 5)))), ..Default::default()
    });
    assert_eq!(preedit(&mut runtime, &mut world).focus_state, CanvasFocusState::Composing);
    let draws = runtime.draw_commands(&world, |_, _, _| None);
    let underline = draws.iter().find(|d| d.entity == text && d.color == [56_u8, 189, 248, 255].map(|channel| f32::from(channel) / 255.0)).unwrap();
    assert!(matches!(underline.primitive, CanvasPrimitive::Solid { corner_radius: 0.0 }));
    assert!((underline.rect.height * 0.75 - 1.5).abs() < 0.001);

    let composed = runtime.route_nav_input(&mut world, &CanvasNavInput {
        keys_just_pressed: vec![KeyCode::Enter, KeyCode::Tab, KeyCode::F2], typed_chars: "duplicate".into(), ..Default::default()
    });
    assert_eq!(composed.focus_state, CanvasFocusState::Composing);
    assert!(composed.consumption.consumes_key(KeyCode::F2));
    assert_eq!(runtime.input_history(&world, field).submitted, 1);
    let first_escape = pulse(&mut runtime, &mut world, KeyCode::Escape);
    assert!(first_escape.cancel_consumed && first_escape.ime_request.allowed);
    assert_eq!(first_escape.focus_state, CanvasFocusState::Editing);

    preedit(&mut runtime, &mut world);
    let committed = runtime.route_nav_input(&mut world, &CanvasNavInput { ime_committed: "张三丰李四王五".into(),
        typed_chars: "should not leak".into(), ..Default::default() });
    assert_eq!(committed.focus_state, CanvasFocusState::Editing);
    assert_eq!(world.get::<UiInputField>(field).unwrap().text, "Her张三丰李o");
    assert_eq!(runtime.input_history(&world, field).value_changed, 2);
    let second_escape = pulse(&mut runtime, &mut world, KeyCode::Escape);
    assert!(second_escape.cancel_consumed && !second_escape.ime_request.allowed);
    assert_eq!(second_escape.focus_state, CanvasFocusState::Selected);
    assert_eq!(world.get::<UiInputField>(field).unwrap().text, "Hero");
    assert_eq!(runtime.input_history(&world, field).value_changed, 3);
    let third_escape = pulse(&mut runtime, &mut world, KeyCode::Escape);
    assert!(!third_escape.cancel_consumed && !third_escape.consumption.consumes_key(KeyCode::Escape));
    assert_eq!(third_escape.canvas_cancel, Some(CanvasCancelSource::Escape));
    assert_eq!(third_escape.focused_entity, Some(field));

    let typed = runtime.route_nav_input(&mut world, &CanvasNavInput { typed_chars: "界".into(), ..Default::default() });
    assert_eq!(typed.focus_state, CanvasFocusState::Editing);
    assert_eq!(world.get::<UiInputField>(field).unwrap().text, "Hero界");
    preedit(&mut runtime, &mut world);
    assert!(!runtime.set_nav_paused(&world, true).allowed);
    assert_eq!(runtime.focus_state(), CanvasFocusState::Editing);
    runtime.set_nav_paused(&world, false);
    assert!(runtime.nav_ime_request(&world).allowed);
    let point = local(&runtime, confirm, [0.0, 0.0]);
    route(&mut runtime, &mut world, point, PointerAction::Move);
    assert_eq!(runtime.selectable_visual_state(&world, confirm), SelectableVisualState::Hovered);
    assert_eq!(runtime.focused_entity(), Some(field));
    preedit(&mut runtime, &mut world);
    let point = local(&runtime, confirm, [0.0, 0.0]);
    route(&mut runtime, &mut world, point, PointerAction::Press(Left));
    assert!(!runtime.nav_ime_request(&world).allowed);
    assert_eq!(route(&mut runtime, &mut world, point, PointerAction::Release(Left)).click.unwrap().button, confirm);
    assert_eq!(runtime.focused_entity(), Some(confirm));
    assert_eq!(world.get::<UiInputField>(field).unwrap().text, "Hero界");
    let late_commit = runtime.route_nav_input(&mut world, &CanvasNavInput { ime_committed: "残留".into(), ..Default::default() });
    assert!(late_commit.consumption.ime);
    assert_eq!(world.get::<UiInputField>(field).unwrap().text, "Hero界");

    world.get_mut::<UiCanvas>(canvas).unwrap().send_navigation_events = false;
    runtime.layout_frame(&mut world, viewport);
    assert_eq!(runtime.focused_entity(), None);
    let point = local(&runtime, field, [0.0, 0.0]);
    click(&mut runtime, &mut world, point);
    assert_eq!(runtime.focus_state(), CanvasFocusState::Editing);
    assert!(runtime.nav_ime_request(&world).allowed);
    assert_eq!(pulse(&mut runtime, &mut world, KeyCode::Escape).focus_state, CanvasFocusState::None);
}

#[test]
fn multiline_input_scroll_follows_caret_and_preserves_masked_hit_geometry() {
    let mut world = World::new();
    let TextFixture { field, text, confirm, .. } = text_fixture(&mut world);
    {
        let mut input = world.get_mut::<UiInputField>(field).unwrap();
        input.character_limit = 0;
        input.line_type = InputLineType::MultiLineNewline;
    }
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    runtime.layout_frame(&mut world, CanvasViewport {
        window_slot: me_ui::UiRect { x: 60.0, y: 90.0, width: 420.0, height: 360.0 },
        target_size: [525, 450],
        dpi_scale: 1.5,
    });
    let point = local(&runtime, text, [0.0; 2]);
    click(&mut runtime, &mut world, point);
    let committed = "line one\n第二行\nthird line\n最后一行";
    assert!(runtime.route_text(&mut world, committed, 2).value_changed);
    let last = runtime.input_state(&world, field).unwrap();
    assert!(last.scroll_y > 0.0 && last.scroll_x == 0.0);
    let caret = last.caret.expect("last line caret is visible");
    assert_eq!(runtime.ime_cursor_area(&world), Some(caret));
    assert!(runtime.nav_ime_request(&world).cursor_area_px.is_some());

    let before_click = last.caret_index;
    click(&mut runtime, &mut world, [caret.x + 0.01, caret.y + caret.height * 0.5]);
    assert_eq!(runtime.input_caret_index(field), before_click, "click hits the scrolled last line");

    assert!(runtime.route_key(&mut world, CanvasKeySample {
        key: KeyCode::ArrowUp, time: 3, modifiers: Modifiers { shift: true, ..Default::default() },
    }, None).consumed);
    let selected = runtime.input_state(&world, field).unwrap();
    assert!(selected.selection.is_some_and(|range| !range.is_empty()));
    assert!(!selected.selection_rects.is_empty());
    let node = runtime.frame().node(text).unwrap();
    let rect = if node.legacy { node.target_rect } else { node.local_rect.top_down() };
    let commands = runtime.draw_commands(&world, |_, _, _| None);
    let glyphs = commands.iter().find(|draw| draw.entity == text && matches!(draw.primitive, CanvasPrimitive::Text { .. })).unwrap();
    assert!((glyphs.rect.y - (rect.y - selected.scroll_y)).abs() < 0.001);
    assert!(glyphs.clip.y >= rect.y && glyphs.clip.y + glyphs.clip.height <= rect.y + rect.height + 0.001);

    for time in 4..8 { assert!(key(&mut runtime, &mut world, KeyCode::ArrowUp, time).consumed); }
    let first = runtime.input_state(&world, field).unwrap();
    assert!(first.scroll_y < last.scroll_y);
    assert!(first.caret.is_some());

    let point = local(&runtime, confirm, [0.0; 2]);
    click(&mut runtime, &mut world, point);
    assert!(runtime.ime_cursor_area(&world).is_none());
    assert_eq!(runtime.input_state(&world, field).unwrap().scroll_y, 0.0);
    assert_eq!(world.get::<UiInputField>(field).unwrap().text, committed);
}

#[test]
fn multiline_input_scroll_tracks_utf8_ime_preedit_until_commit() {
    let mut world = World::new();
    let TextFixture { field, text, placeholder, .. } = text_fixture(&mut world);
    {
        let mut input = world.get_mut::<UiInputField>(field).unwrap();
        input.character_limit = 0;
        input.line_type = InputLineType::MultiLineNewline;
    }
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    runtime.layout_frame(&mut world, CanvasViewport::from_target(420, 360, 1.0));
    let point = local(&runtime, text, [0.0; 2]);
    click(&mut runtime, &mut world, point);
    let preedit = "正在重新编辑当前字段".repeat(8);
    assert!(runtime.route_ime(&mut world, CanvasImeEvent::Preedit(&preedit, Some((preedit.len(), preedit.len()))), 2).consumed);
    let state = runtime.input_state(&world, field).unwrap();
    assert!(state.scroll_y > 0.0 && state.composing && !state.preedit_underlines.is_empty());
    assert_eq!(runtime.ime_cursor_area(&world), state.caret);
    assert!(state.caret.is_some());
    assert!(world.get::<UiInputField>(field).unwrap().text.is_empty());
    assert!(!runtime.draw_commands(&world, |_, _, _| None).iter().any(|draw| draw.entity == placeholder));
    assert!(runtime.route_ime(&mut world, CanvasImeEvent::Commit("你好"), 3).value_changed);
    let state = runtime.input_state(&world, field).unwrap();
    assert!(!state.composing && state.caret.is_some());
    assert!(state.preedit_underlines.is_empty());
    assert_eq!(state.committed_text.as_deref(), Some("你好"));
    assert_eq!(state.caret_index, Some(2));
    assert!(state.scroll_y.abs() < 0.01);
}
