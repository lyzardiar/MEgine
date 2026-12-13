use crate::*;
use me_ecs::{ParentEntity, SceneActive, SiblingIndex};
use me_platform::{GamepadButton, GamepadId, GamepadState, KeyCode, Modifiers, MouseButton::{Left, Right}, NavDirection};
use me_scene::{ButtonClickBinding, CanvasScaleMode, CanvasScaler, NavigationMode, RectMask2D, RectTransform, RuntimeCanvasEntityBinding as Binding, SceneName, ScrollRect, UiButton, UiCanvas, UiImage, UiNavigation};
use me_ui::UiRect;

fn overlay(world: &mut World, order: i32) -> Entity {
    world.spawn((UiCanvas { sorting_order: order, ..Default::default() }, CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id()
}

fn button(world: &mut World, parent: Entity, index: u32, position: [f32; 2]) -> Entity {
    world.spawn((ParentEntity(parent), SiblingIndex(index), RectTransform { anchored_position: position, size_delta: [60.0, 30.0], ..Default::default() },
        UiImage::default(), UiButton::default())).id()
}

fn present(runtime: &mut CanvasRuntime, world: &mut World, id: u64) {
    runtime.layout_frame(world, CanvasView::new(id, CanvasViewport::from_target(400, 300, 1.0), None));
}

fn pulse(runtime: &mut CanvasRuntime, world: &mut World, key: KeyCode) -> CanvasNavOutput {
    runtime.route_nav_input(world, &CanvasNavInput { keys_just_pressed: vec![key], keys_just_released: vec![key], ..Default::default() })
}

fn pointer(runtime: &mut CanvasRuntime, world: &mut World, action: PointerAction, position: [f32; 2]) -> CanvasPointerEvent {
    runtime.route_pointer(world, CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position: Some(position), time: 0 })
}

fn set_default(world: &mut World, canvas: Entity, entity: Entity) {
    world.get_mut::<UiCanvas>(canvas).unwrap().first_selected = Binding::bind(entity);
}

#[test]
fn defaults_wake_tab_and_explicit_targets_respect_canvas_and_view() {
    let mut world = World::new();
    let low = overlay(&mut world, 0);
    let high = overlay(&mut world, 1);
    let source = button(&mut world, low, 0, [-100.0, 0.0]);
    let target = button(&mut world, high, 0, [100.0, 0.0]);
    set_default(&mut world, low, source);
    set_default(&mut world, high, source);
    world.entity_mut(source).insert(UiNavigation {
        mode: NavigationMode::Explicit, select_on_up: Binding::Missing(999), select_on_right: Binding::bind(target), ..Default::default()
    });
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    present(&mut runtime, &mut world, 1);
    assert_eq!(runtime.focused_entity(), Some(source));
    assert_eq!(runtime.take_focus_diagnostics()[0].issue, CanvasFocusIssue::FocusFirstSelectedInvalid);
    let out = pulse(&mut runtime, &mut world, KeyCode::ArrowUp);
    assert_eq!(out.focused_entity, Some(source));
    assert_eq!(out.diagnostics[0].direction, Some(NavDirection::Up));
    assert_eq!(out.diagnostics[0].stable_id, 999);
    assert!(pulse(&mut runtime, &mut world, KeyCode::ArrowUp).diagnostics.is_empty());
    assert_eq!(pulse(&mut runtime, &mut world, KeyCode::ArrowDown).focused_entity, Some(source));
    world.get_mut::<UiButton>(target).unwrap().interactable = false;
    assert_eq!(pulse(&mut runtime, &mut world, KeyCode::ArrowRight).focused_entity, Some(source));
    world.get_mut::<UiButton>(target).unwrap().interactable = true;
    assert_eq!(pulse(&mut runtime, &mut world, KeyCode::ArrowRight).focused_entity, Some(target));
    assert_eq!(pulse(&mut runtime, &mut world, KeyCode::Tab).focused_entity, Some(source));
    let backwards = CanvasNavInput { keys_just_pressed: vec![KeyCode::Tab], modifiers: Modifiers { shift: true, ..Default::default() }, ..Default::default() };
    assert_eq!(runtime.route_nav_input(&mut world, &backwards).focused_entity, Some(target));
    present(&mut runtime, &mut world, 2);
    assert_eq!(pulse(&mut runtime, &mut world, KeyCode::ArrowUp).focused_entity, Some(source));
    let out = pulse(&mut runtime, &mut world, KeyCode::ArrowUp);
    assert!(out.diagnostics.iter().any(|d| d.view_id == 2 && d.stable_id == 999));

    world.get_mut::<UiCanvas>(low).unwrap().first_selected = Binding::Unassigned;
    world.get_mut::<UiCanvas>(high).unwrap().first_selected = Binding::Unassigned;
    runtime.begin_play(&mut world);
    present(&mut runtime, &mut world, 2);
    assert_eq!(runtime.focus_state(), CanvasFocusState::None);
    assert_eq!(pulse(&mut runtime, &mut world, KeyCode::ArrowRight).focused_entity, Some(target));
    runtime.focus_lost(&mut world);
    assert_eq!(pulse(&mut runtime, &mut world, KeyCode::ArrowLeft).focused_entity, Some(source));
}

#[test]
fn ordered_key_release_cannot_rearm_button_from_same_frame_pad_sample() {
    let mut world = World::new();
    let canvas = overlay(&mut world, 0);
    let target = button(&mut world, canvas, 0, [0.0, 0.0]);
    set_default(&mut world, canvas, target);
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    present(&mut runtime, &mut world, 1);
    let down = CanvasNavInput { keys_down: vec![KeyCode::Enter], keys_just_pressed: vec![KeyCode::Enter], ..Default::default() };
    let up = CanvasNavInput { keys_just_released: vec![KeyCode::Enter], ..Default::default() };
    let south = [GamepadButton::South].into_iter().collect();
    let pad = |state| CanvasNavInput { gamepads: vec![(GamepadId(0), state)], ..Default::default() };
    let press = pad(GamepadState { connected: true, pressed: south, just_pressed: south, ..Default::default() });
    let release = pad(GamepadState { connected: true, just_released: south, ..Default::default() });
    assert!(runtime.route_nav_input(&mut world, &down).clicks.is_empty());
    runtime.begin_nav_frame();
    assert_eq!(runtime.route_nav_samples(&mut world, &up, |_, _, _| {}).clicks, [CanvasClick { button: target, count: 1 }]);
    assert!(runtime.route_nav_samples(&mut world, &press, |_, _, _| {}).clicks.is_empty());
    runtime.end_nav_frame();
    assert_eq!(runtime.selectable_visual_state(&world, target), SelectableVisualState::Focused);
    assert!(runtime.route_nav_input(&mut world, &release).clicks.is_empty());
    assert!(runtime.route_nav_input(&mut world, &press).clicks.is_empty());
    assert_eq!(runtime.selectable_visual_state(&world, target), SelectableVisualState::Pressed);
    assert_eq!(runtime.route_nav_input(&mut world, &release).clicks, [CanvasClick { button: target, count: 2 }]);
}

#[test]
fn same_physical_confirm_release_recovers_and_suppresses_pointer_duplicates() {
    let mut world = World::new();
    let canvas = overlay(&mut world, 0);
    let source = button(&mut world, canvas, 0, [-80.0, 0.0]);
    let fallback = button(&mut world, canvas, 1, [80.0, 0.0]);
    world.entity_mut(source).insert(SceneName("Volatile".into()));
    world.get_mut::<UiButton>(source).unwrap().on_click = ButtonClickBinding::SetButtonInteractable { target_name: "Volatile".into(), interactable: false };
    set_default(&mut world, canvas, source);
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    present(&mut runtime, &mut world, 1);

    let down = CanvasNavInput { keys_down: vec![KeyCode::NumpadEnter], keys_just_pressed: vec![KeyCode::NumpadEnter], ..Default::default() };
    assert!(runtime.route_nav_input(&mut world, &down).clicks.is_empty());
    assert_eq!(runtime.selectable_visual_state(&world, source), SelectableVisualState::Pressed);
    let pad = GamepadId(0);
    let south = GamepadState { connected: true, pressed: [GamepadButton::South].into_iter().collect(), just_pressed: [GamepadButton::South].into_iter().collect(), ..Default::default() };
    let competing = CanvasNavInput { unscaled_dt_sec: 0.5, keys_down: vec![KeyCode::NumpadEnter], keys_just_released: vec![KeyCode::Enter], gamepads: vec![(pad, south)], ..Default::default() };
    let blocked = runtime.route_nav_input(&mut world, &competing);
    assert!(blocked.clicks.is_empty() && blocked.consumption.consumes_gamepad_button(pad, GamepadButton::South));
    let released = CanvasNavInput { keys_down: Vec::new(), keys_just_released: vec![KeyCode::NumpadEnter], ..competing.clone() };
    let out = runtime.route_nav_input(&mut world, &released);
    assert_eq!(out.clicks, vec![CanvasClick { button: source, count: 1 }]);
    assert!(out.layout_changed && out.consumption.consumes_key(KeyCode::NumpadEnter));
    assert_eq!(out.focused_entity, Some(fallback));
    assert_eq!(runtime.selectable_visual_state(&world, source), SelectableVisualState::Disabled);
    assert_eq!(runtime.selectable_visual_state(&world, fallback), SelectableVisualState::Focused);

    runtime.route_nav_input(&mut world, &down);
    for action in [PointerAction::Press(Right), PointerAction::Release(Right)] {
        let right = pointer(&mut runtime, &mut world, action, [280.0, 150.0]);
        eprintln!("right {action:?} during confirm: consumed={} click={:?}", right.consumed, right.click);
        assert!(!right.consumed);
        assert_eq!(right.click, None);
    }
    assert_eq!(runtime.selectable_visual_state(&world, fallback), SelectableVisualState::Pressed);
    pointer(&mut runtime, &mut world, PointerAction::Press(Left), [280.0, 150.0]);
    let click = pointer(&mut runtime, &mut world, PointerAction::Release(Left), [280.0, 150.0]).click.unwrap();
    assert_eq!(click, CanvasClick { button: fallback, count: 1 });
    assert!(pulse(&mut runtime, &mut world, KeyCode::NumpadEnter).clicks.is_empty());

    runtime.route_nav_input(&mut world, &CanvasNavInput { gamepads: vec![(pad, south.clone())], ..Default::default() });
    let gone = GamepadState { just_released: [GamepadButton::South].into_iter().collect(), ..Default::default() };
    assert!(runtime.route_nav_input(&mut world, &CanvasNavInput { gamepads: vec![(pad, gone.clone())], ..Default::default() }).clicks.is_empty());
    assert!(runtime.route_nav_input(&mut world, &CanvasNavInput { gamepads: vec![(pad, south)], ..Default::default() }).clicks.is_empty());
    let up = GamepadState { connected: true, ..gone };
    assert_eq!(runtime.route_nav_input(&mut world, &CanvasNavInput { gamepads: vec![(pad, up)], ..Default::default() }).clicks, vec![CanvasClick { button: fallback, count: 2 }]);

    world.get_mut::<UiButton>(source).unwrap().interactable = true;
    world.entity_mut(fallback).insert(SceneActive(false));
    present(&mut runtime, &mut world, 1);
    assert_eq!(runtime.focused_entity(), Some(source));
    world.despawn(source);
    present(&mut runtime, &mut world, 1);
    assert_eq!(runtime.focused_entity(), None);
}

#[test]
fn stick_hysteresis_and_repeat_keep_phase_during_pause_and_cancel_when_unavailable() {
    let mut world = World::new();
    let canvas = overlay(&mut world, 0);
    let first = button(&mut world, canvas, 0, [-100.0, 0.0]);
    let middle = button(&mut world, canvas, 1, [0.0, 0.0]);
    let last = button(&mut world, canvas, 2, [100.0, 0.0]);
    set_default(&mut world, canvas, first);
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    present(&mut runtime, &mut world, 1);
    let id = GamepadId(1);
    let stick = |dt, x| CanvasNavInput { unscaled_dt_sec: dt, gamepads: vec![(id, GamepadState { connected: true, left_stick: [x, 0.0].into(), ..Default::default() })], ..Default::default() };
    let out = runtime.route_nav_input(&mut world, &stick(0.0, 0.62));
    assert_eq!(out.focused_entity, Some(middle));
    assert!(out.consumption.consumes_left_stick(id));
    assert_eq!(runtime.route_nav_input(&mut world, &stick(0.2, 0.42)).focused_entity, Some(middle));
    runtime.route_nav_input(&mut world, &CanvasNavInput { keys_down: vec![KeyCode::Space], keys_just_pressed: vec![KeyCode::Space], gamepads: stick(0.0, 0.42).gamepads, ..Default::default() });
    assert_eq!(runtime.selectable_visual_state(&world, middle), SelectableVisualState::Pressed);
    assert!(!runtime.set_nav_paused(&world, true).allowed);
    assert_eq!(runtime.selectable_visual_state(&world, middle), SelectableVisualState::Focused);
    assert!(runtime.route_nav_input(&mut world, &stick(1.0, 0.62)).consumption.blocked);
    runtime.set_nav_paused(&world, false);
    assert_eq!(runtime.route_nav_input(&mut world, &stick(0.199, 0.42)).focused_entity, Some(middle));
    assert_eq!(runtime.route_nav_input(&mut world, &stick(0.002, 0.42)).focused_entity, Some(last));
    assert!(runtime.route_nav_input(&mut world, &CanvasNavInput { keys_just_released: vec![KeyCode::Space], ..Default::default() }).clicks.is_empty());
    assert_eq!(runtime.route_nav_input(&mut world, &stick(0.1, -0.8)).focused_entity, Some(middle));
    runtime.focus_lost(&mut world);
    assert_eq!(runtime.focused_entity(), None);
    assert_eq!(runtime.selectable_visual_state(&world, middle), SelectableVisualState::Normal);
    runtime.reset_interaction();
    assert!(pulse(&mut runtime, &mut world, KeyCode::Tab).consumption.blocked);
}

#[test]
fn scrolling_excludes_hidden_children_and_reveals_only_navigation_targets() {
    let mut world = World::new();
    let canvas = overlay(&mut world, 0);
    let viewport = world.spawn((ParentEntity(canvas), RectTransform { size_delta: [140.0, 100.0], ..Default::default() },
        RectMask2D { padding: [0.0, 5.0, 0.0, 0.0], ..Default::default() })).id();
    let content = world.spawn((ParentEntity(viewport), RectTransform { anchor_min: [0.5, 1.0], anchor_max: [0.5, 1.0],
        pivot: [0.5, 1.0], size_delta: [140.0, 220.0], ..Default::default() })).id();
    world.entity_mut(viewport).insert(ScrollRect { content: Binding::bind(content), ..Default::default() });
    let item = |world: &mut World, index, y| world.spawn((ParentEntity(content), SiblingIndex(index),
        RectTransform { anchor_min: [0.5, 1.0], anchor_max: [0.5, 1.0], anchored_position: [0.0, y], size_delta: [60.0, 30.0], ..Default::default() },
        UiButton::default(), UiImage::default())).id();
    let first = item(&mut world, 0, -30.0);
    let partial = item(&mut world, 1, -92.0);
    let hidden = item(&mut world, 2, -155.0);
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    present(&mut runtime, &mut world, 1);
    assert!(runtime.frame().clipped_screen_rect(partial).unwrap().height < 30.0);
    assert!(runtime.frame().clipped_screen_rect(hidden).is_none());
    pointer(&mut runtime, &mut world, PointerAction::Press(Left), [200.0, 185.0]);
    pointer(&mut runtime, &mut world, PointerAction::Release(Left), [200.0, 185.0]);
    assert_eq!(runtime.focused_entity(), Some(partial));
    assert_eq!(world.get::<RectTransform>(content).unwrap().anchored_position, [0.0, 0.0]);

    assert_eq!(pulse(&mut runtime, &mut world, KeyCode::ArrowUp).focused_entity, Some(first));
    let out = pulse(&mut runtime, &mut world, KeyCode::ArrowDown);
    assert_eq!(out.focused_entity, Some(partial));
    assert!(out.layout_changed);
    assert!((runtime.frame().clipped_screen_rect(partial).unwrap().height - 30.0).abs() < 0.001);
    assert!(runtime.scroll_status(&world, viewport).unwrap().normalized_position[1] < 1.0);
    assert_eq!(pulse(&mut runtime, &mut world, KeyCode::ArrowDown).focused_entity, Some(partial));

    let wheel = runtime.route_wheel(&mut world, CanvasWheelSample { pointer_id: MOUSE_POINTER_ID, position: [200.0, 180.0],
        delta: CanvasWheelDelta::Lines([0.0, -20.0]), shift: false, time: 0 });
    assert!(wheel.consumed && wheel.layout_changed);
    assert!(runtime.frame().clipped_screen_rect(partial).is_none());
    assert_eq!(runtime.focused_entity(), Some(hidden));
}

#[test]
fn oriented_clip_requires_positive_polygon_area_and_applies_window_slot_mapping() {
    let mut world = World::new();
    let canvas = overlay(&mut world, 0);
    let mask = world.spawn((ParentEntity(canvas), RectTransform { rotation_degrees: 45.0, size_delta: [80.0, 60.0], ..Default::default() },
        UiImage { clip_children: true, raycast_target: false, ..Default::default() })).id();
    let across_edge = button(&mut world, mask, 0, [45.0, 0.0]);
    let tangent = button(&mut world, mask, 1, [0.0, 46.0]);
    let outside = button(&mut world, mask, 2, [82.0, 0.0]);
    let viewport = CanvasViewport { window_slot: UiRect { x: 30.0, y: 40.0, width: 300.0, height: 225.0 }, target_size: [400, 300], dpi_scale: 1.0 };
    let mut runtime = CanvasRuntime::default();
    runtime.layout_frame(&mut world, CanvasView::new(1, viewport, None));
    let rect = runtime.frame().clipped_screen_rect(across_edge).unwrap();
    let node = runtime.frame().node(across_edge).unwrap();
    let [l, b] = node.local_rect.min;
    let [r, t] = node.local_rect.max;
    let xs = [[l, b], [l, t], [r, b], [r, t]].map(|point| viewport.target_to_window(runtime.frame().project_local(across_edge, point).unwrap()).unwrap()[0]);
    let full_width = xs.into_iter().reduce(f32::max).unwrap() - xs.into_iter().reduce(f32::min).unwrap();
    assert!(rect.width > 0.0 && rect.width < full_width - 1.0 && rect.x >= 30.0 && rect.y >= 40.0, "{rect:?}, full_width={full_width}");
    assert!(runtime.frame().clipped_screen_rect(tangent).is_none());
    assert!(runtime.frame().clipped_screen_rect(outside).is_none());
    assert_eq!(pulse(&mut runtime, &mut world, KeyCode::Tab).focused_entity, Some(across_edge));
}

#[test]
fn script_modal_owns_confirm_and_cancel_and_clears_focus() {
    use me_scene::SceneScriptHost;
    use me_script::{ScriptComponents, ScriptSessionOptions, ScriptSlot, begin_play_session, end_play_session};

    let root = std::env::temp_dir().join(format!("me-script-modal-{}", std::process::id()));
    std::fs::create_dir_all(root.join("assets")).unwrap();
    std::fs::write(root.join("assets/modal.js"), r#"
        function modal(ctx, open) {
            const panel = ctx.findEntityByName("Panel");
            ctx.setActive(panel, open);
            ctx.setCanvasModal(ctx.entity, open ? panel : null);
            ctx.setCanvasFocus(ctx.entity, open ? ctx.findEntityByName("Done") : null);
        }
        export default {
            onEnable(ctx) { ctx.setCanvasInputEnabled(ctx.entity, true); },
            onCanvasAction(ctx, action) {
                if (action === "open") modal(ctx, true);
                if (action === "close") modal(ctx, false);
            },
            onCanvasInput(ctx, input) {
                const open = ctx.isActive(ctx.findEntityByName("Panel"));
                if (input.gamepads.some(pad => pad.buttonsPressed.includes("North")) || (open && input.keysPressed.includes("Escape"))) {
                    modal(ctx, !open);
                    ctx.consumeCanvasInput();
                }
            },
        };
    "#).unwrap();

    let mut world = World::new();
    let canvas = overlay(&mut world, 0);
    world.entity_mut(canvas).insert(ScriptComponents::from_slots(vec![
        ScriptSlot { slot_id: 1, script_path: "assets/modal.js".into(), ..Default::default() },
    ], 2));
    let top = button(&mut world, canvas, 0, [-100.0, 0.0]);
    let panel = world.spawn((ParentEntity(canvas), RectTransform::default(), SceneName("Panel".into()), SceneActive(false))).id();
    let done = button(&mut world, panel, 0, [0.0, 0.0]);
    world.entity_mut(done).insert(SceneName("Done".into()));
    for (button, name) in [(top, "open"), (done, "close")] {
        world.get_mut::<UiButton>(button).unwrap().on_click = ButtonClickBinding::ScriptCallback { fn_name: name.into() };
    }
    begin_play_session(&mut world, ScriptSessionOptions::editor(&root, None).with_adapter(SceneScriptHost)).unwrap();
    std::fs::remove_file(root.join("assets/modal.js")).unwrap();
    std::fs::remove_dir(root.join("assets")).unwrap();
    std::fs::remove_dir(root).unwrap();
    let mut runtime = CanvasRuntime::default();
    runtime.begin_play(&mut world);
    present(&mut runtime, &mut world, 1);

    let moved = pulse(&mut runtime, &mut world, KeyCode::ArrowRight);
    assert!(moved.focused_entity.is_none() && !moved.consumption.consumes_key(KeyCode::ArrowRight));
    assert_eq!(pulse(&mut runtime, &mut world, KeyCode::Tab).focused_entity, Some(top));
    let opened = pulse(&mut runtime, &mut world, KeyCode::Space);
    assert_eq!(opened.focused_entity, Some(done));
    assert!(opened.consumption.consumes_key(KeyCode::Space));
    assert_eq!(pulse(&mut runtime, &mut world, KeyCode::Tab).focused_entity, Some(done));
    let closed = pulse(&mut runtime, &mut world, KeyCode::Space);
    assert!(closed.focused_entity.is_none() && closed.consumption.consumes_key(KeyCode::Space));
    assert!(!pulse(&mut runtime, &mut world, KeyCode::Space).consumption.consumes_key(KeyCode::Space));

    assert_eq!(pulse(&mut runtime, &mut world, KeyCode::Tab).focused_entity, Some(top));
    assert_eq!(pulse(&mut runtime, &mut world, KeyCode::Enter).focused_entity, Some(done));
    let cancelled = pulse(&mut runtime, &mut world, KeyCode::Escape);
    assert!(cancelled.cancel_consumed && cancelled.canvas_cancel.is_none() && cancelled.focused_entity.is_none());
    assert_eq!(pulse(&mut runtime, &mut world, KeyCode::Escape).canvas_cancel, Some(CanvasCancelSource::Escape));

    let pad = |button| CanvasNavInput {
        gamepads: vec![(GamepadId(1), GamepadState {
            connected: true, just_pressed: [button].into_iter().collect(), just_released: [button].into_iter().collect(), ..Default::default()
        })], ..Default::default()
    };
    let moved = runtime.route_nav_input(&mut world, &pad(GamepadButton::DPadRight));
    assert!(moved.focused_entity.is_none() && !moved.consumption.consumes_gamepad_button(GamepadId(1), GamepadButton::DPadRight));
    assert_eq!(runtime.route_nav_input(&mut world, &pad(GamepadButton::North)).focused_entity, Some(done));
    let closed = runtime.route_nav_input(&mut world, &pad(GamepadButton::South));
    assert!(closed.focused_entity.is_none() && closed.consumption.consumes_gamepad_button(GamepadId(1), GamepadButton::South));
    assert!(!runtime.route_nav_input(&mut world, &pad(GamepadButton::South)).consumption.consumes_gamepad_button(GamepadId(1), GamepadButton::South));
    end_play_session(&mut world);
}
