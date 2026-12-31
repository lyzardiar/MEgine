use super::*;

#[test]
fn project_move_history_blocks_deep_edits_replacements_sidecar_changes_and_collisions() {
    use std::io::Write;

    let (stage, mut state) = project();
    let mut app = crate::build_editor_shell_app(true);
    let source = state.assets_root.join("Original");
    let destination = state.assets_root.join("Moved");
    fs::create_dir_all(source.join("Nested")).unwrap();
    fixture(&source.join("Nested/asset.txt"));
    fs::write(AssetMeta::sidecar_path(&source), b"folder metadata").unwrap();
    assert!(move_asset_with_history(&mut state, &mut app, &source, &destination, true, "Move Asset").unwrap());
    let id = app.world.resource::<TransactionLog>().last_undo_id();
    let file = destination.join("Nested/asset.txt");
    let time = fs::metadata(&file).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    let mut writer = File::options().write(true).open(&file).unwrap();
    writer.write_all(b"X").unwrap();
    writer.set_modified(time).unwrap();
    drop(writer);
    assert!(state.undo(&mut app).is_none());
    assert_eq!(fs::read(&file).unwrap(), b"Xsset bytes");
    fs::write(&file, b"asset bytes").unwrap();

    let backup = stage.path().join("backup.txt");
    fs::rename(&file, &backup).unwrap();
    fs::write(&file, b"asset bytes").unwrap();
    assert!(state.undo(&mut app).is_none());
    fs::remove_file(&file).unwrap();
    fs::rename(&backup, &file).unwrap();

    let extra = destination.join("Nested/new.txt");
    fs::write(&extra, b"external child").unwrap();
    assert!(state.undo(&mut app).is_none());
    fs::remove_file(extra).unwrap();

    let sidecar = AssetMeta::sidecar_path(&destination);
    fs::write(&sidecar, b"external metadata").unwrap();
    assert!(state.undo(&mut app).is_none());
    fs::write(&sidecar, b"folder metadata").unwrap();
    fs::create_dir(&source).unwrap();
    assert!(state.undo(&mut app).is_none());
    fs::remove_dir(&source).unwrap();
    let log = app.world.resource::<TransactionLog>();
    assert_eq!((log.last_undo_id(), log.undo_len(), log.redo_len()), (id, 1, 0));
    assert_eq!(state.undo(&mut app).as_deref(), Some("Move Asset"));
    assert_eq!(fs::read(AssetMeta::sidecar_path(&source)).unwrap(), b"folder metadata");
    assert!(!move_asset_with_history(&mut state, &mut app, &source, &source, true, "Move Asset").unwrap());
    fs::write(&destination, b"occupied after undo").unwrap();
    assert!(state.redo(&mut app).is_none());
    assert_eq!(app.world.resource::<TransactionLog>().redo_len(), 1);
    assert_eq!(fs::read(&destination).unwrap(), b"occupied after undo");
    fs::remove_file(&destination).unwrap();
    assert_eq!(state.redo(&mut app).as_deref(), Some("Move Asset"));
    assert_eq!(state.undo(&mut app).as_deref(), Some("Move Asset"));

    // A new edit after Undo clears the old redo branch.
    let other = state.assets_root.join("Other");
    assert!(move_asset_with_history(&mut state, &mut app, &source, &other, true, "Rename Asset").unwrap());
    assert!(state.redo(&mut app).is_none());
    assert!(other.join("Nested/asset.txt").exists() && !destination.exists());
}
