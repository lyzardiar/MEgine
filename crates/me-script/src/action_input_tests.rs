use super::*;
use me_platform::{
    KeyCode,
    action_eval::ActionEvaluator,
    action_model::{ActionBindings, InputActionAsset, InputBinding, InputTrigger},
    action_rebind::RebindStatus,
};
use std::time::Duration;

fn evaluator() -> ActionEvaluator {
    ActionEvaluator::new(ActionBindings::new(InputActionAsset::builtin_default()).unwrap())
}

#[test]
fn input_edges_reach_frame_update_and_exactly_one_fixed_step() {
    let project = Project::new();
    project.write("assets/input.js", r#"
        export default {
            onFixedUpdate(ctx) { ctx.log.info("fixed:" + ctx.getInput().keysPressed.join(",")); },
            onUpdate(ctx) { ctx.log.info("frame:" + ctx.getInput().keysPressed.join(",")); },
        };
    "#);
    let mut app = app();
    app.world.spawn(ScriptComponents::from_slots(vec![slot(1, "assets/input.js")], 2));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    let press = |app: &mut App, key| app.world.resource_mut::<ScriptGameInput>().submit(ScriptInputSample { keys_pressed: vec![key], ..Default::default() });

    press(&mut app, KeyCode::Digit1);
    app.tick(0.25);
    assert_eq!(trace(&mut app.world), ["fixed:Digit1", "fixed:", "frame:Digit1"]);
    press(&mut app, KeyCode::Digit4);
    app.tick(0.0625);
    assert_eq!(trace(&mut app.world), ["frame:Digit4"]);
    app.world.resource_mut::<ScriptGameInput>().submit(ScriptInputSample::default());
    app.tick(0.0625);
    assert_eq!(trace(&mut app.world), ["fixed:Digit4", "frame:"]);
}

#[test]
fn pointer_lock_request_expires_after_one_frame() {
    let project = Project::new();
    project.write("assets/look.js", r#"
        export default { onUpdate(ctx) { if (ctx.getInput().cursorDelta[0] === 7) ctx.setPointerLock(true); } };
    "#);
    let mut app = app();
    app.world.spawn(ScriptComponents::from_slots(vec![slot(1, "assets/look.js")], 2));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    app.world.resource_mut::<ScriptGameInput>().add_cursor_delta([7.0, -2.0]);
    app.tick(0.0625);
    assert!(app.world.resource::<ScriptGameInput>().pointer_lock_requested());
    app.tick(0.0625);
    assert!(!app.world.resource::<ScriptGameInput>().pointer_lock_requested());
}

#[test]
fn pointer_motion_accumulates_once_for_each_update_clock() {
    let mut input = ScriptGameInput::default();
    input.add_cursor_delta([2.0, -1.0]);
    input.end_frame_update();
    input.submit(ScriptInputSample::default());
    input.add_cursor_delta([4.0, 3.0]);
    input.begin_fixed_update();
    assert_eq!(input.sample().cursor_delta, [6.0, 2.0]);
    input.end_fixed_update();
    assert_eq!(input.sample().cursor_delta, [0.0; 2]);
    input.begin_frame_update();
    assert_eq!(input.sample().cursor_delta, [4.0, 3.0]);
    input.consume_edges();
    assert_eq!(input.sample().cursor_delta, [0.0; 2]);
}

#[test]
fn action_input_canvas_callbacks_share_commits_and_flush_latest_overrides() {
    let project = Project::new();
    let path = project.root().join("Save/input_overrides.ron");
    project.write("scripts/main.js", r#"
        globalThis.beginRebind = () => {
            const input = ME.input;
            const jump = "Gameplay/Jump";
            if (!input.isActionPressed(jump) || !input.wasActionJustPressed(jump)) throw Error("missing input edge");
            if (input.bindAction(jump, 0, "KeyD")) throw Error("conflict accepted");
            if (input.getActionBindingLabel(jump, 0) !== "Space") throw Error("conflict changed binding");
            if (!input.bindAction(jump, 0, "Shift+KeyK")) throw Error("bind rejected");
            if (input.getActionBindingLabel(jump, 0) !== "Shift + K") throw Error("missing staged binding");
            input.startInteractiveRebind(jump, 1);
            input.saveInputOverrides();
        };
    "#);
    project.write("assets/action.js", r#"
        export default { onCanvasClick(ctx, count) {
            const input = ctx.input;
            const jump = "Gameplay/Jump";
            if (count === 1) {
                const state = input.getRebindState();
                if (!Object.isFrozen(state) || state.status !== "Listening" || state.actionId !== jump || state.slot !== 1) throw Error("missing listening snapshot");
                if (!input.wasActionJustCanceled(jump) || input.wasActionJustReleased(jump) || input.isActionPressed(jump)) throw Error("wrong cancellation flags");
                if (input.getActionBindingLabel(jump, 0) !== "Shift + K") throw Error("uncommitted binding");
                if (input.getActionBindingLabel("Missing/Action", 1) !== null || input.isActionPressed("Missing/Action")) throw Error("wrong unknown action result");
            } else {
                const state = input.getRebindState();
                if (state.status !== "Completed" || state.candidateLabel !== "B") throw Error("missing completed capture");
                input.resetActionBindings(jump);
                if (input.getActionBindingLabel(jump, 0) !== "Space" || input.getActionBindingLabel(jump, 1) !== "Unbound") throw Error("restore failed");
                input.saveInputOverrides();
            }
            ctx.log.info("verified:" + count);
        } };
    "#);
    let mut app = app();
    let mut actions = evaluator();
    actions.begin_frame(1, Duration::ZERO);
    actions.key_event(KeyCode::Space, true, false, false);
    app.world.insert_resource(ScriptActionState::new(actions, Some(path.clone())));
    let entity = app.world.spawn(ScriptComponents::from_slots(vec![slot(1, "assets/action.js")], 2)).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), Some("scripts/main.js".into()))).unwrap();

    dispatch_canvas_click(&mut app.world, entity, 1, Some("beginRebind")).unwrap();
    let actions = app.world.resource_mut::<ScriptActionState>().into_inner().evaluator_mut();
    assert!(actions.rebind_owns_input());
    actions.key_event(KeyCode::B, true, false, false);
    assert_eq!(actions.effective_binding("Gameplay/Jump", 1), Some(InputBinding::new(InputTrigger::Key(KeyCode::B))));
    dispatch_canvas_click(&mut app.world, entity, 2, None).unwrap();
    assert_eq!(trace(&mut app.world), ["verified:1", "verified:2"]);
    assert!(!path.exists(), "save must wait for frame end");
    app.world.resource_mut::<ScriptActionState>().flush_save().unwrap();
    let restored = ActionBindings::load(&project.root().join("ProjectSettings/InputActions.ron"), Some(&path)).unwrap();
    assert!(path.is_file());
    assert!(restored.overrides().overrides.is_empty());
}

#[test]
fn action_input_canvas_fault_and_timeout_discard_all_mutations() {
    let project = Project::new();
    let path = project.root().join("Save/input_overrides.ron");
    project.write("assets/fault.js", r#"
        export default { onCanvasClick(ctx) {
            ctx.input.bindAction("Gameplay/Jump", 0, "KeyB");
            ctx.input.setActionMapEnabled("Gameplay", false);
            ctx.input.startInteractiveRebind("Gameplay/Jump", 1);
            ctx.input.saveInputOverrides();
            throw Error("rollback input actions");
        } };
    "#);
    project.write("assets/timeout.js", r#"
        export default { onCanvasClick(ctx) {
            ctx.input.bindAction("Gameplay/Jump", 1, "MouseRight", "Swap");
            ctx.input.setActionMapEnabled("Gameplay", false);
            ctx.input.startInteractiveRebind("Gameplay/Jump", 0);
            ctx.input.saveInputOverrides();
            while (true) {}
        } };
    "#);
    project.write("assets/verify.js", r#"
        export default { onCanvasClick(ctx) {
            const input = ctx.input;
            const jump = "Gameplay/Jump";
            if (!input.isActionMapEnabled("Gameplay") || !input.isActionPressed(jump) || input.wasActionJustCanceled(jump)) throw Error("leaked map changes");
            if (input.getRebindState().status !== "Idle" || input.getActionBindingLabel(jump, 0) !== "Space" || input.getActionBindingLabel(jump, 1) !== "Unbound") throw Error("leaked rebinding");
            function expectError(kind, call) {
                try { call(); } catch (error) { if (error instanceof kind) return; throw error; }
                throw Error("missing parameter exception");
            }
            expectError(TypeError, () => input.setActionMapEnabled("Gameplay", 1));
            expectError(TypeError, () => input.bindAction(jump, 0, {}));
            expectError(RangeError, () => input.setActionMapEnabled("Missing", true));
            expectError(RangeError, () => input.startInteractiveRebind("Gameplay/Missing", 0));
            expectError(RangeError, () => input.startInteractiveRebind(jump, 0.5));
            expectError(RangeError, () => input.bindAction(jump, 1, "NotAKey"));
            expectError(RangeError, () => input.bindAction(jump, 1, "KeyB", "Unknown"));
            ctx.log.info("input validated");
        } };
    "#);
    let mut app = app();
    let mut actions = evaluator();
    actions.begin_frame(1, Duration::ZERO);
    actions.key_event(KeyCode::Space, true, false, false);
    app.world.insert_resource(ScriptActionState::new(actions, Some(path.clone())));
    let entity = app.world.spawn(ScriptComponents::from_slots(vec![
        slot(1, "assets/fault.js"), slot(2, "assets/timeout.js"), slot(3, "assets/verify.js"),
    ], 4)).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();

    dispatch_canvas_click(&mut app.world, entity, 1, None).unwrap();
    let entries = logs(&mut app.world);
    assert_eq!(entries.len(), 3, "{entries:?}");
    assert_eq!(entries[0].fault_kind, Some(ScriptFaultKind::RuntimeException));
    assert!(entries[0].message.contains("rollback input actions"));
    assert_eq!(entries[1].fault_kind, Some(ScriptFaultKind::ExecutionTimeout));
    assert_eq!(entries[2].message, "input validated");
    let mut state = app.world.resource_mut::<ScriptActionState>();
    assert_eq!(state.evaluator().rebind_status(), &RebindStatus::Idle);
    state.flush_save().unwrap();
    assert!(!path.exists());
}

#[test]
fn action_input_memory_saves_preserve_session_overrides() {
    let project = Project::new();
    project.write("assets/memory.js", r#"
        export default { onCanvasClick(ctx, count) {
            const input = ctx.input;
            const jump = "Gameplay/Jump";
            if (count === 1) {
                if (!input.wasActionJustReleased(jump) || input.wasActionJustCanceled(jump)) throw Error("wrong release flags");
                input.startInteractiveRebind(jump, 0);
                input.cancelInteractiveRebind();
                if (input.getRebindState().reason !== "Explicit") throw Error("missing cancellation reason");
                if (!input.bindAction(jump, 0, "MouseRight", "UnbindExisting")) throw Error("replace rejected");
                if (input.getActionBindingLabel("Gameplay/SecondaryAction", 0) !== "Unbound") throw Error("replace left a conflict");
                input.setActionMapEnabled("Gameplay", false);
                input.saveInputOverrides();
            } else {
                if (input.isActionMapEnabled("Gameplay") || input.getActionBindingLabel(jump, 0) !== "Mouse Right") throw Error("session overrides lost");
                input.resetActionBindings(jump, 0);
                if (input.getActionBindingLabel(jump, 0) !== "Space") throw Error("slot restore failed");
                input.resetActionBindings();
                if (input.getActionBindingLabel("Gameplay/SecondaryAction", 0) !== "Mouse Right") throw Error("global restore failed");
                input.setActionMapEnabled("Gameplay", true);
            }
            ctx.log.info("memory:" + count);
        } };
    "#);
    let mut app = app();
    let mut actions = evaluator();
    actions.begin_frame(1, Duration::ZERO);
    actions.key_event(KeyCode::Space, true, false, false);
    actions.key_event(KeyCode::Space, false, false, false);
    app.world.insert_resource(ScriptActionState::new(actions, None));
    let entity = app.world.spawn(ScriptComponents::from_slots(vec![slot(1, "assets/memory.js")], 2)).id();
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();

    dispatch_canvas_click(&mut app.world, entity, 1, None).unwrap();
    let mut state = app.world.resource_mut::<ScriptActionState>();
    state.flush_save().unwrap();
    assert_eq!(state.evaluator().bindings().overrides().overrides.len(), 2);
    dispatch_canvas_click(&mut app.world, entity, 2, None).unwrap();
    assert_eq!(trace(&mut app.world), ["memory:1", "memory:2"]);
    assert!(app.world.resource::<ScriptActionState>().evaluator().bindings().overrides().overrides.is_empty());
    assert!(!project.root().join("Save").exists());
}

#[test]
fn device_input_script_reads_mouse_touch_and_gamepad_and_requests_vibration() {
    use me_platform::{GamepadButton::South, GamepadId, GamepadState, MouseButton};
    let project = Project::new();
    project.write("assets/devices.js", r#"
        export default { onUpdate(ctx) {
            const input = ctx.getInput();
            if (input.cursorPosition.join() !== "20,40" || input.wheelDelta.join() !== "0,-2") throw Error("pointer");
            if (input.mouseButtonsPressed.join() !== "Left" || input.mouseButtonsReleased.join() !== "Left") throw Error("mouse tap");
            if (input.touchEvents[0].phase !== "up" || input.gestures[0].kind !== "tap") throw Error("touch");
            const pad = input.gamepads[0];
            if (pad.id !== 7 || pad.rightStick[0] !== 0.5 || pad.leftTrigger !== 0.25 || pad.buttonsReleased.join() !== "South") throw Error("gamepad");
            if (ctx.setGamepadVibration(8, 0.25, 0.5, 200) || !ctx.setGamepadVibration(pad.id, 0.25, 0.5, 200)) throw Error("vibration");
            ctx.log.info("device input validated");
        } };
    "#);
    let mut app = app();
    app.world.spawn(ScriptComponents::from_slots(vec![slot(1, "assets/devices.js")], 2));
    begin_play_session(&mut app.world, ScriptSessionOptions::editor(project.root(), None)).unwrap();
    let mut pad = GamepadState { connected: true, can_vibrate: true, left_trigger: 0.25, ..Default::default() };
    pad.right_stick.x = 0.5;
    pad.just_released.insert(South);
    app.world.resource_mut::<ScriptGameInput>().submit(ScriptInputSample {
        pointer: Some(crate::ScriptPointerInput { position: Some([20.0, 40.0]), wheel: [0.0, -2.0], buttons_pressed: vec![MouseButton::Left], buttons_released: vec![MouseButton::Left], ..Default::default() }),
        touch: Some(crate::ScriptTouchInput {
            touch_events: vec![crate::ScriptTouch { id: 1, position: [10.0, 20.0], phase: crate::ScriptTouchPhase::Up }],
            gestures: vec![crate::ScriptTouchGesture::Tap { id: 1, position: [10.0, 20.0] }],
            ..Default::default()
        }),
        gamepads: vec![(GamepadId(7), pad)],
        ..Default::default()
    });
    app.tick(0.0625);
    assert_eq!(trace(&mut app.world), ["device input validated"]);
    assert_eq!(app.world.resource_mut::<ScriptGameInput>().take_gamepad_vibration().collect::<Vec<_>>(),
        [crate::GamepadVibration { id: GamepadId(7), low: 0.25, high: 0.5, duration_ms: 200 }]);
}
