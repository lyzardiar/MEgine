use super::*;
use crate::{build_scenes::{command, draw}, state::ActiveModal};
use me_asset::{AssetMeta, ImporterKind};

const ADD: &str = "Btn_BuildAddOpenScene";

fn project() -> (me_project::StagingDir, EditorState, PathBuf) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/emptyactions/checks");
    fs::create_dir_all(&base).unwrap();
    let dir = me_project::StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let root = dir.path();
    let assets = root.join("assets");
    fs::create_dir(&assets).unwrap();
    let path = assets.join("Example.mscene.ron");
    fs::write(root.join("meproject.ron"), r#"(schema_version:1,name:"Test",engine_version:"2.0.0",startup_scene:"assets/Example.mscene.ron")"#).unwrap();
    let scene = me_scene::capture_scene_document(&mut me_ecs::World::new(), "Example");
    me_scene::save_scene_ron(&path, &scene).unwrap();
    AssetMeta::for_path("assets/Example.mscene.ron", ImporterKind::Scene).write(&path).unwrap();
    let mut state = EditorState::for_project(root.into(), assets);
    state.active_modal = ActiveModal::BuildSettings;
    state.build_scenes = Draft::load(root).unwrap();
    state.active_scene_path = Some(path.clone());
    (dir, state, path)
}

fn assert_disabled(state: &EditorState, id: &str, reason: &str) {
    let mut tree = UiTree::new();
    let pane = tree.spawn("SceneSettings", WidgetKind::Panel, UiStyle::default());
    draw(&mut tree, pane, state);
    let (_, node) = tree.iter().find(|(_, node)| node.name == id).unwrap();
    assert!(node.style.hit_test_transparent);
    let expected = if id == ADD { format!("Add Open Scene  ·  {reason}") } else { reason.into() };
    assert!(matches!(&node.kind, WidgetKind::Label { text, .. } if text == &expected));
}

#[test]
fn unavailable_open_scene_and_empty_relink_do_not_mutate_draft_or_history() {
    let (_dir, mut state, path) = project();
    let mut app = me_app::App::new();
    assert_disabled(&state, ADD, "In List");
    assert_disabled(&state, "Btn_BuildRelink_0", "Relink");
    assert!(command(&mut state, &mut app, "Btn_BuildRelink_0"));
    assert!(state.build_scenes.picker.is_none());
    assert!(command(&mut state, &mut app, ADD));
    state.active_scene_path = None;
    assert_disabled(&state, ADD, "Open or save a scene first");
    assert!(command(&mut state, &mut app, ADD));
    assert!(state.build_scenes.undo.is_empty());
    assert_eq!(state.build_scenes.rows.len(), 1);
    state.active_scene_path = Some(path);
    assert!(command(&mut state, &mut app, "Btn_BuildRemove_0"));
    assert!(current(&state, false).is_ok());
    assert!(command(&mut state, &mut app, ADD));
    assert_eq!(state.build_scenes.rows.len(), 1);
    assert_eq!(state.build_scenes.undo.len(), 2);
    assert_disabled(&state, ADD, "In List");
}

#[test]
fn binary_scene_is_addable_saved_and_checked_on_reopen() {
    let (_dir, mut state, _) = project();
    let mut app = me_app::App::new();
    let relative = "assets/Playable.mscene.bin";
    let binary = state.project_root.join(relative);
    let scene = me_scene::capture_scene_document(&mut me_ecs::World::new(), "Playable");
    me_scene::save_scene_bin(&binary, &scene).unwrap();
    AssetMeta::for_path(relative, ImporterKind::Scene).write(&binary).unwrap();
    state.build_scenes = Draft::load(&state.project_root).unwrap();
    state.active_scene_path = Some(binary.clone());
    assert_eq!(current(&state, false).unwrap().path, relative);
    assert!(command(&mut state, &mut app, ADD));
    assert_disabled(&state, ADD, "In List");
    assert!(command(&mut state, &mut app, "Btn_BuildSaveManifest"));
    let saved = Draft::load(&state.project_root).unwrap();
    assert_eq!(saved.rows.len(), 2);
    assert_eq!(saved.rows[1].path, relative);
    assert!(saved.valid());
    fs::write(&binary, b"truncated").unwrap();
    let damaged = Draft::load(&state.project_root).unwrap();
    assert_eq!(damaged.issue(&damaged.rows[1]), Some("SceneCorruptOrUnsupported"));
    assert!(!damaged.valid());
}

#[test]
fn add_revalidates_stale_choices_and_rejects_duplicate_guid_and_corrupt_data() {
    let (_dir, mut state, path) = project();
    let mut app = me_app::App::new();
    state.build_scenes.rows.clear();
    assert!(current(&state, false).is_ok());
    let copy = state.assets_root.join("Other.mscene.ron");
    fs::copy(&path, &copy).unwrap();
    fs::copy(AssetMeta::sidecar_path(&path), AssetMeta::sidecar_path(&copy)).unwrap();
    assert!(command(&mut state, &mut app, ADD));
    assert!(state.build_scenes.notice.contains("duplicate"));
    let meta = AssetMeta::sidecar_path(&path);
    fs::write(&meta, format!("guid: {}", state.build_scenes.choices[0].guid)).unwrap();
    assert_disabled(&state, ADD, "Invalid scene meta");
    assert!(command(&mut state, &mut app, ADD));
    fs::copy(AssetMeta::sidecar_path(&copy), &meta).unwrap();
    fs::write(&path, "bad").unwrap();
    assert_disabled(&state, ADD, "Unreadable scene");
    assert!(command(&mut state, &mut app, ADD));
    fs::remove_file(&path).unwrap();
    assert_disabled(&state, ADD, "Scene missing");
    assert!(command(&mut state, &mut app, ADD));
    assert!(state.build_scenes.rows.is_empty() && state.build_scenes.undo.is_empty());
}

#[test]
fn relink_can_fix_a_changed_guid_without_adding_another_row() {
    let (_dir, mut state, _) = project();
    let mut app = me_app::App::new();
    let guid = state.build_scenes.rows[0].guid;
    state.build_scenes.rows[0].guid = me_base::AssetGuid::from_hash(b"previous");
    assert_disabled(&state, ADD, "In List");
    assert!(command(&mut state, &mut app, "Btn_BuildRelink_0"));
    assert_eq!(state.build_scenes.picker, Some(0));
    assert!(command(&mut state, &mut app, "SceneChoice_0"));
    assert_eq!(state.build_scenes.rows.len(), 1);
    assert_eq!(state.build_scenes.rows[0].guid, guid);
    assert_eq!(state.build_scenes.undo.len(), 1);
}

#[test]
fn implicit_orca_startups_pass_web_preflight_with_original_manifest_and_guid() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (project, startup) in [
        ("assets/pbr-showcase", "scenes/Main.mscene"),
        ("demos/quaternius-stylized-nature", "assets/scenes/Main.mscene"),
    ] {
        let root = workspace.join(project).canonicalize().unwrap();
        let manifest = fs::read(root.join(me_project::PROJECT_FILE)).unwrap();
        let mut state = EditorState::for_project(root.clone(), me_project::asset_mount(&root));
        state.active_modal = ActiveModal::BuildSettings;
        state.build_target = crate::state::BuildTarget::WebWasm;
        state.build_scenes = Draft::load(&root).unwrap();
        assert!(state.build_scenes.legacy);
        assert_eq!(crate::player_build::blocked(&state), None, "{project}");
        let (source, rows) = state.build_scenes.saved_build_inputs();
        assert_eq!(source, manifest);
        let [row] = rows.as_slice() else { panic!("expected an implicit startup row for {project}"); };
        assert_eq!(row.path, startup);
        assert_eq!(row.guid, AssetMeta::read(&root.join(startup), startup, ImporterKind::Scene).unwrap().guid);
    }
}

#[test]
fn unreadable_orca_startup_blocks_web_before_and_after_saving() {
    let (_dir, mut state, _) = project();
    let mut disabled = state.build_scenes.rows[0].clone();
    disabled.enabled = false;
    let relative = "assets/Orca.mscene";
    let path = state.project_root.join(relative);
    fs::write(&path, b"{").unwrap();
    AssetMeta::for_path(relative, ImporterKind::Scene).write(&path).unwrap();
    fs::write(state.project_root.join(me_project::PROJECT_FILE),
        format!(r#"(schema_version:1,name:"Test",engine_version:"2.0.0",startup_scene:{relative:?})"#)).unwrap();
    state.build_scenes = Draft::load(&state.project_root).unwrap();
    let save = |state: &mut EditorState| {
        assert!(crate::build_scenes::key(state, winit::keyboard::KeyCode::KeyS, true, false, false));
        assert!(state.build_scenes.notice.is_empty(), "{}", state.build_scenes.notice);
    };
    state.build_target = crate::state::BuildTarget::WebWasm;
    assert!(crate::player_build::blocked(&state).unwrap().contains(relative));

    state.build_scenes.edit(|rows| rows.insert(0, disabled));
    assert_eq!(crate::player_build::blocked(&state), Some("Save the modified scene list before building."));
    save(&mut state);
    assert!(!state.build_scenes.legacy);
    assert!(crate::player_build::blocked(&state).unwrap().contains(relative));

    state.build_scenes = Draft::load(&state.project_root).unwrap();
    assert!(!state.build_scenes.rows[0].enabled);
    assert!(crate::player_build::blocked(&state).unwrap().contains(relative));
    state.build_target = crate::state::BuildTarget::AndroidApk;
    assert_eq!(crate::player_build::blocked(&state), None);

    state.build_target = crate::state::BuildTarget::WebWasm;
    fs::write(path, br#"{"version":2,"world":{"entities":[]}}"#).unwrap();
    save(&mut state);
    assert_eq!(crate::player_build::blocked(&state), None);
}
