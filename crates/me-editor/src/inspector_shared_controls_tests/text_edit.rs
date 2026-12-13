use super::*;
use crate::inspector_2d::text_edit::{INITIAL, TEST_PASTE};
use crate::inspector_panel::script_console::TEST_CLIPBOARD_WRITE;
use crate::state::FocusedInput;
use me_scene::{CanvasBindingSlot, InputContentType, InputLineType, UiInputField, UiText};

const SOURCE: &str = "CanvasEdit_UiText";
const CTRL: ModifiersState = ModifiersState::CONTROL;
const SHIFT: ModifiersState = ModifiersState::SHIFT;

fn source(text: &str) -> Probe {
    let mut p = Probe::new(200.0, "Header_TitleText", Some(CANVAS));
    p.app.world.get_mut::<UiText>(p.entity).unwrap().text = text.into();
    p.click(SOURCE);
    p
}

fn input_field() -> Probe {
    let mut p = Probe::new(368.0, "Header_TitleText", Some(CANVAS));
    assert!(crate::control_actions::handle_unity_command("Menu_CreateUiInputField", &mut p.state, &mut p.app, None));
    p.entity = p.state.selected.unwrap();
    p
}

fn visible(tree: &UiTree, id: &str) {
    let view = rect(tree, &format!("{id}::viewport"));
    let caret = rect(tree, &format!("{id}::caret"));
    assert!(view.contains(caret.x, caret.y) && view.contains(caret.x + caret.width, bottom(caret)), "{view:?}, {caret:?}");
}

#[test]
fn inspector_text_ime_selection_clipboard_and_one_history_entry() {
    let mut p = source("水ab火");
    let before = p.history();
    p.tap(KeyCode::Home);
    p.tap(KeyCode::ArrowRight);
    p.key(KeyCode::ArrowRight, SHIFT, None);
    p.key(KeyCode::ArrowRight, SHIFT, None);
    let tree = p.tree();
    visible(&tree, SOURCE);
    assert!(rect(&tree, "CanvasEdit_UiText::selection").width > 1.0);
    TEST_CLIPBOARD_WRITE.set(Some(|s| s == "ab"));
    p.key(KeyCode::KeyC, CTRL, None);
    assert_eq!(p.state.clipboard_text, "ab");
    TEST_CLIPBOARD_WRITE.set(Some(|_| false));
    p.key(KeyCode::KeyX, CTRL, None);
    assert_eq!(p.state.numeric_draft, "水ab火");
    TEST_CLIPBOARD_WRITE.set(Some(|s| s == "ab"));
    p.key(KeyCode::KeyX, CTRL, None);
    TEST_CLIPBOARD_WRITE.set(None);
    assert_eq!(p.state.numeric_draft, "水火");
    TEST_PASTE.set(Some("汉\r\n🚀"));
    p.key(KeyCode::KeyV, CTRL, None);
    TEST_PASTE.set(None);
    assert_eq!(p.state.numeric_draft, "水汉\n🚀火");
    p.tap(KeyCode::Backspace);
    p.key(KeyCode::ArrowRight, SHIFT, None);
    p.state.ime_preedit = "한".into();
    p.tap(KeyCode::Enter);
    let tree = p.tree();
    assert!(rect(&tree, "CanvasEdit_UiText::preedit").width > 0.0);
    assert_eq!(p.state.numeric_draft, "水汉\n火");
    p.input.handle_ime_commit("한", &mut p.state);
    p.tap(KeyCode::Home);
    p.tap(KeyCode::Delete);
    p.key(KeyCode::KeyN, ModifiersState::empty(), Some("雪"));
    assert_eq!(p.state.numeric_draft, "水汉\n雪");
    assert_eq!(p.history(), before);
    p.tap(KeyCode::Enter);
    assert_eq!(p.app.world.get::<UiText>(p.entity).unwrap().text, "水汉\n雪");
    assert_eq!(p.history().0, before.0 + 1);
    p.state.undo(&mut p.app).unwrap();
    assert_eq!(p.app.world.get::<UiText>(p.entity).unwrap().text, "水ab火");
}

#[test]
fn inspector_text_drag_hit_uses_shaped_mixed_width_glyphs_and_blur_commits() {
    let mut p = source("Wi中\n冰z");
    p.key(KeyCode::Home, CTRL, None);
    p.tap(KeyCode::ArrowRight);
    let start = rect(&p.tree(), "CanvasEdit_UiText::caret");
    p.key(KeyCode::End, CTRL, None);
    p.tap(KeyCode::ArrowLeft);
    let tree = p.tree();
    let end = rect(&tree, "CanvasEdit_UiText::caret");
    assert!(end.y > start.y);
    p.input.cursor_px = [start.x, center(start)[1]];
    p.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut p.state, &mut p.app, None);
    p.input.handle_cursor_moved(end.x, center(end)[1], Some(&tree), &mut p.state, &mut p.app);
    p.input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut p.state, &mut p.app, None);
    let selected = p.tree();
    assert_eq!(selected.iter().filter(|(_, n)| n.name == "CanvasEdit_UiText::selection").count(), 2);
    p.input.handle_ime_commit("替", &mut p.state);
    assert_eq!(p.state.numeric_draft, "W替z");
    p.key(KeyCode::Enter, SHIFT, None);
    assert_eq!(p.state.numeric_draft, "W替\nz");
    let depth = p.history().0;
    p.click("CanvasEdit_UiFontSize");
    assert_eq!(p.app.world.get::<UiText>(p.entity).unwrap().text, "W替\nz");
    assert_eq!(p.history().0, depth + 1);
    assert_eq!(p.state.numeric_field.as_deref(), Some("UiFontSize"));
    p.replace_number("27");
    p.tap(KeyCode::Enter);
    assert_eq!(p.app.world.get::<UiText>(p.entity).unwrap().font_size, 27.0);
}

#[test]
fn inspector_text_long_source_scroll_cancel_and_stale_target_protection() {
    let mut p = source("unchanged");
    let before = p.history();
    p.key(KeyCode::KeyA, CTRL, None);
    let long = "中A\n".repeat(1400);
    p.input.handle_ime_commit(&long, &mut p.state);
    assert_eq!(p.state.numeric_draft, long);
    visible(&p.tree(), SOURCE);
    p.key(KeyCode::Home, CTRL, None);
    visible(&p.tree(), SOURCE);
    p.tap(KeyCode::Escape);
    assert_eq!(p.history(), before);
    assert_eq!(p.app.world.get::<UiText>(p.entity).unwrap().text, "unchanged");
    p.click(SOURCE);
    p.replace_number("草稿");
    p.app.world.get_mut::<UiText>(p.entity).unwrap().text = "external".into();
    p.tap(KeyCode::Enter);
    assert_eq!(p.state.focused_input, FocusedInput::InspectorCanvas);
    assert_eq!(p.state.numeric_draft, "草稿");
    p.tap(KeyCode::Escape);
    assert_eq!(p.app.world.get::<UiText>(p.entity).unwrap().text, "external");
}

#[test]
fn inspector_initial_value_validation_multiline_child_sync_and_undo() {
    let mut p = input_field();
    let label = CanvasBindingSlot::InputText.resolve(&p.app.world, p.entity).unwrap();
    {
        let mut field = p.app.world.get_mut::<UiInputField>(p.entity).unwrap();
        field.line_type = InputLineType::MultiLineSubmit;
        field.character_limit = 5;
    }
    let depth = p.history().0;
    p.click(INITIAL);
    p.input.handle_ime_commit("甲乙", &mut p.state);
    p.tap(KeyCode::ArrowLeft);
    p.key(KeyCode::Enter, SHIFT, None);
    p.input.handle_ime_commit("あ한X", &mut p.state);
    assert_eq!(p.state.numeric_draft, "甲\nあ한乙");
    let tree = p.tree();
    visible(&tree, INITIAL);
    assert!(matches!(&node(&tree, "Lbl_InputCharCounter").kind, WidgetKind::Label {text, ..} if text.contains("5 / 5")));
    p.tap(KeyCode::NumpadEnter);
    assert_eq!(p.app.world.get::<UiInputField>(p.entity).unwrap().text, "甲\nあ한乙");
    assert_eq!(p.app.world.get::<UiText>(label).unwrap().text, "甲\nあ한乙");
    assert_eq!(p.history().0, depth + 1);
    p.state.undo(&mut p.app).unwrap();
    assert!(p.app.world.get::<UiInputField>(p.entity).unwrap().text.is_empty());
    assert!(p.app.world.get::<UiText>(label).unwrap().text.is_empty());
}

#[test]
fn initial_value_rejected_input_preserves_selection_and_password_never_copies() {
    let mut p = input_field();
    p.app.world.get_mut::<UiInputField>(p.entity).unwrap().content_type = InputContentType::IntegerNumber;
    p.click(INITIAL);
    p.replace_number("-12");
    p.key(KeyCode::KeyA, CTRL, None);
    p.input.handle_ime_commit("invalid", &mut p.state);
    p.key(KeyCode::Enter, SHIFT, None);
    assert_eq!(p.state.numeric_draft, "-12");
    assert!(rect(&p.tree(), "Input_FieldInitialText::selection").width > 0.0);
    p.input.handle_ime_commit("35", &mut p.state);
    assert_eq!(p.state.numeric_draft, "35");
    p.tap(KeyCode::Escape);
    p.app.world.get_mut::<UiInputField>(p.entity).unwrap().content_type = InputContentType::Password;
    p.click(INITIAL);
    let secret = "密码".repeat(80);
    p.input.handle_ime_commit(&secret, &mut p.state);
    let tree = p.tree();
    visible(&tree, INITIAL);
    assert!(matches!(&node(&tree, "Input_FieldInitialText::Draft").kind, WidgetKind::TextInput { value, .. } if value == &"•".repeat(160)));
    p.key(KeyCode::KeyA, CTRL, None);
    TEST_CLIPBOARD_WRITE.set(Some(|_| panic!("password copied")));
    p.key(KeyCode::KeyC, CTRL, None);
    p.key(KeyCode::KeyX, CTRL, None);
    TEST_CLIPBOARD_WRITE.set(None);
    assert_eq!(p.state.numeric_draft, secret);
    p.input.handle_window_focus_lost(&mut p.state, &mut p.app);
    assert_eq!(p.app.world.get::<UiInputField>(p.entity).unwrap().text, secret);
}
