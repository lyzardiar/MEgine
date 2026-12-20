use crate::{
    controls::EditorInputController,
    keyboard::EditorKeyInput,
    state::{EditorState, FocusPanel},
};
use me_app::App;
use me_asset::AssetMeta;
use me_ecs::LocalTransform;
use me_project::StagingDir;
use me_ui::WidgetKind;
use std::{fs, path::Path};
use winit::keyboard::{KeyCode, ModifiersState};

#[test]
fn creator_compiler_failure_blocks_play_before_starting_scripts() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/creator-compiler-tests");
    fs::create_dir_all(&base).unwrap();
    let project = StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let root = project.path();
    let assets = root.join("assets");
    fs::create_dir_all(&assets).unwrap();
    fs::create_dir_all(root.join(me_project::creator_scripts::SETTINGS_PATH)).unwrap();

    let mut state = EditorState::for_project(root.into(), assets);
    let mut app = crate::build_editor_shell_app(true);
    state.new_2d_scene(&mut app);
    state.spawn_gameobject("empty", None, &mut app);
    let authored = me_scene::capture_scene_document(&mut app.world, "Author");
    let history = app.world.resource::<me_scene::TransactionLog>().undo_len();
    let dirty = state.scene_dirty;
    state.enter_play_mode_with(&mut app, |_, _, _| panic!("compiler failure allowed stale scripts to start"));
    assert!(!state.is_playing);
    assert_eq!(state.scene_dirty, dirty);
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), history);
    assert_eq!(me_scene::capture_scene_document(&mut app.world, "Author"), authored);
    assert!(state.console_logs.iter().any(|entry| entry.message.contains("CreatorScriptsSettingsUnreadable")));
}

#[test]
fn play_ctrl_s_preserves_scene_and_sidecar_and_reports_to_status_bar() {
    fn tap(input: &mut EditorInputController, state: &mut EditorState, app: &mut App, key: KeyCode) {
        input.modifiers = ModifiersState::CONTROL;
        for pressed in [true, false] {
            input.route_key(EditorKeyInput { code: Some(key), pressed, repeat: false, text: None }, state, app, None);
        }
        input.modifiers = ModifiersState::empty();
    }

    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/play-input-probes");
    fs::create_dir_all(&base).unwrap();
    let project = StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let root = project.path();
    let assets = root.join("assets");
    fs::create_dir_all(assets.join("scenes")).unwrap();
    fs::write(root.join(me_project::PROJECT_FILE),
        r#"(schema_version:1,name:"Play save probe",engine_version:"2.0.0",startup_scene:"assets/scenes/NewScene2D.mscene.ron")"#,
    ).unwrap();
    let mut state = EditorState::for_project(root.into(), assets);
    let mut app = crate::build_editor_shell_app(true);
    let mut input = EditorInputController::default();
    state.new_2d_scene(&mut app);
    state.spawn_gameobject("empty", None, &mut app);

    tap(&mut input, &mut state, &mut app, KeyCode::Digit1);
    assert_eq!(state.focus_panel, FocusPanel::Scene);
    tap(&mut input, &mut state, &mut app, KeyCode::KeyS);
    let path = state.active_scene_path.clone().unwrap();
    let sidecar = AssetMeta::sidecar_path(&path);
    let saved = fs::read(&path).unwrap();
    let saved_meta = fs::read(&sidecar).unwrap();
    assert!(!state.scene_dirty);

    let edit_position = [8.0, 4.0, 0.0];
    state.edit_selected_transform(&mut app, |tr| tr.translation = edit_position, "Edit position");
    assert!(state.scene_dirty);
    tap(&mut input, &mut state, &mut app, KeyCode::KeyP);
    assert!(state.is_playing && !state.is_paused);
    let entity = state.selected.unwrap();
    let runtime_position = [32.0, -2.0, 0.0];
    app.world.get_mut::<LocalTransform>(entity).unwrap().translation = runtime_position;

    tap(&mut input, &mut state, &mut app, KeyCode::KeyS);
    let warning = "Cannot save scene during Play Mode; exit Play Mode first";
    assert_eq!(state.status_message, warning);
    assert!(state.console_logs.iter().any(|entry| entry.level == "WARN" && entry.message == warning));
    let tree = crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut app, &state, 1000.0, 650.0);
    assert!(tree.iter().any(|(_, node)| node.name == "StatusMsg"
        && matches!(&node.kind, WidgetKind::Label { text, .. } if text == warning)));
    assert!(state.is_playing && !state.is_paused && state.scene_dirty);
    assert_eq!(state.active_scene_path.as_ref(), Some(&path));
    assert_eq!(app.world.get::<LocalTransform>(entity).unwrap().translation, runtime_position);
    assert_eq!(fs::read(&path).unwrap(), saved);
    assert_eq!(fs::read(&sidecar).unwrap(), saved_meta);

    tap(&mut input, &mut state, &mut app, KeyCode::KeyP);
    assert!(!state.is_playing && state.scene_dirty);
    let restored = state.selected.unwrap();
    assert_eq!(app.world.get::<LocalTransform>(restored).unwrap().translation, edit_position);
    assert_eq!(fs::read(&path).unwrap(), saved);
    assert_eq!(fs::read(&sidecar).unwrap(), saved_meta);
}
