use super::{Editor, FocusedInput};
use crate::state::{EditorLayout, ViewportTab};

#[test]
fn play_restores_the_editor_and_respects_layout_changes() {
    let mut editor = Editor::new();
    editor.open("draft.ts", "// original");
    editor.text("draft");
    let state = &mut editor.state;
    state.apply_layout(EditorLayout::CodeChat);
    for maximize in [false, true] {
        state.game_maximize_on_play = maximize;
        state.enter_play_mode(&mut editor.app);
        assert!(state.is_playing && state.dock.is_tab_active("game_view"));
        assert_ne!(state.focused_input, FocusedInput::CodeEditor);
        state.exit_play_mode(&mut editor.app);
        assert!(state.dock.is_tab_active("code_editor") && state.dock.is_tab_active("copilot"));
        assert_eq!(state.focused_input, FocusedInput::CodeEditor);
        assert!(state.code.pending(&Default::default()).is_some());
    }

    state.enter_play_mode(&mut editor.app);
    state.apply_layout(EditorLayout::Default);
    state.exit_play_mode(&mut editor.app);
    assert!(state.dock.is_tab_active("scene_view") && !state.dock.is_tab_active("code_editor"));
    state.enter_play_mode(&mut editor.app);
    state.apply_layout(EditorLayout::CodeChat);
    state.exit_play_mode(&mut editor.app);
    assert!(state.dock.is_tab_active("code_editor") && state.dock.is_tab_active("copilot"));
}

#[test]
fn stop_and_saved_layout_restore_the_underlying_code_tab() {
    let mut editor = Editor::new();
    editor.open("play.ts", "// play");
    let state = &mut editor.state;
    state.apply_layout(EditorLayout::CodeChat);
    state.game_maximize_on_play = false;
    state.toggle_maximize_focused_panel();
    state.enter_play_mode(&mut editor.app);
    assert!(state.dock.is_tab_active("game_view"));
    state.exit_play_mode(&mut editor.app);
    assert_eq!(state.dock.maximized.as_ref().unwrap().id, "code_editor");
    state.toggle_maximize_focused_panel();
    assert!(state.dock.is_tab_active("code_editor") && state.dock.is_tab_active("copilot"));

    let (path, index) = state.dock.tab_location("game_view").unwrap();
    state.dock.close_tab(&path, index).unwrap();
    assert!(state.dock.is_tab_active("code_editor"));
    state.enter_play_mode(&mut editor.app);
    assert!(state.dock.is_tab_active("game_view"));
    state.save_custom_layout();
    assert!(state.dock.is_tab_active("game_view"));
    state.exit_play_mode(&mut editor.app);
    assert!(state.dock.is_tab_active("code_editor"));
    state.apply_layout(EditorLayout::Default);
    state.restore_custom_layout(&mut editor.app);
    assert!(state.dock.is_tab_active("code_editor") && state.dock.is_tab_active("copilot"));
}

#[test]
fn stop_keeps_the_layout_loaded_during_play() {
    let mut editor = Editor::new();
    let state = &mut editor.state;
    state.apply_layout(EditorLayout::CodeChat);
    state.open_dock_panel("game_view", "Game", &["scene_view"]);
    state.save_custom_layout();
    state.apply_layout(EditorLayout::Default);
    state.apply_layout(EditorLayout::CodeChat);
    state.game_maximize_on_play = true;
    state.enter_play_mode(&mut editor.app);
    state.restore_custom_layout(&mut editor.app);
    assert!(state.dock.is_tab_active("game_view") && state.dock.maximized.is_none());
    state.exit_play_mode(&mut editor.app);
    assert_eq!(state.viewport_tab, ViewportTab::Game);
    assert!(state.dock.is_tab_active("game_view") && state.dock.is_tab_active("copilot"));
}

#[test]
fn explorer_state_and_tabs_survive_play_stop_and_layout_restore() {
    let mut editor = Editor::new();
    let alpha = editor.open("alpha.ts", "// alpha");
    editor.text("draft ");
    let beta = editor.open("beta.ts", "// beta");
    editor.state.refresh_assets();
    editor.state.apply_layout(EditorLayout::CodeChat);
    editor.click("CodeExplorerOpenFiles");
    editor.click("CodeExplorerFilter");
    editor.text("alpha");
    assert!(editor.state.code.explorer.open_files_collapsed);
    assert_eq!(editor.state.code.explorer.filter, "alpha");
    assert_eq!(editor.state.code.docs.len(), 2);
    assert_eq!(editor.state.code.active, 1);

    editor.state.save_custom_layout();
    editor.state.enter_play_mode(&mut editor.app);
    editor.state.exit_play_mode(&mut editor.app);
    editor.state.apply_layout(EditorLayout::Default);
    editor.state.restore_custom_layout(&mut editor.app);

    let state = &editor.state;
    assert!(state.dock.is_tab_active("code_editor") && state.dock.is_tab_active("copilot"));
    assert!(state.code.explorer.open_files_collapsed);
    assert_eq!(state.code.explorer.filter, "alpha");
    assert_eq!(state.code.docs.len(), 2);
    assert_eq!(state.code.docs[0].path, alpha);
    assert!(state.code.docs[0].dirty());
    assert_eq!(state.code.docs[1].path, beta);
    assert_eq!(state.code.active, 1);

    // Collapsed Explorer state also persists across Play/Stop and layout restore.
    editor.click("CodeExplorerToggle");
    assert!(!editor.state.code.explorer.is_open());
    editor.state.enter_play_mode(&mut editor.app);
    editor.state.exit_play_mode(&mut editor.app);
    editor.state.apply_layout(EditorLayout::Default);
    editor.state.restore_custom_layout(&mut editor.app);
    assert!(!editor.state.code.explorer.is_open());
}
