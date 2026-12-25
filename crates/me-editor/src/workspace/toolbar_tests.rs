use super::{build_editor_ui_tree, find_rect, MENU_BAR_H, TITLE_H, TOOLBAR_H};
use crate::control_actions::handle_unity_command;
use crate::controls_ctx::hover_name;
use crate::state::{ActiveModal, EditorState};
use crate::theme_ext::{build_ide_theme, pk};

#[test]
fn unity_dual_row_toolbar_layout_and_actions_do_not_collide_with_menu_ids() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let theme = build_ide_theme();

    let tree = build_editor_ui_tree(&theme, &mut app, &state, 1280.0, 800.0);
    let title = find_rect(&tree, "TitleBar").expect("TitleBar missing");
    let menu_bar = find_rect(&tree, "MenuBar").expect("MenuBar missing");
    let main_toolbar = find_rect(&tree, "MainToolbar").expect("MainToolbar missing");
    assert!((title.height - TITLE_H).abs() < 0.1);
    assert!((menu_bar.height - MENU_BAR_H).abs() < 0.1);
    assert!((main_toolbar.height - TOOLBAR_H).abs() < 0.1);
    assert!((main_toolbar.y - MENU_BAR_H).abs() < 0.1);

    // Closed menus must not expose menu-only IDs while toolbar buttons are present.
    assert!(find_rect(&tree, "SaveSceneBtn").is_none());
    assert!(find_rect(&tree, "OpenProjectSettingsBtn").is_none());

    for id in [
        "Toolbar_SaveBtn",
        "Toolbar_UndoBtn",
        "Toolbar_RedoBtn",
        "PlayButton",
        "PauseButton",
        "StepButton",
        "Toolbar_UndoHistoryBtn",
        "Toolbar_SettingsBtn",
        "LayoutMenuBtn",
    ] {
        let r = find_rect(&tree, id).unwrap_or_else(|| panic!("{id} missing"));
        let cx = r.x + r.width * 0.5;
        let cy = r.y + r.height * 0.5;
        assert_eq!(hover_name(&tree, cx, cy), id, "{id} center obscured");
    }

    // Toolbar buttons route to real modals and play state.
    assert!(handle_unity_command("Toolbar_UndoHistoryBtn", &mut state, &mut app, None));
    assert_eq!(state.active_modal, ActiveModal::UndoHistory);
    assert!(handle_unity_command("Toolbar_SettingsBtn", &mut state, &mut app, None));
    assert_eq!(state.active_modal, ActiveModal::ProjectSettings);
    state.active_modal = ActiveModal::None;

    state.is_playing = true;
    let play_tree = build_editor_ui_tree(&theme, &mut app, &state, 1280.0, 800.0);
    let title_node = play_tree.iter().find(|(_, n)| n.name == "TitleBar").unwrap().1;
    let play_node = play_tree.iter().find(|(_, n)| n.name == "PlayButton").unwrap().1;
    assert_eq!(title_node.style.fill_color, pk::TITLE_PLAY);
    assert_eq!(play_node.style.fill_color, pk::ACCENT_FILL);
}
