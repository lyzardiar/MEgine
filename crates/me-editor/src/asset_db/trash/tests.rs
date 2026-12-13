use super::*;

mod availability;
use crate::controls::EditorInputController;
use crate::keyboard::EditorKeyInput;
use crate::state::FocusPanel;
use me_asset::{AssetMeta, ImporterKind};
use me_project::StagingDir;
use me_ui::{UiStyle, WidgetKind};
use std::fs;
use winit::{
    event::{ElementState, MouseButton},
    keyboard::KeyCode,
};

// Only the private, newly allocated scratch project is ever modified.
fn scratch() -> StagingDir {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-audit/trash");
    fs::create_dir_all(&root).unwrap();
    StagingDir::new(&root.canonicalize().unwrap()).unwrap()
}

fn project() -> (StagingDir, EditorState) {
    let temp = scratch();
    let assets = temp.path().join("assets");
    fs::create_dir(&assets).unwrap();
    let mut state = EditorState::for_project(temp.path().to_owned(), assets);
    state.focus_panel = FocusPanel::Project;
    (temp, state)
}

fn pair(state: &EditorState) -> PathBuf {
    let path = state.assets_root.join("英雄.prefab.ron");
    fs::write(&path, b"original").unwrap();
    AssetMeta::for_path(&state.rel_path(&path), ImporterKind::Prefab)
        .write(&path)
        .unwrap();
    path
}

fn click(state: &mut EditorState, app: &mut App, id: &str) {
    let mut tree = UiTree::new();
    let root = tree.spawn("root", WidgetKind::Panel, UiStyle::default());
    crate::modal_windows::attach_active_modal(&mut tree, root, app, state, 600.0, 400.0);
    tree.set_root(root);
    tree.compute_layout(600.0, 400.0);
    let rect = crate::controls_ctx::find_named_rect(&tree, id).unwrap();
    let mut input = EditorInputController::default();
    input.cursor_px = [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0];
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, state, app, None);
}

#[test]
fn asset_delete_saved_review_back_cancel_and_scene_change_reconfirmation() {
    let (_temp, mut state) = project();
    let mut app = crate::build_editor_shell_app(true);
    let path = pair(&state);
    let meta = fs::read(AssetMeta::sidecar_path(&path)).unwrap();
    state.refresh_assets();
    state.selected_asset = Some(path.clone());
    state.delete_selected_asset(&app);
    assert!(state.pending_asset_delete.as_ref().unwrap().live.is_empty());
    click(&mut state, &mut app, "AssetDeleteReview");
    assert_eq!(state.active_modal, ActiveModal::AssetReferences);
    assert!(state.project_refs.is_some());
    click(&mut state, &mut app, "ProjectRefsClose");
    assert_eq!(state.active_modal, ActiveModal::AssetDelete);
    assert!(super::super::project_refs::trash_summary(&state, &path).is_some());
    click(&mut state, &mut app, "AssetDeleteCancel");
    assert!(state.project_refs.is_none() && state.pending_asset_delete.is_none());
    assert_eq!(fs::read(&path).unwrap(), b"original");
    assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), meta);

    state.delete_selected_asset(&app);
    let owner = app.world.spawn((
        me_ecs::LocalTransform::IDENTITY, me_physics::Collider2D::default(),
        me_scene::PhysicsMaterial2DPaths { collider: state.rel_path(&path), ..Default::default() },
    )).id();
    click(&mut state, &mut app, "AssetDeleteConfirm");
    assert_eq!(state.active_modal, ActiveModal::AssetDelete);
    let request = state.pending_asset_delete.as_ref().unwrap();
    assert!(request.changed && request.live.len() == 1 && request.live[0].entity == owner);
    assert_eq!(fs::read(&path).unwrap(), b"original");
    fs::write(&path, b"changed by another writer").unwrap();
    click(&mut state, &mut app, "AssetDeleteConfirm");
    assert_eq!(fs::read(&path).unwrap(), b"changed by another writer");
    assert_eq!(fs::read(AssetMeta::sidecar_path(&path)).unwrap(), meta);
    assert_eq!(state.active_modal, ActiveModal::None);
}

#[test]
fn asset_delete_requests_confirmation_and_cancel_is_read_only() {
    let (temp, mut state) = project();
    let mut app = crate::build_editor_shell_app(true);
    let path = pair(&state);
    let meta = AssetMeta::sidecar_path(&path);
    let original = fs::read(&meta).unwrap();
    state.selected_asset = Some(path.clone());
    let mut input = EditorInputController::default();
    let key = |code| EditorKeyInput {
        code: Some(code),
        pressed: true,
        repeat: false,
        text: None,
    };
    input.route_key(key(KeyCode::Delete), &mut state, &mut app, None);
    assert_eq!(state.active_modal, ActiveModal::AssetDelete);
    input.route_key(key(KeyCode::Enter), &mut state, &mut app, None);
    input.route_key(key(KeyCode::Delete), &mut state, &mut app, None);
    assert_eq!(state.active_modal, ActiveModal::AssetDelete);
    input.route_key(key(KeyCode::Escape), &mut state, &mut app, None);
    assert!(state.pending_asset_delete.is_none());
    for id in ["CloseModalBtn", "AssetDeleteCancel"] {
        assert!(crate::control_actions::handle_unity_command(
            "AssetDelBtn",
            &mut state,
            &mut app,
            None
        ));
        assert_eq!(state.active_modal, ActiveModal::AssetDelete);
        click(&mut state, &mut app, id);
        assert_eq!(state.active_modal, ActiveModal::None);
    }
    state.delete_selected_asset(&app);
    assert!(command("ModalBackdrop", &mut state, &mut app));
    assert!(!command("AssetDeleteConfirm", &mut state, &mut app));
    assert_eq!(state.selected_asset, Some(path.clone()));
    assert_eq!(fs::read(&path).unwrap(), b"original");
    assert_eq!(fs::read(meta).unwrap(), original);
    assert!(!temp.path().join("Library/ProjectTrash").exists());
}

#[test]
fn asset_delete_restores_paired_folder_after_restart() {
    let (temp, mut state) = project();
    let mut app = crate::build_editor_shell_app(true);
    let folder = state.assets_root.join("图集");
    let sub = folder.join("nested");
    fs::create_dir_all(&sub).unwrap();
    let file = sub.join("hero.png");
    fs::write(&file, b"sprite").unwrap();
    let mut sprite = AssetMeta::for_path(&state.rel_path(&file), ImporterKind::Sprite);
    sprite.sprite.pixels_per_unit = 250.0;
    sprite.write(&file).unwrap();
    let meta = AssetMeta::sidecar_path(&file);
    let original_meta = fs::read(&meta).unwrap();
    let folder_meta = AssetMeta::sidecar_path(&folder);
    fs::write(&folder_meta, b"legacy-sidecar").unwrap();
    state.open_folder(sub.clone());
    state.selected_asset = Some(folder.clone());
    state.delete_selected_asset(&app);
    assert!(folder.is_dir());
    click(&mut state, &mut app, "AssetDeleteConfirm");
    assert!(!folder.exists() && !folder_meta.exists());
    assert!(state.selected_asset.is_none());
    assert_eq!(state.current_dir, state.assets_root);
    assert!(!state.expanded_dirs.contains(&sub));
    let mut reopened = EditorState::for_project(temp.path().to_owned(), state.assets_root.clone());
    assert!(crate::control_actions::handle_unity_command(
        "AssetRestoreBtn",
        &mut reopened,
        &mut app,
        None
    ));
    assert_eq!(fs::read(file).unwrap(), b"sprite");
    assert_eq!(fs::read(meta).unwrap(), original_meta);
    assert_eq!(fs::read(folder_meta).unwrap(), b"legacy-sidecar");
    assert!(reopened.disk_entries.iter().any(|e| e.path == folder));
}

#[test]
fn asset_delete_rechecks_selection_disk_state_and_protected_paths() {
    let (temp, mut state) = project();
    let mut app = App::new();
    let path = pair(&state);
    let meta = AssetMeta::sidecar_path(&path);
    let other = temp.path().join("outside");
    fs::write(&other, b"untouched").unwrap();
    for denied in [
        state.assets_root.clone(),
        other.clone(),
        state.assets_root.join("../outside"),
        meta.clone(),
    ] {
        state.selected_asset = Some(denied);
        state.delete_selected_asset(&app);
        assert!(state.pending_asset_delete.is_none());
    }
    state.selected_asset = Some(path.clone());
    state.is_playing = true;
    state.delete_selected_asset(&app);
    assert!(state.pending_asset_delete.is_none());
    state.is_playing = false;
    state.project_sprite_slice = 3;
    state.delete_selected_asset(&app);
    assert!(state.pending_asset_delete.is_none());
    state.project_sprite_slice = 0;
    state.delete_selected_asset(&app);
    state.selected_asset = Some(other.clone());
    assert!(command("AssetDeleteConfirm", &mut state, &mut app));
    assert!(path.is_file() && other.is_file());
    state.selected_asset = Some(path.clone());
    state.delete_selected_asset(&app);
    fs::write(&meta, b"edited").unwrap();
    assert!(command("AssetDeleteConfirm", &mut state, &mut app));
    assert_eq!(fs::read(meta).unwrap(), b"edited");
    assert!(path.is_file());
    let scenes = state.assets_root.join("Scenes");
    fs::create_dir(&scenes).unwrap();
    state.active_scene_path = Some(scenes.join("current.mscene.ron"));
    state.selected_asset = Some(scenes);
    state.delete_selected_asset(&app);
    assert!(state.pending_asset_delete.is_none());
}

#[test]
fn asset_delete_restore_refuses_asset_and_sidecar_conflicts() {
    let (_temp, mut state) = project();
    let path = pair(&state);
    let meta = AssetMeta::sidecar_path(&path);
    let original = fs::read(&meta).unwrap();
    let before = storage::inspect(&state, &path).unwrap();
    let location = storage::store(&state, &path, &before).unwrap();
    fs::write(&meta, b"unrelated sidecar").unwrap();
    assert!(storage::restore(&state).is_err());
    assert_eq!(fs::read(&meta).unwrap(), b"unrelated sidecar");
    assert!(!path.exists());
    fs::rename(&meta, state.assets_root.join("other.meta")).unwrap();
    fs::write(&path, b"new asset").unwrap();
    assert!(storage::restore(&state).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"new asset");
    fs::rename(&path, state.assets_root.join("other")).unwrap();
    fs::rename(location.join("payload.meta"), location.join("missing")).unwrap();
    assert!(storage::restore(&state).is_err());
    fs::rename(location.join("missing"), location.join("payload.meta")).unwrap();
    restore(&mut state, &mut App::new());
    assert_eq!(fs::read(&path).unwrap(), b"original");
    assert_eq!(fs::read(&meta).unwrap(), original);
}

#[test]
fn asset_delete_rolls_back_failed_sidecar_move_and_preserves_unpaired_files() {
    let (_temp, state) = project();
    let path = state.assets_root.join("readme.txt");
    let destination = state.assets_root.join("moved.txt");
    fs::write(&path, b"no sidecar").unwrap();
    // Simulate .meta disappearing between preflight and the second rename.
    assert!(storage::move_pair(&path, &destination, true).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"no sidecar");
    assert!(!destination.exists());
    let before = storage::inspect(&state, &path).unwrap();
    storage::store(&state, &path, &before).unwrap();
    assert_eq!(storage::restore(&state).unwrap(), path);
    assert!(!AssetMeta::sidecar_path(&path).exists());
}

#[cfg(unix)]
#[test]
fn asset_delete_rejects_linked_parent_and_linked_trash() {
    use std::os::unix::fs::symlink;
    let (temp, state) = project();
    let outside = temp.path().join("other");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("target"), b"outside").unwrap();
    symlink(&outside, state.assets_root.join("link")).unwrap();
    assert!(storage::inspect(&state, &state.assets_root.join("link/target")).is_err());
    fs::create_dir_all(temp.path().join("Library")).unwrap();
    symlink(&outside, temp.path().join("Library/ProjectTrash")).unwrap();
    let path = pair(&state);
    let before = storage::inspect(&state, &path).unwrap();
    assert!(storage::store(&state, &path, &before).is_err());
    assert!(path.is_file());
    assert_eq!(fs::read(outside.join("target")).unwrap(), b"outside");
}

#[test]
fn asset_delete_flat_project_protects_settings_mount_and_trash() {
    let temp = scratch();
    let root = temp.path();
    for directory in ["scenes", "ProjectSettings", "Library/ProjectTrash"] {
        fs::create_dir_all(root.join(directory)).unwrap();
    }
    let state = EditorState::for_project(root.to_owned(), root.to_owned());
    for directory in ["scenes", "ProjectSettings", "Library", "Library/ProjectTrash"] {
        assert!(storage::inspect(&state, &root.join(directory)).is_err());
    }
    let path = pair(&state);
    let before = storage::inspect(&state, &path).unwrap();
    storage::store(&state, &path, &before).unwrap();
    assert_eq!(storage::restore(&state).unwrap(), path);
}
