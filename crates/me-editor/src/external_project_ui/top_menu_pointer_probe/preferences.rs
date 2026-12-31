use super::*;
use super::super::{PREFETCH, PREFETCH_FILE};

fn profile() -> StagingDir {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/docs-artifacts/editor-wave2/top-menu-probes");
    fs::create_dir_all(&base).unwrap();
    StagingDir::new(&base.canonicalize().unwrap()).unwrap()
}

fn restart(editor: &mut Workspace, user: &Path) {
    let root = editor.state.project_root.clone();
    editor.state = EditorState::for_project(root.clone(), root.join("assets"));
    editor.state.external_projects = State::with_registry(Registry::with_settings(Some(
        user.join("external-adapters.ron"),
    )));
    editor.state.new_2d_scene(&mut editor.app);
    editor.input = EditorInputController::default();
}

fn open(editor: &mut Workspace) {
    editor.menu("Menu_Edit", OpenMenu::Edit);
    editor.row(PRIMARY, PREFERENCES);
    assert_eq!(named_label(&editor.tree(), "ExternalDialogTitle"), "Preferences");
}

#[test]
fn quick_search_shortcut_selects_a_scene_object_and_opens_a_panel() {
    let mut editor = Workspace::new(760.0);
    let entity = editor.spawn();
    editor.app.world.get_mut::<SceneName>(entity).unwrap().0 = "Search Target".into();
    editor.state.select_entity(None, &editor.app);

    editor.key(KeyCode::KeyK, CTRL);
    assert_eq!(editor.state.active_modal, crate::state::ActiveModal::QuickSearch);
    crate::keyboard::handle_ime_commit(&mut editor.state, "scene: search target");
    editor.key(KeyCode::Enter, NO_MODS);
    assert_eq!(editor.state.active_modal, crate::state::ActiveModal::None);
    assert_eq!(editor.state.selected, Some(entity));

    editor.key(KeyCode::KeyK, CTRL);
    crate::keyboard::handle_ime_commit(&mut editor.state, "cmd: open console");
    editor.click("QuickSearchRow0");
    assert_eq!(editor.state.active_modal, crate::state::ActiveModal::None);
    assert_eq!(editor.state.focus_panel, FocusPanel::Console);
}

fn check_page(editor: &Workspace, enabled: bool) {
    let state = &editor.state;
    let mut tree = UiTree::new();
    let root = crate::project_panel::build_project_body(&mut tree, state, 800.0, 192.0);
    tree.set_root(root);
    tree.compute_layout(800.0, 192.0);
    let visible = crate::project_panel::rows::visible_image_paths(state);
    assert!(!visible.is_empty() && visible.len() < 80);
    let mut ahead = Vec::new();
    crate::project_panel::rows::adjacent_assets(state, |entry| ahead.push(entry.path.clone()));
    assert_eq!(!ahead.is_empty(), enabled);
    assert!(ahead.iter().all(|path| !visible.contains(path)));
}

#[test]
fn top_probe_preferences_prefetch_round_trip_across_projects() {
    let user = profile();
    let mut first = Workspace::new(760.0);
    for i in 0..80 {
        fs::write(first.state.assets_root.join(format!("image{i:02}.png")), []).unwrap();
    }
    restart(&mut first, user.path());
    first.state.project_zoom = 72.0;
    let history = first.history();
    let dirty = first.state.scene_dirty;
    check_page(&first, true);
    open(&mut first);
    assert_eq!(named_label(&first.tree(), PREFETCH), "On");
    first.click("ExternalAdapter_0");
    let adapters = user.path().join("external-adapters.ron");
    let saved = fs::read(&adapters).unwrap();
    first.click(PREFETCH);
    assert_eq!(named_label(&first.tree(), PREFETCH), "Off");
    first.click("ExternalCancel");
    assert_eq!(first.history(), history);
    assert_eq!(first.state.scene_dirty, dirty);
    assert_eq!(first.state.project_zoom, 72.0);
    check_page(&first, false);

    restart(&mut first, user.path());
    check_page(&first, false);
    let mut second = Workspace::new(760.0);
    assert_ne!(first.state.project_root, second.state.project_root);
    restart(&mut second, user.path());
    open(&mut second);
    assert_eq!(named_label(&second.tree(), PREFETCH), "Off");
    assert!(second.state.external_projects.enabled());
    second.click(PREFETCH);
    second.click("ExternalCancel");
    assert_eq!(fs::read(adapters).unwrap(), saved);
    restart(&mut first, user.path());
    check_page(&first, true);
}

#[test]
fn top_probe_preferences_prefetch_failed_save_keeps_value_and_retries() {
    let user = profile();
    let mut editor = Workspace::new(760.0);
    let file = user.path().join(PREFETCH_FILE);
    fs::write(&file, "false").unwrap();
    restart(&mut editor, user.path());
    open(&mut editor);
    let backup = user.path().join("previous.ron");
    fs::rename(&file, &backup).unwrap();
    fs::create_dir(&file).unwrap();
    editor.click(PREFETCH);
    assert_eq!(named_label(&editor.tree(), PREFETCH), "Off");
    assert!(named_label(&editor.tree(), "ExternalDialogError").contains("Could not save"));
    assert!(file.is_dir());
    fs::remove_dir(&file).unwrap();
    fs::rename(backup, &file).unwrap();
    editor.click("ExternalSettingsRetry");
    assert_eq!(named_label(&editor.tree(), PREFETCH), "On");
    assert!(editor.state.external_projects.error.is_none());
    assert!(!user.path().join("external-adapters.ron").exists());
    restart(&mut editor, user.path());
    assert!(editor.state.external_projects.thumbnail_prefetch());
}

#[test]
fn top_probe_preferences_editor_settings_round_trip() {
    let user = profile();
    let mut editor = Workspace::new(760.0);
    restart(&mut editor, user.path());
    open(&mut editor);
    editor.click("PrefGeneral");
    editor.click("PrefTheme");
    editor.click("PrefAutosave");
    assert_eq!(named_label(&editor.tree(), "PrefTheme"), "Slate");
    assert_eq!(editor.state.external_projects.preferences.interval(), Some(std::time::Duration::from_secs(120)));
    assert_ne!(editor.tree().iter().find(|(_, node)| node.name == "EditorRoot").unwrap().1.style.fill_color, crate::theme_ext::pk::TITLE);

    editor.click("PrefShortcuts");
    editor.click("PrefMaximizeShortcut");
    let ctrl_shift = ModifiersState::CONTROL | ModifiersState::SHIFT;
    editor.key(KeyCode::KeyS, ctrl_shift);
    assert!(named_label(&editor.tree(), "ExternalDialogError").contains("already assigned"));
    editor.key(KeyCode::KeyM, ctrl_shift);
    assert_eq!(named_label(&editor.tree(), "PrefMaximizeShortcut"), "Ctrl+Shift+M");
    editor.click("ExternalCancel");
    editor.state.focus_panel = crate::state::FocusPanel::Scene;
    editor.key(KeyCode::Space, ModifiersState::SHIFT);
    assert!(editor.state.dock.maximized.is_none());
    editor.key(KeyCode::KeyM, ctrl_shift);
    assert!(editor.state.dock.maximized.is_some());
    restart(&mut editor, user.path());
    assert!(editor.state.external_projects.preferences.slate());
    open(&mut editor);
    editor.click("PrefShortcuts");
    assert_eq!(named_label(&editor.tree(), "PrefMaximizeShortcut"), "Ctrl+Shift+M");
    editor.click("PrefMaximizeShortcut");
    editor.key(KeyCode::Backspace, ModifiersState::empty());
    assert_eq!(named_label(&editor.tree(), "PrefMaximizeShortcut"), "Shift+Space");
}

#[test]
fn top_probe_preferences_rebound_save_and_play_commit_hierarchy_name() {
    let user = profile();
    let mut editor = Workspace::new(760.0);
    restart(&mut editor, user.path());
    open(&mut editor);
    editor.click("PrefShortcuts");
    for (field, key, label) in [("PrefSaveShortcut", KeyCode::KeyJ, "Ctrl+Shift+J"), ("PrefPlayShortcut", KeyCode::KeyK, "Ctrl+Shift+K")] {
        editor.click(field);
        editor.key(key, CTRL | SHIFT);
        assert_eq!(named_label(&editor.tree(), field), label);
    }
    editor.click("ExternalCancel");
    assert!(!editor.state.external_projects.routed());

    let entity = editor.spawn();
    let original = editor.app.world.get::<SceneName>(entity).unwrap().0.clone();
    editor.menu("Menu_File", OpenMenu::File);
    editor.row(PRIMARY, "SaveSceneBtn");
    let path = editor.state.active_scene_path.clone().unwrap();
    assert!(path.starts_with(&editor.state.assets_root));
    let initial = fs::read(&path).unwrap();

    editor.state.focus_panel = FocusPanel::Hierarchy;
    editor.key(KeyCode::F2, NO_MODS);
    assert_eq!(editor.state.focused_input, crate::state::FocusedInput::HierarchyRename);
    crate::keyboard::handle_ime_commit(&mut editor.state, "Rebound Save Name");
    editor.key(KeyCode::KeyS, CTRL);
    assert_eq!(editor.state.focused_input, crate::state::FocusedInput::HierarchyRename);
    assert_eq!(editor.state.rename_draft, "Rebound Save Name");
    assert_eq!(editor.app.world.get::<SceneName>(entity).unwrap().0, original);
    assert_eq!(fs::read(&path).unwrap(), initial);

    editor.key(KeyCode::KeyJ, CTRL | SHIFT);
    assert_eq!(editor.state.focused_input, crate::state::FocusedInput::None);
    assert_eq!(editor.app.world.get::<SceneName>(entity).unwrap().0, "Rebound Save Name");
    let saved = me_scene::load_scene_ron(&path).unwrap();
    assert!(saved.entities.iter().any(|record| record.name == "Rebound Save Name"));
    assert!(!editor.state.scene_dirty);

    editor.key(KeyCode::F2, NO_MODS);
    assert_eq!(editor.state.focused_input, crate::state::FocusedInput::HierarchyRename);
    crate::keyboard::handle_ime_commit(&mut editor.state, "Rebound Play Name");
    editor.key(KeyCode::KeyP, CTRL);
    assert!(!editor.state.is_playing);
    assert_eq!(editor.state.focused_input, crate::state::FocusedInput::HierarchyRename);
    assert_eq!(editor.state.rename_draft, "Rebound Play Name");
    assert_eq!(editor.app.world.get::<SceneName>(entity).unwrap().0, "Rebound Save Name");

    editor.key(KeyCode::KeyK, CTRL | SHIFT);
    assert!(editor.state.is_playing);
    assert_eq!(editor.state.focused_input, crate::state::FocusedInput::None);
    assert!(editor.app.world.query::<&SceneName>().iter(&editor.app.world).any(|name| name.0 == "Rebound Play Name"));
    editor.key(KeyCode::KeyK, CTRL | SHIFT);
    assert!(!editor.state.is_playing);
    assert!(editor.app.world.query::<&SceneName>().iter(&editor.app.world).any(|name| name.0 == "Rebound Play Name"));
}

#[test]
fn top_probe_preferences_copilot_does_not_persist_api_key() {
    let user = profile();
    let mut editor = Workspace::new(760.0);
    restart(&mut editor, user.path());
    open(&mut editor);
    editor.click("PrefCopilot");
    for (id, value) in [("PrefEndpoint", "https://api.example/v1"), ("PrefModel", "test-model"), ("PrefApiKey", "session-only-key")] {
        editor.click(id);
        assert!(super::super::text(&mut editor.state, value));
    }
    assert!(format!("{:?}", editor.tree().iter().find(|(_, node)| node.name == "PrefApiKey").unwrap().1.kind).contains("••"));
    editor.click("PrefCopilotSave");
    assert!(editor.state.external_projects.preferences.has_api_key());
    assert_eq!(editor.state.copilot_config().unwrap().label(), "test-model · api.example");
    let config = fs::read_to_string(user.path().join("editor-preferences.ron")).unwrap();
    assert!(config.contains("https://api.example/v1") && config.contains("test-model") && !config.contains("session-only-key"));
    editor.click("PrefEndpoint");
    editor.key(KeyCode::KeyA, ModifiersState::CONTROL);
    assert!(super::super::text(&mut editor.state, "https://new.example/v1"));
    editor.click("PrefCopilotSave");
    assert!(!editor.state.external_projects.preferences.has_api_key());
    assert_eq!(editor.state.copilot_config().unwrap().label(), "test-model · new.example");
}

fn copilot_field(editor: &mut Workspace, id: &str, value: &str) {
    editor.click(id);
    editor.key(KeyCode::KeyA, ModifiersState::CONTROL);
    assert!(super::super::text(&mut editor.state, value));
}

#[test]
fn top_probe_preferences_copilot_profiles_round_trip_and_keep_credentials_separate() {
    let user = profile();
    let mut editor = Workspace::new(760.0);
    restart(&mut editor, user.path());
    open(&mut editor);
    editor.size[0] = 360.0;
    editor.click("PrefCopilot");
    let tree = editor.tree();
    let panel = crate::workspace::find_rect(&tree, "ExternalDialog").unwrap();
    for id in ["PrefCopilotNew", "PrefCopilotTest"] {
        let rect = crate::workspace::find_rect(&tree, id).unwrap();
        assert!(rect.x >= panel.x && rect.x + rect.width <= panel.x + panel.width);
        assert!(rect.y >= panel.y && rect.y + rect.height <= panel.y + panel.height);
    }
    editor.click("PrefCopilotNew");
    copilot_field(&mut editor, "PrefEndpoint", "https://api.example/v1");
    copilot_field(&mut editor, "PrefModel", "first");
    copilot_field(&mut editor, "PrefApiKey", "session-fixture-first");
    editor.click("PrefCopilotSave");
    assert!(editor.state.external_projects.preferences.has_api_key());

    editor.click("PrefCopilotNew");
    copilot_field(&mut editor, "PrefEndpoint", "https://api.example/v1");
    copilot_field(&mut editor, "PrefModel", "second");
    assert!(!editor.state.external_projects.preferences.has_api_key());
    copilot_field(&mut editor, "PrefApiKey", "session-fixture-second");
    editor.click("PrefCopilotSave");
    assert_eq!(editor.state.copilot_profile_labels(), ["first · api.example", "second · api.example"]);
    assert_eq!(editor.state.copilot_profile_index(), Some(1));

    editor.click("PrefCopilotPrevious");
    assert!(editor.state.external_projects.preferences.has_api_key());
    editor.click("PrefCopilotUse");
    assert_eq!(editor.state.copilot_profile_index(), Some(0));
    copilot_field(&mut editor, "PrefApiKey", "session-fixture-unsaved");
    copilot_field(&mut editor, "PrefEndpoint", "https://api.example/v2");
    assert!(!editor.state.external_projects.preferences.has_api_key());
    editor.click("PrefCopilotSave");
    assert!(!editor.state.external_projects.preferences.has_api_key());
    editor.click("PrefCopilotNext");
    assert!(editor.state.external_projects.preferences.has_api_key());
    assert_eq!(editor.state.select_copilot_profile(1).unwrap().label(), "second · api.example");
    assert_eq!(editor.state.copilot_profile_index(), Some(1));
    let saved = fs::read_to_string(user.path().join("editor-preferences.ron")).unwrap();
    assert!(!saved.contains("session-fixture"));
    assert!(saved.contains("https://api.example/v1") && saved.contains("https://api.example/v2"));

    editor.key(KeyCode::Escape, ModifiersState::empty());
    assert!(!editor.state.external_projects.routed());
    editor.size[0] = 760.0;
    restart(&mut editor, user.path());
    assert_eq!(editor.state.copilot_profile_index(), Some(1));
    open(&mut editor);
    editor.click("PrefCopilot");
    assert!(!editor.state.external_projects.preferences.has_api_key());
    editor.click("PrefCopilotDelete");
    assert_eq!(editor.state.copilot_profile_labels().len(), 2);
    editor.click("PrefCopilotKeep");
    assert_eq!(editor.state.copilot_profile_labels().len(), 2);
    editor.click("PrefCopilotDelete");
    editor.click("PrefCopilotConfirmDelete");
    assert_eq!(editor.state.copilot_profile_labels(), ["first · api.example"]);
    assert_eq!(editor.state.copilot_profile_index(), None);
    editor.click("PrefCopilotUse");
    editor.click("PrefCopilotReset");
    assert_eq!(editor.state.copilot_profile_labels(), ["first · api.example"]);
    assert_eq!(editor.state.copilot_profile_index(), None);
    editor.click("PrefCopilotNext");
    editor.click("PrefCopilotUse");
    editor.click("PrefCopilotDelete");
    editor.click("PrefCopilotConfirmDelete");
    assert!(editor.state.copilot_profile_labels().is_empty());
    assert_eq!(editor.state.copilot_profile_index(), None);
}

#[test]
fn top_probe_preferences_copilot_saves_inactive_profile_while_chat_runs() {
    let user = profile();
    let mut editor = Workspace::new(760.0);
    restart(&mut editor, user.path());
    open(&mut editor);
    editor.click("PrefCopilot");
    copilot_field(&mut editor, "PrefEndpoint", "https://api.example/v1");
    copilot_field(&mut editor, "PrefModel", "first");
    editor.click("PrefCopilotSave");

    editor.state.agent.orchestrator.run_state = me_agent::AgentRunState::Running;
    editor.click("PrefCopilotNew");
    copilot_field(&mut editor, "PrefEndpoint", "https://api.example/v2");
    copilot_field(&mut editor, "PrefModel", "second");
    assert_eq!(named_label(&editor.tree(), "PrefCopilotSave"), "Save");
    assert!(crate::workspace::find_rect(&editor.tree(), "PrefCopilotTest").is_some());
    editor.click("PrefCopilotSave");
    assert_eq!(editor.state.copilot_profile_index(), Some(0));
    assert_eq!(editor.state.copilot_profile_labels().len(), 2);
    assert!(editor.state.select_copilot_profile(1).is_err());
    assert!(crate::workspace::find_rect(&editor.tree(), "PrefCopilotUse").is_none());
    assert!(crate::workspace::find_rect(&editor.tree(), "PrefCopilotReset").is_none());
}
