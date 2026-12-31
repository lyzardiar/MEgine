use me_platform::action_eval::{ActionEvaluator, ActionPhase, ActionState};
use me_platform::action_model::{ActionBindings, BindingError, ConflictPolicy, InputActionAsset, InputBinding, InputTrigger, ModifierMask};
use me_platform::action_rebind::{RebindCancelReason, RebindStatus};
use me_platform::input::{InputEdge, InputState, KeyCode, MouseButton};
use std::time::Duration;

#[path = "input_actions/storage.rs"]
mod input_actions_storage;

const JUMP: &str = "Gameplay/Jump";
const INTERACT: &str = "Gameplay/Interact";
const MOVE_UP: &str = "Gameplay/MoveUp";
const PAUSE: &str = "UI/Pause";

fn defaults() -> ActionBindings { ActionBindings::new(InputActionAsset::builtin_default()).unwrap() }

fn key(key: KeyCode) -> InputBinding { InputBinding::new(InputTrigger::Key(key)) }

fn send(eval: &mut ActionEvaluator, key: KeyCode, pressed: bool) { eval.key_event(key, pressed, false, false); }

fn frame(eval: &mut ActionEvaluator, n: u64) { eval.begin_frame(n, Duration::from_millis(n)); }

fn edges(eval: &ActionEvaluator) -> Vec<(&str, ActionPhase)> {
    eval.events().iter().map(|event| (event.action_id.as_str(), event.phase)).collect()
}

#[test]
fn quiet_frames_preserve_holds_and_neutral_gates_without_stale_edges() {
    let mut eval = ActionEvaluator::new(defaults());
    frame(&mut eval, 1);
    send(&mut eval, KeyCode::W, true);
    for tick in 2..=4 {
        frame(&mut eval, tick);
        assert_eq!(eval.state(MOVE_UP), Some(ActionState { is_pressed: true, ..Default::default() }));
        assert!(eval.events().is_empty());
    }
    eval.set_focused(false);
    eval.set_focused(false);
    assert_eq!(edges(&eval), [(MOVE_UP, ActionPhase::Canceled)]);
    for tick in 5..=7 {
        frame(&mut eval, tick);
        eval.set_focused(false);
        assert_eq!(eval.state(MOVE_UP), Some(ActionState::default()));
        assert!(eval.events().is_empty());
    }
    eval.set_focused(true);
    send(&mut eval, KeyCode::W, true);
    assert!(eval.events().is_empty());
    send(&mut eval, KeyCode::W, false);
    send(&mut eval, KeyCode::W, true);
    send(&mut eval, KeyCode::W, false);
    assert_eq!(edges(&eval), [(MOVE_UP, ActionPhase::Started), (MOVE_UP, ActionPhase::Released)]);
    frame(&mut eval, 8);
    assert_eq!(eval.state(MOVE_UP), Some(ActionState::default()));
}

#[test]
fn dual_slots_release_only_after_last_hold_and_repeat_has_no_edge() {
    use ActionPhase::*;
    use KeyCode::*;
    let mut eval = ActionEvaluator::new(defaults());
    frame(&mut eval, 1);
    send(&mut eval, W, true);
    assert_eq!(edges(&eval), [(MOVE_UP, Started)]);
    assert_eq!(eval.events()[0].frame, 1);
    frame(&mut eval, 2);
    eval.key_event(W, true, true, false);
    send(&mut eval, ArrowUp, true);
    send(&mut eval, W, false);
    assert_eq!(eval.state(MOVE_UP), Some(ActionState { is_pressed: true, ..ActionState::default() }));
    assert!(edges(&eval).is_empty());
    frame(&mut eval, 3);
    send(&mut eval, ArrowUp, false);
    assert_eq!(edges(&eval), [(MOVE_UP, Released)]);
}

#[test]
fn ordered_input_preserves_same_frame_key_and_mouse_taps() {
    use ActionPhase::*;
    let mut eval = ActionEvaluator::new(defaults());
    let mut input = InputState::default();
    input.set_key_event(KeyCode::Space, true, true);
    input.set_key_event(KeyCode::Space, true, false);
    input.set_key_event(KeyCode::Space, true, true);
    input.set_key(KeyCode::Space, false);
    input.set_mouse_button(MouseButton::Left, true);
    input.set_mouse_button(MouseButton::Left, false);
    assert_eq!(input.edges().len(), 4);
    for &edge in input.edges() { eval.process_edge(edge, false); }
    let fire = "Gameplay/PrimaryFire";
    assert_eq!(edges(&eval), [(JUMP, Started), (JUMP, Released), (fire, Started), (fire, Released)]);
    assert_eq!(eval.state(JUMP), Some(ActionState { just_pressed: true, just_released: true, ..ActionState::default() }));
    input.clear_all_holds();
    input.set_key(KeyCode::Space, false);
    assert_eq!(input.edges(), [InputEdge::Key { key: KeyCode::Space, pressed: false }]);
    assert!(!input.is_key_just_released(KeyCode::Space));
}

#[test]
fn exact_modifier_match_and_main_key_latch_use_physical_sides() {
    use ActionPhase::*;
    use KeyCode::*;
    let mut eval = ActionEvaluator::new(defaults());
    let special = "Gameplay/SpecialInteract";
    let sprint = "Gameplay/Sprint";
    send(&mut eval, ShiftRight, true);
    send(&mut eval, ShiftLeft, true);
    send(&mut eval, E, true);
    assert_eq!(edges(&eval), [(sprint, Started), (special, Started)]);
    frame(&mut eval, 1);
    send(&mut eval, ShiftRight, false);
    send(&mut eval, ShiftLeft, false);
    assert_eq!(edges(&eval), [(sprint, Released)]);
    assert!(eval.state(special).unwrap().is_pressed);
    assert!(!eval.state(INTERACT).unwrap().is_pressed);
    frame(&mut eval, 2);
    send(&mut eval, E, false);
    send(&mut eval, E, true);
    assert_eq!(edges(&eval), [(special, Released), (INTERACT, Started)]);
    let all = ModifierMask::from_held(|key| matches!(key, ControlRight | ShiftLeft | AltRight));
    assert_eq!(all, ModifierMask { ctrl: true, shift: true, alt: true });
    assert_eq!(all.without_trigger(InputTrigger::Key(ControlLeft)), ModifierMask { ctrl: false, ..all });
    assert_eq!(all.without_trigger(InputTrigger::Key(AltLeft)), ModifierMask { alt: false, ..all });
}

#[test]
fn conflict_transactions_are_atomic_and_maps_share_in_declaration_order() {
    use ActionPhase::*;
    use ConflictPolicy::*;
    use KeyCode::*;
    let mut bindings = defaults();
    let before = bindings.effective().clone();
    assert_eq!(bindings.bind_action(JUMP, 0, key(E), Reject), Err(BindingError::SameMapExactConflict { conflicting_action: INTERACT.into(), conflicting_slot: 0 }));
    assert_eq!(bindings.effective(), &before);
    assert!(bindings.overrides().overrides.is_empty());
    bindings.bind_action(JUMP, 0, key(E), Swap).unwrap();
    assert_eq!(bindings.baseline_binding(JUMP, 0), Some(key(Space)));
    assert_eq!(bindings.effective_binding(JUMP, 0), Some(key(E)));
    assert_eq!(bindings.explicit_binding(JUMP, 0), Some(key(E)));
    assert_eq!(bindings.effective().action(INTERACT).unwrap().bindings[0], key(Space));
    bindings.bind_action(JUMP, 1, key(E), UnbindExisting).unwrap();
    assert_eq!(bindings.explicit_binding(JUMP, 0), Some(InputBinding::UNBOUND));
    bindings.bind_action(PAUSE, 1, key(E), Reject).unwrap();
    let mut eval = ActionEvaluator::new(bindings);
    send(&mut eval, E, true);
    assert_eq!(edges(&eval), [(JUMP, Started), (PAUSE, Started)]);
    frame(&mut eval, 1);
    eval.set_action_map_enabled("Gameplay", false).unwrap();
    eval.set_action_map_enabled("Gameplay", true).unwrap();
    send(&mut eval, E, true);
    assert_eq!(edges(&eval), [(JUMP, Canceled)]);
    assert!(eval.state(PAUSE).unwrap().is_pressed);
    send(&mut eval, E, false);
    send(&mut eval, E, true);
    assert_eq!(&edges(&eval)[1..], [(PAUSE, Released), (JUMP, Started), (PAUSE, Started)]);
}

#[test]
fn recovery_removes_conflict_chains_and_supports_slot_action_map_and_global_scope() {
    use ConflictPolicy::*;
    use KeyCode::*;
    let mut bindings = defaults();
    bindings.bind_action(JUMP, 0, key(E), Swap).unwrap();
    bindings.bind_action(JUMP, 1, key(Q), Reject).unwrap();
    bindings.reset_binding_slot(JUMP, 0).unwrap();
    assert_eq!(bindings.effective().action(INTERACT).unwrap().bindings[0], key(E));
    assert_eq!(bindings.explicit_binding(INTERACT, 0), None);
    assert_eq!(bindings.explicit_binding(JUMP, 1), Some(key(Q)));
    bindings.bind_action(JUMP, 0, key(E), Swap).unwrap();
    bindings.bind_action(INTERACT, 0, key(W), Swap).unwrap();
    bindings.reset_action_bindings(JUMP).unwrap();
    assert_eq!(bindings.effective(), bindings.baseline());
    bindings.bind_action(MOVE_UP, 0, key(Q), Reject).unwrap();
    bindings.bind_action(PAUSE, 0, key(Q), Reject).unwrap();
    bindings.reset_all_bindings(Some("Gameplay")).unwrap();
    assert_eq!(bindings.explicit_binding(MOVE_UP, 0), None);
    assert_eq!(bindings.explicit_binding(PAUSE, 0), Some(key(Q)));
    bindings.reset_all_bindings(None).unwrap();
    assert!(bindings.overrides().overrides.is_empty());
    assert_eq!(bindings.effective(), bindings.baseline());
}

#[test]
fn listener_uses_solo_modifier_up_and_captures_chords_without_leaking() {
    use ConflictPolicy::*;
    use KeyCode::*;
    let mut eval = ActionEvaluator::new(defaults());
    eval.start_interactive_rebind(JUMP, 1, Reject, None).unwrap();
    send(&mut eval, ControlRight, true);
    assert!(matches!(eval.rebind_status(), RebindStatus::Listening { held_modifiers, .. } if held_modifiers.ctrl));
    send(&mut eval, ControlRight, false);
    assert_eq!(eval.effective_binding(JUMP, 1), Some(key(ControlRight)));
    assert!(matches!(eval.rebind_status(), RebindStatus::Completed { slot: 1, .. }));
    assert!(edges(&eval).is_empty());
    frame(&mut eval, 1);
    eval.start_interactive_rebind(JUMP, 1, Reject, None).unwrap();
    send(&mut eval, AltRight, true);
    send(&mut eval, Other(0), true);
    send(&mut eval, AltRight, false);
    send(&mut eval, Other(0), false);
    assert!(matches!(eval.rebind_status(), RebindStatus::Listening { .. }));
    send(&mut eval, ShiftRight, true);
    send(&mut eval, Escape, true);
    send(&mut eval, Space, true);
    let chord = InputBinding { modifiers: ModifierMask { shift: true, ..ModifierMask::NONE }, ..key(Escape) };
    assert_eq!(eval.effective_binding(JUMP, 1), Some(chord));
    assert!(edges(&eval).is_empty());
    frame(&mut eval, 2);
    send(&mut eval, Escape, true);
    assert!(edges(&eval).is_empty());
    send(&mut eval, Escape, false);
    send(&mut eval, Escape, true);
    assert_eq!(edges(&eval), [(JUMP, ActionPhase::Started)]);
}

#[test]
fn listener_reports_reject_escape_timeout_explicit_and_focus_cancellation() {
    use ConflictPolicy::*;
    use KeyCode::*;
    let mut eval = ActionEvaluator::new(defaults());
    eval.start_interactive_rebind(JUMP, 0, Reject, None).unwrap();
    send(&mut eval, E, true);
    assert_eq!(eval.rebind_status(), &RebindStatus::RejectedConflict { action_id: JUMP.into(), slot: 0, candidate: key(E), conflicting_action: INTERACT.into(), conflicting_slot: 0 });
    send(&mut eval, E, false);
    eval.start_interactive_rebind(JUMP, 0, Reject, None).unwrap();
    send(&mut eval, Escape, true);
    assert_eq!(eval.rebind_status(), &RebindStatus::Canceled { reason: RebindCancelReason::Escape });
    assert!(eval.events().is_empty());
    eval.start_interactive_rebind(JUMP, 0, Reject, None).unwrap();
    frame(&mut eval, 9_999);
    assert!(eval.rebind_owns_input());
    frame(&mut eval, 10_000);
    assert_eq!(eval.rebind_status(), &RebindStatus::Canceled { reason: RebindCancelReason::Timeout });
    eval.start_interactive_rebind(JUMP, 0, Reject, None).unwrap();
    eval.cancel_interactive_rebind();
    assert_eq!(eval.rebind_status(), &RebindStatus::Canceled { reason: RebindCancelReason::Explicit });
    eval.start_interactive_rebind(JUMP, 0, Reject, None).unwrap();
    eval.set_focused(false);
    assert_eq!(eval.rebind_status(), &RebindStatus::Canceled { reason: RebindCancelReason::FocusLost });
    assert_eq!(eval.effective_binding(JUMP, 0), Some(key(Space)));
}

#[test]
fn rejected_candidate_can_be_dismissed_or_resolved_without_recapturing() {
    use ConflictPolicy::*;
    use KeyCode::*;
    for policy in [None, Some(Swap), Some(UnbindExisting)] {
        let mut eval = ActionEvaluator::new(defaults());
        eval.start_interactive_rebind(JUMP, 0, Reject, None).unwrap();
        assert_eq!(eval.rebind_remaining_fraction(), 1.0);
        frame(&mut eval, 5_000);
        assert_eq!(eval.rebind_remaining_fraction(), 0.5);
        send(&mut eval, E, true);
        assert_eq!(eval.effective_binding(JUMP, 0), Some(key(Space)));
        assert_eq!(eval.effective_binding(INTERACT, 0), Some(key(E)));
        if let Some(policy) = policy {
            assert!(eval.resolve_rebind_conflict(policy).unwrap());
            assert_eq!(eval.effective_binding(JUMP, 0), Some(key(E)));
            assert_eq!(eval.effective_binding(INTERACT, 0), Some(if policy == Swap { key(Space) } else { InputBinding::UNBOUND }));
            assert!(!eval.resolve_rebind_conflict(policy).unwrap());
            send(&mut eval, E, false);
            assert!(eval.events().is_empty());
            send(&mut eval, E, true);
            assert_eq!(edges(&eval), [(JUMP, ActionPhase::Started)]);
        } else {
            send(&mut eval, Escape, true);
            assert_eq!(eval.rebind_status(), &RebindStatus::Canceled { reason: RebindCancelReason::Escape });
            assert!(eval.bindings().overrides().overrides.is_empty());
            assert!(eval.events().is_empty());
        }
    }
}

#[test]
fn consumed_edges_update_listener_holds_without_capturing_or_completing_a_solo_modifier() {
    use KeyCode::*;
    let mut eval = ActionEvaluator::new(defaults());
    eval.start_interactive_rebind(JUMP, 1, ConflictPolicy::Reject, None).unwrap();
    send(&mut eval, ShiftLeft, true);
    eval.key_event(E, true, false, true);
    eval.key_event(E, false, false, true);
    eval.key_event(ShiftLeft, false, false, true);
    assert!(matches!(eval.rebind_status(), RebindStatus::Listening { held_modifiers, .. } if *held_modifiers == ModifierMask::NONE));
    assert_eq!(eval.effective_binding(JUMP, 1), Some(InputBinding::UNBOUND));
    send(&mut eval, Q, true);
    assert_eq!(eval.effective_binding(JUMP, 1), Some(key(Q)));
    assert!(eval.events().is_empty());
}

#[test]
fn focus_consumption_and_binding_edits_cancel_without_releasing() {
    use ActionPhase::*;
    use ConflictPolicy::*;
    use KeyCode::*;
    let mut eval = ActionEvaluator::new(defaults());
    send(&mut eval, Space, true);
    frame(&mut eval, 1);
    eval.set_focused(false);
    eval.set_focused(true);
    send(&mut eval, Space, true);
    send(&mut eval, Space, false);
    assert_eq!(edges(&eval), [(JUMP, Canceled)]);
    assert_eq!(eval.state(JUMP), Some(ActionState { just_canceled: true, ..ActionState::default() }));
    send(&mut eval, Space, true);
    frame(&mut eval, 2);
    eval.cancel_where(|trigger| matches!(trigger, InputTrigger::Key(_)));
    eval.key_event(Space, false, false, true);
    assert_eq!(edges(&eval), [(JUMP, Canceled)]);
    send(&mut eval, Space, true);
    frame(&mut eval, 3);
    eval.bind_action(JUMP, 0, key(Q), Reject).unwrap();
    send(&mut eval, Space, false);
    assert_eq!(edges(&eval), [(JUMP, Canceled)]);
    send(&mut eval, Q, true);
    frame(&mut eval, 4);
    eval.start_interactive_rebind(JUMP, 0, Reject, None).unwrap();
    send(&mut eval, Q, false);
    assert_eq!(edges(&eval), [(JUMP, Canceled)]);
}

#[test]
fn gamepad_actions_keep_aggregate_holds_and_cancel_on_ownership_loss() {
    use me_platform::{GamepadButton::South, GamepadId, GamepadState};
    use ActionPhase::*;
    let mut eval = ActionEvaluator::new(defaults());
    let trigger = InputTrigger::GamepadButton(South);
    eval.bind_action(JUMP, 1, InputBinding::new(trigger), ConflictPolicy::Reject).unwrap();
    let mut down = GamepadState { connected: true, ..Default::default() };
    down.pressed.insert(South);
    let mut pads = [(GamepadId(1), down), (GamepadId(2), down)];
    frame(&mut eval, 1);
    eval.process_gamepads(&pads, |_, _| false);
    assert_eq!(edges(&eval), [(JUMP, Started)]);
    frame(&mut eval, 2);
    pads[0].1.connected = false;
    eval.process_gamepads(&pads, |_, _| false);
    assert!(edges(&eval).is_empty());
    eval.process_gamepads(&pads, |_, active| active == trigger);
    assert_eq!(edges(&eval), [(JUMP, Canceled)]);
    frame(&mut eval, 3);
    eval.process_gamepads(&pads, |_, _| false);
    assert!(edges(&eval).is_empty());
    pads[1].1.pressed.remove(South);
    eval.process_gamepads(&pads, |_, _| false);
    pads[1].1.just_pressed.insert(South);
    pads[1].1.just_released.insert(South);
    eval.process_gamepads(&pads, |_, _| false);
    assert_eq!(edges(&eval), [(JUMP, Started), (JUMP, Released)]);
}

#[test]
fn gamepad_actions_rebind_axis_with_hysteresis_and_round_trip() {
    use me_platform::{AxisDirection::Positive, GamepadAxis::RightX, GamepadId, GamepadState};
    use ActionPhase::*;
    let mut eval = ActionEvaluator::new(defaults());
    let binding = InputBinding::new(InputTrigger::GamepadAxis(RightX, Positive));
    let mut pads = [(GamepadId(1), GamepadState { connected: true, ..Default::default() })];
    frame(&mut eval, 1);
    eval.start_interactive_rebind(JUMP, 1, ConflictPolicy::Reject, None).unwrap();
    pads[0].1.right_stick.x = 0.6;
    eval.process_gamepads(&pads, |_, _| false);
    assert_eq!(eval.effective_binding(JUMP, 1), Some(binding));
    assert!(edges(&eval).is_empty());
    pads[0].1.right_stick.x = 0.3;
    eval.process_gamepads(&pads, |_, _| true);
    frame(&mut eval, 2);
    for x in [0.45, 0.6, 0.4] {
        pads[0].1.right_stick.x = x;
        eval.process_gamepads(&pads, |_, _| false);
        assert_eq!(eval.state(JUMP).unwrap().is_pressed, x != 0.45);
    }
    pads[0].1.right_stick.x = 0.3;
    eval.process_gamepads(&pads, |_, _| false);
    assert_eq!(edges(&eval), [(JUMP, Started), (JUMP, Released)]);
    let asset = eval.bindings().effective();
    assert_eq!(&InputActionAsset::decode_bytes(&asset.encode_bin().unwrap()).unwrap(), asset);
    let ron = ron::to_string(asset).unwrap();
    assert_eq!(&InputActionAsset::decode_bytes(ron.as_bytes()).unwrap(), asset);
}
