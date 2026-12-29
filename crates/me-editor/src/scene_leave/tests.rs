use super::*;
use crate::{control_actions::{click_asset, handle_unity_command}, controls::EditorInputController};
use me_scene::{SceneName, TransactionLog};
use std::{fs, path::Path};
use winit::event::{ElementState, MouseButton};

mod animation_drafts;
mod blend_guard;
mod drafts;
mod file_menu;

struct Editor {
    state: EditorState,
    app: App,
    input: EditorInputController,
    _stage: me_project::StagingDir,
}

impl Editor {
    fn dirty() -> Self {
        let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-audit/scene-tests");
        fs::create_dir_all(&parent).unwrap();
        let stage = me_project::StagingDir::new(&parent).unwrap();
        let root = stage.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("assets/scenes")).unwrap();
        let mut state = EditorState::for_project(root.clone(), root.join("assets"));
        let mut app = crate::build_editor_app(true);
        state.new_2d_scene(&mut app);
        state.spawn_gameobject("empty", None, &mut app);
        assert!(state.scene_dirty && state.selected.is_some());
        Self { state, app, input: EditorInputController::default(), _stage: stage }
    }

    fn action(&mut self, id: &str) {
        assert!(handle_unity_command(id, &mut self.state, &mut self.app, None), "{id}");
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.input.modifiers = modifiers;
        for pressed in [true, false] {
            let input = EditorKeyInput { code: Some(code), pressed, repeat: false, text: None };
            self.input.route_key(input, &mut self.state, &mut self.app, None);
        }
        self.input.modifiers = ModifiersState::empty();
    }

    fn click(&mut self, id: &str) {
        self.click_with_renderer(id, None);
    }

    fn click_with_renderer(&mut self, id: &str, mut renderer: Option<&mut SceneRenderer>) {
        let theme = crate::theme_ext::build_ide_theme();
        let tree = crate::workspace::build_editor_ui_tree(&theme, &mut self.app, &self.state, 880.0, 640.0);
        let rect = crate::workspace::find_rect(&tree, id).unwrap();
        let x = rect.x + rect.width * 0.5;
        let y = rect.y + rect.height * 0.5;
        assert_eq!(crate::controls_ctx::hover_name(&tree, x, y), id);
        self.input.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
        for event in [ElementState::Pressed, ElementState::Released] {
            self.input.handle_mouse_button(MouseButton::Left, event, &tree, &mut self.state, &mut self.app, renderer.as_deref_mut());
        }
    }

    fn history(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
    fn selected(&self) -> String {
        self.app.world.get::<SceneName>(self.state.selected.unwrap()).unwrap().0.clone()
    }
    fn exit(&mut self) { request(Action::Exit, &mut self.state, &mut self.app, None); }
}

fn open_keyboard_menu(editor: &mut Editor, id: &str) {
    editor.click(id);
    let theme = crate::theme_ext::build_ide_theme();
    let _ = crate::workspace::build_editor_ui_tree(&theme, &mut editor.app, &editor.state, 880.0, 640.0);
}

#[test]
fn file_menu_keyboard_exit_uses_the_dirty_scene_confirmation() {
    let mut editor = Editor::dirty();
    let selected = editor.state.selected;
    let history = editor.history();

    for accept in [false, true] {
        open_keyboard_menu(&mut editor, "Menu_File");
        editor.key(KeyCode::End, ModifiersState::empty());
        assert_eq!(editor.state.menu_navigation.focus.as_deref(), Some("WinCloseBtn"));
        editor.key(KeyCode::Enter, ModifiersState::empty());
        assert_eq!(editor.state.window_action.take(), Some(WindowAction::Close));
        assert_eq!(editor.state.active_modal, ActiveModal::None);
        editor.exit();
        assert_eq!(editor.state.active_modal, ActiveModal::SceneLeave);
        assert!(editor.state.window_action.is_none());

        if accept {
            editor.action("SceneLeaveDiscard");
            assert_eq!(editor.state.window_action.take(), Some(WindowAction::CloseConfirmed));
        } else {
            editor.key(KeyCode::Escape, ModifiersState::empty());
            assert_eq!(editor.state.active_modal, ActiveModal::None);
            assert!(editor.state.window_action.is_none());
        }
        assert_eq!((editor.state.selected, editor.history()), (selected, history));
        assert!(editor.state.scene_dirty);
        assert!(!editor.state.assets_root.join("scenes/NewScene2D.mscene.ron").exists());
    }
}

#[test]
fn edit_menu_keyboard_undo_and_redo_execute_exactly_one_scene_transaction() {
    let mut editor = Editor::dirty();
    editor.state.spawn_gameobject("empty", None, &mut editor.app);
    let depth = editor.history();
    assert!(depth >= 2);
    open_keyboard_menu(&mut editor, "Menu_Edit");
    editor.key(KeyCode::Home, ModifiersState::empty());
    assert_eq!(editor.state.menu_navigation.focus.as_deref(), Some("UndoButton"));
    editor.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(editor.history(), depth - 1);
    assert_eq!(editor.state.open_menu, crate::state::OpenMenu::None);

    open_keyboard_menu(&mut editor, "Menu_Edit");
    editor.key(KeyCode::Home, ModifiersState::empty());
    editor.key(KeyCode::ArrowDown, ModifiersState::empty());
    assert_eq!(editor.state.menu_navigation.focus.as_deref(), Some("RedoButton"));
    editor.key(KeyCode::NumpadEnter, ModifiersState::empty());
    assert_eq!(editor.history(), depth);
    assert_eq!(editor.state.open_menu, crate::state::OpenMenu::None);
}

#[test]
fn assets_menu_keyboard_refresh_updates_the_catalog_once() {
    let mut editor = Editor::dirty();
    let revision = editor.state.asset_index_revision;
    let new_asset = editor.state.assets_root.join("new.txt");
    fs::write(&new_asset, b"added after opening the project").unwrap();
    assert!(!editor.state.asset_index.iter().any(|entry| entry.path == new_asset));

    open_keyboard_menu(&mut editor, "Menu_Assets");
    editor.state.menu_navigation.focus = Some("AssetRefreshBtn".into());
    editor.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(editor.state.asset_index_revision, revision + 1);
    assert!(editor.state.asset_index.iter().any(|entry| entry.path == new_asset));
    assert_eq!(editor.state.open_menu, crate::state::OpenMenu::None);
}

#[test]
fn new_and_samples_wait_for_a_real_choice_and_cancel_preserves_history() {
    let mut editor = Editor::dirty();
    let selected = editor.state.selected;
    let depth = editor.history();
    for command in [
        "ResetDefaultSceneBtn", "New2DSceneBtn", "LoadPhysics2DMvpBtn", "LoadCanvas2DMvpBtn",
        "LoadPbrGalleryBtn", "LoadPbrCalibBtn", "LoadForestMorningBtn", "LoadForestMistyBtn",
        "LoadSunTempleBtn", "LoadSunTempleExtBtn", "LoadBistroDayBtn", "LoadBistroNightBtn",
    ] {
        editor.action(command);
        assert_eq!(editor.state.active_modal, ActiveModal::SceneLeave, "{command}");
        editor.exit();
        editor.key(KeyCode::Delete, ModifiersState::empty());
        editor.key(KeyCode::Escape, ModifiersState::empty());
        assert_eq!((editor.state.selected, editor.history()), (selected, depth));
        assert!(editor.state.scene_dirty && editor.state.window_action.is_none());
    }
    editor.key(KeyCode::KeyN, ModifiersState::CONTROL | ModifiersState::ALT);
    editor.click("SceneLeaveCancel");
    assert_eq!((editor.state.selected, editor.history()), (selected, depth));
    editor.key(KeyCode::KeyN, ModifiersState::CONTROL);
    editor.click("SceneLeaveDiscard");
    assert!(!editor.state.scene_dirty && !editor.state.scene_is_2d);
    assert_eq!(editor.history(), 0);
    assert!(!editor.state.assets_root.join("scenes/NewScene2D.mscene.ron").exists());
}

#[test]
fn failed_save_stays_in_the_same_scene_until_retry_or_cancel() {
    let mut editor = Editor::dirty();
    let selected = editor.state.selected;
    let name = editor.selected();
    let depth = editor.history();
    let blocker = editor.state.assets_root.join("blocked");
    fs::write(&blocker, b"keep").unwrap();
    editor.state.active_scene_path = Some(blocker.join("Draft.mscene.ron"));
    editor.action("ResetDefaultSceneBtn");
    editor.click("SceneLeaveSave");
    assert_eq!(editor.state.active_modal, ActiveModal::SceneLeave);
    assert!(editor.state.scene_document.pending_scene_leave.as_ref().unwrap().error.is_some());
    assert_eq!((editor.state.selected, editor.history()), (selected, depth));
    assert!(editor.state.scene_dirty && editor.state.window_action.is_none());
    assert_eq!(fs::read(&blocker).unwrap(), b"keep");
    editor.click("CloseModalBtn");
    assert!(editor.state.scene_document.pending_scene_leave.is_none());
    editor.exit();
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    assert!(editor.state.window_action.is_none() && editor.state.scene_dirty);
    let path = editor.state.assets_root.join("scenes/Draft.mscene.ron");
    editor.state.active_scene_path = Some(path.clone());
    editor.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(editor.state.window_action, Some(WindowAction::CloseConfirmed));
    assert!(!editor.state.scene_dirty && me_asset::AssetMeta::sidecar_path(&path).is_file());
    assert!(me_scene::load_scene_ron(&path).unwrap().entities.iter().any(|e| e.name == name));
}

#[test]
fn same_path_reopen_and_failed_open_keep_the_correct_draft() {
    let mut editor = Editor::dirty();
    editor.state.begin_rename_selected(&editor.app);
    editor.state.rename_draft = "Authored".into();
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    let path = editor.state.active_scene_path.clone().unwrap();
    let original = fs::read(&path).unwrap();
    assert!(me_scene::load_scene_ron(&path).unwrap().entities.iter().any(|e| e.name == "Authored"));
    editor.state.spawn_gameobject("empty", None, &mut editor.app);
    let selected = editor.state.selected;
    click_asset(&mut editor.state, path.clone(), false, true, &mut editor.app, None);
    editor.click("SceneLeaveCancel");
    assert_eq!(editor.state.selected, selected);
    let missing = path.with_file_name("Missing.mscene.bin");
    editor.state.open_asset(&missing, &mut editor.app, None);
    editor.action("SceneLeaveDiscard");
    assert_eq!(editor.state.selected, selected);
    assert!(editor.state.scene_dirty && editor.app.world.get_entity(selected.unwrap()).is_ok());
    editor.state.selected_asset = Some(path.clone());
    editor.action("AssetOpenSelectedBtn");
    editor.key(KeyCode::Tab, ModifiersState::empty());
    editor.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(editor.state.active_scene_path.as_deref(), Some(path.as_path()));
    assert!(!editor.state.scene_dirty && editor.history() == 0);
    assert_eq!(fs::read(&path).unwrap(), original);
}

#[test]
fn external_edit_blocks_shortcut_and_leave_save_after_stop_until_explicit_reload() {
    let mut editor = Editor::dirty();
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    let path = editor.state.active_scene_path.clone().unwrap();
    let meta = me_asset::AssetMeta::sidecar_path(&path);
    let original_meta = fs::read(&meta).unwrap();
    let next = path.with_file_name("Next.mscene.ron");
    me_scene::save_scene_ron(&next, &crate::canvas_ops::new_2d_template()).unwrap();
    editor.state.open_scene_document(&path, &mut editor.app).unwrap();
    editor.state.spawn_gameobject("empty", None, &mut editor.app);
    editor.state.begin_rename_selected(&editor.app);
    editor.state.rename_draft = "LocalOnly".into();
    finish_scene_text(&mut editor.state, &mut editor.app);
    let history = editor.history();
    editor.state.enter_play_mode(&mut editor.app);
    let mut external = me_scene::load_scene_ron(&path).unwrap();
    external.name = "ExternalTitle".into();
    me_scene::save_scene_ron(&path, &external).unwrap();
    let external_bytes = fs::read(&path).unwrap();

    request(Action::Open(next), &mut editor.state, &mut editor.app, None);
    editor.action("SceneLeaveSave");
    assert!(!editor.state.is_playing);
    assert_eq!(editor.state.active_modal, ActiveModal::SceneLeave);
    assert_eq!(editor.state.active_scene_path.as_ref(), Some(&path));
    assert!(editor.state.scene_document.pending_scene_leave.as_ref().unwrap().error.as_deref().unwrap().contains("changed on disk"));
    assert!(editor.state.scene_dirty);
    assert_eq!(editor.history(), history);
    editor.action("SceneLeaveCancel");
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    assert!(editor.state.scene_dirty);
    assert_eq!(editor.history(), history);
    assert_eq!(fs::read(&path).unwrap(), external_bytes);
    assert_eq!(fs::read(&meta).unwrap(), original_meta);

    editor.action("ReloadSceneBtn");
    editor.action("SceneLeaveCancel");
    assert!(editor.state.scene_dirty);
    assert_eq!(editor.history(), history);
    editor.action("ReloadSceneBtn");
    editor.action("SceneLeaveDiscard");
    assert!(!editor.state.scene_dirty && editor.state.scene_document.scene_save_conflict.is_none());
    assert_eq!(editor.history(), 0);
    assert!(!editor.app.world.query::<&SceneName>().iter(&editor.app.world).any(|label| label.0 == "LocalOnly"));

    editor.state.spawn_gameobject("empty", None, &mut editor.app);
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    let first_save = fs::read(&path).unwrap();
    assert_ne!(first_save, external_bytes);
    assert!(!editor.state.scene_dirty);
    editor.state.spawn_gameobject("empty", None, &mut editor.app);
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    assert!(!editor.state.scene_dirty);
    assert_ne!(fs::read(&path).unwrap(), first_save);
    assert_eq!(fs::read(meta).unwrap(), original_meta);
}

#[test]
fn deleted_or_replaced_binary_scene_is_not_recreated_or_overwritten() {
    let mut editor = Editor::dirty();
    let path = editor.state.assets_root.join("scenes/Tracked.mscene.bin");
    let snapshot = crate::canvas_ops::new_2d_template();
    crate::scene_document::save_scene_document(&path, "assets/scenes/Tracked.mscene.bin", &snapshot).unwrap();
    editor.state.open_scene_document(&path, &mut editor.app).unwrap();
    editor.state.spawn_gameobject("empty", None, &mut editor.app);
    let meta = me_asset::AssetMeta::sidecar_path(&path);
    let original_meta = fs::read(&meta).unwrap();
    fs::remove_file(&path).unwrap();
    let history = editor.history();
    editor.action("SaveSceneBtn");
    assert!(editor.state.scene_document.scene_save_conflict.unwrap().contains("deleted"));
    assert!(!path.exists());
    fs::write(&path, b"external binary bytes").unwrap();
    editor.action("SaveSceneBtn");
    assert!(editor.state.scene_document.scene_save_conflict.unwrap().contains("changed"));
    assert_eq!(fs::read(&path).unwrap(), b"external binary bytes");
    assert_eq!(fs::read(meta).unwrap(), original_meta);
    assert!(editor.state.scene_dirty);
    assert_eq!(editor.history(), history);
}

#[test]
fn leaving_play_saves_the_edit_world_and_cancel_keeps_play_running() {
    let mut editor = Editor::dirty();
    let authored = editor.selected();
    editor.state.enter_play_mode(&mut editor.app);
    assert!(editor.state.is_playing && editor.state.play_restore.pre_play_dirty);
    let before = editor.state.selected;
    editor.state.spawn_gameobject("empty", None, &mut editor.app);
    assert_ne!(editor.state.selected, before);
    let runtime = editor.selected();
    assert_ne!(runtime, authored);
    editor.state.scene_dirty = false;
    editor.exit();
    editor.action("SceneLeaveCancel");
    assert!(editor.state.is_playing && editor.state.window_action.is_none());
    editor.exit();
    editor.action("SceneLeaveSave");
    assert!(!editor.state.is_playing);
    assert_eq!(editor.state.window_action, Some(WindowAction::CloseConfirmed));
    let saved = me_scene::load_scene_ron(editor.state.active_scene_path.as_ref().unwrap()).unwrap();
    assert_eq!(saved.entities.iter().filter(|e| e.name == authored).count(), 1);
    assert!(!saved.entities.iter().any(|e| e.name == runtime));
}

#[test]
fn startup_and_project_changes_do_not_skip_dirty_mixer_or_scene() {
    let mut editor = Editor::dirty();
    editor.state.active_modal = ActiveModal::BuildSettings;
    request(Action::Startup("Missing.mscene.ron".into()), &mut editor.state, &mut editor.app, None);
    editor.action("SceneLeaveCancel");
    assert!(!editor.state.is_playing && editor.state.active_modal == ActiveModal::BuildSettings);
    editor.state.active_modal = ActiveModal::None;
    editor.state.mixer.asset.scene_load_policy = me_project::audio_mixer::SceneLoadMixerPolicy::KeepCurrentSnapshot;
    editor.exit();
    assert_eq!(editor.state.active_modal, ActiveModal::AudioMixerLeave);
    editor.key(KeyCode::Escape, ModifiersState::empty());
    assert!(editor.state.mixer.dirty() && editor.state.window_action.is_none());
    request(Action::Project("AnotherProject".into()), &mut editor.state, &mut editor.app, None);
    assert_eq!(editor.state.active_modal, ActiveModal::AudioMixerLeave);
    editor.action("MixerLeaveDiscard");
    assert_eq!(editor.state.active_modal, ActiveModal::SceneLeave);
    editor.action("SceneLeaveCancel");
    assert!(editor.state.scene_dirty && editor.state.mixer.dirty() && editor.state.window_action.is_none());

    editor.state.active_modal = ActiveModal::BuildSettings;
    editor.exit();
    assert_eq!(editor.state.active_modal, ActiveModal::AudioMixerLeave);
    editor.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(editor.state.active_modal, ActiveModal::BuildSettings);
    assert!(editor.state.mixer.dirty() && editor.state.scene_document.pending_scene_leave.is_none());
}

#[test]
fn save_as_shortcut_recovers_external_edit_with_ime_and_retargets_subsequent_saves() {
    use me_asset::{AssetMeta, ImporterKind};
    use winit::event::Ime;
    let mut editor = Editor::dirty();
    editor.state.game_window_focus(&mut editor.app, true);
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    let old = editor.state.active_scene_path.clone().unwrap();
    let old_meta = fs::read(AssetMeta::sidecar_path(&old)).unwrap();
    let old_guid = AssetMeta::read(&old, "", ImporterKind::Scene).unwrap().guid;
    let folder = editor.state.assets_root.join("Backups");
    fs::create_dir(&folder).unwrap();
    fs::write(&old, b"external").unwrap();
    editor.state.spawn_gameobject("empty", None, &mut editor.app);
    editor.state.begin_rename_selected(&editor.app);
    editor.state.rename_draft = "LocalOnly".into();
    finish_scene_text(&mut editor.state, &mut editor.app);
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    assert!(editor.state.scene_document.scene_save_conflict.is_some());
    let selected = editor.state.selected;
    let history = editor.history();
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL | ModifiersState::SHIFT);
    assert_eq!(editor.state.active_modal, ActiveModal::SceneSaveAs);
    editor.click("SceneSaveAsUp");
    editor.click("SceneSaveAsFolder0");
    editor.state.sync_replay_ime(&mut editor.app);
    editor.state.route_native_ime(&mut editor.app, Ime::Preedit("副".into(), Some((3, 3))));
    editor.key(KeyCode::Enter, ModifiersState::empty());
    let theme = crate::theme_ext::build_ide_theme();
    let tree = crate::workspace::build_editor_ui_tree(&theme, &mut editor.app, &editor.state, 880.0, 640.0);
    let field = crate::workspace::find_rect(&tree, "SceneSaveAsName::input").unwrap();
    assert!(field.width > 80.0 && field.height > 10.0);
    assert!(crate::workspace::find_rect(&tree, "SceneSaveAsName::preedit").is_some());
    editor.state.route_native_ime(&mut editor.app, Ime::Commit("副本1".into()));
    editor.key(KeyCode::Backspace, ModifiersState::empty());
    editor.click("SceneSaveAsCreate");
    let path = folder.join("副本.mscene.ron");
    assert_eq!(editor.state.active_modal, ActiveModal::None);
    assert_eq!(editor.state.active_scene_path.as_ref(), Some(&path));
    assert_eq!(editor.state.active_scene_name, "副本.mscene.ron");
    assert!(!editor.state.scene_dirty && editor.state.scene_document.scene_save_conflict.is_none());
    assert_eq!((editor.state.selected, editor.history()), (selected, history));
    let scene = me_scene::load_scene_ron(&path).unwrap();
    assert_eq!(scene.name, "副本");
    assert!(scene.entities.iter().any(|e| e.name == "LocalOnly"));
    let first_bytes = fs::read(&path).unwrap();
    assert_eq!(editor.state.scene_document.scene_disk_revision, Some((path.clone(), blake3::hash(&first_bytes))));
    let guid = AssetMeta::read(&path, "", ImporterKind::Scene).unwrap().guid;
    assert!(!guid.is_zero() && guid != old_guid);
    editor.state.spawn_gameobject("empty", None, &mut editor.app);
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    assert_ne!(fs::read(&path).unwrap(), first_bytes);
    assert_eq!(AssetMeta::read(&path, "", ImporterKind::Scene).unwrap().guid, guid);
    assert_eq!(fs::read(&old).unwrap(), b"external");
    assert_eq!(fs::read(AssetMeta::sidecar_path(&old)).unwrap(), old_meta);
}

#[test]
fn save_as_menu_rejects_invalid_names_and_preserves_both_halves_until_retry() {
    let mut editor = Editor::dirty();
    let folder = editor.state.assets_root.join("scenes");
    let orphan = folder.join("Busy.mscene.ron.meta");
    let occupied = folder.join("Taken.mscene.ron");
    fs::write(&orphan, b"reserved").unwrap();
    fs::write(&occupied, b"occupied").unwrap();
    editor.state.open_menu = crate::state::OpenMenu::File;
    editor.click("SaveSceneAsBtn");
    editor.exit();
    assert_eq!(editor.state.active_modal, ActiveModal::SceneSaveAs);
    assert!(editor.state.window_action.is_none());
    let history = editor.history();
    for name in ["../escape", r"..\escape", "nul", "COM1.log", ".hidden", "trailing.", "x:y", "x*", "Busy", "Taken"] {
        editor.key(KeyCode::KeyA, ModifiersState::CONTROL);
        editor.input.handle_ime_commit(name, &mut editor.state);
        editor.key(KeyCode::Enter, ModifiersState::empty());
        assert_eq!(editor.state.active_modal, ActiveModal::SceneSaveAs, "{name}");
        assert!(editor.state.scene_dirty && editor.state.active_scene_path.is_none());
        assert_eq!(editor.history(), history);
    }
    assert!(!folder.join("Busy.mscene.ron").exists());
    assert!(!folder.join("Taken.mscene.ron.meta").exists());
    assert!(!editor.state.assets_root.join("escape.mscene.ron").exists());
    assert_eq!(fs::read(orphan).unwrap(), b"reserved");
    assert_eq!(fs::read(occupied).unwrap(), b"occupied");
    editor.input.handle_ime_commit("2", &mut editor.state);
    editor.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(editor.state.active_scene_path, Some(folder.join("Taken2.mscene.ron")));
    assert!(!editor.state.scene_dirty);
    editor.action("SaveSceneAsBtn");
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    editor.key(KeyCode::Escape, ModifiersState::empty());
    assert_eq!(editor.state.active_modal, ActiveModal::None);
    assert!(!folder.join("Taken2 Copy.mscene.ron").exists());
}

#[test]
fn legacy_save_shows_conversion_notice_and_protects_both_existing_files() {
    let mut editor = Editor::dirty();
    let folder = editor.state.assets_root.join("scenes");
    let source = folder.join("Imported.mscene");
    let occupied = folder.join("Imported.mscene.ron");
    let reserved = folder.join("Imported_2.mscene.ron.meta");
    let copy = folder.join("Imported_3.mscene.ron");
    fs::write(&source, b"legacy").unwrap();
    fs::write(&occupied, b"older native scene").unwrap();
    fs::write(&reserved, b"reserved sidecar").unwrap();
    editor.state.active_scene_name = "Imported".into();
    editor.state.scene_document.legacy_scene_source = Some(source.clone());

    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    assert_eq!(editor.state.active_modal, ActiveModal::SceneSaveAs);
    let theme = crate::theme_ext::build_ide_theme();
    let tree = crate::workspace::build_editor_ui_tree(&theme, &mut editor.app, &editor.state, 880.0, 640.0);
    for index in 0..crate::scene_document::save_as::LEGACY_NOTICE.len() {
        assert!(crate::workspace::find_rect(&tree, &format!("SceneSaveAsLegacy{index}")).is_some());
    }
    assert!(!copy.exists());
    editor.key(KeyCode::Escape, ModifiersState::empty());
    assert!(editor.state.scene_dirty && editor.state.active_scene_path.is_none());
    assert_eq!(editor.state.scene_document.legacy_scene_source.as_ref(), Some(&source));

    editor.action("SaveSceneAsBtn");
    editor.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(editor.state.active_modal, ActiveModal::SceneSaveAs);
    assert!(!copy.exists());
    editor.key(KeyCode::Escape, ModifiersState::empty());
    editor.action("SaveSceneBtn");
    editor.click("SceneSaveAsCreate");
    assert_eq!(editor.state.active_scene_path.as_ref(), Some(&copy));
    assert!(editor.state.scene_document.legacy_scene_source.is_none());
    assert_eq!(fs::read(&source).unwrap(), b"legacy");
    assert_eq!(fs::read(&occupied).unwrap(), b"older native scene");
    assert_eq!(fs::read(&reserved).unwrap(), b"reserved sidecar");
    assert!(me_asset::AssetMeta::sidecar_path(&copy).is_file());

    editor.state.open_scene_document(&copy, &mut editor.app).unwrap();
    assert!(editor.state.scene_document.legacy_scene_source.is_none());
}

#[test]
fn legacy_scene_leave_defaults_to_cancel_and_saves_only_after_confirmation() {
    let mut editor = Editor::dirty();
    let folder = editor.state.assets_root.join("scenes");
    let source = folder.join("Imported.mscene");
    let copy = source.with_extension("mscene.ron");
    fs::write(&source, b"legacy").unwrap();
    editor.state.active_scene_name = "Imported".into();
    editor.state.scene_document.legacy_scene_source = Some(source.clone());

    editor.exit();
    assert_eq!(editor.state.active_modal, ActiveModal::SceneLeave);
    let theme = crate::theme_ext::build_ide_theme();
    let tree = crate::workspace::build_editor_ui_tree(&theme, &mut editor.app, &editor.state, 880.0, 640.0);
    assert!(crate::workspace::find_rect(&tree, "SceneLeaveLegacy2").is_some());
    editor.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(editor.state.active_modal, ActiveModal::None);
    assert!(editor.state.window_action.is_none());
    assert!(!copy.exists());

    editor.exit();
    editor.click("SceneLeaveSave");
    assert_eq!(editor.state.active_scene_path.as_ref(), Some(&copy));
    assert!(editor.state.scene_document.legacy_scene_source.is_none());
    assert_eq!(editor.state.window_action, Some(WindowAction::CloseConfirmed));
    assert_eq!(fs::read(&source).unwrap(), b"legacy");
}

#[test]
fn deleted_binary_save_as_preserves_format_and_never_recreates_old_path() {
    let mut editor = Editor::dirty();
    let old = editor.state.assets_root.join("scenes/Tracked.mscene.bin");
    crate::scene_document::save_scene_document(&old, "assets/scenes/Tracked.mscene.bin", &crate::canvas_ops::new_2d_template()).unwrap();
    editor.state.open_scene_document(&old, &mut editor.app).unwrap();
    editor.state.spawn_gameobject("empty", None, &mut editor.app);
    fs::remove_file(&old).unwrap();
    fs::remove_file(me_asset::AssetMeta::sidecar_path(&old)).unwrap();
    editor.action("SaveSceneBtn");
    editor.action("SaveSceneAsBtn");
    editor.input.handle_ime_commit("Tracked", &mut editor.state);
    editor.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(editor.state.active_modal, ActiveModal::SceneSaveAs);
    editor.input.handle_ime_commit("2", &mut editor.state);
    editor.key(KeyCode::Enter, ModifiersState::empty());
    let path = old.with_file_name("Tracked2.mscene.bin");
    assert_eq!(editor.state.active_scene_path.as_ref(), Some(&path));
    assert!(!old.exists() && !me_asset::AssetMeta::sidecar_path(&old).exists());
    assert_eq!(me_scene::format::load_scene_bin(&path).unwrap().name, "Tracked2");
    assert!(me_asset::AssetMeta::sidecar_path(&path).is_file());
    editor.state.enter_play_mode(&mut editor.app);
    editor.action("SaveSceneAsBtn");
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL | ModifiersState::SHIFT);
    assert!(editor.state.is_playing && editor.state.scene_document.scene_save_as.is_none());
    assert_eq!(editor.state.active_scene_path.as_ref(), Some(&path));
}

#[test]
fn open_scene_filters_current_project_and_keeps_dirty_scene_and_history_on_cancel_or_failure() {
    use crate::scene_document::open_recent;
    use winit::event::Ime;
    let mut editor = Editor::dirty();
    open_recent::enable_history(&mut editor.state);
    let folder = editor.state.assets_root.join("scenes");
    let path = folder.join("森林.mscene.ron");
    me_scene::save_scene_ron(&path, &crate::canvas_ops::new_2d_template()).unwrap();
    let broken = folder.join("Broken.mscene.ron");
    fs::write(&broken, b"bad scene").unwrap();
    let environment = editor.state.project_root.join(me_project::PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
    fs::create_dir_all(environment.parent().unwrap()).unwrap();
    fs::write(&environment, "(exposure_ev: 1.5)").unwrap();
    let previous_exposure = crate::preview_lighting::viewport_environment(&editor.state).exposure_ev;
    assert_ne!(previous_exposure, 1.5);
    editor.state.game_window_focus(&mut editor.app, true);
    editor.state.refresh_assets();
    let previous = (editor.state.selected, editor.history());
    editor.state.mixer.asset.scene_load_policy = me_project::audio_mixer::SceneLoadMixerPolicy::KeepCurrentSnapshot;
    editor.key(KeyCode::KeyO, ModifiersState::CONTROL);
    assert_eq!(editor.state.active_modal, ActiveModal::SceneOpen);
    editor.state.sync_replay_ime(&mut editor.app);
    editor.state.route_native_ime(&mut editor.app, Ime::Commit("scenes/森林".into()));
    editor.click("SceneOpenRow0");
    assert_eq!(editor.state.active_modal, ActiveModal::SceneLeave);
    editor.click("SceneLeaveCancel");
    assert!(editor.state.scene_document.recent_scenes.paths.is_empty());
    assert_eq!(crate::preview_lighting::viewport_environment(&editor.state).exposure_ev, previous_exposure);
    editor.action("OpenSceneBtn");
    editor.input.handle_ime_commit("broken", &mut editor.state);
    editor.key(KeyCode::Enter, ModifiersState::empty());
    editor.action("SceneLeaveDiscard");
    assert!(editor.state.scene_dirty && editor.state.scene_document.recent_scenes.paths.is_empty());
    assert_eq!((editor.state.selected, editor.history()), previous);
    assert_eq!(crate::preview_lighting::viewport_environment(&editor.state).exposure_ev, previous_exposure);
    editor.action("OpenSceneBtn");
    editor.input.handle_ime_commit(r"scenes\森林", &mut editor.state);
    editor.click("SceneOpenConfirm");
    editor.action("SceneLeaveDiscard");
    assert_eq!(editor.state.active_scene_path.as_ref(), Some(&path));
    assert_eq!(editor.state.scene_document.recent_scenes.paths, vec![path.clone()]);
    assert_eq!(crate::preview_lighting::viewport_environment(&editor.state).exposure_ev, 1.5);
    assert!(editor.state.mixer.dirty());
    editor.state.spawn_gameobject("empty", None, &mut editor.app);
    editor.action("SaveSceneAsBtn");
    editor.input.handle_ime_commit("Other", &mut editor.state);
    editor.action("SceneSaveAsCreate");
    let other = folder.join("Other.mscene.ron");
    assert_eq!(editor.state.scene_document.recent_scenes.paths, vec![other.clone(), path.clone()]);
    let mut reopened = EditorState::for_project(editor.state.project_root.clone(), editor.state.assets_root.clone());
    open_recent::enable_history(&mut reopened);
    assert_eq!(reopened.scene_document.recent_scenes.paths, vec![other.clone(), path.clone()]);
    fs::write(&environment, "(exposure_ev: -1.5)").unwrap();
    editor.state.open_menu = crate::state::OpenMenu::File;
    editor.click("OpenRecentBtn");
    editor.key(KeyCode::ArrowDown, ModifiersState::empty());
    editor.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(editor.state.active_scene_path.as_ref(), Some(&path));
    assert_eq!(editor.state.scene_document.recent_scenes.paths, vec![path, other]);
    assert_eq!(crate::preview_lighting::viewport_environment(&editor.state).exposure_ev, -1.5);
}

fn tracked_dirty_scene() -> (Editor, PathBuf) {
    let mut editor = Editor::dirty();
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    let path = editor.state.active_scene_path.clone().unwrap();
    editor.state.open_scene_document(&path, &mut editor.app).unwrap();
    editor.state.spawn_gameobject("empty", None, &mut editor.app);
    (editor, path)
}

#[test]
fn scene_save_rejects_missing_malformed_and_wrong_importer_sidecars_without_losing_draft() {
    for external in ["missing", "malformed", "wrong importer"] {
        let (mut editor, path) = tracked_dirty_scene();
        let sidecar = me_asset::AssetMeta::sidecar_path(&path);
        let original_scene = fs::read(&path).unwrap();
        match external {
            "missing" => fs::remove_file(&sidecar).unwrap(),
            "malformed" => fs::write(&sidecar, b"not valid RON").unwrap(),
            "wrong importer" => {
                let mut meta = me_asset::AssetMeta::read(&path, &editor.state.rel_path(&path), me_asset::ImporterKind::Scene).unwrap();
                meta.importer = me_asset::ImporterKind::Raw;
                meta.write(&path).unwrap();
            }
            _ => unreachable!(),
        }
        let external_meta = fs::read(&sidecar).ok();
        let history = editor.history();
        editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
        assert!(editor.state.scene_document.scene_save_conflict.is_some(), "{external}");
        assert!(editor.state.scene_dirty, "{external}");
        assert_eq!(editor.history(), history, "{external}");
        assert_eq!(fs::read(&path).unwrap(), original_scene, "{external}");
        assert_eq!(fs::read(&sidecar).ok(), external_meta, "{external}");
    }
}

#[test]
fn scene_save_rejects_changed_guid_then_reload_rebinds_and_allows_retry() {
    let (mut editor, path) = tracked_dirty_scene();
    let sidecar = me_asset::AssetMeta::sidecar_path(&path);
    let original_scene = fs::read(&path).unwrap();
    let mut external = me_asset::AssetMeta::read(&path, &editor.state.rel_path(&path), me_asset::ImporterKind::Scene).unwrap();
    external.guid = me_base::AssetGuid::from_hash(b"external replacement scene identity");
    external.write(&path).unwrap();
    let external_meta = fs::read(&sidecar).unwrap();
    let history = editor.history();

    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    assert!(editor.state.scene_document.scene_save_conflict.unwrap().contains("GUID changed"));
    assert!(editor.state.scene_dirty);
    assert_eq!(editor.history(), history);
    assert_eq!(fs::read(&path).unwrap(), original_scene);
    assert_eq!(fs::read(&sidecar).unwrap(), external_meta);

    editor.state.open_scene_document(&path, &mut editor.app).unwrap();
    assert!(!editor.state.scene_dirty && editor.state.scene_document.scene_save_conflict.is_none());
    editor.state.spawn_gameobject("empty", None, &mut editor.app);
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    assert!(!editor.state.scene_dirty);
    assert_eq!(me_asset::AssetMeta::read(&path, &editor.state.rel_path(&path), me_asset::ImporterKind::Scene).unwrap().guid, external.guid);
}

#[test]
fn tracked_save_allows_import_settings_changes_when_scene_guid_is_preserved() {
    let (mut editor, path) = tracked_dirty_scene();
    let mut external = me_asset::AssetMeta::read(&path, &editor.state.rel_path(&path), me_asset::ImporterKind::Scene).unwrap();
    let guid = external.guid;
    external.texture.max_size = 1024;
    external.write(&path).unwrap();
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    assert!(!editor.state.scene_dirty && editor.state.scene_document.scene_save_conflict.is_none());
    let saved = me_asset::AssetMeta::read(&path, &editor.state.rel_path(&path), me_asset::ImporterKind::Scene).unwrap();
    assert_eq!(saved.guid, guid);
    assert_eq!(saved.texture.max_size, 1024);
}

#[test]
fn explicit_scene_output_publishes_a_pair_then_tracks_the_saved_identity() {
    for ext in ["ron", "bin"] {
        let mut editor = Editor::dirty();
        let path = editor.state.project_root.join(format!("outside/Export.mscene.{ext}"));
        let sidecar = me_asset::AssetMeta::sidecar_path(&path);
        editor.state.active_scene_path = Some(path.clone());
        editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
        assert!(!editor.state.scene_dirty, "{}", editor.state.status_message);
        assert!(path.is_file());
        let original = fs::read(&sidecar).unwrap();
        let bytes = fs::read(&path).unwrap();
        editor.state.spawn_gameobject("empty", None, &mut editor.app);
        editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
        assert!(!editor.state.scene_dirty, "{}", editor.state.status_message);
        assert_ne!(fs::read(&path).unwrap(), bytes);
        assert_eq!(fs::read(&sidecar).unwrap(), original);
    }
}

#[test]
fn explicit_scene_output_rejects_existing_asset_or_orphan_identity() {
    for orphan in [true, false] {
        let mut editor = Editor::dirty();
        let path = editor.state.project_root.join("Collision.mscene.ron");
        let meta = me_asset::AssetMeta::sidecar_path(&path);
        let (occupied, absent) = if orphan { (&meta, &path) } else { (&path, &meta) };
        fs::write(occupied, b"external").unwrap();
        editor.state.active_scene_path = Some(path.clone());
        editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
        assert!(editor.state.scene_dirty && editor.state.scene_document.scene_save_conflict.is_some());
        assert_eq!(fs::read(occupied).unwrap(), b"external");
        assert!(!absent.exists());
    }
}

#[test]
fn tracked_scene_without_sidecar_can_receive_its_first_identity_on_save() {
    let mut editor = Editor::dirty();
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    let path = editor.state.active_scene_path.clone().unwrap();
    let sidecar = me_asset::AssetMeta::sidecar_path(&path);
    fs::remove_file(&sidecar).unwrap();
    editor.state.open_scene_document(&path, &mut editor.app).unwrap();
    assert_eq!(editor.state.scene_document.scene_meta_identity.as_ref().unwrap().1, crate::state::SceneMetaIdentity::Missing);
    editor.state.spawn_gameobject("empty", None, &mut editor.app);
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    assert!(!editor.state.scene_dirty);
    assert_eq!(me_asset::AssetMeta::read(&path, &editor.state.rel_path(&path), me_asset::ImporterKind::Scene).unwrap().importer, me_asset::ImporterKind::Scene);
}

#[test]
fn save_as_keeps_old_sidecar_conflict_separate_from_new_scene_identity() {
    let (mut editor, old) = tracked_dirty_scene();
    let old_scene = fs::read(&old).unwrap();
    let old_meta = me_asset::AssetMeta::sidecar_path(&old);
    let mut external = me_asset::AssetMeta::read(&old, &editor.state.rel_path(&old), me_asset::ImporterKind::Scene).unwrap();
    external.guid = me_base::AssetGuid::from_hash(b"external scene identity before save as");
    external.write(&old).unwrap();
    let external_meta = fs::read(&old_meta).unwrap();

    editor.action("SaveSceneAsBtn");
    editor.input.handle_ime_commit("RecoveredCopy", &mut editor.state);
    editor.key(KeyCode::Enter, ModifiersState::empty());
    let saved_as = old.with_file_name("RecoveredCopy.mscene.ron");
    assert_eq!(editor.state.active_scene_path.as_ref(), Some(&saved_as));
    assert!(!editor.state.scene_dirty);
    assert_eq!(fs::read(&old).unwrap(), old_scene);
    assert_eq!(fs::read(&old_meta).unwrap(), external_meta);
    assert_ne!(me_asset::AssetMeta::read(&saved_as, &editor.state.rel_path(&saved_as), me_asset::ImporterKind::Scene).unwrap().guid, external.guid);
}

#[test]
fn open_scene_rechecks_the_file_after_leave_and_skips_external_outputs_and_deleted_recents() {
    let mut editor = Editor::dirty();
    let path = editor.state.assets_root.join("scenes/Next.mscene.bin");
    me_scene::format::save_scene_bin(&path, &crate::canvas_ops::new_2d_template()).unwrap();
    editor.state.refresh_assets();
    editor.action("OpenSceneBtn");
    editor.click("SceneOpenRow0");
    fs::remove_file(&path).unwrap();
    editor.action("SceneLeaveDiscard");
    assert!(editor.state.scene_dirty && editor.state.scene_document.recent_scenes.paths.is_empty());
    let external = editor.state.project_root.join("Export.mscene.ron");
    editor.state.active_scene_path = Some(external.clone());
    assert!(editor.state.try_save_current_scene(&mut editor.app));
    assert!(external.is_file() && editor.state.scene_document.recent_scenes.paths.is_empty());
    editor.state.active_scene_path = None;
    assert!(editor.state.try_save_current_scene(&mut editor.app));
    let local = editor.state.active_scene_path.clone().unwrap();
    assert_eq!(editor.state.scene_document.recent_scenes.paths, vec![local.clone()]);
    editor.action("OpenRecentBtn");
    fs::remove_file(&local).unwrap();
    editor.click("SceneOpenRow0");
    assert_eq!(editor.state.active_modal, ActiveModal::SceneOpen);
    editor.key(KeyCode::Escape, ModifiersState::empty());
    assert_eq!(editor.state.active_scene_path, Some(local));
}

#[test]
fn open_during_play_keeps_the_running_world_until_the_scene_choice_is_confirmed() {
    let mut editor = Editor::dirty();
    let path = editor.state.assets_root.join("scenes/Target.mscene.ron");
    me_scene::save_scene_ron(&path, &crate::canvas_ops::new_2d_template()).unwrap();
    editor.state.refresh_assets();
    editor.state.enter_play_mode(&mut editor.app);
    editor.action("OpenSceneBtn");
    editor.action("SceneOpenConfirm");
    editor.action("SceneLeaveCancel");
    assert!(editor.state.is_playing && editor.state.scene_document.recent_scenes.paths.is_empty());
    editor.action("OpenSceneBtn");
    editor.action("SceneOpenConfirm");
    editor.action("SceneLeaveDiscard");
    assert!(!editor.state.is_playing && !editor.state.scene_dirty);
    assert_eq!(editor.state.active_scene_path, Some(path.clone()));
    assert_eq!(editor.state.scene_document.recent_scenes.paths, vec![path]);
}
