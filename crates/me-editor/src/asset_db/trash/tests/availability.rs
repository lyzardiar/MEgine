use super::*;
use crate::menu_engine::MenuEntry;

fn reason(state: &EditorState) -> Option<String> {
    let entry = crate::context_menus::build_project_context_menu(state).into_iter().find(|entry|
        matches!(entry, MenuEntry::Item { id, .. } if id == "AssetRestoreBtn")).unwrap();
    let MenuEntry::Item { enabled, shortcut, .. } = entry else { unreachable!() };
    assert_eq!(enabled, shortcut.is_empty());
    (!enabled).then_some(shortcut)
}

#[test]
fn restore_menu_probe_never_creates_trash_and_respects_play_and_empty_receipts() {
    let (dir, mut state) = project();
    let mut app = App::new();
    let root = dir.path().join("Library/ProjectTrash");
    assert_eq!(reason(&state).as_deref(), Some("Trash empty"));
    assert!(!root.exists());
    restore(&mut state, &mut app);
    assert!(!root.exists());
    let path = pair(&state);
    let backup = storage::store(&state, &path, &storage::inspect(&state, &path).unwrap()).unwrap();
    assert_eq!(reason(&state), None);
    assert!(!path.exists() && backup.join("payload").exists());
    state.is_playing = true;
    assert_eq!(reason(&state).as_deref(), Some("Stop Play"));
    restore(&mut state, &mut app);
    assert!(!path.exists());
    state.is_playing = false;
    restore(&mut state, &mut app);
    assert_eq!(fs::read(&path).unwrap(), b"original");
    assert_eq!(reason(&state).as_deref(), Some("Trash empty"));
}

#[test]
fn restore_rechecks_conflicts_after_menu_draw_and_keeps_invalid_backup_intact() {
    let (_dir, mut state) = project();
    let mut app = App::new();
    let path = pair(&state);
    let backup = storage::store(&state, &path, &storage::inspect(&state, &path).unwrap()).unwrap();
    assert_eq!(reason(&state), None);
    let meta = AssetMeta::sidecar_path(&path);
    fs::write(&meta, "unrelated").unwrap();
    restore(&mut state, &mut app);
    assert_eq!(reason(&state).as_deref(), Some("Path in use"));
    assert_eq!(fs::read(&meta).unwrap(), b"unrelated");
    assert!(!path.exists());
    fs::remove_file(&meta).unwrap();
    fs::write(backup.join("payload.meta"), "damaged").unwrap();
    state.close_menus();
    assert_eq!(reason(&state).as_deref(), Some("Check backup"));
    restore(&mut state, &mut app);
    assert_eq!(fs::read(backup.join("payload")).unwrap(), b"original");
    assert!(!path.exists() && !meta.exists());
}
