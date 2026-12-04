use super::*;
use me_platform::{KeyCode as K, MouseButton as M};
use me_ui::{UiNode, UiRect, WidgetKind};

const W: f32 = 200.0;
const H: f32 = 470.0;
const JUMP: Slot = Slot { map: 0, action: 4, index: 0 };

fn editable() -> InputActionsPanelState {
    let mut state = InputActionsPanelState::default();
    state.draft.legacy = false;
    state
}

fn snapshot() -> ActionBindings { ActionBindings::new(InputActionAsset::builtin_default()).unwrap() }

fn render(state: &mut InputActionsPanelState, width: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = build(&mut tree, &App::new(), state, width, H);
    tree.set_root(root);
    tree.compute_layout(width, H);
    tree
}

fn named<'a>(tree: &'a UiTree, name: &str) -> (UiNodeId, &'a UiNode) {
    tree.iter().find(|(_, node)| node.name == name).unwrap_or_else(|| panic!("missing {name}"))
}

fn click(tree: &UiTree, state: &mut InputActionsPanelState, name: &str, source: Option<M>) {
    let (_, node) = named(tree, name);
    let r = node.computed_rect;
    let hit = tree.hit_test(r.x + r.width * 0.5, r.y + r.height * 0.5).unwrap();
    assert_eq!(tree.get(hit).unwrap().name, name);
    assert!(control(state, name, source));
}

fn edge(state: &mut InputActionsPanelState, key: K, pressed: bool) -> bool {
    physical(state, InputEdge::Key { key, pressed }, false, ModifierMask::NONE)
}

fn tap(state: &mut InputActionsPanelState, key: K) {
    assert!(edge(state, key, true), "down {key:?}");
    assert!(edge(state, key, false), "up {key:?}");
}

fn open_slot(state: &mut InputActionsPanelState, slot: Slot) -> UiTree {
    state.reveal_row = Some(slot.action);
    render(state, W)
}

fn slot_value(state: &InputActionsPanelState, slot: Slot) -> InputBinding { state.asset().maps[slot.map].actions[slot.action].bindings[slot.index] }

fn assert_geometry(tree: &UiTree) -> usize {
    let active: Vec<_> = tree.iter().filter(|(_, node)| {
        matches!(node.kind, WidgetKind::Button { .. } | WidgetKind::TextInput { .. }) && !node.style.hit_test_transparent
    }).collect();
    let right = |r: UiRect| r.x + r.width;
    let bottom = |r: UiRect| r.y + r.height;
    for (i, (id, node)) in active.iter().enumerate() {
        let r = node.computed_rect;
        assert!(r.width > 0.0 && r.height > 0.0, "empty {}", node.name);
        let mut parent = node.parent;
        while let Some(id) = parent {
            let p = tree.get(id).unwrap();
            let pr = p.computed_rect;
            assert!(r.x >= pr.x && r.y >= pr.y && right(r) <= right(pr) + 0.01 && bottom(r) <= bottom(pr) + 0.01, "{} outside {}: {r:?} {pr:?}", node.name, p.name);
            parent = p.parent;
        }
        assert_eq!(tree.hit_test(r.x + r.width * 0.5, r.y + r.height * 0.5), Some(*id), "center of {}", node.name);
        for (_, other) in &active[..i] {
            let o = other.computed_rect;
            assert!(right(r) <= o.x + 0.01 || right(o) <= r.x + 0.01 || bottom(r) <= o.y + 0.01 || bottom(o) <= r.y + 0.01, "{} overlaps {}", node.name, other.name);
        }
    }
    for (_, node) in tree.iter() {
        let r = node.computed_rect;
        if (0.0 < r.width && r.width <= 4.0) || (0.0 < r.height && r.height <= 4.0) {
            assert_eq!(node.style.corner_radius, 0.0, "thin {}", node.name);
        }
    }
    active.len()
}

#[test]
fn iab12_layout_hit_tests_and_conflict_geometry() {
    let mut state = InputActionsPanelState::default();
    let mut bindings = snapshot();
    bindings.bind_action("Gameplay/Jump", 0, InputBinding::new(InputTrigger::Key(K::J)), ConflictPolicy::UnbindExisting).unwrap();
    assert_eq!(bindings.explicit_binding("Gameplay/PrimaryFire", 1), Some(InputBinding::UNBOUND));
    state.set_runtime(Some(&bindings), true);
    let primary_fire = Slot { map: 0, action: 8, index: 0 };
    let secondary_fire = Slot { index: 1, ..primary_fire };
    let tree = open_slot(&mut state, secondary_fire);
    let normal = assert_geometry(&tree);
    assert_eq!(named(&tree, "Btn_InputMapDropdown").1.computed_rect.width, 184.0);
    let row = named(&tree, "InputActionRow_0_8").1.computed_rect;
    let primary = named(&tree, &primary_fire.bind_id()).1.computed_rect;
    let secondary = named(&tree, &secondary_fire.bind_id()).1.computed_rect;
    assert_eq!((row.width, row.height, primary.width, secondary.width), (184.0, 70.0, 122.0, 122.0));
    assert_eq!((primary.y - row.y, secondary.y - row.y), (24.0, 48.0));
    let override_bar = named(&tree, "Btn_BindSlot_0_8_1::ovr_bar").1;
    assert_eq!((override_bar.computed_rect.x - row.x, override_bar.computed_rect.width, override_bar.style.corner_radius), (2.0, 3.0, 0.0));
    assert!(named(&tree, &secondary_fire.bind_id()).1.accessible_label.as_deref().unwrap().contains("Cleared locally · Project default: J"));
    click(&tree, &mut state, &secondary_fire.bind_id(), Some(M::Left));
    assert!(physical(&mut state, InputEdge::Mouse { button: M::Left, pressed: false }, false, ModifierMask::NONE));
    let listening = render(&mut state, W);
    assert_geometry(&listening);
    let countdown = named(&listening, "Btn_BindSlot_0_8_1::countdown").1;
    assert_eq!((countdown.computed_rect.height, countdown.style.corner_radius), (2.0, 0.0));
    tap(&mut state, K::E);
    let tree = render(&mut state, W);
    let conflict_count = assert_geometry(&tree);
    let card = named(&tree, "InputConflictCard").1.computed_rect;
    assert_eq!(card.width, 184.0);
    assert!(card.y >= named(&tree, "InputActionRow_0_8").1.computed_rect.y + 70.0);
    let mut last = card.y;
    for id in ["Btn_ConflictSwap", "Btn_ConflictReplace", "Btn_ConflictCancel"] {
        let r = named(&tree, id).1.computed_rect;
        assert_eq!((r.width, r.height), (172.0, 22.0));
        assert!(r.y >= last);
        last = r.y + r.height;
    }
    assert_eq!(slot_value(&state, secondary_fire), InputBinding::UNBOUND);
    println!("IAB-12 width=200 usable=184 bind=122 row_offsets=0,24,48 override=3/r0 countdown=2/r0 conflict=184 buttons=172x22 centers={normal}/{normal},{conflict_count}/{conflict_count}");
}

#[test]
fn iab12_activation_edges_and_escape_focus() {
    for activation in [Some(K::Enter), Some(K::Space), None] {
        let mut state = editable();
        let tree = open_slot(&mut state, JUMP);
        let initial = slot_value(&state, JUMP);
        if let Some(key) = activation {
            click(&tree, &mut state, "Btn_CopyActionId_0_4", None);
            tap(&mut state, K::Tab);
            assert_eq!(state.focus_id(), Some(JUMP.bind_id().as_str()));
            assert!(edge(&mut state, key, true));
            assert!(physical(&mut state, InputEdge::Key { key, pressed: true }, true, ModifierMask::NONE));
            assert!(edge(&mut state, key, false));
        } else {
            click(&tree, &mut state, &JUMP.bind_id(), Some(M::Left));
            for pressed in [true, false] { assert!(physical(&mut state, InputEdge::Mouse { button: M::Left, pressed }, false, ModifierMask::NONE)); }
        }
        assert!(state.is_listening());
        assert_eq!(slot_value(&state, JUMP), initial);
        tap(&mut state, K::Escape);
        assert_eq!(state.focus_id(), Some(JUMP.bind_id().as_str()));
        let tree = render(&mut state, W);
        click(&tree, &mut state, &JUMP.bind_id(), None);
        // J is already in the project's Gameplay map; use the same target on the UI map below.
        tap(&mut state, K::J);
        assert_eq!(state.conflict.as_ref().unwrap().binding, InputBinding::new(InputTrigger::Key(K::J)));
        assert_eq!(slot_value(&state, JUMP), initial);
        let tree = render(&mut state, W);
        click(&tree, &mut state, "Btn_ConflictCancel", None);
        assert_eq!(state.focus_id(), Some(JUMP.bind_id().as_str()));
    }
    for activation in [Some(K::Enter), Some(K::Space), None] {
        let mut state = editable();
        state.map = 1;
        let slot = Slot { map: 1, action: 0, index: 1 };
        let tree = open_slot(&mut state, slot);
        if let Some(key) = activation {
            click(&tree, &mut state, "Btn_SlotDropdown_1_0_0", None);
            tap(&mut state, K::Escape);
            tap(&mut state, K::Tab);
            tap(&mut state, K::Tab);
            assert_eq!(state.focus_id(), Some(slot.bind_id().as_str()));
            tap(&mut state, key);
        } else {
            click(&tree, &mut state, &slot.bind_id(), Some(M::Left));
            assert!(physical(&mut state, InputEdge::Mouse { button: M::Left, pressed: false }, false, ModifierMask::NONE));
        }
        assert_eq!(slot_value(&state, slot).trigger, InputTrigger::Key(K::P));
        tap(&mut state, K::J);
        assert_eq!(slot_value(&state, slot).trigger, InputTrigger::Key(K::J));
        assert_eq!(state.focus_id(), Some(slot.bind_id().as_str()));
    }
    let mut state = editable();
    let tree = open_slot(&mut state, JUMP);
    click(&tree, &mut state, "Btn_SlotDropdown_0_4_0", None);
    render(&mut state, W);
    assert!(state.text_input("Key(E)"));
    let tree = render(&mut state, W);
    let popup = named(&tree, "InputTriggerPickerPopup").1.computed_rect;
    assert_eq!(popup.width, 192.0);
    assert!(popup.x >= 0.0 && popup.x + popup.width <= W);
    let option = picker::options("Key(E)").pop().unwrap();
    click(&tree, &mut state, &format!("Btn_TriggerOption_{}", option.index), None);
    assert_eq!(state.layer(), Layer::Conflict);
    render(&mut state, W);
    tap(&mut state, K::Escape);
    assert_eq!(state.layer(), Layer::Picker);
    assert_eq!(state.focus_id(), Some(JUMP.bind_id().as_str()));
    render(&mut state, W);
    tap(&mut state, K::Escape);
    assert_eq!(state.layer(), Layer::Main);
    assert_eq!(state.focus_id(), Some(JUMP.bind_id().as_str()));
    tap(&mut state, K::Escape);
    assert_eq!(state.drain_commands().last(), Some(PanelCommand::Close));
    println!("IAB-12 activation=Enter,Space,MouseLeft down/up swallowed; J accepted; Escape=listen,conflict,picker,close");
}

#[test]
fn capture_modifier_and_all_mouse_buttons() {
    for trigger in [InputTrigger::Key(K::ShiftLeft), InputTrigger::Mouse(M::Left), InputTrigger::Mouse(M::Right), InputTrigger::Mouse(M::Middle), InputTrigger::Mouse(M::Back), InputTrigger::Mouse(M::Forward)] {
        let mut state = editable();
        state.map = 1;
        let slot = Slot { map: 1, action: 0, index: 1 };
        let tree = open_slot(&mut state, slot);
        click(&tree, &mut state, &slot.bind_id(), None);
        for pressed in [true, false] {
            let mut mods = ModifierMask::NONE;
            let input = match trigger {
                InputTrigger::Key(key) => { mods.shift = pressed; InputEdge::Key { key, pressed } }
                InputTrigger::Mouse(button) => InputEdge::Mouse { button, pressed },
                InputTrigger::Unbound => unreachable!(),
            };
            assert!(physical(&mut state, input, false, mods));
            if pressed && trigger.is_modifier() { assert!(state.is_listening()); }
        }
        assert_eq!(slot_value(&state, slot), InputBinding::new(trigger));
    }
}

#[test]
fn click_on_release_enters_capture_and_applies_conflict_policy() {
    let mut state = editable();
    open_slot(&mut state, JUMP);
    assert!(!pointer_control(&mut state, &JUMP.bind_id(), M::Left, true));
    assert!(pointer_control(&mut state, &JUMP.bind_id(), M::Left, false));
    assert!(state.is_listening());
    tap(&mut state, K::E);
    let tree = render(&mut state, W);
    click(&tree, &mut state, "Btn_ConflictSwap", None);
    assert_eq!(slot_value(&state, JUMP).trigger, InputTrigger::Key(K::E));
    assert_eq!(state.asset().action("Gameplay/Interact").unwrap().bindings[0].trigger, InputTrigger::Key(K::Space));
    assert_eq!(state.focus_id(), Some(JUMP.bind_id().as_str()));
    tap(&mut state, K::Enter);
    tap(&mut state, K::Space);
    let tree = render(&mut state, W);
    click(&tree, &mut state, "Btn_ConflictReplace", None);
    assert_eq!(slot_value(&state, JUMP).trigger, InputTrigger::Key(K::Space));
    assert_eq!(state.asset().action("Gameplay/Interact").unwrap().bindings[0], InputBinding::UNBOUND);
}

#[test]
fn draft_close_guard_and_runtime_reset_commands() {
    let mut state = editable();
    state.map = 1;
    let slot = Slot { map: 1, action: 0, index: 1 };
    let tree = open_slot(&mut state, slot);
    click(&tree, &mut state, &slot.bind_id(), None);
    tap(&mut state, K::J);
    tap(&mut state, K::Escape);
    let tree = render(&mut state, W);
    click(&tree, &mut state, "Btn_CloseCancel", None);
    assert_eq!(state.focus_id(), Some(slot.bind_id().as_str()));
    assert!(state.is_dirty());
    let mut runtime = snapshot();
    runtime.bind_action("UI/Pause", 1, InputBinding::UNBOUND, ConflictPolicy::Reject).unwrap();
    state.set_runtime(Some(&runtime), true);
    let tree = open_slot(&mut state, slot);
    assert!(tree.iter().all(|(_, node)| node.name != "Btn_InputSave" && node.name != "Btn_InputAddMap"));
    for pressed in [true, false] {
        assert!(physical(&mut state, InputEdge::Key { key: K::Z, pressed }, false, ModifierMask { ctrl: true, ..ModifierMask::NONE }));
    }
    click(&tree, &mut state, "Btn_ResetSlot_1_0_1", None);
    assert_eq!(slot_value(&state, slot).trigger, InputTrigger::Key(K::P));
    let tree = render(&mut state, W);
    click(&tree, &mut state, "Btn_ResetAllDefaults", None);
    let tree = render(&mut state, W);
    click(&tree, &mut state, "Btn_ConfirmReset", None);
    let mut evaluator = ActionEvaluator::new(runtime);
    let results: Vec<_> = state.drain_commands().filter_map(|command| match command { PanelCommand::Runtime(command) => Some(command), _ => None }).collect();
    assert_eq!(results, [RuntimeCommand::ResetSlot { action: "UI/Pause".into(), slot: 1 }, RuntimeCommand::ResetAll, RuntimeCommand::Save]);
    for command in results { command.apply(&mut evaluator, None).unwrap(); }
    assert!(evaluator.bindings().overrides().overrides.is_empty());
    state.set_runtime(None, false);
    assert_eq!(slot_value(&state, slot).trigger, InputTrigger::Key(K::J));
}

#[test]
fn responsive_layout_and_reserved_key_badge() {
    let mut state = editable();
    let reserved = InputBinding { trigger: InputTrigger::Key(K::P), modifiers: ModifierMask { ctrl: true, ..ModifierMask::NONE } };
    state.draft.bind(Slot { map: 0, action: 0, index: 1 }, reserved, ConflictPolicy::Reject).unwrap();
    for width in [200.0, 319.0, 320.0, 559.0, 560.0, 720.0] {
        let tree = render(&mut state, width);
        assert_geometry(&tree);
        let row = named(&tree, "InputActionRow_0_0").1.computed_rect;
        let expected = if width < 320.0 { 70.0 } else if width < 560.0 { 46.0 } else { 22.0 };
        assert_eq!(row.height, expected);
        assert!(named(&tree, "Btn_BindSlot_0_0_1").1.accessible_label.as_deref().unwrap().contains("Editor Host Key"));
        named(&tree, "Btn_BindSlot_0_0_1::host_key");
    }
}
