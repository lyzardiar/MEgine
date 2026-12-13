use super::*;
use me_asset::{AssetMeta, ImporterKind};
use std::{fs, path::Path, time::{Duration, Instant}};

#[test]
fn asset_reimport_reports_index_failure_and_limits_success_to_completed_work() {
    use crate::menu_engine::MenuEntry;
    let dir = stage();
    let mut state = editor(&dir);
    let mut app = crate::build_editor_shell_app(true);
    let file = dir.path().join("assets/notes.txt");
    fs::write(&file, "notes").unwrap();
    state.selected_asset = Some(file.clone());
    let click = |state: &mut EditorState, app: &mut App| {
        assert!(crate::control_actions::handle_unity_command("AssetReimportBtn", state, app, None));
    };
    assert!(matches!(state.reimport_menu_entry(true), MenuEntry::Item { label, enabled: true, .. } if label == "Refresh Asset Index"));
    click(&mut state, &mut app);
    assert!(state.asset_index.iter().any(|entry| entry.path == file));
    assert!(state.console_logs.iter().any(|entry| entry.message.starts_with("Refreshed asset index")));
    assert!(!state.console_logs.iter().any(|entry| entry.message.starts_with("Reimported")));
    let model = dir.path().join("assets/test.glb");
    fs::write(&model, []).unwrap();
    state.selected_asset = Some(model);
    assert!(matches!(state.reimport_menu_entry(true), MenuEntry::Item { label, enabled: true, .. } if label == "Reimport"));
    click(&mut state, &mut app);
    assert_eq!(state.status_message, "Model reimport needs a renderer");
    state.is_playing = true;
    assert!(matches!(state.reimport_menu_entry(true), MenuEntry::Item { enabled: false, .. }));
    state.is_playing = false;
    state.selected_asset = Some(file);
    state.assets_root = dir.path().join("missing-mount");
    click(&mut state, &mut app);
    assert!(state.status_message.starts_with("Project refresh failed:"));
    assert_eq!(state.console_logs.back().unwrap().level, "ERR");
}

fn stage() -> me_project::StagingDir {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/bigindex/checks");
    fs::create_dir_all(&base).unwrap();
    let stage = me_project::StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    fs::create_dir(stage.path().join("assets")).unwrap();
    stage
}

fn editor(stage: &me_project::StagingDir) -> EditorState {
    let mut state = EditorState::for_project(stage.path().into(), stage.path().join("assets"));
    state.asset_refresh.native = true;
    state
}

fn drain(state: &mut EditorState, app: &mut App) -> Duration {
    let start = Instant::now();
    let mut last = Duration::ZERO;
    while state.asset_refresh.running() {
        assert!(start.elapsed() < Duration::from_secs(90), "Project refresh timeout");
        std::thread::sleep(Duration::from_millis(1));
        let tick = Instant::now();
        state.poll_asset_refresh(app);
        last = tick.elapsed();
    }
    last
}

#[test]
fn native_refresh_checks_only_visible_files_and_forgets_the_page_on_sync_rescan() {
    let dir = stage();
    let assets = dir.path().join("assets");
    for index in 0..120 {
        fs::write(assets.join(format!("sample-{index:03}.png")), [index as u8]).unwrap();
    }
    let mut app = crate::build_editor_shell_app(true);
    let mut state = editor(&dir);
    assert!(state.asset_refresh.page_checks.is_none());
    assert!(crate::project_panel::rows::visible_image_paths(&state).is_empty());
    let mut tree = me_ui::UiTree::new();
    let _ = crate::project_panel::build_project_body(&mut tree, &state, 800.0, 290.0);
    let page = crate::project_panel::rows::visible_image_paths(&state);
    assert!((2..120).contains(&page.len()), "visible: {}", page.len());
    let removed = page.iter().next().unwrap();
    fs::rename(removed, assets.join("outside-view.png")).unwrap();
    state.request_asset_refresh(&mut app);
    assert!(state.asset_refresh.page_checks.is_none());
    drain(&mut state, &mut app);
    let (revision, mut verified) = state.asset_refresh.page_checks.as_ref().unwrap().observed();
    assert_eq!(revision, state.asset_index_revision);
    assert_eq!(verified.len(), page.len() - 1);
    assert!(verified.all(|path| path != removed && page.contains(path)));
    drop(verified);
    state.refresh_assets();
    assert!(state.asset_refresh.page_checks.is_none());
}

#[test]
fn native_refresh_keeps_previous_query_until_complete_and_reuses_one_request() {
    let dir = stage();
    let root = dir.path().join("assets");
    let mut app = crate::build_editor_shell_app(true);
    fs::create_dir(root.join("A")).unwrap();
    fs::write(root.join("A/first.png"), []).unwrap();
    let mut state = editor(&dir);
    state.project_search = ".png".into();
    let original = state.project_matches().unwrap();
    assert_eq!(original.len(), 1);
    let revision = state.asset_index_revision;
    let next = root.join("A/second.png");
    fs::write(&next, []).unwrap();
    let meta = AssetMeta::for_path("assets/A/second.png", ImporterKind::Sprite);
    meta.write(&next).unwrap();
    let sidecar = AssetMeta::sidecar_path(&next);
    let bytes = fs::read(&sidecar).unwrap();
    state.request_asset_refresh(&mut app);
    let token = state.asset_refresh.job.as_ref().unwrap().cancel.clone();
    state.request_asset_refresh(&mut app);
    assert!(Arc::ptr_eq(&token, &state.asset_refresh.job.as_ref().unwrap().cancel));
    assert!(std::rc::Rc::ptr_eq(&original, &state.project_matches().unwrap()));
    assert_eq!(state.asset_index_revision, revision);
    state.open_folder(root.join("A"));
    assert_eq!(state.disk_entries.len(), 1);
    drain(&mut state, &mut app);
    assert_eq!(state.asset_index_revision, revision + 1);
    assert_eq!(state.project_matches().unwrap().len(), 2);
    assert_eq!(state.disk_entries.len(), 2);
    let index = state.sprite_picker_guid_indices[&meta.guid].unwrap();
    assert_eq!(state.asset_index[index].path, next);
    assert_eq!(fs::read(sidecar).unwrap(), bytes);
    assert!(!root.join("A/first.png.meta").exists());
}

fn queue(state: &mut EditorState, result: io::Result<Snapshot>) -> Arc<AtomicBool> {
    let (send, receive) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    state.asset_refresh.job = Some(Job { revision: Revision::capture(state), cancel: cancel.clone(), result: receive });
    assert!(send.send(result).is_ok());
    cancel
}

#[test]
fn cancellation_failure_and_stale_results_cannot_replace_the_snapshot() {
    let dir = stage();
    let other = stage();
    let mut app = crate::build_editor_shell_app(true);
    let mut state = editor(&dir);
    let old = Revision::capture(&state);
    let scan = || old.scan(true, &AtomicBool::new(false));
    let cancelled = AtomicBool::new(true);
    assert!(matches!(old.scan(true, &cancelled), Err(error) if error.kind() == io::ErrorKind::Interrupted));
    let token = queue(&mut state, scan());
    state.cancel_asset_refresh();
    assert!(token.load(Ordering::Relaxed));
    state.poll_asset_refresh(&mut app);
    assert_eq!(state.asset_index_revision, old.index);
    queue(&mut state, scan());
    state.project_root = other.path().to_owned();
    state.poll_asset_refresh(&mut app);
    assert_eq!(state.asset_index_revision, old.index);
    state.project_root = old.project.clone();
    queue(&mut state, scan());
    state.assets_root = other.path().join("assets");
    state.poll_asset_refresh(&mut app);
    assert_eq!(state.asset_index_revision, old.index);
    state.assets_root = old.mount.clone();
    queue(&mut state, scan());
    state.asset_index_revision += 1;
    state.poll_asset_refresh(&mut app);
    assert_eq!(state.asset_index_revision, old.index + 1);
    let token = queue(&mut state, scan());
    let new = old.mount.join("new.txt");
    fs::write(&new, "user data").unwrap();
    state.refresh_assets();
    assert!(token.load(Ordering::Relaxed));
    state.poll_asset_refresh(&mut app);
    let revision = state.asset_index_revision;
    queue(&mut state, Err(io::ErrorKind::PermissionDenied.into()));
    state.poll_asset_refresh(&mut app);
    assert_eq!(state.asset_index_revision, revision);
    assert_eq!(state.disk_entries[0].path, new);
}

#[test]
fn scan_is_ordered_and_identifier_indices_share_the_same_visible_paths() {
    let dir = stage();
    let root = dir.path().join("assets");
    fs::create_dir(root.join("Visible")).unwrap();
    fs::create_dir(root.join(".ignored")).unwrap();
    fs::write(root.join(".ignored/secret.png"), []).unwrap();
    for file in ["z.wav", "Item.prefab.ron", "alpha.png", "beta.png"] {
        fs::write(root.join(file), []).unwrap();
    }
    let clip = AssetMeta::for_path("assets/z.wav", ImporterKind::Audio);
    clip.write(&root.join("z.wav")).unwrap();
    let prefab = AssetMeta::for_path("assets/Item.prefab.ron", ImporterKind::Prefab);
    prefab.write(&root.join("Item.prefab.ron")).unwrap();
    let image = AssetMeta::for_path("assets/alpha.png", ImporterKind::Sprite);
    for name in ["alpha.png", "beta.png"] { image.write(&root.join(name)).unwrap(); }
    let state = editor(&dir);
    let snapshot = Revision::capture(&state).scan(true, &AtomicBool::new(false)).unwrap();
    let ids = snapshot.catalog.identities.unwrap();
    assert_eq!(snapshot.catalog.entries.iter().map(|entry| entry.name.as_str()).collect::<Vec<_>>(),
        ["Visible", "alpha.png", "beta.png", "Item.prefab.ron", "z.wav"]);
    assert_eq!(snapshot.guids.get(&image.guid), Some(&None));
    assert_eq!(ids.clips, [(root.join("z.wav"), clip.guid)]);
    assert_eq!(ids.prefabs.resolve_strict(Some(prefab.guid), "assets/Item.prefab.ron").unwrap().path, root.join("Item.prefab.ron"));
    assert!(ids.audio.unwrap().resolve(clip.guid, "").is_ok());
}

#[cfg(any(windows, unix))]
#[test]
fn linked_folders_and_sidecars_are_not_followed() {
    #[cfg(unix)]
    use std::os::unix::fs::{symlink as symlink_dir, symlink as symlink_file};
    #[cfg(windows)]
    use std::os::windows::fs::{symlink_dir, symlink_file};
    let dir = stage();
    let root = dir.path().join("assets");
    let outside = dir.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("hidden.png"), []).unwrap();
    if let Err(error) = symlink_dir(&root, root.join("loop")) {
        if cfg!(windows) && error.raw_os_error() == Some(1314) { return; }
        panic!("{error}");
    }
    symlink_dir(&outside, root.join("escape")).unwrap();
    let meta = AssetMeta::for_path("outside/hidden.png", ImporterKind::Sprite);
    meta.write(&outside.join("hidden.png")).unwrap();
    fs::write(root.join("image.png"), []).unwrap();
    symlink_file(outside.join("hidden.png.meta"), root.join("image.png.meta")).unwrap();
    let state = editor(&dir);
    assert_eq!(state.asset_index.len(), 1);
    assert!(state.sprite_picker_guid_indices.is_empty());
    assert!(project_scan::scan(dir.path(), &root.join("escape"), Path::new(""), false, || false).is_err());
}

#[test]
#[ignore = "Creates 20,005 assets to measure synchronous scan and native publication"]
fn project_index_20005_assets() {
    let dir = stage();
    let root = dir.path().join("assets");
    let mut app = crate::build_editor_shell_app(true);
    let mut state = editor(&dir);
    fs::create_dir(root.join("A_tail")).unwrap();
    fs::create_dir(root.join("Z_bulk")).unwrap();
    for i in 0..20_004 { fs::write(root.join(format!("Z_bulk/File_{i:05}.txt")), []).unwrap(); }
    let target = root.join("A_tail/last-visible.txt");
    fs::write(&target, "first").unwrap();
    let start = Instant::now();
    state.refresh_assets();
    let sync = start.elapsed();
    state.project_search = "last-visible".into();
    assert_eq!(state.asset_index.len(), 20_007);
    assert_eq!(state.project_item(0).unwrap().path, target);
    fs::write(root.join("A_tail/last-visible-2.txt"), "second").unwrap();
    let start = Instant::now();
    state.request_asset_refresh(&mut app);
    let dispatch = start.elapsed();
    assert_eq!(state.project_matches().unwrap().len(), 1);
    let publish = drain(&mut state, &mut app);
    let elapsed = start.elapsed();
    assert_eq!(state.project_matches().unwrap().len(), 2);
    assert_eq!(state.asset_index.len(), 20_008);
    eprintln!("Project sync={sync:?} dispatch={dispatch:?} background_total={elapsed:?} publish={publish:?}");
}
