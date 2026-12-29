use super::*;
use super::super::{EditorLayout, GameAspect, resolution, tests::{audio_muted, click, editor, layout_menu, run_command, tempdir}};
use crate::{controls::EditorInputController, keyboard::EditorKeyInput, modal_windows, state::OpenMenu};
use me_ui::{DockTab, UiStyle, UiTree, WidgetKind};
use winit::{event::Ime, keyboard::KeyCode};

fn manager(state: &EditorState) -> &Manager { state.tools.layout_profiles.as_deref().unwrap() }

fn modal(state: &EditorState, app: &App) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("Workspace", WidgetKind::Panel, UiStyle { width: Some(640.0), height: Some(420.0), ..Default::default() });
    tree.set_root(root);
    modal_windows::attach_active_modal(&mut tree, root, app, state, 640.0, 420.0);
    tree.compute_layout(640.0, 420.0);
    tree
}

fn press(code: KeyCode, state: &mut EditorState, app: &mut App) {
    let input = EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None };
    key(input, Default::default(), state, app);
}

#[test]
fn named_layout_menu_ime_and_load_keep_quick_save_and_sync_game_view() {
    let project = tempdir().unwrap();
    let mut state = editor(project.path());
    let mut app = crate::build_editor_app(true);
    state.apply_layout(EditorLayout::Wide);
    state.save_custom_layout();
    let startup = std::fs::read(project.path().join(super::super::FILE)).unwrap();
    state.apply_layout(EditorLayout::Tall);
    state.game_aspect = GameAspect::Fixed([920, 540]);
    state.game_resolution = resolution::Draft::from_saved_custom(Some([920, 540]));
    run_command("GameMuteBtn", &mut state, &mut app);
    let saved = ron::to_string(&state.dock).unwrap();
    let mut input = EditorInputController::default();
    state.game_window_focus(&mut app, true);
    for id in ["LayoutMenuBtn", "LayoutProfilesBtn"] {
        let tree = layout_menu(&state, &mut app);
        click(&mut input, &mut app, &mut state, &tree, id);
    }
    assert_eq!(state.active_modal, ActiveModal::LayoutProfiles);
    assert_eq!(state.open_menu, OpenMenu::None);
    assert!(modal_windows::blocks_workspace(&state));
    state.sync_replay_ime(&mut app);
    state.route_native_ime(&mut app, Ime::Preedit("dong".into(), Some((4, 4))));
    assert_eq!(state.ime_preedit, "dong");
    let tree = modal(&state, &app);
    click(&mut input, &mut app, &mut state, &tree, "LayoutAdd");
    assert!(!project.path().join(FILE).exists());
    state.route_native_ime(&mut app, Ime::Preedit(String::new(), None));
    state.route_native_ime(&mut app, Ime::Commit("动画工具".into()));
    assert_eq!(manager(&state).name, "动画工具");
    for id in ["LayoutAdd", "CloseModalBtn"] {
        let tree = modal(&state, &app);
        click(&mut input, &mut app, &mut state, &tree, id);
    }
    assert!(state.tools.layout_profiles.is_none());
    state.sync_replay_ime(&mut app);
    state.route_native_ime(&mut app, Ime::Commit("late".into()));
    run_command("LoadCustomLayoutBtn", &mut state, &mut app);
    assert!(!audio_muted(&app));
    assert_ne!(ron::to_string(&state.dock).unwrap(), saved);
    run_command("LayoutProfilesBtn", &mut state, &mut app);
    assert_eq!(manager(&state).library.profiles[0].name, "动画工具");
    for id in ["LayoutPick_0", "LayoutUse"] {
        let tree = modal(&state, &app);
        click(&mut input, &mut app, &mut state, &tree, id);
    }
    assert_eq!(state.active_modal, ActiveModal::None);
    assert_eq!(ron::to_string(&state.dock).unwrap(), saved);
    assert_eq!(app.world.get_resource::<GameAspect>(), Some(&GameAspect::Fixed([920, 540])));
    assert_eq!(state.game_resolution.last_custom(), Some([920, 540]));
    assert!(audio_muted(&app));
    assert_eq!(std::fs::read(project.path().join(super::super::FILE)).unwrap(), startup);
    assert_eq!(editor(project.path()).game_aspect, GameAspect::Free);
}

#[test]
fn named_layout_paging_rename_and_confirmed_actions_are_scoped_to_selection() {
    let project = tempdir().unwrap();
    let mut state = editor(project.path());
    let mut app = crate::build_editor_shell_app(true);
    open(&mut state, &mut app);
    for name in ["Top", "Front", "Side", "World"] {
        insert(&mut state, name);
        command("LayoutAdd", &mut state, &mut app);
        assert!(manager(&state).error.is_none());
    }
    assert_eq!(manager(&state).page, PAGE);
    let original = snapshot(project.path()).unwrap();
    insert(&mut state, "TOP");
    command("LayoutRename", &mut state, &mut app);
    assert!(manager(&state).error.is_some());
    assert_eq!(snapshot(project.path()).unwrap(), original);
    press(KeyCode::PageUp, &mut state, &mut app);
    assert!(manager(&state).selection.is_none());
    press(KeyCode::PageDown, &mut state, &mut app);
    command("LayoutPick_0", &mut state, &mut app);
    let wide = "星".repeat(40);
    insert(&mut state, &wide);
    insert(&mut state, "x");
    assert_eq!(manager(&state).name, wide);
    assert!(manager(&state).error.is_some());
    press(KeyCode::Backspace, &mut state, &mut app);
    insert(&mut state, "光");
    command("LayoutRename", &mut state, &mut app);
    assert_eq!(Manager::read(project.path()).unwrap().library.profiles[3].name, format!("{}光", "星".repeat(39)));
    let renamed = snapshot(project.path()).unwrap();
    state.apply_layout(EditorLayout::TwoByThree);
    command("LayoutReplace", &mut state, &mut app);
    press(KeyCode::Escape, &mut state, &mut app);
    assert_eq!(snapshot(project.path()).unwrap(), renamed);
    command("LayoutReplace", &mut state, &mut app);
    press(KeyCode::Enter, &mut state, &mut app);
    assert_ne!(snapshot(project.path()).unwrap(), renamed);
    let replaced = Manager::read(project.path()).unwrap();
    assert_eq!(ron::to_string(&replaced.library.profiles[3].layout.dock).unwrap(), ron::to_string(&state.dock).unwrap());
    command("LayoutDelete", &mut state, &mut app);
    command("LayoutCancelAction", &mut state, &mut app);
    assert_eq!(manager(&state).library.profiles.len(), 4);
    command("LayoutDelete", &mut state, &mut app);
    command("LayoutConfirm", &mut state, &mut app);
    assert_eq!(manager(&state).page, 0);
    assert!(manager(&state).selection.is_none());
    assert_eq!(Manager::read(project.path()).unwrap().library.profiles.len(), PAGE);
    press(KeyCode::Escape, &mut state, &mut app);
    assert!(!modal_windows::blocks_workspace(&state));
    assert!(state.tools.layout_profiles.is_none());
}

#[test]
fn named_layout_rejects_corruption_duplicate_viewports_and_external_edits() {
    let project = tempdir().unwrap();
    let root = project.path();
    let mut state = editor(root);
    let mut app = crate::build_editor_shell_app(true);
    for name in ["", " front", "front ", "a\nb", &"a".repeat(41)] { assert!(!valid(name)); }
    open(&mut state, &mut app);
    insert(&mut state, "First");
    command("LayoutAdd", &mut state, &mut app);
    let good = snapshot(root).unwrap();
    state.dock.detach_to_floating(DockTab::new("game_view", "Copy", true), [120.0, 90.0], [520.0, 320.0]);
    command("LayoutReplace", &mut state, &mut app);
    command("LayoutConfirm", &mut state, &mut app);
    assert!(manager(&state).error.is_some());
    assert_eq!(snapshot(root).unwrap(), good);
    let mut invalid = Manager::read(root).unwrap().library;
    invalid.profiles[0].layout.dock = state.dock.clone();
    layout_file::write(root, FILE, &ron::to_string(&invalid).unwrap()).unwrap();
    assert!(Manager::read(root).is_err());
    for id in ["LayoutUse", "LayoutDelete", "LayoutConfirm"] { command(id, &mut state, &mut app); }
    assert_eq!(manager(&state).error, Some(CHANGED));
    assert_eq!(snapshot(root).unwrap().unwrap(), ron::to_string(&invalid).unwrap());
    command("LayoutClose", &mut state, &mut app);
    for text in ["(version:2,profiles:[])", "(invalid"] {
        layout_file::write(root, FILE, text).unwrap();
        open(&mut state, &mut app);
        assert_eq!(state.active_modal, ActiveModal::None);
        assert_eq!(snapshot(root).unwrap().as_deref(), Some(text));
    }
}
