use super::*;
use me_scene::TransactionLog;
use std::{fs, path::Path};

#[test]
fn input_style_inspector_invalid_drag_undo_and_scene_reopen() {
    const BLINK: &str = "Input_FieldBlinkInterval";
    const WIDTH: &str = "Input_FieldCaretWidth";
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/docs-artifacts/E440")
        .join(me_project::unique_id().unwrap());
    fs::create_dir_all(root.join("assets")).unwrap();
    let root = root.canonicalize().unwrap();
    let path = root.join("assets/input-style.mscene.ron");
    let mut editor = Editor::new();
    editor.state.project_root = root.clone();
    editor.state.open_project_assets_dir(root.join("assets"));
    editor.command("Menu_CreateUiInputField");
    let input = editor.state.selected.unwrap();
    let style = |editor: &Editor| editor.app.world.get::<UiInputField>(input).unwrap().effective_edit_style();
    let history = |editor: &Editor| editor.app.world.resource::<TransactionLog>().undo_len();

    assert_eq!(style(&editor).caret_width, 2);
    editor.field(WIDTH, "4");
    assert_eq!(style(&editor).caret_width, 4);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(style(&editor).caret_width, 2);
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert_eq!(style(&editor).caret_width, 4);
    let width_style = style(&editor);
    let width_count = history(&editor);
    for invalid in ["0", "6", "-1", "1.5", "NaN", "4294967296"] {
        editor.field(WIDTH, invalid);
        assert_eq!(style(&editor), width_style, "invalid width {invalid} changed data");
        assert_eq!(history(&editor), width_count);
        editor.key(KeyCode::Escape, ModifiersState::empty());
    }
    editor.state.locked_entities.insert(input.to_bits());
    let locked_tree = editor.tree();
    assert!(locked_tree.iter().any(|(_, n)| n.name == WIDTH && matches!(n.kind, WidgetKind::Panel)));
    assert!(edit_field(&mut editor.state, &mut editor.app, input, WIDTH, "5"));
    assert_eq!(style(&editor), width_style);
    editor.state.locked_entities.remove(&input.to_bits());
    let parent = editor.app.world.get::<ParentEntity>(input).unwrap().0;
    editor.state.locked_entities.insert(parent.to_bits());
    assert!(!caret_width_editable(&editor.state, &editor.app.world, input));
    assert!(edit_field(&mut editor.state, &mut editor.app, input, WIDTH, "5"));
    assert_eq!(style(&editor), width_style);
    editor.state.locked_entities.remove(&parent.to_bits());
    editor.state.is_playing = true;
    let play_tree = editor.tree();
    assert!(play_tree.iter().any(|(_, n)| n.name == WIDTH && matches!(n.kind, WidgetKind::Panel)));
    assert!(edit_field(&mut editor.state, &mut editor.app, input, WIDTH, "5"));
    assert_eq!(style(&editor), width_style);
    assert_eq!(history(&editor), width_count);
    editor.state.is_playing = false;

    editor.field(BLINK, "120");
    assert_eq!(style(&editor).caret_blink_interval_ms, 120);
    let valid = style(&editor);
    let count = history(&editor);
    for invalid in ["-1", "5001", "NaN", "4294967296"] {
        editor.field(BLINK, invalid);
        assert_eq!(style(&editor), valid, "invalid interval {invalid} changed data");
        assert_eq!(history(&editor), count);
        editor.key(KeyCode::Escape, ModifiersState::empty());
    }

    // A scrub previews without adding history. Losing focus cancels it;
    // a completed scrub makes one undoable edit.
    editor.click(BLINK); // scroll the field into view
    editor.key(KeyCode::Escape, ModifiersState::empty());
    let tree = editor.tree();
    let point = center(find_rect(&tree, BLINK).unwrap());
    assert_eq!(hover_name(&tree, point[0], point[1]), BLINK);
    let press = |editor: &mut Editor| {
        editor.ctrl.handle_cursor_moved(point[0], point[1], Some(&tree), &mut editor.state, &mut editor.app);
        editor.ctrl.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut editor.state, &mut editor.app, None);
    };
    press(&mut editor);
    editor.ctrl.handle_cursor_moved(point[0] + 30.0, point[1], Some(&tree), &mut editor.state, &mut editor.app);
    assert_eq!(style(&editor).caret_blink_interval_ms, 220);
    assert_eq!(history(&editor), count);
    editor.ctrl.handle_window_focus_lost(&mut editor.state, &mut editor.app);
    assert_eq!(style(&editor), valid);
    assert_eq!(history(&editor), count);
    press(&mut editor);
    editor.ctrl.handle_cursor_moved(point[0] + 30.0, point[1], Some(&tree), &mut editor.state, &mut editor.app);
    editor.ctrl.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut editor.state, &mut editor.app, None);
    assert_eq!(style(&editor).caret_blink_interval_ms, 220);
    assert_eq!(history(&editor), count + 1);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(style(&editor), valid);
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert_eq!(style(&editor).caret_blink_interval_ms, 220);

    editor.click("Color_InputSelection");
    editor.click("ColorSwatch_4");
    let expected = style(&editor);
    assert_ne!(expected.selection_color, valid.selection_color);
    assert_eq!(expected.caret_color, valid.caret_color);
    assert_eq!(expected.caret_width, 4);
    assert_eq!(expected.caret_blink_interval_ms, 220);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(style(&editor).selection_color, valid.selection_color);
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert_eq!(style(&editor), expected);

    editor.state.close_menus();
    editor.state.active_scene_path = Some(path.clone());
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    assert!(!editor.state.scene_dirty, "save failed: {}", editor.state.status_message);
    assert!(path.is_file());
    editor.state.new_2d_scene(&mut editor.app);
    editor.state.open_scene_document(&path, &mut editor.app).unwrap();
    let reopened = editor.entity("InputField");
    assert_eq!(editor.app.world.get::<UiInputField>(reopened).unwrap().effective_edit_style(), expected);
    editor.select(reopened);
    assert!(find_rect(&editor.tree(), BLINK).is_some());
    assert!(find_rect(&editor.tree(), WIDTH).is_some());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn input_caret_width_scrub_clamps_and_rejects_a_newly_locked_owner() {
    const WIDTH: &str = "Input_FieldCaretWidth";
    let mut editor = Editor::new();
    editor.command("Menu_CreateUiInputField");
    let input = editor.state.selected.unwrap();
    let width = |editor: &Editor| editor.app.world.get::<UiInputField>(input).unwrap().effective_edit_style().caret_width;
    let history = |editor: &Editor| editor.app.world.resource::<TransactionLog>().undo_len();
    editor.click(WIDTH);
    editor.key(KeyCode::Escape, ModifiersState::empty());
    let tree = editor.tree();
    let point = center(find_rect(&tree, WIDTH).unwrap());
    assert_eq!(hover_name(&tree, point[0], point[1]), WIDTH);
    let press = |editor: &mut Editor| {
        editor.ctrl.handle_cursor_moved(point[0], point[1], Some(&tree), &mut editor.state, &mut editor.app);
        editor.ctrl.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut editor.state, &mut editor.app, None);
    };
    let base = history(&editor);
    press(&mut editor);
    editor.ctrl.handle_cursor_moved(point[0] + 90.0, point[1], Some(&tree), &mut editor.state, &mut editor.app);
    assert_eq!(width(&editor), 5);
    assert_eq!(history(&editor), base);
    editor.state.locked_entities.insert(input.to_bits());
    editor.ctrl.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut editor.state, &mut editor.app, None);
    assert_eq!(width(&editor), 2);
    assert_eq!(history(&editor), base);
    editor.state.locked_entities.remove(&input.to_bits());
    press(&mut editor);
    editor.ctrl.handle_cursor_moved(point[0] - 90.0, point[1], Some(&tree), &mut editor.state, &mut editor.app);
    editor.ctrl.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut editor.state, &mut editor.app, None);
    assert_eq!(width(&editor), 1);
    assert_eq!(history(&editor), base + 1);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(width(&editor), 2);
    assert!(editor.state.redo(&mut editor.app).is_some());
    assert_eq!(width(&editor), 1);
}
