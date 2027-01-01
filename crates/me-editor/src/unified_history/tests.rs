use super::*;
use crate::{
    controls::EditorInputController,
    keyboard::EditorKeyInput,
    project_panel::{build_project_body, rows::Cursor, selection},
    state::FocusPanel,
};
use me_asset::{AssetMeta, ImporterKind};
use me_ecs::LocalTransform;
use me_project::StagingDir;
use me_scene::SceneOp;
use me_ui::UiTree;
use winit::keyboard::KeyCode;

fn setup() -> (StagingDir, EditorState, App) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/wave8-unified-history");
    fs::create_dir_all(&base).unwrap();
    let stage = StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let root = stage.path().canonicalize().unwrap();
    let assets = root.join("assets");
    fs::create_dir_all(&assets).unwrap();
    fs::write(
        root.join(me_project::PROJECT_FILE),
        r#"(schema_version:1,name:"History Test",engine_version:"2.0.0",startup_scene:"assets/scenes/Main.mscene.ron")"#,
    )
    .unwrap();
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::for_project(root, assets);
    state.new_2d_scene(&mut app);
    state.focus_panel = FocusPanel::Project;
    (stage, state, app)
}

fn write_asset(assets: &Path, name: &str, bytes: &[u8], kind: ImporterKind) -> PathBuf {
    let path = assets.join(name);
    fs::write(&path, bytes).unwrap();
    AssetMeta::for_path(&format!("assets/{name}"), kind).write(&path).unwrap();
    path
}

fn project_tree(state: &EditorState) -> UiTree {
    let mut tree = UiTree::new();
    let root = build_project_body(&mut tree, state, 760.0, 290.0);
    tree.set_root(root);
    tree.compute_layout(760.0, 290.0);
    tree
}

#[test]
fn mixed_timeline_undoes_and_redoes_scene_batch_and_material_in_order() {
    let (_stage, mut state, mut app) = setup();
    let a = write_asset(&state.assets_root, "a.txt", b"alpha", ImporterKind::Raw);
    let b = write_asset(&state.assets_root, "b.txt", b"beta", ImporterKind::Raw);
    let mat_before = b"(base_color:(1.0,1.0,1.0,1.0))".to_vec();
    let mat_after = b"(base_color:(0.2,0.4,0.8,1.0))".to_vec();
    let mat = write_asset(&state.assets_root, "wall.mat.ron", &mat_before, ImporterKind::Material);
    let mat_guid = AssetMeta::read(&mat, "", ImporterKind::Material).unwrap().guid;
    state.refresh_assets();

    // 1. Scene op: spawn entity and move transform.
    state.spawn_gameobject("empty", None, &mut app);
    let entity = state.selected.expect("spawned entity");
    let before_pos = app.world.get::<LocalTransform>(entity).unwrap().translation;
    state.edit_transform(&mut app, entity, |tr| tr.translation = [3.0, 4.0, 5.0], "Move Entity");
    assert_eq!(app.world.get::<LocalTransform>(entity).unwrap().translation, [3.0, 4.0, 5.0]);

    // 2. Real multi-file Project batch rename (recorded onto TransactionLog).
    let _ = project_tree(&state);
    selection::clear(&mut state);
    selection::modified_click(&mut state, Cursor::Asset(a.clone()), true, false);
    selection::modified_click(&mut state, Cursor::Asset(b.clone()), true, false);
    assert!(crate::control_actions::handle_unity_command("ProjBatchRename", &mut state, &mut app, None));
    assert!(crate::name_edit::insert(&mut state, "Item"));
    EditorInputController::default().route_key(
        EditorKeyInput { code: Some(KeyCode::Enter), pressed: true, repeat: false, text: None },
        &mut state,
        &mut app,
        None,
    );
    let review_tree = project_tree(&state);
    let confirm_id = review_tree
        .iter()
        .find_map(|(_, node)| node.name.starts_with("ProjBatchConfirm_").then(|| node.name.clone()))
        .expect("ProjBatchConfirm button");
    assert!(crate::control_actions::handle_unity_command(&confirm_id, &mut state, &mut app, None));
    let a_renamed = state.assets_root.join("Item_001.txt");
    let b_renamed = state.assets_root.join("Item_002.txt");
    assert!(a_renamed.is_file() && b_renamed.is_file() && !a.exists() && !b.exists());

    // 3. Material edit on disk.
    fs::write(&mat, &mat_after).unwrap();
    record_material_edit(
        &state,
        &mut app,
        "assets/wall.mat.ron",
        mat.clone(),
        Some(mat_guid),
        mat_before.clone(),
        mat_after.clone(),
    );

    let log = app.world.resource::<TransactionLog>();
    let top_idx = log.undo_len() - 1;
    assert_eq!(entry_category_tag(log, false, top_idx), "[Material]");
    assert_eq!(entry_category_tag(log, false, top_idx - 1), "[Batch]");
    assert_eq!(entry_category_tag(log, false, top_idx - 2), "[Scene]");

    // Undo × 3: Material -> Batch -> Scene transform.
    assert!(state.undo(&mut app).is_some());
    assert_eq!(fs::read(&mat).unwrap(), mat_before);
    assert!(a_renamed.is_file());

    assert!(state.undo(&mut app).is_some());
    assert!(a.is_file() && b.is_file() && !a_renamed.exists() && !b_renamed.exists());
    assert_eq!(app.world.get::<LocalTransform>(entity).unwrap().translation, [3.0, 4.0, 5.0]);

    assert!(state.undo(&mut app).is_some());
    assert_eq!(app.world.get::<LocalTransform>(entity).unwrap().translation, before_pos);

    // Redo × 3: Scene transform -> Batch -> Material.
    assert!(state.redo(&mut app).is_some());
    assert_eq!(app.world.get::<LocalTransform>(entity).unwrap().translation, [3.0, 4.0, 5.0]);
    assert!(a.is_file());

    assert!(state.redo(&mut app).is_some());
    assert!(a_renamed.is_file() && b_renamed.is_file() && !a.exists() && !b.exists());
    assert_eq!(fs::read(&mat).unwrap(), mat_before);

    assert!(state.redo(&mut app).is_some());
    assert_eq!(fs::read(&mat).unwrap(), mat_after);
}

#[test]
fn external_modification_guard_blocks_material_and_meta_replay() {
    let (_stage, mut state, mut app) = setup();
    let mat_before = b"(metallic:0.1)".to_vec();
    let mat_after = b"(metallic:0.8)".to_vec();
    let mat = write_asset(&state.assets_root, "guard.mat.ron", &mat_after, ImporterKind::Material);
    let meta_path = AssetMeta::sidecar_path(&mat);
    let meta_before = fs::read(&meta_path).unwrap();
    let meta_after = [meta_before.as_slice(), b"\n"].concat();
    fs::write(&meta_path, &meta_after).unwrap();

    record_material_edit(&state, &mut app, "assets/guard.mat.ron", mat.clone(), None, mat_before, mat_after);
    fs::write(&mat, b"(metallic:0.5)").unwrap();
    assert!(state.undo(&mut app).is_none());
    assert_eq!(fs::read(&mat).unwrap(), b"(metallic:0.5)");

    let fresh_log = TransactionLog::default();
    app.world.insert_resource(fresh_log);
    record_asset_meta_edit(&state, &mut app, "assets/guard.mat.ron.meta", meta_path.clone(), meta_before, meta_after);
    fs::write(&meta_path, b"external-meta").unwrap();
    assert!(state.undo(&mut app).is_none());
    assert_eq!(fs::read(&meta_path).unwrap(), b"external-meta");
}

#[test]
fn persistent_history_caps_entries_rejects_corrupt_and_prunes_stale_hashes() {
    let (_stage, state, mut app) = setup();
    let key = scene_history_key(None, "Main.mscene.ron");
    let mat_before = b"(metallic:0.0)".to_vec();
    let mat_after = b"(metallic:1.0)".to_vec();
    let live_mat = write_asset(&state.assets_root, "live.mat.ron", &mat_after, ImporterKind::Material);
    let stale_mat = write_asset(&state.assets_root, "stale.mat.ron", b"changed-on-disk", ImporterKind::Material);

    for i in 0..(MAX_PERSISTED_ENTRIES + 10) {
        let mut log = app.world.remove_resource::<TransactionLog>().unwrap();
        let batch = me_scene::TransactionBatch {
            label: format!("Edit {i}"),
            ops: vec![SceneOp::SetName { entity_bits: 1, name: format!("N{i}") }],
        };
        let tx_id = log.record_editor_history(batch.label.clone(), format!("marker-{i}"), Vec::new());
        app.world.insert_resource(log);
        record_scene_commit(&mut app, tx_id, &batch.label, &batch.ops);
    }
    record_material_edit(&state, &mut app, "assets/live.mat.ron", live_mat, None, mat_before.clone(), mat_after.clone());
    record_material_edit(&state, &mut app, "assets/stale.mat.ron", stale_mat, None, mat_before, mat_after);

    let log = app.world.resource::<TransactionLog>();
    let ledger = app.world.resource::<HistoryJournalLedger>();
    let saved = save_persistent_history(&state.project_root, &key, log, Some(ledger)).unwrap();
    assert_eq!(saved, MAX_PERSISTED_ENTRIES);

    let loaded = load_persistent_history(&state.project_root, &key).unwrap();
    assert_eq!(loaded.entries.len(), MAX_PERSISTED_ENTRIES - 1);
    assert!(loaded.entries.iter().any(|e| e.label == "Material: assets/live.mat.ron"));
    assert!(!loaded.entries.iter().any(|e| e.label == "Material: assets/stale.mat.ron"));

    let mut fresh = TransactionLog::default();
    let restored = restore_persistent_history_into_log(&state.project_root, &loaded, &mut fresh);
    assert_eq!(restored, 1);

    fs::write(journal_path(&state.project_root, &key), b"{{not valid ron").unwrap();
    assert!(load_persistent_history(&state.project_root, &key).is_err());

    let bad_schema = "(schema_version:99,scene_key:\"x\",entries:[])";
    fs::write(journal_path(&state.project_root, &key), bad_schema).unwrap();
    assert!(load_persistent_history(&state.project_root, &key).is_err());
}

#[test]
fn persistent_history_blocks_path_traversal_and_prunes_external_entries() {
    let (_stage, state, mut app) = setup();
    let outside_base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/wave8-unified-history");
    let outside_stage = StagingDir::new(&outside_base.canonicalize().unwrap()).unwrap();
    let outside_bytes = b"(metallic:0.9)".to_vec();
    let outside_file = outside_stage.path().join("outside.mat.ron");
    fs::write(&outside_file, &outside_bytes).unwrap();

    let traversal_key = "../escape";
    let path = journal_path(&state.project_root, traversal_key);
    let expected_dir = state.project_root.join(HISTORY_DIR);
    assert_eq!(path.parent(), Some(expected_dir.as_path()));
    let file_name = path.file_name().unwrap().to_string_lossy();
    assert!(!file_name.contains("escape") && !file_name.contains(".."));
    assert!(file_name.ends_with(".history.ron"));

    let inside_bytes = b"(metallic:0.3)".to_vec();
    let inside_file = write_asset(&state.assets_root, "inside.mat.ron", &inside_bytes, ImporterKind::Material);
    record_material_edit(&state, &mut app, "assets/inside.mat.ron", inside_file, None, b"(metallic:0.0)".to_vec(), inside_bytes);
    record_material_edit(&state, &mut app, "outside.mat.ron", outside_file, None, b"(metallic:0.0)".to_vec(), outside_bytes);

    let log = app.world.resource::<TransactionLog>();
    let ledger = app.world.resource::<HistoryJournalLedger>();
    let saved = save_persistent_history(&state.project_root, traversal_key, log, Some(ledger)).unwrap();
    assert_eq!(saved, 2);

    let loaded = load_persistent_history(&state.project_root, traversal_key).unwrap();
    assert_eq!(loaded.entries.len(), 1);
    assert!(loaded.entries.iter().any(|e| e.label == "Material: assets/inside.mat.ron"));
    assert!(!loaded.entries.iter().any(|e| e.label == "Material: outside.mat.ron"));

    assert_eq!(saved_entry_count(&app, &state.project_root, traversal_key), 1);
    clear_for_scene_switch(&mut app);
    assert!(app.world.resource::<HistoryJournalLedger>().saved_count.lock().unwrap().is_none());
}
