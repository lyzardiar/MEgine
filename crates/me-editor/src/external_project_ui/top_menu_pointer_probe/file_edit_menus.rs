use super::*;

#[test]
fn top_probe_file_save_menu_and_ctrl_s_write_stage_scene_and_block_play_write() {
    let mut editor = Workspace::new(760.0);
    editor.spawn();
    editor.menu("Menu_File", OpenMenu::File);
    editor.row(PRIMARY, "SaveSceneBtn");
    let path = editor
        .state
        .active_scene_path
        .clone()
        .expect("File > Save Scene must set a path");
    assert!(path.starts_with(&editor.state.assets_root));
    assert!(!editor.state.scene_dirty);
    let first = fs::read(&path).unwrap();
    let entity = editor.spawn();
    editor.state.edit_selected_transform(
        &mut editor.app,
        |transform| transform.translation = [8.0, 4.0, 0.0],
        "Menu probe transform",
    );
    editor.key(KeyCode::KeyS, CTRL);
    let saved = fs::read(&path).unwrap();
    assert_ne!(saved, first);
    assert!(!editor.state.scene_dirty);
    assert!(editor.app.world.get::<SceneName>(entity).is_some());

    editor.key(KeyCode::KeyP, CTRL);
    assert!(editor.state.is_playing);
    editor.menu("Menu_File", OpenMenu::File);
    editor.row(PRIMARY, "SaveSceneBtn");
    assert_eq!(fs::read(path).unwrap(), saved);
    assert!(
        editor
            .state
            .status_message
            .contains("Cannot save scene during Play Mode")
    );
    editor.key(KeyCode::KeyP, CTRL);
    assert!(!editor.state.is_playing);
}

#[test]
fn top_probe_file_build_menu_and_ctrl_shift_b_open_dismissible_settings() {
    let mut editor = Workspace::new(760.0);
    editor.menu("Menu_File", OpenMenu::File);
    editor.row(PRIMARY, "OpenBuildSettingsBtn");
    editor.modal(ActiveModal::BuildSettings, "Build Settings");
    editor.click("CloseModalBtn");
    assert!(editor.state.active_modal == ActiveModal::None);
    editor.key(KeyCode::KeyB, CTRL | SHIFT);
    editor.modal(ActiveModal::BuildSettings, "Build Settings");
    editor.click("CloseModalBtn");
    assert!(editor.state.active_modal == ActiveModal::None);
}

#[test]
fn top_probe_file_exit_pointer_requests_close_and_cancel_preserves_dirty_scene() {
    let mut editor = Workspace::new(760.0);
    let entity = editor.spawn();
    let history = editor.history();
    editor.menu("Menu_File", OpenMenu::File);
    // The title-bar close icon shares this ID. Use the File popover hit.
    editor.row(PRIMARY, "WinCloseBtn");
    assert_eq!(editor.state.window_action.take(), Some(WindowAction::Close));
    crate::scene_leave::request(
        crate::scene_leave::Action::Exit,
        &mut editor.state,
        &mut editor.app,
        None,
    );
    assert!(editor.state.active_modal == ActiveModal::SceneLeave);
    editor.click("SceneLeaveCancel");
    assert!(editor.state.active_modal == ActiveModal::None);
    assert!(editor.state.window_action.is_none() && editor.state.scene_dirty);
    assert_eq!(editor.history(), history);
    assert_eq!(editor.state.selected, Some(entity));
}

#[test]
fn top_probe_edit_history_dispatches_and_skips_disabled_rows() {
    let mut editor = Workspace::new(760.0);
    editor.menu("Menu_Edit", OpenMenu::Edit);
    let tree = editor.tree();
    disabled_row(&tree, PRIMARY, "Undo");
    disabled_row(&tree, PRIMARY, "Redo");
    editor.key(KeyCode::Home, NO_MODS);
    assert_eq!(
        editor.state.menu_navigation.focus.as_deref(),
        Some("OpenUndoHistoryBtn")
    );
    editor.key(KeyCode::Enter, NO_MODS);
    editor.modal(ActiveModal::UndoHistory, "Undo History");
    editor.click("CloseModalBtn");

    editor.spawn();
    let history = editor.history();
    let edit = editor
        .app
        .world
        .resource::<TransactionLog>()
        .last_undo_label()
        .unwrap()
        .to_owned();
    editor.menu("Menu_Edit", OpenMenu::Edit);
    assert_eq!(
        row_label(&editor.tree(), PRIMARY, "UndoButton"),
        format!("Undo {edit}")
    );
    editor.row(PRIMARY, "UndoButton");
    assert_eq!(editor.history(), (history.0 - 1, history.1 + 1));
    editor.menu("Menu_Edit", OpenMenu::Edit);
    assert_eq!(
        row_label(&editor.tree(), PRIMARY, "RedoButton"),
        format!("Redo {edit}")
    );
    editor.row(PRIMARY, "RedoButton");
    assert_eq!(editor.history(), history);

    editor.key(KeyCode::KeyP, CTRL);
    editor.menu("Menu_Edit", OpenMenu::Edit);
    let tree = editor.tree();
    // Play owns a fresh TransactionLog. The edit label must stay in the saved Edit session.
    assert!(editor.state.is_playing);
    assert_eq!(editor.history(), (0, 0));
    let disabled = disabled_row(&tree, PRIMARY, "Undo");
    let point = editor.point(&tree, disabled.computed_rect, &disabled.name, Some(PRIMARY));
    let play_history = editor.history();
    editor.press(&tree, point, MouseButton::Left);
    assert_eq!(editor.history(), play_history);
    assert!(editor.state.is_playing);
    editor.key(KeyCode::Escape, NO_MODS);
    editor.key(KeyCode::KeyP, CTRL);
    assert!(!editor.state.is_playing);
    assert_eq!(editor.history(), history);
    editor.menu("Menu_Edit", OpenMenu::Edit);
    assert_eq!(row_label(&editor.tree(), PRIMARY, "UndoButton"), format!("Undo {edit}"));
}

#[test]
fn top_probe_edit_hierarchy_clipboard_delete_and_console_focus_choose_correct_rows() {
    let mut editor = Workspace::new(760.0);
    let original = editor.spawn();
    let title = editor
        .app
        .world
        .get::<SceneName>(original)
        .unwrap()
        .0
        .clone();
    editor.menu("Menu_Edit", OpenMenu::Edit);
    disabled_row(&editor.tree(), PRIMARY, "Paste");
    editor.row(PRIMARY, "HierCopyBtn");
    assert!(editor.state.copied_entity.is_some());
    assert!(editor.app.world.get_entity(original).is_ok());

    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.row(PRIMARY, "HierPasteBtn");
    let pasted = editor.state.selected.unwrap();
    assert_ne!(pasted, original);
    assert_eq!(
        editor.app.world.get::<SceneName>(pasted).unwrap().0,
        format!("{title}_Paste")
    );
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.row(PRIMARY, "HierDupBtn");
    let duplicate = editor.state.selected.unwrap();
    assert_ne!(duplicate, pasted);
    let duplicate_name = format!("{title}_Paste_Copy");
    assert_eq!(
        editor.app.world.get::<SceneName>(duplicate).unwrap().0,
        duplicate_name
    );
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.row(PRIMARY, "HierDelBtn");
    assert!(editor.app.world.get_entity(duplicate).is_err());
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.row(PRIMARY, "UndoButton");
    assert!(
        editor
            .app
            .world
            .query::<&SceneName>()
            .iter(&editor.app.world)
            .any(|name| name.0 == duplicate_name)
    );

    editor.state.select_entity(Some(original), &editor.app);
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.row(PRIMARY, "HierCutBtn");
    assert!(editor.app.world.get_entity(original).is_err());
    assert!(editor.state.copied_entity.is_some());

    editor.key(KeyCode::KeyC, CTRL | SHIFT);
    assert_eq!(editor.state.focus_panel, FocusPanel::Console);
    editor.menu("Menu_Edit", OpenMenu::Edit);
    assert_eq!(
        row_label(&editor.tree(), PRIMARY, "ConsoleCopyMsgBtn"),
        "Copy Message"
    );
    editor.key(KeyCode::Escape, NO_MODS);
    editor.state.clear_console();
    editor.menu("Menu_Edit", OpenMenu::Edit);
    disabled_row(&editor.tree(), PRIMARY, "Copy Message");
}

#[test]
fn top_probe_edit_frame_selected_handles_missing_selection_and_f_shortcut() {
    let mut editor = Workspace::new(760.0);
    editor.state.select_entity(None, &editor.app);
    editor.menu("Menu_Edit", OpenMenu::Edit);
    disabled_row(&editor.tree(), PRIMARY, "Frame Selected");
    editor.key(KeyCode::Escape, NO_MODS);
    editor.spawn();
    editor.state.edit_selected_transform(
        &mut editor.app,
        |transform| transform.translation = [6.0, -3.0, 0.0],
        "Menu probe frame target",
    );
    let expected = me_base::Vec3::new(6.0, -3.0, 0.0);
    assert_ne!(editor.state.cam_target, expected);
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.row(PRIMARY, "InspFocusBtn");
    assert_eq!(editor.state.cam_target, expected);
    editor.state.cam_target = me_base::Vec3::ZERO;
    editor.state.focus_panel = FocusPanel::Scene;
    editor.key(KeyCode::KeyF, NO_MODS);
    assert_eq!(editor.state.cam_target, expected);
}

#[test]
fn top_probe_edit_play_pause_step_pointer_and_shortcuts_route_once() {
    let mut editor = Workspace::new(760.0);
    for via_menu in [true, false] {
        let action = |editor: &mut Workspace, button, modifiers| {
            if via_menu {
                editor.menu("Menu_Edit", OpenMenu::Edit);
                editor.row(PRIMARY, button);
            } else {
                editor.key(KeyCode::KeyP, modifiers);
            }
        };
        action(&mut editor, "PlayButton", CTRL);
        assert!(editor.state.is_playing && !editor.state.is_paused);
        action(&mut editor, "PauseButton", CTRL | SHIFT);
        assert!(editor.state.is_playing && editor.state.is_paused);
        let steps = editor.state.play_step_count;
        action(&mut editor, "StepButton", CTRL | ALT);
        assert_eq!(editor.state.play_step_count, steps + 1);
        assert!(editor.state.is_playing && editor.state.is_paused);
        editor.menu("Menu_Edit", OpenMenu::Edit);
        let tree = editor.tree();
        assert_eq!(row_label(&tree, PRIMARY, "PlayButton"), "Stop Play Mode");
        assert!(checked(&tree, PRIMARY, "PauseButton"));
        editor.key(KeyCode::Escape, NO_MODS);
        action(&mut editor, "PlayButton", CTRL);
        assert!(!editor.state.is_playing && !editor.state.is_paused);
    }
}

#[test]
fn top_probe_edit_debugger_opens_session_settings_and_generates_project_launch_json() {
    let mut editor = Workspace::new(760.0);
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.branch("edit-script-debugger");
    assert_eq!(
        row_label(&editor.tree(), FLYOUT, "DbgToggleServiceBtn"),
        "Enable Server"
    );
    editor.row(FLYOUT, "DbgOpenPopoverBtn");
    assert_eq!(editor.state.open_menu, OpenMenu::ScriptDebugPopover);
    editor.key(KeyCode::Escape, NO_MODS);
    assert_eq!(editor.state.open_menu, OpenMenu::None);

    // Request an OS-selected local port so parallel test processes need no fixed port.
    let root = editor.state.project_root.clone();
    editor.state.script_debug.enable(&root, 0).unwrap();
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.branch("edit-script-debugger");
    assert_eq!(
        row_label(&editor.tree(), FLYOUT, "DbgToggleServiceBtn"),
        "Disable Server"
    );
    editor.row(FLYOUT, "DbgToggleServiceBtn");
    assert!(editor.state.script_debug.port().is_none());
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.branch("edit-script-debugger");
    editor.row(FLYOUT, "DbgToggleServiceBtn");
    let port = editor
        .state
        .script_debug
        .port()
        .expect("enable server via Edit");
    assert_ne!(port, 0);
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.branch("edit-script-debugger");
    editor.row(FLYOUT, "DbgWriteLaunchJsonBtn");
    let config: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join(".vscode/launch.json")).unwrap()).unwrap();
    assert_eq!(
        config["configurations"][0]["debugServer"].as_u64(),
        Some(u64::from(port))
    );
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.branch("edit-script-debugger");
    editor.row(FLYOUT, "DbgToggleServiceBtn");
    assert!(editor.state.script_debug.port().is_none());
}

#[test]
fn top_probe_edit_project_settings_and_preferences_keep_distinct_modal_routes() {
    let mut editor = Workspace::new(760.0);
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.row(PRIMARY, "OpenProjectSettingsBtn");
    editor.modal(ActiveModal::ProjectSettings, "Project Settings");
    editor.click("CloseModalBtn");
    assert!(editor.state.active_modal == ActiveModal::None);
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.row(PRIMARY, PREFERENCES);
    assert_eq!(
        named_label(&editor.tree(), "ExternalDialogTitle"),
        "Preferences · External Project Adapters"
    );
    editor.click("ExternalCancel");
    assert!(!editor.state.external_projects.routed());
}

#[test]
fn top_probe_terminal_edit_and_window_settings_preserve_scene_list_draft_through_file_build() {
    let mut editor = Workspace::new(760.0);
    editor.menu("Menu_File", OpenMenu::File);
    editor.row(PRIMARY, "SaveSceneBtn");
    assert!(
        editor
            .state
            .active_scene_path
            .as_ref()
            .is_some_and(|path| path.is_file())
    );
    let manifest = editor.state.project_root.join(me_project::PROJECT_FILE);
    let before = fs::read(&manifest).unwrap();
    let history = editor.history();
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.row(PRIMARY, "OpenProjectSettingsBtn");
    editor.modal(ActiveModal::ProjectSettings, "Project Settings");
    editor.click("SettingsCat_Scenes");
    assert_eq!(named_label(&editor.tree(), "Chk_BuildScene_0"), "On");
    editor.click("Chk_BuildScene_0");
    assert_eq!(named_label(&editor.tree(), "Chk_BuildScene_0"), "Off");
    editor.click("CloseModalBtn");

    for (menu, route) in [
        ("Menu_Edit", OpenMenu::Edit),
        ("Menu_Window", OpenMenu::Window),
    ] {
        editor.menu(menu, route);
        editor.row(PRIMARY, "OpenProjectSettingsBtn");
        editor.modal(ActiveModal::ProjectSettings, "Project Settings");
        assert_eq!(named_label(&editor.tree(), "Chk_BuildScene_0"), "Off");
        editor.click("CloseModalBtn");
    }
    for (menu, route) in [
        ("Menu_File", OpenMenu::File),
        ("Menu_Window", OpenMenu::Window),
    ] {
        editor.menu(menu, route);
        editor.row(PRIMARY, "OpenBuildSettingsBtn");
        editor.modal(ActiveModal::BuildSettings, "Build Settings");
        assert_eq!(named_label(&editor.tree(), "Chk_BuildScene_0"), "Off");
        editor.click("CloseModalBtn");
    }
    editor.key(KeyCode::KeyB, CTRL | SHIFT);
    editor.modal(ActiveModal::BuildSettings, "Build Settings");
    assert_eq!(named_label(&editor.tree(), "Chk_BuildScene_0"), "Off");
    editor.click("CloseModalBtn");
    assert_eq!(fs::read(&manifest).unwrap(), before);
    assert_eq!(editor.history(), history);
}
