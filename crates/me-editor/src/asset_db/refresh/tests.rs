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

#[test]
fn asset_reimport_all_keeps_ambiguous_guids_unassigned_and_reloads_prefab_labels() {
    let dir = stage();
    let assets = dir.path().join("assets");
    let mut state = editor(&dir);
    let mut app = crate::build_editor_shell_app(true);
    let original = crate::asset_db::creation::template(&state, &assets, "Panel", "prefab.ron", "").unwrap();
    let copy = assets.join("Copy.prefab.ron");
    let sidecar = AssetMeta::sidecar_path(&original);
    let copied_sidecar = AssetMeta::sidecar_path(&copy);
    let bytes = fs::read(&sidecar).unwrap();
    fs::copy(&original, &copy).unwrap();
    fs::copy(&sidecar, &copied_sidecar).unwrap();
    state.refresh_assets();
    state.selected_asset = Some(original.clone());
    assert!(labels::begin(&mut state).is_err());
    state.request_reimport_all(&mut app);
    drain(&mut state, &mut app);
    assert_eq!(state.status_message, "Reimport All: 0 imported, 0 indexed, 0 skipped, 2 failed");
    assert_eq!(fs::read(&copied_sidecar).unwrap(), bytes);
    fs::remove_file(&copied_sidecar).unwrap();
    state.refresh_assets();
    labels::begin(&mut state).unwrap();
    assert!(crate::name_edit::insert(&mut state, "UI"));
    crate::keyboard::finish_text_focus(&mut state, &mut app);
    state.project_search = "t:prefab l:ui".into();
    state.request_reimport_all(&mut app);
    drain(&mut state, &mut app);
    assert_eq!(state.status_message, "Reimport All: 2 imported, 0 indexed, 0 skipped, 0 failed");
    assert_eq!(fs::read(&sidecar).unwrap(), bytes);
    assert_ne!(AssetMeta::parse_bytes(&bytes).unwrap().guid, AssetMeta::read(&copy, "", ImporterKind::Prefab).unwrap().guid);
    assert_eq!(state.project_matches().unwrap().len(), 1);
    assert_eq!(state.project_item(0).unwrap().path, original);
}

#[test]
fn asset_reimport_all_rebuilds_cache_preserves_sidecars_and_continues_after_errors() {
    let dir = stage();
    let assets = dir.path().join("assets");
    let sprite = assets.join("Nested/Button.png");
    fs::create_dir(assets.join("Nested")).unwrap();
    fs::create_dir(assets.join("Empty")).unwrap();
    image::RgbaImage::new(4, 4).save(&sprite).unwrap();
    let mut meta = AssetMeta::for_path("assets/Nested/Button.png", ImporterKind::Sprite);
    meta.sprite.srgb = false;
    meta.write(&sprite).unwrap();
    let original = fs::read(AssetMeta::sidecar_path(&sprite)).unwrap();
    let cache = me_asset::CookCache::new(dir.path().join("Library/Cache"), 2 << 30).unwrap();
    let key = me_asset::CookKey::compute(&fs::read(&sprite).unwrap(), &[], b"sprite_rgba8_unorm");
    let cooked = cache.path_for(key);
    fs::create_dir_all(cooked.parent().unwrap()).unwrap();
    fs::write(&cooked, b"broken").unwrap();
    let broken = assets.join("Bad.ts");
    let missing = assets.join("Fresh.ts");
    let invalid = assets.join("Invalid.png");
    let unknown = assets.join("Notes.txt");
    for path in [&broken, &missing, &invalid, &unknown] { fs::write(path, "// source").unwrap(); }
    fs::write(AssetMeta::sidecar_path(&broken), "invalid metadata").unwrap();
    let mut state = editor(&dir);
    let mut app = crate::build_editor_shell_app(true);
    state.open_folder(assets.join("Empty"));
    state.project_search = "no matches".into();
    let run = |state: &mut EditorState, app: &mut App| {
        assert!(crate::control_actions::handle_unity_command("AssetReimportAllBtn", state, app, None));
    };
    state.is_playing = true;
    run(&mut state, &mut app);
    assert!(!state.asset_refresh.running());
    assert!(!AssetMeta::sidecar_path(&missing).exists());
    state.is_playing = false;
    run(&mut state, &mut app);
    assert!(state.asset_refresh.running());
    assert!(!state.can_reimport_all());
    drain(&mut state, &mut app);
    assert_eq!(state.status_message, "Reimport All: 2 imported, 0 indexed, 1 skipped, 2 failed");
    assert_eq!(fs::read(AssetMeta::sidecar_path(&sprite)).unwrap(), original);
    assert_eq!(fs::read_to_string(AssetMeta::sidecar_path(&broken)).unwrap(), "invalid metadata");
    assert!(!AssetMeta::sidecar_path(&invalid).exists());
    assert!(!AssetMeta::sidecar_path(&unknown).exists());
    let new_meta = fs::read(AssetMeta::sidecar_path(&missing)).unwrap();
    assert_eq!(AssetMeta::parse_bytes(&new_meta).unwrap().importer, ImporterKind::Script);
    assert_eq!(me_asset::load_cooked_texture(&cooked).unwrap().width, 4);
    assert_eq!(state.current_dir, assets.join("Empty"));
    assert_eq!(state.project_search, "no matches");
    run(&mut state, &mut app);
    drain(&mut state, &mut app);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&missing)).unwrap(), new_meta);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&sprite)).unwrap(), original);
}

fn editor(stage: &me_project::StagingDir) -> EditorState {
    let mut state = EditorState::for_project(stage.path().into(), stage.path().join("assets"));
    state.asset_refresh.native = true;
    state
}

#[test]
fn native_startup_publishes_the_same_index_as_synchronous_startup() {
    let dir = stage();
    let mount = dir.path().join("assets");
    let scenes = mount.join("pack/scenes");
    fs::create_dir_all(&scenes).unwrap();
    fs::write(scenes.join("Main.mscene.ron"), "()").unwrap();
    let mut native = EditorState::for_startup(Some((dir.path().into(), mount.clone())), true);
    assert_eq!(native.asset_index_revision, 0);
    assert!(native.asset_index.is_empty());
    assert!(!native.expanded_dirs.contains(&scenes));
    assert!(!native.console_logs.iter().any(|entry| entry.message.starts_with("Asset database mounted")));

    native.finish_native_startup_assets();
    let mut synchronous = EditorState::for_project(dir.path().into(), mount);
    let paths = |state: &EditorState| state.asset_index.iter().map(|entry| entry.path.clone()).collect::<Vec<_>>();
    assert_eq!(paths(&native), paths(&synchronous));
    assert_eq!(native.asset_index_revision, synchronous.asset_index_revision);
    for path in [dir.path().join("assets"), scenes.parent().unwrap().to_path_buf(), scenes.clone()] {
        assert_eq!(native.expanded_dirs.contains(&path), synchronous.expanded_dirs.contains(&path));
    }
    assert!(native.expanded_dirs.contains(&scenes));
    assert!(native.asset_refresh.startup.is_none());
    let revision = synchronous.asset_index_revision;
    let logs = synchronous.console_logs.len();
    synchronous.finish_native_startup_assets();
    assert_eq!(synchronous.asset_index_revision, revision);
    assert_eq!(synchronous.console_logs.len(), logs);
}

#[test]
fn native_startup_preserves_failed_mount_diagnostics() {
    let dir = stage();
    let missing = dir.path().join("missing-mount");
    let mut state = EditorState::for_startup(Some((dir.path().into(), missing)), true);
    state.finish_native_startup_assets();
    assert!(state.asset_index.is_empty());
    assert!(state.console_logs.iter().any(|entry| entry.level == "ERR" && entry.message.starts_with("Project refresh failed:")));
    assert!(state.asset_refresh.startup.is_none());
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
fn explicit_asset_refresh_reloads_current_environment_hdr_once() {
    use crate::{compositor::EditorCompositor, controls::EditorInputController, keyboard::EditorKeyInput, preview_lighting::{hdr_override, viewport_environment}};
    use winit::keyboard::{KeyCode, ModifiersState};

    let dir = stage();
    let mut state = editor(&dir);
    let mut app = crate::build_editor_app(true);
    let assets = state.assets_root.clone();
    let native = assets.join("Native.mscene.ron");
    let legacy = assets.join("Legacy.mscene");
    let sky = assets.join("sky.hdr");
    let manual = assets.join("manual.hdr");
    let settings = dir.path().join(me_project::PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
    let cache = dir.path().join("Library/Cache/fast_v4");
    let write_hdr = |path: &Path, red| fs::write(path, [b"#?RGBE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 1\n".as_slice(), &[red, 0x40, 0x20, 0x81]].concat()).unwrap();
    let hdr_entries = || fs::read_dir(&cache).unwrap().filter(|entry| entry.as_ref().is_ok_and(|entry| entry.file_name().to_string_lossy().starts_with("h_"))).count();
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    crate::scene_document::save_scene_document(&native, "assets/Native.mscene.ron", &crate::canvas_ops::new_2d_template()).unwrap();
    fs::write(&legacy, r#"{"world":{"entities":[{"name":"Environment","components":{"EnvironmentLight":{"texture":"sky.hdr","hdr_tint":[0.5,0.75,1.0],"hdr_sun_exclusion":{"center_uv":[0.5,0.5],"radius_deg":0.75}}}}]}}"#).unwrap();

    let gpu = me_gpu::GpuDevice::new_headless(Default::default()).unwrap();
    let mut compositor = EditorCompositor::new(gpu, me_gpu::wgpu::TextureFormat::Rgba8UnormSrgb);
    let paint = me_ui::PaintOutput::default();
    let revision = |compositor: &EditorCompositor| compositor.scene_renderer.static_preview_resources(0, [0.0; 4]).unwrap()[1];
    let refresh = |state: &mut EditorState, app: &mut App, compositor: &mut EditorCompositor, expected_uploads: u64| {
        let before = revision(compositor);
        let mut controls = EditorInputController::default();
        controls.modifiers = ModifiersState::CONTROL;
        for pressed in [true, false] {
            controls.route_key(EditorKeyInput { code: Some(KeyCode::KeyR), pressed, repeat: false, text: None }, state, app, None);
        }
        assert!(state.asset_refresh.running(), "Ctrl+R did not start native asset refresh");
        drain(state, app);
        assert_eq!(revision(compositor), before);
        compositor.prepare_views(app, state, &paint);
        assert_eq!(revision(compositor), before + expected_uploads);
        compositor.prepare_viewports(app, state, &paint);
        assert_eq!(revision(compositor), before + expected_uploads, "the second viewport preparation repeated the HDR upload");
    };

    fs::write(&settings, r#"(hdr_texture: Some("  "), ambient_intensity: 0.375)"#).unwrap();
    state.try_load_mscene_path_into_viewport(&native, &mut app, Some(&mut compositor.scene_renderer)).unwrap();
    refresh(&mut state, &mut app, &mut compositor, 0);
    fs::write(&settings, r#"(hdr_texture: Some("assets/sky.hdr"), ambient_intensity: 0.375)"#).unwrap();

    for (scene, warning) in [(&native, "Failed to decode project environment HDR"), (&legacy, "Legacy environment HDR failed")] {
        write_hdr(&sky, 0x80);
        state.try_load_mscene_path_into_viewport(scene, &mut app, Some(&mut compositor.scene_renderer)).unwrap();
        let authored = viewport_environment(&state);
        let cached = hdr_entries();
        if scene == &legacy {
            let crate::scene_ops::EnvironmentHdr::Legacy { environment, .. } = &state.scene_environment_hdr else { panic!("legacy HDR descriptor missing"); };
            assert_eq!(environment.validated_hdr_sun_exclusion(), Ok(Some(([0.5, 0.5], 0.75))));
            refresh(&mut state, &mut app, &mut compositor, 1);
            assert_eq!(hdr_entries(), cached, "unchanged authored exclusion missed its warm cache");
        }
        write_hdr(&sky, 0x90);
        let before = revision(&compositor);
        state.refresh_assets();
        compositor.prepare_views(&mut app, &mut state, &paint);
        assert_eq!(revision(&compositor), before, "ordinary index refresh reloaded the HDR");
        refresh(&mut state, &mut app, &mut compositor, 1);
        assert_eq!(hdr_entries(), cached + 1, "changed scene HDR was not decoded");

        fs::write(&sky, b"corrupt HDR").unwrap();
        refresh(&mut state, &mut app, &mut compositor, 1);
        assert_eq!(state.console_logs.iter().filter(|entry| entry.message.contains(warning)).count(), 1);
        assert_eq!(viewport_environment(&state), authored, "fallback changed the authored environment");
        write_hdr(&sky, 0xa0);
        refresh(&mut state, &mut app, &mut compositor, 1);
        assert_eq!(hdr_entries(), cached + 2, "repaired scene HDR was not decoded");
    }

    write_hdr(&manual, 0xb0);
    state.open_asset(&manual, &mut app, Some(&mut compositor.scene_renderer));
    assert_eq!(hdr_override(&state), Some(manual.as_path()));
    write_hdr(&manual, 0xc0);
    write_hdr(&sky, 0xd0);
    let cached = hdr_entries();
    refresh(&mut state, &mut app, &mut compositor, 1);
    assert_eq!(hdr_override(&state), Some(manual.as_path()));
    assert_eq!(hdr_entries(), cached + 1, "only the current manual HDR should be decoded");

    fs::remove_file(&manual).unwrap();
    refresh(&mut state, &mut app, &mut compositor, 1);
    assert_eq!(hdr_override(&state), None);
    assert_eq!(hdr_entries(), cached + 2, "the authored HDR was not decoded as fallback");
    assert!(state.console_logs.iter().any(|entry| entry.message.contains("Failed to decode preview environment HDR")));
    assert!(!state.scene_dirty);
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
