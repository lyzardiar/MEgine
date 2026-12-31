use super::*;
use crate::{
    controls::EditorInputController,
    project_panel::{ZOOM_MIN, build_project_body},
    workspace::find_rect,
};
use winit::event::{ElementState, MouseButton};

fn project() -> (me_project::StagingDir, EditorState) {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/docs-artifacts/editor-wave2/rename-checks");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = me_project::StagingDir::new(&artifacts).unwrap();
    let assets = stage.path().join("assets");
    fs::create_dir(&assets).unwrap();
    let state = EditorState::for_project(stage.path().to_owned(), assets);
    (stage, state)
}

fn fixture(source: &Path) {
    fs::write(source, b"asset bytes").unwrap();
    fs::write(AssetMeta::sidecar_path(source), b"original metadata").unwrap();
}

#[test]
fn folder_move_and_f2_rename_remap_authored_mesh_texture_hints() {
    use me_asset::ImporterKind;
    use me_ecs::LocalTransform;
    use me_render::MeshRenderer;
    use me_scene::{MeshTextureRef, MeshTextureRefs, TransactionLog};

    let (_stage, mut state) = project();
    let mut app = crate::build_editor_shell_app(true);
    let source = state.assets_root.join("Old");
    let target = state.assets_root.join("New");
    fs::create_dir(&source).unwrap();
    let base = source.join("map.png");
    let normal = source.join("normal.png");
    fs::write(&base, b"base").unwrap();
    fs::write(&normal, b"legacy normal").unwrap();
    let meta = AssetMeta::for_path(&state.rel_path(&base), ImporterKind::TextureColor);
    meta.write(&base).unwrap();
    let original_meta = fs::read(AssetMeta::sidecar_path(&base)).unwrap();
    let references = MeshTextureRefs {
        base: Some(MeshTextureRef { guid: Some(meta.guid), path: state.rel_path(&base) }),
        normal: Some(MeshTextureRef { guid: None, path: state.rel_path(&normal) }),
        orm: Some(MeshTextureRef { guid: Some(meta.guid), path: state.rel_path(&base) }),
        ..Default::default()
    };
    let archived = app.world.spawn((LocalTransform::IDENTITY, me_scene::SceneName("Archived".into()), MeshRenderer::default(), references.clone())).id();
    state.select_entity(Some(archived), &mut app);
    state.delete_selected(&mut app);
    assert!(app.world.get_entity(archived).is_err());
    let owner = app.world.spawn((LocalTransform::IDENTITY, me_scene::SceneName("Owner".into()), MeshRenderer::default(), references)).id();
    let unrelated = MeshTextureRefs {
        base: Some(MeshTextureRef { guid: Some(me_base::AssetGuid::from_hash(b"foreign")), path: state.rel_path(&base) }),
        normal: Some(MeshTextureRef { guid: None, path: "assets/OldOther/normal.png".into() }),
        orm: Some(MeshTextureRef { guid: None, path: "assets/New/normal.png".into() }),
        ..Default::default()
    };
    let other = app.world.spawn((LocalTransform::IDENTITY, MeshRenderer::default(), unrelated.clone())).id();
    state.custom_textures.push(("assets/Old/map.png".into(), 5, false));
    state.scene_dirty = false;
    assert!(move_asset_with_history(&mut state, &mut app, &source, &target, true, "Move Asset").unwrap());
    assert!(state.scene_dirty);
    assert_eq!(state.custom_textures[0].0, "assets/New/map.png");
    let refs = app.world.get::<MeshTextureRefs>(owner).unwrap();
    assert_eq!(refs.get(false).unwrap().path, "assets/New/map.png");
    assert_eq!(refs.get(false).unwrap().guid, Some(meta.guid));
    assert_eq!(refs.orm.as_ref().unwrap().path, "assets/New/map.png");
    assert_eq!(refs.get(true).unwrap().path, "assets/New/normal.png");
    assert!(refs.get(true).unwrap().guid.is_none());
    assert_eq!(app.world.get::<MeshTextureRefs>(other), Some(&unrelated));

    state.selected_asset = Some(target.join("map.png"));
    state.begin_rename_selected_asset();
    state.asset_rename_draft = "renamed".into();
    crate::keyboard::finish_text_focus(&mut state, &mut app);
    let renamed = target.join("renamed.png");
    assert_eq!(state.selected_asset.as_deref(), Some(renamed.as_path()));
    assert_eq!(fs::read(AssetMeta::sidecar_path(&renamed)).unwrap(), original_meta);
    assert!(!AssetMeta::sidecar_path(&target.join("normal.png")).exists());
    let refs = app.world.get::<MeshTextureRefs>(owner).unwrap();
    assert_eq!(refs.get(false).unwrap().path, "assets/New/renamed.png");
    assert_eq!(refs.get(false).unwrap().guid, Some(meta.guid));
    assert_eq!(refs.get(true).unwrap().path, "assets/New/normal.png");
    assert_eq!(refs.orm.as_ref().unwrap().path, "assets/New/renamed.png");
    let log = app.world.resource::<TransactionLog>();
    assert_eq!((log.undo_len(), log.redo_len()), (3, 0));

    // A later scene transaction can give this owner a new ECS handle.
    state.select_entity(Some(owner), &mut app);
    state.delete_selected(&mut app);
    assert_eq!(state.undo(&mut app).as_deref(), Some("delete_entity"));
    let mut query = app.world.query::<(Entity, &me_scene::SceneName)>();
    let owner = query.iter(&app.world).find(|(_, name)| name.0 == "Owner").unwrap().0;
    assert_eq!(state.undo(&mut app).as_deref(), Some("Rename Asset"));
    assert_eq!(fs::read(AssetMeta::sidecar_path(&target.join("map.png"))).unwrap(), original_meta);
    assert_eq!(state.undo(&mut app).as_deref(), Some("Move Asset"));
    let refs = app.world.get::<MeshTextureRefs>(owner).unwrap();
    assert_eq!(refs.get(true).unwrap().path, "assets/Old/normal.png");
    assert_eq!(refs.orm.as_ref().unwrap().path, "assets/Old/map.png");
    assert_eq!(app.world.get::<MeshTextureRefs>(other), Some(&unrelated));
    assert_eq!(state.custom_textures[0].0, "assets/Old/map.png");
    assert_eq!(state.undo(&mut app).as_deref(), Some("delete_entity"));
    let mut query = app.world.query::<(&me_scene::SceneName, &MeshTextureRefs)>();
    let (_, archived) = query.iter(&app.world).find(|(name, _)| name.0 == "Archived").unwrap();
    let archived_base = archived.get(false).unwrap();
    assert_eq!(archived_base.path, "assets/Old/map.png");
    let index = me_asset::mesh_texture::Index::scan(&state.project_root).unwrap();
    assert_eq!(index.resolve(archived_base.guid, &archived_base.path).unwrap().path, "assets/Old/map.png");
    assert_eq!(state.redo(&mut app).as_deref(), Some("delete_entity"));
    assert_eq!(state.redo(&mut app).as_deref(), Some("Move Asset"));
    assert_eq!(state.redo(&mut app).as_deref(), Some("Rename Asset"));
    assert_eq!(app.world.get::<MeshTextureRefs>(owner).unwrap().orm.as_ref().unwrap().path, "assets/New/renamed.png");
    assert_eq!(app.world.get::<MeshTextureRefs>(other), Some(&unrelated));
    assert!(renamed.is_file());
}

mod history;

#[test]
fn open_prefab_source_blocks_project_moves_and_stale_delete_without_changing_undo() {
    use crate::{menu_engine::MenuEntry, scene_document::prefab, state::ActiveModal};
    use me_scene::{SceneName, SceneOp, TransactionBatch};

    let (_stage, mut state) = project();
    let mut app = crate::build_editor_app(true);
    state.new_2d_scene(&mut app);
    assert!(state.try_save_current_scene(&mut app));
    let bytes = br#"(schema_version: 2, name: "Source", entities: [
        (stable_id: 1, name: "Root", tag: "", translation: (0.0,0.0,0.0), rotation: (0.0,0.0,0.0,1.0), scale: (1.0,1.0,1.0)),
    ])"#;
    let source = me_asset::create_prefab_asset(&state.project_root, "assets/Group/Prefabs/Source.prefab.ron", bytes).unwrap();
    let revision = source.read_for_apply().unwrap();
    let folder = state.assets_root.join("Group");
    state.selected_asset = Some(folder.clone());
    state.begin_rename_selected_asset();
    let rename_path = state.rename_asset_path.take();
    let rename_source = state.rename_asset_source.take();
    assert_eq!(rename_path.as_ref(), Some(&folder));
    assert!(rename_source.is_some());
    state.focused_input = crate::state::FocusedInput::None;
    state.delete_selected_asset(&app);
    assert_eq!(state.active_modal, ActiveModal::AssetDelete);
    let pending = state.pending_asset_delete.take().unwrap();
    state.active_modal = ActiveModal::None;

    prefab::open(&mut state, &mut app, &source.path, source.guid, None).unwrap();
    let entity = state.selected.unwrap();
    assert!(state.commit_tx(&mut app, TransactionBatch {
        label: "Rename Prefab root".into(),
        ops: vec![SceneOp::SetName { entity_bits: entity.to_bits(), name: "Edited".into() }],
    }).is_some());
    assert_eq!(app.world.get::<SceneName>(entity).unwrap().0, "Edited");

    state.selected_asset = Some(folder.clone());
    state.rename_asset_path = rename_path;
    state.rename_asset_source = rename_source;
    state.asset_rename_draft = "Renamed".into();
    assert!(!state.commit_asset_rename());
    assert!(!state.assets_root.join("Renamed").exists());
    state.pending_asset_delete = Some(pending);
    state.active_modal = ActiveModal::AssetDelete;
    assert!(trash::command("AssetDeleteConfirm", &mut state, &mut app));
    assert_eq!(state.active_modal, ActiveModal::None);
    assert!(state.pending_asset_delete.is_none());

    let move_to = state.assets_root.join("Destination");
    fs::create_dir(&move_to).unwrap();
    for (path, is_folder) in [(source.path.as_path(), false), (source.path.parent().unwrap(), true), (folder.as_path(), true)] {
        state.selected_asset = Some(path.to_owned());
        let expected = prefab::asset_mutation_reason(&state, path).unwrap();
        let entries = crate::context_menus::build_project_context_menu(&state);
        for action in ["AssetRenameBtn", "AssetDelBtn"] {
            assert!(entries.iter().any(|entry| matches!(entry, MenuEntry::Item { id, enabled: false, shortcut, .. } if id == action && shortcut == expected)));
        }
        state.begin_rename_selected_asset();
        assert!(state.rename_asset_path.is_none());
        state.delete_selected_asset(&app);
        assert_eq!(state.active_modal, ActiveModal::None);
        let destination = move_to.join(path.file_name().unwrap());
        assert_eq!(move_asset(&mut state, path, &destination, is_folder).unwrap_err().to_string(), expected);
        assert!(!destination.exists());
    }

    let sibling = source.path.with_file_name("Sibling.png");
    fixture(&sibling);
    let moved = state.assets_root.join("Sibling.png");
    assert!(move_asset(&mut state, &sibling, &moved, false).unwrap());
    assert_eq!(state.undo(&mut app).as_deref(), Some("Rename Prefab root"));
    assert_eq!(app.world.get::<SceneName>(entity).unwrap().0, "Root");
    assert_eq!(source.read_for_apply().unwrap(), revision);
    assert!(prefab::save(&mut state, &mut app));
    assert_eq!(source.read_for_apply().unwrap(), revision);
    prefab::close(&mut state, &mut app, None).unwrap();
    let destination = state.assets_root.join("Renamed");
    assert!(move_asset(&mut state, &folder, &destination, true).unwrap());
    let moved_source = destination.join("Prefabs/Source.prefab.ron");
    assert_eq!(fs::read(&moved_source).unwrap(), revision.0);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&moved_source)).unwrap(), revision.1);
}

#[test]
#[cfg(any(windows, unix))]
fn project_move_rechecks_same_size_edits_without_reading_large_sprite_metadata() {
    use std::{io::Write, time::Instant};
    let (_stage, state) = project();
    let path = state.assets_root.join("atlas.png");
    let meta = AssetMeta::sidecar_path(&path);
    fixture(&path);
    File::options().write(true).open(&meta).unwrap().set_len(8 * 1024 * 1024).unwrap();
    let start = Instant::now();
    for _ in 0..32 {
        let pending = MoveSource::capture(&state, &path).unwrap();
        assert!(pending.current(&state, &path));
    }
    println!("32 Project move identity checks, 8 MiB metadata: {:?}", start.elapsed());
    for item in [&meta, &path] {
        let pending = MoveSource::capture(&state, &path).unwrap();
        let previous_time = fs::metadata(item).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let mut writer = File::options().write(true).open(item).unwrap();
        writer.write_all(b"X").unwrap();
        writer.set_modified(previous_time).unwrap();
        drop(writer);
        assert!(!pending.current(&state, &path), "unchanged size and mtime: {item:?}");
    }
}

#[test]
fn pending_rename_rejects_another_file_or_sidecar_at_the_same_path() {
    let (_stage, mut state) = project();
    let source = state.assets_root.join("Hero.prefab.ron");
    let target = state.assets_root.join("Other.prefab.ron");
    let sidecar = AssetMeta::sidecar_path(&source);
    fixture(&source);
    state.refresh_assets();
    state.selected_asset = Some(source.clone());
    state.begin_rename_selected_asset();
    state.asset_rename_draft = "Other".into();
    fs::write(&sidecar, b"replacement metadata").unwrap();
    assert!(!state.commit_asset_rename());
    assert_eq!(fs::read(&sidecar).unwrap(), b"replacement metadata");
    state.begin_rename_selected_asset();
    state.asset_rename_draft = "Other".into();
    fs::rename(&source, state.assets_root.join("Saved.prefab.ron")).unwrap();
    fs::write(&source, b"other bytes").unwrap();
    assert!(!state.commit_asset_rename());
    assert_eq!(fs::read(&source).unwrap(), b"other bytes");
    assert_eq!(fs::read(&sidecar).unwrap(), b"replacement metadata");
    assert!(!target.exists() && !AssetMeta::sidecar_path(&target).exists());
}

#[test]
fn rename_keeps_compound_type_and_refuses_orphan_meta() {
    let (_stage, mut state) = project();
    let source = state.assets_root.join("Hero.v2.prefab.ron");
    fixture(&source);
    let target = state.assets_root.join("Knight.prefab.ron");
    let sidecar = AssetMeta::sidecar_path(&target);
    fs::write(&sidecar, b"other asset metadata").unwrap();
    state.refresh_assets();
    state.selected_asset = Some(source.clone());
    for bad_name in ["foreign.meta", "../outside", "Knight"] {
        state.begin_rename_selected_asset();
        state.asset_rename_draft = bad_name.into();
        assert!(!state.commit_asset_rename());
        assert_eq!(state.selected_asset.as_ref(), Some(&source));
        assert_eq!(fs::read(&sidecar).unwrap(), b"other asset metadata");
        assert_eq!(
            fs::read(AssetMeta::sidecar_path(&source)).unwrap(),
            b"original metadata"
        );
        assert!(!target.exists());
    }
    fs::remove_file(&sidecar).unwrap();
    state.begin_rename_selected_asset();
    state.asset_rename_draft = "Knight".into();
    assert!(state.commit_asset_rename());
    assert_eq!(state.selected_asset.as_ref(), Some(&target));
    assert_eq!(fs::read(&sidecar).unwrap(), b"original metadata");
    assert!(!source.exists());
    assert!(!AssetMeta::sidecar_path(&source).exists());
}

#[test]
fn folder_move_updates_project_paths_and_preserves_child_and_folder_sidecars() {
    let (_stage, mut state) = project();
    let source = state.assets_root.join("Old");
    let child = source.join("Child");
    let target_parent = state.assets_root.join("Destination");
    fs::create_dir_all(&child).unwrap();
    fs::create_dir(&target_parent).unwrap();
    fs::write(AssetMeta::sidecar_path(&source), b"folder id").unwrap();
    let file = child.join("readme.txt");
    fixture(&file);
    state.open_folder(child.clone());
    state.selected_asset = Some(file.clone());
    state.active_scene_path = Some(child.join("scene.mscene"));
    assert!(move_asset(&mut state, &source, &child.join("Old"), true).is_err());
    assert!(source.exists());
    let target = target_parent.join("Old");
    assert!(move_asset(&mut state, &source, &target, true).unwrap());
    let child_target = target.join("Child");
    let file_target = child_target.join("readme.txt");
    assert_eq!(state.current_dir, child_target);
    assert_eq!(state.selected_asset, Some(file_target.clone()));
    assert!(state.expanded_dirs.contains(&child_target));
    assert!(state.expanded_dirs.contains(&target_parent));
    assert!(!state.expanded_dirs.contains(&child));
    assert_eq!(
        state.active_scene_path,
        Some(child_target.join("scene.mscene"))
    );
    assert_eq!(
        fs::read(AssetMeta::sidecar_path(&target)).unwrap(),
        b"folder id"
    );
    assert_eq!(
        fs::read(AssetMeta::sidecar_path(&file_target)).unwrap(),
        b"original metadata"
    );
    assert!(!source.exists());
}

#[test]
fn late_metadata_failure_rolls_back_or_keeps_recovery_receipt_and_bytes() {
    let (_stage, state) = project();
    let source = state.assets_root.join("from.txt");
    let destination = state.assets_root.join("to.txt");
    fixture(&source);
    let receipt = Receipt {
        source: source.clone(),
        destination: destination.clone(),
        source_meta: AssetMeta::sidecar_path(&source),
        destination_meta: AssetMeta::sidecar_path(&destination),
        paired: true,
    };
    for contested_rollback in [false, true] {
        let recovery = Recovery::record(&state, &receipt).unwrap();
        let record = recovery.path.clone();
        let result = move_pair(&receipt, recovery, |from, to| {
            if from == receipt.source_meta {
                if contested_rollback {
                    fs::write(&source, b"new unrelated file").unwrap();
                }
                return Err(Error::other("simulated late sidecar error"));
            }
            rename_exclusive(from, to)
        });
        assert!(result.is_err());
        assert_eq!(
            fs::read(&receipt.source_meta).unwrap(),
            b"original metadata"
        );
        assert!(!receipt.destination_meta.exists());
        assert_eq!(record.exists(), contested_rollback);
        if contested_rollback {
            assert_eq!(fs::read(&source).unwrap(), b"new unrelated file");
            assert_eq!(fs::read(&destination).unwrap(), b"asset bytes");
            let recovered: Receipt = ron::from_str(&fs::read_to_string(&record).unwrap()).unwrap();
            assert_eq!(recovered.source_meta, receipt.source_meta);
            assert_eq!(recovered.destination, receipt.destination);
        } else {
            assert_eq!(fs::read(&source).unwrap(), b"asset bytes");
            assert!(!destination.exists());
        }
    }
}

#[test]
fn unpaired_move_refuses_a_late_orphan_sidecar_without_claiming_it() {
    let (_stage, state) = project();
    let source = state.assets_root.join("from.txt");
    let destination = state.assets_root.join("to.txt");
    fs::write(&source, b"asset").unwrap();
    let receipt = Receipt {
        source: source.clone(),
        destination: destination.clone(),
        source_meta: AssetMeta::sidecar_path(&source),
        destination_meta: AssetMeta::sidecar_path(&destination),
        paired: false,
    };
    let recovery = Recovery::record(&state, &receipt).unwrap();
    let record = recovery.path.clone();
    let result = move_pair(&receipt, recovery, |from, to| {
        rename_exclusive(from, to)?;
        if from == source {
            fs::write(&receipt.destination_meta, b"foreign").unwrap();
        }
        Ok(())
    });
    assert!(result.is_err());
    assert_eq!(fs::read(&source).unwrap(), b"asset");
    assert_eq!(fs::read(&receipt.destination_meta).unwrap(), b"foreign");
    assert!(!destination.exists() && !receipt.source_meta.exists() && !record.exists());
}

#[test]
fn native_project_drag_moves_a_paired_file_to_a_directory_row() {
    drag_to_folder(false);
}

#[test]
fn native_project_drag_refuses_a_replaced_sidecar_at_release() {
    drag_to_folder(true);
}

fn drag_to_folder(replace: bool) {
    let (_stage, mut state) = project();
    let target = state.assets_root.join("Destination");
    fs::create_dir(&target).unwrap();
    let source = state.assets_root.join("readme.txt");
    fixture(&source);
    state.refresh_assets();
    state.project_zoom = ZOOM_MIN;
    let source_item = state
        .project_items()
        .iter()
        .position(|entry| entry.path == source)
        .unwrap();
    let target_index = state
        .asset_index
        .iter()
        .position(|entry| entry.path == target)
        .unwrap();
    let mut tree = UiTree::new();
    let panel = build_project_body(&mut tree, &state, 800.0, 296.0);
    tree.set_root(panel);
    tree.compute_layout(800.0, 296.0);
    let at = |id: String| {
        let rect = find_rect(&tree, &id).unwrap();
        [rect.x + 65.0, rect.y + rect.height * 0.5]
    };
    let mut controls = EditorInputController::default();
    let mut app = crate::build_editor_app(true);
    controls.cursor_px = at(format!("ProjItem_{source_item}"));
    controls.handle_mouse_button(
        MouseButton::Left,
        ElementState::Pressed,
        &tree,
        &mut state,
        &mut app,
        None,
    );
    if replace {
        fs::write(AssetMeta::sidecar_path(&source), b"foreign metadata").unwrap();
    }
    let to = at(format!("ProjDir_{target_index}"));
    controls.handle_cursor_moved(to[0], to[1], Some(&tree), &mut state, &mut app);
    controls.handle_mouse_button(
        MouseButton::Left,
        ElementState::Released,
        &tree,
        &mut state,
        &mut app,
        None,
    );
    let destination = target.join("readme.txt");
    if replace {
        assert_eq!(fs::read(&source).unwrap(), b"asset bytes");
        assert_eq!(fs::read(AssetMeta::sidecar_path(&source)).unwrap(), b"foreign metadata");
        assert!(!destination.exists() && !AssetMeta::sidecar_path(&destination).exists());
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
        return;
    }
    assert_eq!(state.selected_asset, Some(destination.clone()));
    assert_eq!(fs::read(&destination).unwrap(), b"asset bytes");
    assert_eq!(
        fs::read(AssetMeta::sidecar_path(&destination)).unwrap(),
        b"original metadata"
    );
    assert!(!source.exists());
    assert_eq!(state.undo(&mut app).as_deref(), Some("Move Asset"));
    assert_eq!(state.selected_asset.as_ref(), Some(&source));
    assert_eq!(fs::read(AssetMeta::sidecar_path(&source)).unwrap(), b"original metadata");
    assert_eq!(state.redo(&mut app).as_deref(), Some("Move Asset"));
    assert_eq!(state.selected_asset.as_ref(), Some(&destination));
}

#[test]
fn moving_the_open_scene_keeps_its_disk_revision_and_detects_later_edits() {
    let (_stage, mut state) = project();
    let mut app = crate::build_editor_app(true);
    state.new_2d_scene(&mut app);
    state.spawn_gameobject("empty", None, &mut app);
    assert!(state.try_save_current_scene(&mut app));
    let from = state.active_scene_path.clone().unwrap();
    let title = state.scene_document.opened_scene_title.as_ref().unwrap().1.clone();
    let revision = state.scene_document.scene_disk_revision.as_ref().unwrap().1;
    let folder = from.parent().unwrap();
    let dest = state.assets_root.join("RenamedScenes");
    let path = dest.join(from.file_name().unwrap());
    let scene_cursor = app.world.resource::<TransactionLog>().last_scene_undo_id();
    assert!(move_asset_with_history(&mut state, &mut app, folder, &dest, true, "Move Asset").unwrap());
    assert_eq!(state.active_scene_path, Some(path.clone()));
    assert_eq!(state.scene_document.opened_scene_title, Some((path.clone(), title)));
    assert_eq!(state.scene_document.scene_disk_revision, Some((path.clone(), revision)));
    assert_eq!(state.scene_document.recent_scenes.paths, vec![path.clone()]);
    assert!(!state.scene_dirty);
    assert_eq!(state.undo(&mut app).as_deref(), Some("Move Asset"));
    assert_eq!(state.active_scene_path.as_ref(), Some(&from));
    assert!(!state.scene_dirty);
    assert_eq!(state.redo(&mut app).as_deref(), Some("Move Asset"));
    assert_eq!(state.active_scene_path.as_ref(), Some(&path));
    assert!(!state.scene_dirty);
    assert_eq!(app.world.resource::<TransactionLog>().last_scene_undo_id(), scene_cursor);
    state.spawn_gameobject("empty", None, &mut app);
    assert!(state.scene_dirty);
    assert!(state.undo(&mut app).is_some());
    assert!(!state.scene_dirty);
    state.spawn_gameobject("empty", None, &mut app);
    let mut external = fs::read(&path).unwrap();
    external.extend_from_slice(b" // External change");
    fs::write(&path, &external).unwrap();
    assert!(!state.try_save_current_scene(&mut app));
    assert!(state.scene_dirty);
    assert_eq!(fs::read(&path).unwrap(), external);
    assert!(!from.exists());
}

#[test]
fn project_root_chevron_accepts_drops_only_for_the_painted_workspace() {
    let (_stage, state) = project();
    let mut tree = UiTree::new();
    let panel = build_project_body(&mut tree, &state, 800.0, 310.0);
    tree.set_root(panel);
    tree.compute_layout(800.0, 310.0);
    let name = "AssetFold_Root";
    let rect = find_rect(&tree, name).unwrap();
    let point = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    let actual = crate::controls_ctx::hover_name(&tree, point[0], point[1]);
    assert_eq!(actual, name);
    assert_eq!(drop_directory(&tree, &state, point, &actual).as_ref(), Some(&state.assets_root));

    // Both workspaces are on their first displayed catalog revision.
    let (_other_stage, other) = project();
    assert!(drop_directory(&tree, &other, point, &actual).is_none());
}
