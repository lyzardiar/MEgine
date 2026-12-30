use super::*;
use crate::{insp_widgets::number_text, keyboard::EditorKeyInput, name_edit, state::FocusedInput, workspace::find_rect};
use me_app::App;
use me_ui::FlexDir;
use winit::keyboard::{KeyCode, ModifiersState};

fn row() -> (UiTree, UiNodeId) {
    let mut tree = UiTree::new();
    let root = tree.spawn("Row", WidgetKind::Panel, UiStyle { direction: FlexDir::Row, ..Default::default() });
    tree.set_root(root);
    (tree, root)
}

fn layout_row(tree: &mut UiTree, root: UiNodeId, width: f32) {
    // An auto-sized flex row collapses to its gaps when every axis starts at zero width.
    tree.get_mut(root).unwrap().style.width = Some(width);
    tree.compute_layout(width, 30.0);
    assert_eq!(tree.get(root).unwrap().computed_rect.width, width);
}

fn value(tree: &UiTree, name: &str) -> String {
    let node = tree.iter().find(|(_, node)| node.name == name).unwrap().1;
    let WidgetKind::TextInput { value, focused: false, ime_preedit, .. } = &node.kind else { panic!("expected a composed text input") };
    assert!(ime_preedit.is_empty());
    value.clone()
}

#[test]
fn integer_draws_partial_selection_and_in_place_composition() {
    let mut state = EditorState::default();
    name_edit::begin_number(&mut state, "CtrlInt_3_Val", "1234".into(), false);
    let mut app = App::new();
    let left = EditorKeyInput { code: Some(KeyCode::ArrowLeft), pressed: true, repeat: false, text: None };
    assert!(name_edit::number_key(&mut state, &mut app, left, ModifiersState::empty()));
    assert!(name_edit::number_key(&mut state, &mut app, left, ModifiersState::SHIFT));

    let (mut tree, root) = row();
    number_text(&mut tree, &state, root, "Scrub_CtrlInt_3_Val", "1234".into(), false, None);
    layout_row(&mut tree, root, 180.0);
    let selection = find_rect(&tree, "Scrub_CtrlInt_3_Val::selection").unwrap();
    let caret = find_rect(&tree, "Scrub_CtrlInt_3_Val::caret").unwrap();
    assert!(selection.width > 0.0 && (selection.x - caret.x).abs() < 1.0);

    state.ime_preedit = "56".into();
    name_edit::preedit_cursor(&mut state, Some((1, 1)));
    let (mut tree, root) = row();
    number_text(&mut tree, &state, root, "Scrub_CtrlInt_3_Val", "1234".into(), false, None);
    layout_row(&mut tree, root, 180.0);
    assert_eq!(value(&tree, "Scrub_CtrlInt_3_Val::input"), "12564");
    assert_eq!(state.numeric_draft, "1234");
    assert!(find_rect(&tree, "Scrub_CtrlInt_3_Val::selection").is_none());
    let underline = find_rect(&tree, "Scrub_CtrlInt_3_Val::preedit").unwrap();
    let caret = find_rect(&tree, "Scrub_CtrlInt_3_Val::caret").unwrap();
    assert!(underline.x < caret.x && caret.x < underline.x + underline.width);
}

#[test]
fn narrow_vector_axis_shares_scrolled_text_and_caret_origin() {
    let mut state = EditorState::default();
    let draft = "12345678901234567890";
    name_edit::begin_number(&mut state, "Pos_X", draft.into(), false);
    let (mut tree, root) = row();
    number_text(&mut tree, &state, root, "Scrub_Pos_X", draft.into(), false, Some(("X", pk::HI)));
    number_text(&mut tree, &state, root, "Scrub_Pos_Y", "0".into(), false, Some(("Y", pk::HI)));
    layout_row(&mut tree, root, 110.0);
    let viewport = find_rect(&tree, "Scrub_Pos_X::inp").unwrap();
    let caret = find_rect(&tree, "Scrub_Pos_X::caret").unwrap();
    assert!(viewport.width > caret.width);
    assert!(caret.x >= viewport.x && caret.x + caret.width <= viewport.x + viewport.width);
    let scale = tree.scale_factor;
    assert_eq!(crate::game_input::editor_anchor(&tree, &state), Some([caret.x, caret.y, caret.width, caret.height].map(|v| v * scale)));
    assert!(find_rect(&tree, "Scrub_Pos_X::input").unwrap().x < viewport.x);
    assert!(find_rect(&tree, "Scrub_Pos_Y::caret").is_none());

    layout_row(&mut tree, root, 620.0);
    let viewport = find_rect(&tree, "Scrub_Pos_X::inp").unwrap();
    assert!((find_rect(&tree, "Scrub_Pos_X::input").unwrap().x - viewport.x - 6.0).abs() < 0.01);
}

#[test]
fn canvas_number_shows_whole_replacement_and_composed_value() {
    let mut state = EditorState::default();
    state.focused_input = FocusedInput::InspectorCanvas;
    state.numeric_field = Some("RectWidth".into());
    state.numeric_draft = "42".into();
    state.canvas_replace_draft = true;
    let (mut tree, root) = row();
    crate::inspector_2d::field_in_row(&mut tree, &state, root, "RectWidth", "42", 24.0);
    layout_row(&mut tree, root, 180.0);
    assert!(find_rect(&tree, "CanvasEdit_RectWidth::selection").is_some());

    state.ime_preedit = "9".into();
    let (mut tree, root) = row();
    crate::inspector_2d::field_in_row(&mut tree, &state, root, "RectWidth", "42", 24.0);
    layout_row(&mut tree, root, 180.0);
    assert_eq!(value(&tree, "CanvasEdit_RectWidth::input"), "9");
    assert_eq!(state.numeric_draft, "42");
    assert!(find_rect(&tree, "CanvasEdit_RectWidth::preedit").is_some());
    let caret = find_rect(&tree, "CanvasEdit_RectWidth::caret").unwrap();
    assert_eq!(crate::game_input::editor_anchor(&tree, &state), Some([caret.x, caret.y, caret.width, caret.height].map(|v| v * tree.scale_factor)));
}
