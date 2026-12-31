use super::*;

const FADE_WIDTH_0: &str = "LodGroup_FadeWidth_0";
const FADE_WIDTH_1: &str = "LodGroup_FadeWidth_1";

fn label_text(tree: &UiTree, id: &str) -> Option<String> {
    let target = format!("{id}::lbl");
    tree.iter().find_map(|(_, node)| match (&node.name, &node.kind) {
        (name, WidgetKind::Label { text, .. }) if name == &target => Some(text.clone()),
        _ => None,
    })
}

#[test]
fn lod_fade_mode_single_toggle_and_width_enable_round_trip_with_history() {
    let mut e = Editor::new();
    let tree = e.tree();
    assert_eq!(label_text(&tree, FADE_MODE).as_deref(), Some("None"));
    assert!(find_rect(&tree, FADE_WIDTH_0).is_none());
    assert!(find_rect(&tree, &format!("{FADE_WIDTH_0}::disabled")).is_some());

    e.click(FADE_MODE);
    assert_eq!(e.group().fade_mode, LodFadeMode::CrossFade);
    assert_eq!(e.undo_count(), 1);
    assert!(e.state.scene_dirty);

    let tree = e.tree();
    assert_eq!(label_text(&tree, FADE_MODE).as_deref(), Some("CrossFade"));
    assert!(find_rect(&tree, FADE_WIDTH_0).is_some());
    assert_eq!(label_text(&tree, FADE_WIDTH_0).as_deref(), Some("0"));

    e.click(FADE_MODE);
    assert_eq!(e.group().fade_mode, LodFadeMode::None);
    assert_eq!(e.undo_count(), 2);

    e.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(e.group().fade_mode, LodFadeMode::CrossFade);
    assert_eq!(e.undo_count(), 1);
    e.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(e.group().fade_mode, LodFadeMode::None);
    assert_eq!(e.undo_count(), 0);
    e.key(KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(e.group().fade_mode, LodFadeMode::CrossFade);
    assert_eq!(e.undo_count(), 1);
}

#[test]
fn lod_fade_width_accepts_percent_bounds_and_commits_via_enter_or_tab() {
    let mut e = Editor::new();
    e.click(FADE_MODE);
    assert_eq!(e.group().fade_mode, LodFadeMode::CrossFade);

    e.click(FADE_WIDTH_0);
    e.type_text("25");
    e.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(e.group().levels[0].fade_transition_width, 0.25);
    assert_eq!(e.undo_count(), 2);
    assert_eq!(label_text(&e.tree(), FADE_WIDTH_0).as_deref(), Some("25"));

    e.click(FADE_WIDTH_0);
    e.type_text("100");
    e.key(KeyCode::Tab, ModifiersState::empty());
    assert_eq!(e.group().levels[0].fade_transition_width, 1.0);
    assert_eq!(e.undo_count(), 3);

    e.click(FADE_WIDTH_0);
    e.type_text("12.5");
    e.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(e.group().levels[0].fade_transition_width, 0.125);
    assert_eq!(e.undo_count(), 4);

    e.click(FADE_WIDTH_0);
    e.type_text("-0");
    e.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(e.group().levels[0].fade_transition_width.to_bits(), 0.0_f32.to_bits());

    e.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(e.group().levels[0].fade_transition_width, 0.125);
    e.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(e.group().levels[0].fade_transition_width, 1.0);
    e.key(KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(e.group().levels[0].fade_transition_width, 0.125);
}

#[test]
fn lod_fade_width_rejects_out_of_range_and_blocks_mode_toggle_on_invalid_blur() {
    let mut e = Editor::new();
    e.click(FADE_MODE);
    assert_eq!(e.group().fade_mode, LodFadeMode::CrossFade);

    for bad in ["-1", "100.5", "NaN", "inf"] {
        e.click(FADE_WIDTH_0);
        e.type_text(bad);
        e.key(KeyCode::Enter, ModifiersState::empty());
        assert_eq!(e.state.lod_inspector.error.as_ref().unwrap().0, FADE_WIDTH_0, "bad={bad}");
        assert!(e.tree().iter().any(|(_, node)| node.name.starts_with("LodGroup_FadeWidth_0::error")));
        assert_eq!(e.group().levels[0].fade_transition_width, 0.0);
        assert_eq!(e.undo_count(), 1);
    }

    e.click(FADE_WIDTH_0);
    e.type_text("150");
    e.click(FADE_MODE);
    assert_eq!(e.state.lod_inspector.error.as_ref().unwrap().0, FADE_WIDTH_0);
    assert_eq!(e.group().fade_mode, LodFadeMode::CrossFade, "invalid blur must not also toggle Fade Mode");
    assert_eq!(e.group().levels[0].fade_transition_width, 0.0);
    assert_eq!(e.undo_count(), 1);
}

#[test]
fn lod_fade_mode_and_width_multiedit_unify_mixed_state_atomically() {
    let (mut e, peer) = shared_editor();
    e.app.world.get_mut::<LodGroup>(peer).unwrap().fade_mode = LodFadeMode::CrossFade;
    e.app.world.get_mut::<LodGroup>(peer).unwrap().levels[0].fade_transition_width = 0.2;

    let tree = e.tree();
    assert_eq!(label_text(&tree, FADE_MODE).as_deref(), Some("Mixed"));
    assert!(find_rect(&tree, FADE_WIDTH_0).is_some());
    assert_eq!(label_text(&tree, FADE_WIDTH_0).as_deref(), Some("—"));
    assert_eq!(label_text(&tree, FADE_WIDTH_1).as_deref(), Some("0"));

    e.click(FADE_MODE);
    assert_eq!(e.group().fade_mode, LodFadeMode::CrossFade);
    assert_eq!(e.app.world.get::<LodGroup>(peer).unwrap().fade_mode, LodFadeMode::CrossFade);
    assert_eq!(e.undo_count(), 1);
    assert_eq!(label_text(&e.tree(), FADE_MODE).as_deref(), Some("CrossFade"));

    e.click(FADE_WIDTH_0);
    e.type_text("35");
    e.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(e.group().levels[0].fade_transition_width, 0.35);
    assert_eq!(e.app.world.get::<LodGroup>(peer).unwrap().levels[0].fade_transition_width, 0.35);
    assert_eq!(e.undo_count(), 2);

    e.click(FADE_MODE);
    assert_eq!(e.group().fade_mode, LodFadeMode::None);
    assert_eq!(e.app.world.get::<LodGroup>(peer).unwrap().fade_mode, LodFadeMode::None);
    assert_eq!(e.undo_count(), 3);

    e.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    e.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    e.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(e.group().fade_mode, LodFadeMode::None);
    assert_eq!(e.group().levels[0].fade_transition_width, 0.0);
    assert_eq!(e.app.world.get::<LodGroup>(peer).unwrap().fade_mode, LodFadeMode::CrossFade);
    assert_eq!(e.app.world.get::<LodGroup>(peer).unwrap().levels[0].fade_transition_width, 0.2);

    e.key(KeyCode::KeyY, ModifiersState::CONTROL);
    e.key(KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(e.group().fade_mode, LodFadeMode::CrossFade);
    assert_eq!(e.group().levels[0].fade_transition_width, 0.35);
    assert_eq!(e.app.world.get::<LodGroup>(peer).unwrap().levels[0].fade_transition_width, 0.35);
}

#[test]
fn lod_same_group_detects_fade_mode_and_width_changes() {
    let base = LodGroup::default();
    let mut mode_changed = base.clone();
    mode_changed.fade_mode = LodFadeMode::CrossFade;
    assert!(!same_group(&base, &mode_changed));

    let mut width_changed = base.clone();
    width_changed.levels[0].fade_transition_width = 0.25;
    assert!(!same_group(&base, &width_changed));

    let mut nan_group = base.clone();
    nan_group.levels[0].fade_transition_width = f32::NAN;
    assert!(!same_group(&base, &nan_group));
}

#[test]
fn lod_fade_mode_respects_read_only_and_stale_layout() {
    let mut e = Editor::new();
    e.state.is_playing = true;
    assert!(find_rect(&e.tree(), FADE_MODE).is_none());
    e.state.is_playing = false;

    let _tree = e.tree();
    e.app.world.get_mut::<LodGroup>(e.owner).unwrap().fade_mode = LodFadeMode::CrossFade;
    e.input.cursor_px = {
        let r = find_rect(&_tree, FADE_MODE).unwrap();
        [r.x + r.width * 0.5, r.y + r.height * 0.5]
    };
    for event in [ElementState::Pressed, ElementState::Released] {
        e.input.handle_mouse_button(MouseButton::Left, event, &_tree, &mut e.state, &mut e.app, None);
    }
    assert_eq!(e.group().fade_mode, LodFadeMode::CrossFade);
    assert_eq!(e.undo_count(), 0);
}
