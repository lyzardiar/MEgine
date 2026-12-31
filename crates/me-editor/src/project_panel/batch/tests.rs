use super::*;
use crate::{
    controls::EditorInputController,
    keyboard::EditorKeyInput,
    project_panel::{build_project_body, rows::Cursor},
    state::OpenMenu,
    workspace::find_rect,
};
use me_asset::{AssetMeta, ImporterKind};
use std::{fs, path::Path};
use winit::event::{ElementState, MouseButton};

struct Project {
    state: EditorState,
    app: App,
    files: Vec<PathBuf>,
    _stage: me_project::StagingDir,
}

fn pair(path: &Path) -> (Vec<u8>, Vec<u8>) {
    (fs::read(path).unwrap(), fs::read(AssetMeta::sidecar_path(path)).unwrap())
}

impl Project {
    fn new(names: &[&str]) -> Self {
        let stage = crate::project_panel::tests::stage();
        let root = stage.path().canonicalize().unwrap();
        let assets = root.join("assets");
        for name in names {
            let path = assets.join(name);
            fs::write(&path, name).unwrap();
            let mut meta = AssetMeta::for_path(&format!("assets/{name}"), ImporterKind::Raw);
            meta.texture.max_size = 1024;
            meta.write(&path).unwrap();
        }
        let mut state = EditorState::for_project(root, assets);
        state.focus_panel = FocusPanel::Project;
        let mut project = Self { state, app: crate::build_editor_shell_app(true), files: Vec::new(), _stage: stage };
        project.select_all();
        project.files = selection::batch_paths(&project.state).unwrap();
        project
    }

    fn panel(&self) -> UiTree {
        let mut tree = UiTree::new();
        let root = build_project_body(&mut tree, &self.state, 760.0, 290.0);
        tree.set_root(root);
        tree.compute_layout(760.0, 290.0);
        tree
    }

    fn select_all(&mut self) {
        self.panel();
        assert!(selection::select_all(&mut self.state));
    }

    fn key(&mut self, code: KeyCode) {
        EditorInputController::default().route_key(EditorKeyInput {
            code: Some(code), pressed: true, repeat: false, text: None,
        }, &mut self.state, &mut self.app, None);
    }

    fn click(&mut self, id: &str) {
        let tree = self.panel();
        let rect = find_rect(&tree, id).unwrap_or_else(|| panic!("missing {id}: {}", self.state.status_message));
        let mut input = EditorInputController::default();
        input.cursor_px = [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0];
        assert_eq!(crate::controls_ctx::hover_name(&tree, input.cursor_px[0], input.cursor_px[1]), id);
        for edge in [ElementState::Pressed, ElementState::Released] {
            input.handle_mouse_button(MouseButton::Left, edge, &tree, &mut self.state, &mut self.app, None);
        }
    }

    fn command(&mut self, id: &str) {
        assert!(crate::control_actions::handle_unity_command(id, &mut self.state, &mut self.app, None));
    }

    fn confirm_id(&self) -> String {
        self.state.project_selection.batch.pending.borrow().as_ref().expect("pending batch review").confirm()
    }

    fn confirm(&mut self) { self.click(&self.confirm_id()); }

    fn undo(&mut self) {
        let id = self.state.project_selection.batch.undo.as_ref().expect("batch undo").command();
        self.click(&id);
    }

    fn rename(&mut self, prefix: &str) {
        self.key(KeyCode::F2);
        assert!(find_rect(&self.panel(), crate::name_edit::PROJECT).is_some());
        assert!(crate::name_edit::insert(&mut self.state, prefix));
        self.key(KeyCode::Enter);
        assert!(self.files.iter().all(|p| p.exists()), "Enter leaves a preview");
        self.confirm();
    }
}

#[test]
fn rename_numbers_in_display_order_keeps_compound_extensions_and_undo_restores_pairs() {
    let mut p = Project::new(&["b.mat.ron", "a.txt"]);
    let before = p.files.iter().map(|path| pair(path)).collect::<Vec<_>>();
    p.rename("角色");
    for (i, path) in p.files.iter().enumerate() {
        let suffix = if path.ends_with("b.mat.ron") { ".mat.ron" } else { ".txt" };
        let moved = path.with_file_name(format!("角色_{:03}{suffix}", i + 1));
        assert!(!path.exists() && !AssetMeta::sidecar_path(path).exists(), "{}", p.state.status_message);
        assert_eq!(pair(&moved), before[i]);
    }
    p.undo();
    for (i, path) in p.files.iter().enumerate() { assert_eq!(pair(path), before[i]); }
    assert!(p.state.project_selection.batch.undo.is_none());
}

#[test]
fn cancelling_name_input_or_filtering_after_preview_invalidates_the_confirmation() {
    let mut p = Project::new(&["a.txt", "b.txt"]);
    p.key(KeyCode::F2);
    assert!(crate::name_edit::insert(&mut p.state, "First"));
    p.key(KeyCode::Escape);
    assert!(find_rect(&p.panel(), "ProjectBatchReview").is_none());
    p.click(RENAME);
    assert!(crate::name_edit::insert(&mut p.state, "Second"));
    p.key(KeyCode::Enter);
    let stale = p.confirm_id();
    p.state.project_search = "a.txt".into();
    p.command(&stale);
    assert!(p.state.project_selection.batch.pending.borrow().is_none());
    assert!(p.files.iter().all(|path| path.is_file()));
    assert!(p.state.project_selection.batch.undo.is_none());
}

#[test]
fn later_rename_conflict_rolls_back_earlier_file_and_leaves_orphan_meta_alone() {
    let mut p = Project::new(&["a.txt", "b.txt"]);
    let before = p.files.iter().map(|path| pair(path)).collect::<Vec<_>>();
    let orphan = p.state.assets_root.join("Name_002.txt.meta");
    fs::write(&orphan, b"reserved").unwrap();
    p.rename("Name");
    assert_eq!(fs::read(orphan).unwrap(), b"reserved");
    assert!(!p.state.assets_root.join("Name_001.txt").exists());
    assert!(!p.state.assets_root.join("Name_001.txt.meta").exists());
    assert!(p.state.project_selection.batch.undo.is_none());
    for (i, path) in p.files.iter().enumerate() { assert_eq!(pair(path), before[i]); }
}

#[test]
fn failed_rename_undo_keeps_the_batch_retryable_after_rollback() {
    let mut p = Project::new(&["a.txt", "b.txt"]);
    let before = p.files.iter().map(|path| pair(path)).collect::<Vec<_>>();
    p.rename("Name");
    fs::write(&p.files[0], b"occupied").unwrap();
    p.undo();
    assert_eq!(fs::read(&p.files[0]).unwrap(), b"occupied");
    assert!(!p.files[1].exists());
    for (i, expected) in before.iter().enumerate() {
        assert_eq!(&pair(&p.state.assets_root.join(format!("Name_{:03}.txt", i + 1))), expected);
    }
    fs::remove_file(&p.files[0]).unwrap();
    p.undo();
    for (i, path) in p.files.iter().enumerate() { assert_eq!(pair(path), before[i]); }
}

#[test]
fn duplicate_regenerates_guids_preserves_settings_and_undo_requires_confirmation() {
    let mut p = Project::new(&["a.txt", "b.txt"]);
    p.state.open_menu = OpenMenu::ProjectContext;
    assert!(matches!(super::super::favorites::context_entry(&p.state), Some(MenuEntry::Submenu { children, .. }) if children.len() == 3));
    p.state.close_menus();
    let before = p.files.iter().map(|path| pair(path)).collect::<Vec<_>>();
    p.click(COPY);
    let copies = ["a_Copy1.txt", "b_Copy1.txt"].map(|name| p.state.assets_root.join(name));
    for (i, path) in copies.iter().enumerate() {
        assert_eq!(pair(&p.files[i]), before[i]);
        assert_eq!(fs::read(path).unwrap(), before[i].0);
        let source = AssetMeta::read(&p.files[i], "", ImporterKind::Raw).unwrap();
        let copy = AssetMeta::read(path, "", ImporterKind::Raw).unwrap();
        assert_ne!(copy.guid, source.guid);
        assert_eq!(copy.texture.max_size, 1024);
    }
    p.undo();
    assert!(copies.iter().all(|path| path.is_file()));
    p.confirm();
    assert!(copies.iter().all(|path| !path.exists() && !AssetMeta::sidecar_path(path).exists()));
    assert!(p.files.iter().all(|path| path.is_file()));
}

#[test]
fn duplicate_rolls_back_on_bad_metadata_and_never_removes_a_modified_copy() {
    let mut p = Project::new(&["a.txt", "b.txt"]);
    let bad = AssetMeta::sidecar_path(&p.files[1]);
    let original = fs::read(&bad).unwrap();
    fs::write(&bad, b"invalid").unwrap();
    p.command(COPY);
    assert!(p.state.project_selection.batch.undo.is_none());
    assert!(!p.state.assets_root.join("a_Copy1.txt").exists());
    assert!(!p.state.assets_root.join("a_Copy1.txt.meta").exists());
    assert_eq!(fs::read(&bad).unwrap(), b"invalid");
    fs::write(bad, original).unwrap();
    p.select_all();
    p.command(COPY);
    let changed = p.state.assets_root.join("a_Copy1.txt");
    fs::write(&changed, b"changed").unwrap();
    p.undo();
    assert_eq!(fs::read(changed).unwrap(), b"changed");
    assert!(p.state.assets_root.join("b_Copy1.txt").is_file());
    assert!(p.state.project_selection.batch.pending.borrow().is_none());
}

#[test]
fn failed_duplicate_undo_restores_copies_and_rechecks_references_on_retry() {
    let mut p = Project::new(&["a.txt", "b.txt"]);
    p.command(COPY);
    let copies = ["a_Copy1.txt", "b_Copy1.txt"].map(|name| p.state.assets_root.join(name));
    let before = copies.each_ref().map(|path| pair(path));
    p.undo();
    p.app.world.spawn((
        me_ecs::LocalTransform::IDENTITY, me_physics::Collider2D::default(),
        me_scene::PhysicsMaterial2DPaths { collider: p.state.rel_path(&copies[0]), ..Default::default() },
    ));
    p.confirm();
    assert!(p.state.status_message.contains("references changed"), "{}", p.state.status_message);
    assert_eq!(copies.each_ref().map(|path| pair(path)), before);
    p.undo();
    p.click("ProjBatchNext");
    p.click("ProjBatchScene");
    assert_eq!(p.state.hierarchy_search, format!("ref:{}", p.state.rel_path(&copies[0])));
    p.confirm();
    assert!(copies.iter().all(|path| !path.exists() && !AssetMeta::sidecar_path(path).exists()));
    assert!(p.files.iter().all(|path| path.is_file()));
}

#[test]
fn delete_review_cancel_reselection_and_stale_confirm_never_write() {
    let mut p = Project::new(&["a.txt", "b.txt"]);
    p.key(KeyCode::Delete);
    let stale = p.confirm_id();
    p.click("ProjBatchRefs");
    assert_eq!(p.state.active_modal, ActiveModal::AssetReferences);
    p.command("ProjectRefsClose");
    p.click(CANCEL);
    p.key(KeyCode::Delete);
    p.command(&stale);
    let current = p.confirm_id();
    selection::modified_click(&mut p.state, Cursor::Asset(p.files[1].clone()), true, false);
    p.command(&current);
    p.select_all();
    p.key(KeyCode::Delete);
    let target = AssetMeta::sidecar_path(&p.files[1]);
    fs::write(&target, b"modified after review").unwrap();
    p.confirm();
    assert_eq!(fs::read(target).unwrap(), b"modified after review");
    assert!(p.files.iter().all(|path| path.exists()));
    assert!(!p.state.project_root.join("Library/ProjectTrash").exists());
    assert!(p.state.pending_asset_delete.is_none());
}

#[test]
fn new_live_reference_on_second_file_rolls_back_the_first_delete() {
    let mut p = Project::new(&["a.txt", "b.txt"]);
    let before = p.files.iter().map(|path| pair(path)).collect::<Vec<_>>();
    p.key(KeyCode::Delete);
    p.app.world.spawn((
        me_ecs::LocalTransform::IDENTITY, me_physics::Collider2D::default(),
        me_scene::PhysicsMaterial2DPaths { collider: p.state.rel_path(&p.files[1]), ..Default::default() },
    ));
    p.confirm();
    assert!(p.state.status_message.contains("references changed"), "{}", p.state.status_message);
    for (i, path) in p.files.iter().enumerate() { assert_eq!(pair(path), before[i]); }
    assert_eq!(p.state.active_modal, ActiveModal::None);
    assert!(p.state.project_selection.batch.undo.is_none());
}

#[test]
fn confirmed_delete_undo_preflights_the_whole_stack_and_rejects_foreign_deletion() {
    let mut p = Project::new(&["a.txt", "b.txt"]);
    let before = p.files.iter().map(|path| pair(path)).collect::<Vec<_>>();
    p.click(DELETE);
    p.confirm();
    assert!(p.files.iter().all(|path| !path.exists() && !AssetMeta::sidecar_path(path).exists()), "{}", p.state.status_message);
    let other = p.state.assets_root.join("other.txt");
    fs::write(&other, b"other").unwrap();
    p.state.selected_asset = Some(other.clone());
    p.state.delete_selected_asset(&p.app);
    p.command("AssetDeleteConfirm");
    p.undo();
    assert!(!other.exists() && p.files.iter().all(|path| !path.exists()));
    trash::restore(&mut p.state, &mut p.app);
    assert_eq!(fs::read(other).unwrap(), b"other");
    let blocker = AssetMeta::sidecar_path(&p.files[0]);
    fs::write(&blocker, b"reserved").unwrap();
    p.undo();
    assert_eq!(fs::read(&blocker).unwrap(), b"reserved");
    assert!(p.files.iter().all(|path| !path.exists()));
    fs::remove_file(blocker).unwrap();
    let mut entries = fs::read_dir(p.state.project_root.join("Library/ProjectTrash")).unwrap()
        .map(|entry| entry.unwrap().path()).collect::<Vec<_>>();
    entries.sort_unstable();
    let meta = entries[0].join("payload.meta");
    fs::write(&meta, b"tampered").unwrap();
    p.undo();
    assert_eq!(fs::read(&meta).unwrap(), b"tampered");
    assert!(p.files.iter().all(|path| !path.exists()));
    fs::write(meta, &before[0].1).unwrap();
    p.undo();
    assert!(p.state.project_selection.batch.undo.is_none(), "{}", p.state.status_message);
    for (i, path) in p.files.iter().enumerate() { assert_eq!(pair(path), before[i]); }
}

#[test]
fn refuses_slices_folders_play_mode_and_active_scene_without_touching_files() {
    let mut p = Project::new(&["a.txt", "b.txt"]);
    let slice = Cursor::Slice { path: p.files[0].clone(), key: me_asset::SpriteKey { guid: me_base::AssetGuid::from_hash(b"test"), slice_id: 1 } };
    selection::modified_click(&mut p.state, slice, true, false);
    p.command(COPY);
    assert!(p.state.status_message.contains("slices"));
    p.select_all();
    p.state.is_playing = true;
    p.command(DELETE);
    p.state.is_playing = false;
    assert!(p.state.project_selection.batch.pending.borrow().is_none());
    p.state.active_scene_path = Some(p.files[1].clone());
    p.command(DELETE);
    assert!(p.state.project_selection.batch.pending.borrow().is_none());
    p.state.active_scene_path = None;
    fs::create_dir(p.state.assets_root.join("Folder")).unwrap();
    p.state.refresh_assets();
    p.select_all();
    p.command(COPY);
    assert!(p.state.status_message.contains("Folders"), "{}", p.state.status_message);
    assert!(p.files.iter().all(|path| path.exists()));
    assert!(!p.state.assets_root.join("a_Copy1.txt").exists());
}
