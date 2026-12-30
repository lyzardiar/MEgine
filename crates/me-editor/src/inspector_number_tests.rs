use super::*;

#[test]
fn number_draft_edits_and_clipboard_stay_local_until_commit() {
    use crate::{inspector_2d::text_edit::TEST_PASTE, inspector_panel::script_console::TEST_CLIPBOARD_WRITE};
    use KeyCode::*;
    let mut p = Probe::empty(320.0);
    let (ctrl, shift) = (ModifiersState::CONTROL, ModifiersState::SHIFT);
    let history = p.history();
    p.click("Scrub_Pos_X");
    p.key(Digit1, ModifiersState::empty(), Some("123"));
    p.tap(ArrowLeft);
    p.key(Digit9, ModifiersState::empty(), Some("9"));
    assert_eq!(p.state.numeric_draft, "1293");
    assert_eq!(crate::name_edit::display(&p.state).caret, 3);
    p.key(KeyZ, ctrl, None);
    assert_eq!(p.state.numeric_draft, "123");
    assert_eq!(crate::name_edit::display(&p.state).caret, 2);
    p.key(KeyZ, ctrl | shift, None);
    p.key(ArrowLeft, shift, None);
    assert_eq!(crate::name_edit::display(&p.state).selection, 2..3);
    TEST_CLIPBOARD_WRITE.set(Some(|_| false));
    p.key(KeyX, ctrl, None);
    TEST_CLIPBOARD_WRITE.set(None);
    assert_eq!(p.state.numeric_draft, "1293");
    TEST_CLIPBOARD_WRITE.set(Some(|text| text == "9"));
    p.key(KeyC, ctrl, None);
    assert_eq!(p.state.numeric_draft, "1293");
    p.key(KeyX, ctrl, None);
    TEST_CLIPBOARD_WRITE.set(None);
    assert_eq!(p.state.numeric_draft, "123");
    assert!(p.state.copied_entity.is_none());
    TEST_PASTE.set(Some("9"));
    p.key(KeyV, ctrl, None);
    TEST_PASTE.set(None);
    assert_eq!(p.state.numeric_draft, "1293");
    p.key(KeyZ, ctrl, None);
    p.key(KeyY, ctrl, None);
    assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
    assert_eq!(p.history(), history);
    p.tap(Enter);
    assert_eq!(p.transform(p.entity).translation[0], 1293.0);
    assert_eq!(p.history(), (history.0 + 1, 0));
    p.click("Scrub_Pos_X");
    p.key(KeyZ, ctrl, None);
    assert_eq!(p.state.numeric_draft, "1293");
    p.replace_number("+=2");
    p.tap(Tab);
    assert_eq!(p.transform(p.entity).translation[0], 1295.0);
    assert_eq!(p.state.numeric_field.as_deref(), Some("Pos_Y"));
    let y = p.state.numeric_draft.clone();
    p.key(KeyZ, ctrl, None);
    assert_eq!(p.state.numeric_draft, y);
    p.replace_number("13");
    p.tap(Escape);
    assert_eq!(p.transform(p.entity).translation, [1295.0, 0.0, 0.0]);
    assert_eq!(p.history(), (history.0 + 2, 0));
    p.key(KeyZ, ctrl, None);
    assert_eq!(p.transform(p.entity).translation[0], 1293.0);
}

#[test]
fn number_draft_preserves_invalid_operands_and_graphemes_during_ime() {
    use crate::inspector_2d::text_edit::TEST_PASTE;
    use KeyCode::*;
    let mut p = Probe::empty(320.0);
    let history = p.history();
    p.click("Scrub_Pos_X");
    TEST_PASTE.set(Some("*=2x3"));
    p.key(KeyV, ModifiersState::CONTROL, None);
    TEST_PASTE.set(None);
    p.tap(Enter);
    assert_eq!(p.state.numeric_field.as_deref(), Some("Pos_X"));
    assert_eq!(p.state.numeric_draft, "*=2x3");
    p.replace_number("1e\u{301}👩‍💻2");
    p.tap(ArrowLeft);
    p.tap(Backspace);
    assert_eq!(p.state.numeric_draft, "1e\u{301}2");
    p.tap(Home);
    p.tap(ArrowRight);
    p.tap(Delete);
    assert_eq!(p.state.numeric_draft, "12");
    p.key(End, ModifiersState::SHIFT, None);
    p.state.ime_preedit = "三".into();
    crate::name_edit::preedit_cursor(&mut p.state, Some((0, 0)));
    let display = crate::name_edit::display(&p.state);
    assert_eq!((display.text.as_str(), display.caret, display.preedit), ("1三", 1, 1..2));
    p.tap(Enter);
    p.tap(Escape);
    assert!(p.state.ime_preedit.is_empty());
    assert_eq!(p.state.numeric_draft, "12");
    p.state.ime_preedit = "三".into();
    p.input.handle_ime_commit("3", &mut p.state);
    assert_eq!(p.state.numeric_draft, "13");
    assert!(p.state.ime_preedit.is_empty());
    p.key(KeyZ, ModifiersState::CONTROL, None);
    assert_eq!(p.state.numeric_draft, "12");
    assert_eq!(crate::name_edit::display(&p.state).selection, 1..2);
    p.input.handle_ime_commit("5", &mut p.state);
    p.key(KeyY, ModifiersState::CONTROL, None);
    assert_eq!(p.state.numeric_draft, "15");
    p.tap(Escape);
    assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
    assert_eq!(p.history(), history);
}

#[test]
fn number_uv_reopen_starts_with_a_fresh_selection_and_history() {
    let mut p = Probe::empty(320.0);
    let mesh = MeshRenderer { uv_offset: [0.123456, 0.0], ..Default::default() };
    p.app.world.entity_mut(p.entity).insert(mesh);
    let history = p.history();
    p.click("Scrub_UvOff_X");
    p.input.handle_ime_commit("7", &mut p.state);
    assert_eq!(p.state.numeric_draft, "7");
    p.tap(KeyCode::Escape);
    p.click("Scrub_UvOff_X");
    p.key(KeyCode::KeyZ, ModifiersState::CONTROL, None);
    assert_eq!(p.state.numeric_draft, "0.123");
    assert_eq!(crate::name_edit::display(&p.state).selection, 0..5);
    p.input.handle_ime_commit("*=2", &mut p.state);
    p.tap(KeyCode::Enter);
    assert_eq!(p.mesh().uv_offset, [0.246912, 0.0]);
    assert_eq!(p.history(), (history.0 + 1, 0));
    p.undo();
    assert_eq!(p.mesh(), mesh);
}

#[test]
fn number_pointer_places_and_extends_selection_without_scrubbing() {
    let mut p = Probe::empty(320.0);
    let history = p.history();
    p.click("Scrub_Pos_X");
    p.replace_number("123");
    let tree = p.tree();
    let input = rect(&tree, "Scrub_Pos_X::inp");
    let at = |text: &str| [input.x + 6.0 + crate::kit::measure(text, 12.0, me_ui::FontKind::Sans), center(input)[1]];
    p.click_point(&tree, at("12"), "Scrub_Pos_X");
    assert_eq!(crate::name_edit::display(&p.state).caret, 2);
    p.input.modifiers = ModifiersState::SHIFT;
    p.click_point(&tree, at("1"), "Scrub_Pos_X");
    p.input.modifiers = ModifiersState::empty();
    assert_eq!(crate::name_edit::display(&p.state).selection, 1..2);
    let start = at("12");
    p.input.cursor_px = start;
    p.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut p.state, &mut p.app, None);
    p.drag(start, at("")[0] - start[0]);
    p.release();
    assert_eq!(crate::name_edit::display(&p.state).selection, 0..2);
    p.key(KeyCode::Digit9, ModifiersState::empty(), Some("9"));
    assert_eq!(p.state.numeric_draft, "93");
    assert_eq!(p.transform(p.entity), LocalTransform::IDENTITY);
    assert_eq!(p.history(), history);
    p.click("Scrub_Pos_Y");
    assert_eq!(p.transform(p.entity).translation[0], 93.0);
    assert_eq!(p.history(), (history.0 + 1, 0));
}

#[test]
fn canvas_alpha_cancel_does_not_replay_scene_history() {
    use crate::inspector_canvas_group_actions::{CHECKS, SLIDER};
    use me_scene::CanvasGroup;
    let mut p = Probe::empty(320.0);
    let canvas = p.object("Canvas");
    p.app.world.entity_mut(canvas).insert((crate::canvas_ops::stretch_rect(), me_scene::UiCanvas::default()));
    p.app.world.entity_mut(p.entity).insert((me_ecs::ParentEntity(canvas), me_scene::RectTransform::default(), CanvasGroup::default()));
    let group = |p: &Probe| *p.app.world.get::<CanvasGroup>(p.entity).unwrap();
    let initial = group(&p);
    let h = p.history().0;
    p.command(CHECKS[0]);
    let before = group(&p);
    assert_ne!(before, initial);
    p.command(CHECKS[1]);
    let after = group(&p);
    p.undo();
    let history = p.history();
    assert_eq!(history, (h + 1, 1));
    assert_eq!(group(&p), before);
    p.state.scene_dirty = false;
    for code in [KeyCode::KeyZ, KeyCode::KeyY] {
        let start = p.press(SLIDER);
        p.drag(start, -20.0);
        assert_ne!(group(&p).alpha, before.alpha);
        p.input.modifiers = ModifiersState::CONTROL;
        for (pressed, repeat) in [(true, false), (true, true), (true, true), (false, false)] {
            p.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat, text: None }, &mut p.state, &mut p.app, None);
            assert_eq!(group(&p), before);
            assert_eq!(p.history(), history);
        }
        p.drag(start, 10.0);
        assert_eq!(group(&p), before);
        p.key(KeyCode::KeyZ, ModifiersState::CONTROL, None);
        assert_eq!(p.history(), history);
        p.key(KeyCode::KeyY, ModifiersState::CONTROL, None);
        assert_eq!(p.history(), history);
        p.input.modifiers = ModifiersState::CONTROL;
        for (pressed, repeat) in [(true, false), (true, true), (false, false)] {
            if repeat { p.release(); }
            p.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat, text: None }, &mut p.state, &mut p.app, None);
        }
        p.input.modifiers = ModifiersState::empty();
        assert_eq!(group(&p), before);
        assert_eq!(p.history(), history);
        assert!(!p.state.scene_dirty);

        let start = p.press(SLIDER);
        p.drag(start, 10.0);
        assert_ne!(group(&p).alpha, before.alpha);
        let replay = if code == KeyCode::KeyZ { p.state.undo(&mut p.app) } else { p.state.redo(&mut p.app) };
        assert!(replay.is_none());
        p.release();
        assert_eq!(group(&p), before);
        assert_eq!(p.history(), history);
        assert!(!p.state.scene_dirty);
    }
    p.key(KeyCode::KeyY, ModifiersState::CONTROL, None);
    assert_eq!(group(&p), after);
    p.key(KeyCode::KeyZ, ModifiersState::CONTROL, None);
    assert_eq!(group(&p), before);
    let start = p.press(SLIDER);
    p.drag(start, 10.0);
    p.drag(start, -20.0);
    let edited = group(&p);
    assert_ne!(edited.alpha, before.alpha);
    assert_eq!(p.history(), history);
    p.release();
    assert_eq!(group(&p), edited);
    assert_eq!(p.history(), (h + 2, 0));
    p.undo();
    assert_eq!(group(&p), before);
    p.redo();
    assert_eq!(group(&p), edited);
}
