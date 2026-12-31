use crate::*;
use me_ecs::{Entity, ParentEntity, SiblingIndex, World};
use me_platform::{KeyCode, MouseButton::Left};
use me_scene::{BoolValueBinding, ButtonClickBinding, CanvasGroup, CanvasScaleMode, CanvasScaler, DropdownOption, FloatValueBinding,
    IntValueBinding, NavigationMode, RectMask2D, RectTransform, RuntimeCanvasEntityBinding as Binding, SceneName, ScrollRect, UiButton, UiCanvas,
    UiDropdown, UiImage, UiInputField, UiNavigation, UiText, UiSlider, UiToggle};

fn rect(x: f32, y: f32, width: f32, height: f32) -> RectTransform {
    RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0],
        size_delta: [width, height], anchored_position: [x, -y], ..Default::default() }
}

fn canvas(world: &mut World) -> Entity {
    world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id()
}

fn button(world: &mut World, parent: Entity, order: u32, position: [f32; 2]) -> Entity {
    world.spawn((ParentEntity(parent), SiblingIndex(order), rect(position[0], position[1], 100.0, 36.0), UiButton::default(), UiImage::default())).id()
}

fn layout(runtime: &mut CanvasRuntime, world: &mut World) {
    runtime.layout_frame(world, CanvasView::new(1, CanvasViewport::from_target(400, 300, 1.0), None));
}

fn pointer(runtime: &mut CanvasRuntime, world: &mut World, action: PointerAction, position: [f32; 2]) -> CanvasPointerEvent {
    runtime.route_pointer(world, CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position: Some(position), time: 0 })
}

fn click(runtime: &mut CanvasRuntime, world: &mut World, position: [f32; 2]) -> CanvasPointerEvent {
    pointer(runtime, world, PointerAction::Press(Left), position);
    pointer(runtime, world, PointerAction::Release(Left), position)
}

fn assert_cancel(runtime: &mut CanvasRuntime, entity: Entity) {
    let cancelled = runtime.take_pointer_cancels();
    assert_eq!(cancelled.len(), 1);
    assert_eq!(cancelled[0].receiver.unwrap().entity, entity);
    assert_eq!(cancelled[0].cancel_reason, Some(CanvasCancelReason::ReceiverInvalid));
}

fn wheel(runtime: &mut CanvasRuntime, world: &mut World, position: [f32; 2]) -> CanvasWheelResult {
    runtime.route_wheel(world, CanvasWheelSample { pointer_id: MOUSE_POINTER_ID, position, delta: CanvasWheelDelta::Lines([0.0, -1.0]), shift: false, time: 0 })
}

#[test]
fn canvas_group_composes_across_nested_canvases_and_preserves_mask_aperture() {
    let mut world = World::new();
    let root = canvas(&mut world);
    let under = button(&mut world, root, 0, [0.0, 0.0]);
    let group = world.spawn((ParentEntity(root), SiblingIndex(1), rect(0.0, 0.0, 100.0, 40.0), CanvasGroup {
        alpha: 0.0, interactable: false, ..Default::default()
    }, RectMask2D::default(), UiImage::default())).id();
    let container = world.spawn(ParentEntity(group)).id();
    let shield = button(&mut world, container, 0, [0.0, 0.0]);
    let nested = canvas(&mut world);
    world.entity_mut(nested).insert((ParentEntity(container), SiblingIndex(2)));
    let inherited = button(&mut world, nested, 0, [250.0, 0.0]);
    let island = button(&mut world, container, 1, [80.0, 0.0]);
    world.entity_mut(island).insert(CanvasGroup { alpha: 0.8, ignore_parent_groups: true, ..Default::default() });
    let grandchild = world.spawn((ParentEntity(island), rect(0.0, 0.0, 100.0, 36.0), CanvasGroup { alpha: 0.5, ..Default::default() },
        UiText { text: "Inherited".into(), color: [0.2, 0.4, 0.6, 0.5], ..Default::default() })).id();

    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    layout(&mut runtime, &mut world);
    assert_eq!(runtime.frame().effective_group(container).effective_alpha, 0.0);
    assert_eq!(runtime.frame().effective_group(inherited), runtime.frame().effective_group(group));
    assert!(!runtime.frame().focusable(&world, inherited));
    assert!(runtime.frame().focusable(&world, island));
    assert_eq!(runtime.frame().hit_test_detail([40.0, 20.0]).unwrap().entity, shield);
    assert_eq!(click(&mut runtime, &mut world, [90.0, 20.0]).click.unwrap().button, island);
    assert_eq!(runtime.focused_entity(), Some(island));
    assert!(wheel(&mut runtime, &mut world, [40.0, 20.0]).consumed);
    assert!(click(&mut runtime, &mut world, [40.0, 20.0]).click.is_none());
    assert_eq!(runtime.focused_entity(), None);
    assert_eq!(runtime.click_count(under), 0);
    assert!(runtime.frame().hit_test_detail([105.0, 20.0]).is_none());
    let draw = runtime.draw_commands(&world, |_, _, _| None);
    assert!(draw.iter().all(|entry| ![shield, group, inherited].contains(&entry.entity)));
    let text = draw.iter().find(|entry| entry.entity == grandchild).unwrap();
    assert_eq!(text.color, [0.2, 0.4, 0.6, 0.2]);
    assert_eq!(world.get::<UiText>(grandchild).unwrap().color[3], 0.5);

    let mut parent = world.get_mut::<CanvasGroup>(group).unwrap();
    parent.interactable = true;
    layout(&mut runtime, &mut world);
    assert_eq!(click(&mut runtime, &mut world, [40.0, 20.0]).click.unwrap().button, shield);
    assert_eq!(runtime.focused_entity(), Some(shield));
    world.get_mut::<CanvasGroup>(group).unwrap().blocks_raycasts = false;
    layout(&mut runtime, &mut world);
    assert_eq!(runtime.focused_entity(), Some(shield));
    assert!(runtime.frame().focusable(&world, shield));
    assert!(!runtime.frame().raycast_eligible(shield));
    assert_eq!(click(&mut runtime, &mut world, [40.0, 20.0]).click.unwrap().button, under);
}

#[test]
fn canvas_group_slider_cancels_once_freezes_value_and_migrates_focus() {
    for block_only in [false, true] {
        let mut world = World::new();
        let root = canvas(&mut world);
        let base = button(&mut world, root, 0, [0.0, 0.0]);
        let group = world.spawn((ParentEntity(root), SiblingIndex(1), rect(0.0, 0.0, 400.0, 300.0), CanvasGroup::default(), SceneName("Panel".into()))).id();
        let slider = world.spawn((ParentEntity(group), SiblingIndex(0), rect(0.0, 0.0, 100.0, 36.0), SceneName("Volume".into()),
            UiSlider { value: 0.2, on_value_changed: FloatValueBinding::SetCanvasGroupAlpha { target_name: "Panel".into() }, ..Default::default() })).id();
        let island = button(&mut world, group, 1, [0.0, 60.0]);
        world.entity_mut(island).insert(CanvasGroup { ignore_parent_groups: true, ..Default::default() });
        let mut runtime = CanvasRuntime::default();
        runtime.begin_play(&mut world);
        layout(&mut runtime, &mut world);

        let press = pointer(&mut runtime, &mut world, PointerAction::Press(Left), [40.0, 20.0]);
        assert_eq!(press.capture.unwrap().entity, slider);
        pointer(&mut runtime, &mut world, PointerAction::Move, [65.0, 20.0]);
        assert!(runtime.route_nav_input(&mut world, &CanvasNavInput::default()).layout_changed);
        let value = world.get::<UiSlider>(slider).unwrap().value;
        assert!(value > 0.2);
        assert_eq!(world.get::<CanvasGroup>(group).unwrap().alpha, value);
        assert_eq!(runtime.take_standard_control_logs().iter().filter(|log| log.starts_with("Canvas slider:") && log.ends_with("count=1")).count(), 1);

        let mut state = world.get_mut::<CanvasGroup>(group).unwrap();
        state.interactable = block_only;
        state.blocks_raycasts = !block_only;
        layout(&mut runtime, &mut world);
        assert_cancel(&mut runtime, slider);
        assert_eq!(runtime.focused_entity(), Some(if block_only { slider } else { island }));
        assert!(pointer(&mut runtime, &mut world, PointerAction::Move, [90.0, 20.0]).consumed);
        assert_eq!(runtime.selectable_visual_state(&world, base), SelectableVisualState::Normal);
        assert!(pointer(&mut runtime, &mut world, PointerAction::Release(Left), [90.0, 20.0]).click.is_none());
        assert!(!runtime.route_nav_input(&mut world, &CanvasNavInput::default()).layout_changed);
        assert_eq!(world.get::<UiSlider>(slider).unwrap().value, value);
        assert!(runtime.take_standard_control_logs().is_empty());
        assert!(runtime.take_pointer_cancels().is_empty());
    }
}

#[test]
fn canvas_group_dropdown_releases_pointer_blocker_and_keeps_keyboard_modal_for_b_only() {
    for block_only in [false, true] {
        let mut world = World::new();
        let root = canvas(&mut world);
        let group = world.spawn((ParentEntity(root), rect(0.0, 0.0, 400.0, 300.0), CanvasGroup::default())).id();
        let base = button(&mut world, root, 0, [160.0, 153.0]);
        let label = world.spawn((SceneName("Selection".into()), UiText { text: "Unselected".into(), ..Default::default() })).id();
        let dropdown = world.spawn((ParentEntity(group), rect(160.0, 50.0, 100.0, 36.0), SceneName("Selection menu".into()),
            UiDropdown { value: 0, options: ["One", "Two"].map(|text| DropdownOption { text: text.into(), ..Default::default() }).into(),
                on_value_changed: IntValueBinding::SyncText { target_name: "Selection".into(), prefix: String::new(), use_option_text: true }, ..Default::default() })).id();
        let mut runtime = CanvasRuntime::default();
        runtime.begin_play(&mut world);
        layout(&mut runtime, &mut world);
        click(&mut runtime, &mut world, [190.0, 70.0]);
        let popup = *runtime.open_dropdown().unwrap();
        let row = popup.layout.row(1, popup.scroll_offset);
        let mid = (me_base::Vec2::from_array(row.min) + me_base::Vec2::from_array(row.max)) * 0.5;
        let choice = runtime.frame().project_plane(root, mid.to_array()).unwrap();
        assert!(pointer(&mut runtime, &mut world, PointerAction::Press(Left), choice).consumed);

        let mut state = world.get_mut::<CanvasGroup>(group).unwrap();
        state.interactable = block_only;
        state.blocks_raycasts = !block_only;
        layout(&mut runtime, &mut world);
        assert_cancel(&mut runtime, dropdown);
        assert_eq!(runtime.open_dropdown().is_some(), block_only);
        assert!(pointer(&mut runtime, &mut world, PointerAction::Move, [190.0, 172.0]).consumed);
        assert_eq!(runtime.selectable_visual_state(&world, base), if block_only { SelectableVisualState::Normal } else { SelectableVisualState::Focused });
        assert!(pointer(&mut runtime, &mut world, PointerAction::Release(Left), choice).consumed);
        assert_eq!(world.get::<UiDropdown>(dropdown).unwrap().value, 0);
        assert_eq!(world.get::<UiText>(label).unwrap().text, "Unselected");
        assert!(runtime.take_standard_control_logs().iter().all(|log| !log.starts_with("Canvas dropdown:")));
        assert!(!wheel(&mut runtime, &mut world, [190.0, 172.0]).consumed);
        if block_only {
            let output = runtime.route_nav_input(&mut world, &CanvasNavInput { keys_just_pressed: vec![KeyCode::End], ..Default::default() });
            assert!(output.consumption.keys.contains(&KeyCode::End));
            runtime.route_nav_input(&mut world, &CanvasNavInput { keys_just_pressed: vec![KeyCode::Enter], ..Default::default() });
            assert_eq!(world.get::<UiText>(label).unwrap().text, "Two");
            assert_eq!(runtime.take_standard_control_logs().iter().filter(|log| log.starts_with("Canvas dropdown:") && log.ends_with("count=1")).count(), 1);
        }
        assert!(runtime.open_dropdown().is_none());
        assert_eq!(click(&mut runtime, &mut world, [190.0, 172.0]).click.unwrap().button, base);
    }
}

#[test]
fn canvas_group_ime_committed_text_survives_and_b_only_keeps_editing() {
    let mut world = World::new();
    let root = canvas(&mut world);
    let group = world.spawn((ParentEntity(root), rect(0.0, 0.0, 400.0, 300.0), CanvasGroup::default())).id();
    let input = world.spawn((ParentEntity(group), SiblingIndex(0), rect(0.0, 0.0, 100.0, 36.0), UiInputField::default())).id();
    let island = button(&mut world, group, 1, [0.0, 60.0]);
    world.entity_mut(island).insert(CanvasGroup { ignore_parent_groups: true, ..Default::default() });
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    layout(&mut runtime, &mut world);
    assert!(runtime.set_input_focus(&mut world, Some(input)));
    runtime.route_nav_input(&mut world, &CanvasNavInput { typed_chars: "Hero!z".into(), typed_before_preedit: 5,
        ime_preedit: Some(("zhang".into(), Some((0, 5)))), ..Default::default() });
    assert!(runtime.input_is_composing());
    let value_changes = runtime.input_history(&world, input).value_changed;
    assert_eq!(value_changes, 1);

    world.get_mut::<CanvasGroup>(group).unwrap().blocks_raycasts = false;
    layout(&mut runtime, &mut world);
    assert!(runtime.nav_ime_request(&world).allowed);
    assert!(runtime.input_is_composing());
    world.get_mut::<CanvasGroup>(group).unwrap().interactable = false;
    layout(&mut runtime, &mut world);
    assert!(!runtime.nav_ime_request(&world).allowed);
    assert_eq!(runtime.focused_entity(), Some(island));
    assert_eq!(runtime.focus_state(), CanvasFocusState::Selected);
    assert_eq!(world.get::<UiInputField>(input).unwrap().text, "Hero!");
    let history = runtime.input_history(&world, input);
    assert_eq!((history.value_changed, history.submitted), (value_changes, 0));
}

#[test]
fn canvas_group_declared_button_and_toggle_synchronize_before_next_pointer_sample() {
    let mut world = World::new();
    let root = canvas(&mut world);
    let group = world.spawn((ParentEntity(root), rect(0.0, 0.0, 400.0, 300.0), CanvasGroup::default(), SceneName("Gate".into()))).id();
    let gated = button(&mut world, group, 0, [0.0, 0.0]);
    world.get_mut::<UiButton>(gated).unwrap().on_click = ButtonClickBinding::SetCanvasGroupState {
        target_name: "Gate".into(), alpha: Some(2.0), interactable: Some(false), blocks_raycasts: None, ignore_parent_groups: None,
    };
    let toggle = world.spawn((ParentEntity(root), rect(160.0, 50.0, 100.0, 36.0), UiToggle {
        is_on: false, on_value_changed: BoolValueBinding::SetCanvasGroupInteractable { target_name: "Gate".into(), invert: false }, ..Default::default()
    })).id();
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    layout(&mut runtime, &mut world);
    assert!(click(&mut runtime, &mut world, [40.0, 20.0]).layout_changed);
    assert!(!runtime.frame().focusable(&world, gated));
    assert!(click(&mut runtime, &mut world, [40.0, 20.0]).click.is_none());
    assert_eq!(world.get::<CanvasGroup>(group).unwrap().alpha, 1.0);
    assert!(click(&mut runtime, &mut world, [190.0, 70.0]).layout_changed);
    assert!(world.get::<CanvasGroup>(group).unwrap().interactable);
    assert!(runtime.frame().focusable(&world, gated));
    world.get_mut::<UiToggle>(toggle).unwrap().on_value_changed = BoolValueBinding::SetCanvasGroupBlocksRaycasts { target_name: "Gate".into(), invert: false };
    assert!(click(&mut runtime, &mut world, [190.0, 70.0]).layout_changed);
    assert!(!world.get::<CanvasGroup>(group).unwrap().blocks_raycasts);
    assert!(runtime.frame().focusable(&world, gated));
    assert!(!runtime.frame().raycast_eligible(gated));
}

#[test]
fn canvas_group_scroll_freezes_drag_but_pending_keeps_an_exempt_button() {
    for block_only in [false, true] {
        let mut world = World::new();
        let root = canvas(&mut world);
        let viewport = world.spawn((ParentEntity(root), rect(0.0, 0.0, 140.0, 100.0), RectMask2D::default(), CanvasGroup::default())).id();
        let content = world.spawn((ParentEntity(viewport), rect(0.0, 0.0, 140.0, 220.0))).id();
        world.entity_mut(viewport).insert(ScrollRect { content: Binding::bind(content), ..Default::default() });
        let island = button(&mut world, content, 0, [0.0, 10.0]);
        world.entity_mut(island).insert(CanvasGroup { ignore_parent_groups: true, ..Default::default() });
        let hit = world.spawn((ParentEntity(content), SiblingIndex(1), rect(0.0, 50.0, 140.0, 50.0), UiImage::default())).id();
        let mut runtime = CanvasRuntime::default();
        runtime.begin_play(&mut world);
        layout(&mut runtime, &mut world);

        let disable = |world: &mut World| {
            let mut group = world.get_mut::<CanvasGroup>(viewport).unwrap();
            group.interactable = block_only;
            group.blocks_raycasts = !block_only;
        };
        pointer(&mut runtime, &mut world, PointerAction::Press(Left), [30.0, 25.0]);
        disable(&mut world);
        layout(&mut runtime, &mut world);
        assert!(runtime.take_pointer_cancels().is_empty());
        assert_eq!(pointer(&mut runtime, &mut world, PointerAction::Release(Left), [30.0, 25.0]).click.unwrap().button, island);

        *world.get_mut::<CanvasGroup>(viewport).unwrap() = CanvasGroup::default();
        layout(&mut runtime, &mut world);
        assert_eq!(runtime.frame().hit_test_detail([30.0, 90.0]).unwrap().entity, hit);
        pointer(&mut runtime, &mut world, PointerAction::Press(Left), [30.0, 90.0]);
        pointer(&mut runtime, &mut world, PointerAction::Move, [30.0, 42.0]);
        assert_eq!(runtime.active_scroll_drag(MOUSE_POINTER_ID).unwrap().entity, viewport);
        let before = runtime.scroll_status(&world, viewport).unwrap();
        assert!((before.offset[1].abs() - 48.0).abs() < 1e-3);
        let anchored = world.get::<RectTransform>(content).unwrap().anchored_position;
        disable(&mut world);
        layout(&mut runtime, &mut world);
        assert_cancel(&mut runtime, viewport);
        assert!(pointer(&mut runtime, &mut world, PointerAction::Move, [30.0, 10.0]).consumed);
        assert!(pointer(&mut runtime, &mut world, PointerAction::Release(Left), [30.0, 10.0]).click.is_none());
        assert_eq!(runtime.click_count(island), 1);
        assert_eq!(world.get::<RectTransform>(content).unwrap().anchored_position, anchored);
        assert_eq!(runtime.scroll_status(&world, viewport).unwrap().normalized_position, before.normalized_position);
    }
}

#[test]
fn canvas_group_submit_latch_only_tracks_interactable_gate() {
    for block_only in [false, true] {
        let mut world = World::new();
        let root = canvas(&mut world);
        let first = button(&mut world, root, 0, [0.0, 0.0]);
        world.entity_mut(first).insert(CanvasGroup::default());
        let next = button(&mut world, root, 1, [0.0, 60.0]);
        world.get_mut::<UiCanvas>(root).unwrap().first_selected = Binding::bind(first);
        let mut runtime = CanvasRuntime::default();
        runtime.begin_play(&mut world);
        layout(&mut runtime, &mut world);
        let press = CanvasNavInput { keys_just_pressed: vec![KeyCode::Space], keys_down: vec![KeyCode::Space], ..Default::default() };
        runtime.route_nav_input(&mut world, &press);
        assert_eq!(runtime.selectable_visual_state(&world, first), SelectableVisualState::Pressed);
        let mut group = world.get_mut::<CanvasGroup>(first).unwrap();
        group.interactable = block_only;
        group.blocks_raycasts = !block_only;
        layout(&mut runtime, &mut world);
        let focused = if block_only { first } else { next };
        assert_eq!(runtime.focused_entity(), Some(focused));
        let release = CanvasNavInput { keys_just_released: vec![KeyCode::Space], ..Default::default() };
        let clicks = runtime.route_nav_input(&mut world, &release).clicks;
        assert_eq!(clicks.iter().map(|click| click.button).collect::<Vec<_>>(), if block_only { vec![first] } else { vec![] });
        *world.get_mut::<CanvasGroup>(first).unwrap() = CanvasGroup::default();
        layout(&mut runtime, &mut world);
        assert_eq!(runtime.focused_entity(), Some(focused));
    }
}

#[test]
fn canvas_group_disabled_explicit_target_is_live_and_reenabled_default_does_not_steal_focus() {
    let mut world = World::new();
    let root = canvas(&mut world);
    let source = button(&mut world, root, 0, [0.0, 0.0]);
    let target = button(&mut world, root, 1, [110.0, 0.0]);
    world.entity_mut(source).insert((CanvasGroup::default(), UiNavigation {
        mode: NavigationMode::Explicit, select_on_right: Binding::bind(target), ..Default::default()
    }));
    world.entity_mut(target).insert(CanvasGroup { interactable: false, ..Default::default() });
    world.get_mut::<UiCanvas>(root).unwrap().first_selected = Binding::bind(source);
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    layout(&mut runtime, &mut world);
    let out = runtime.route_nav_input(&mut world, &CanvasNavInput { keys_just_pressed: vec![KeyCode::ArrowRight], ..Default::default() });
    assert_eq!(out.focused_entity, Some(source));
    assert!(out.diagnostics.is_empty());

    world.get_mut::<CanvasGroup>(source).unwrap().interactable = false;
    layout(&mut runtime, &mut world);
    assert_eq!(runtime.focused_entity(), None);
    world.get_mut::<CanvasGroup>(source).unwrap().interactable = true;
    layout(&mut runtime, &mut world);
    assert_eq!(runtime.focused_entity(), None);
    let out = runtime.route_nav_input(&mut world, &CanvasNavInput { keys_just_pressed: vec![KeyCode::Tab], ..Default::default() });
    assert_eq!(out.focused_entity, Some(source));
}

#[test]
fn tooltip_hover_delay_warm_switch_and_pointer_cancellation() {
    use me_scene::UiTooltipTrigger;
    let mut world = World::new();
    let root = canvas(&mut world);
    let first = button(&mut world, root, 0, [0.0, 0.0]);
    let second = button(&mut world, root, 1, [120.0, 0.0]);
    for (entity, label) in [(first, "First"), (second, "Second")] {
        world.entity_mut(entity).insert(UiTooltipTrigger { text: label.into(), ..Default::default() });
    }
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    layout(&mut runtime, &mut world);
    let source = |entity| CanvasReceiver { entity, canvas: root };
    let first_pos = [10.0, 10.0];
    let second_pos = [130.0, 10.0];
    let blank = [230.0, 10.0];
    pointer(&mut runtime, &mut world, PointerAction::Move, first_pos);
    runtime.advance_tooltip(&world, 499.0);
    assert_eq!(runtime.tooltip_state(), CanvasTooltipState::Pending { source: source(first), elapsed_ms: 499.0 });
    let moved = [11.0, 10.0];
    pointer(&mut runtime, &mut world, PointerAction::Move, moved);
    runtime.advance_tooltip(&world, 1.0);
    assert_eq!(runtime.tooltip_state(), CanvasTooltipState::Open { source: source(first), anchor: moved });

    pointer(&mut runtime, &mut world, PointerAction::Move, blank);
    runtime.advance_tooltip(&world, 299.0);
    assert_eq!(runtime.tooltip_state(), CanvasTooltipState::WarmGrace { remaining_ms: 1.0 });
    pointer(&mut runtime, &mut world, PointerAction::Move, second_pos);
    assert_eq!(runtime.tooltip_state(), CanvasTooltipState::Open { source: source(second), anchor: second_pos });
    pointer(&mut runtime, &mut world, PointerAction::Move, blank);
    runtime.advance_tooltip(&world, 300.0);
    pointer(&mut runtime, &mut world, PointerAction::Move, first_pos);
    assert_eq!(runtime.tooltip_state(), CanvasTooltipState::Pending { source: source(first), elapsed_ms: 0.0 });

    click(&mut runtime, &mut world, first_pos);
    runtime.advance_tooltip(&world, 500.0);
    assert_eq!(runtime.tooltip_state(), CanvasTooltipState::Hidden);
    pointer(&mut runtime, &mut world, PointerAction::Move, second_pos);
    runtime.advance_tooltip(&world, 500.0);
    runtime.route_pointer(&mut world, CanvasPointerSample { pointer_id: 1, action: PointerAction::Press(Left), position: Some(second_pos), time: 0 });
    runtime.route_pointer(&mut world, CanvasPointerSample { pointer_id: 1, action: PointerAction::Release(Left), position: Some(second_pos), time: 1 });
    runtime.advance_tooltip(&world, 500.0);
    assert_eq!(runtime.tooltip_state(), CanvasTooltipState::Hidden);

    pointer(&mut runtime, &mut world, PointerAction::Move, first_pos);
    runtime.advance_tooltip(&world, 500.0);
    runtime.layout_frame(&mut world, CanvasView::new(1, CanvasViewport::from_target(500, 300, 1.0), None));
    assert_eq!(runtime.tooltip_state(), CanvasTooltipState::Hidden);
}

#[test]
fn tooltip_relayout_hands_off_open_but_restarts_pending_delay() {
    let mut world = World::new();
    let root = canvas(&mut world);
    let first = button(&mut world, root, 0, [0.0; 2]);
    let second = button(&mut world, root, 1, [120.0, 0.0]);
    for entity in [first, second] {
        world.entity_mut(entity).insert(me_scene::UiTooltipTrigger { text: "Hover".into(), ..Default::default() });
    }
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    layout(&mut runtime, &mut world);
    let anchor = [10.0; 2];
    pointer(&mut runtime, &mut world, PointerAction::Move, anchor);
    runtime.advance_tooltip(&world, 499.0);
    world.get_mut::<RectTransform>(second).unwrap().anchored_position[0] = 0.0;
    layout(&mut runtime, &mut world);
    assert_eq!(runtime.tooltip_state(), CanvasTooltipState::Pending { source: CanvasReceiver { entity: second, canvas: root }, elapsed_ms: 0.0 });
    runtime.advance_tooltip(&world, 500.0);
    world.get_mut::<RectTransform>(second).unwrap().anchored_position[0] = 120.0;
    layout(&mut runtime, &mut world);
    assert_eq!(runtime.tooltip_state(), CanvasTooltipState::Open { source: CanvasReceiver { entity: first, canvas: root }, anchor });
    world.entity_mut(first).remove::<me_scene::UiTooltipTrigger>();
    layout(&mut runtime, &mut world);
    assert_eq!(runtime.tooltip_state(), CanvasTooltipState::Hidden);
}

#[test]
fn safe_area_insets_use_window_pixels_and_nested_components_only_inset_once() {
    let mut world = World::new();
    let root = canvas(&mut world);
    let stretch = RectTransform { anchor_min: [0.0; 2], anchor_max: [1.0; 2], size_delta: [0.0; 2], ..Default::default() };
    let outer = world.spawn((ParentEntity(root), stretch, me_scene::UiSafeArea::default())).id();
    let inner = world.spawn((ParentEntity(outer), stretch, me_scene::UiSafeArea::default())).id();
    let mut runtime = CanvasRuntime::default();
    let viewport = CanvasViewport { window_slot: me_ui::UiRect { x: 12.0, y: 8.0, width: 800.0, height: 600.0 },
        ..CanvasViewport::from_target(400, 300, 2.0) };
    let view = CanvasView::new(1, viewport, None);
    runtime.layout_frame(&mut world, view);
    assert_eq!(runtime.frame().node(inner).unwrap().target_rect, viewport.target_rect());
    let insets = SafeAreaInsets { left: 80.0, top: 60.0, right: 40.0, bottom: 20.0 };
    runtime.layout_frame(&mut world, view.with_safe_area(insets, ScreenOrientation::LandscapeLeft));
    for entity in [outer, inner] {
        let rect = runtime.frame().node(entity).unwrap().target_rect;
        let actual = [rect.x, rect.y, rect.width, rect.height];
        assert!(actual.into_iter().zip([40.0, 30.0, 340.0, 260.0]).all(|(value, expected)| (value - expected).abs() < 0.01), "{actual:?}");
    }
    assert_eq!(world.get::<RectTransform>(outer), Some(&stretch));
    assert_eq!(world.get::<RectTransform>(inner), Some(&stretch));
}
