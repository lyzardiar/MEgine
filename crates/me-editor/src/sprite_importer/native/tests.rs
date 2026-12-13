use super::*;
use crate::state::FocusPanel;
use std::{fs, sync::atomic::{AtomicUsize, Ordering}};

fn fixture() -> (me_project::StagingDir, EditorState) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/inspectorasync/probe");
    fs::create_dir_all(&base).unwrap();
    let stage = me_project::StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let assets = stage.path().join("assets");
    fs::create_dir(&assets).unwrap();
    let mut state = EditorState::for_project(stage.path().into(), assets);
    state.focus_panel = FocusPanel::Project;
    state.native_sprite_preview.enabled = true;
    (stage, state)
}

fn image_file(state: &EditorState, name: &str, width: u32, height: u32, color: u8) -> PathBuf {
    let path = state.assets_root.join(name);
    image::RgbaImage::from_pixel(width, height, image::Rgba([color, 21, 99, 255])).save(&path).unwrap();
    path
}

fn select(state: &mut EditorState, worker: &mut Worker, path: &Path) {
    crate::control_actions::inspect_asset(state, path.to_owned());
    worker.tick(state, Instant::now());
}

fn finish(state: &mut EditorState, worker: &mut Worker, now: Instant) {
    let started = Instant::now();
    while worker.busy || worker.checked.is_none() {
        assert!(started.elapsed() < Duration::from_secs(180), "worker did not finish");
        std::thread::sleep(Duration::from_millis(1));
        worker.tick(state, now);
    }
}

#[test]
fn tga_preview_preserves_pixels_and_picker_requires_applied_sprite_import() {
    use me_asset::ImporterKind;
    let (_stage, mut state) = fixture();
    let path = state.assets_root.join("Rows.TGA");
    let bytes = [0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 2, 0, 32, 8,
        122, 110, 100, 65, 33, 22, 11, 128];
    fs::write(&path, bytes).unwrap();
    let meta = AssetMeta::for_path(&state.rel_path(&path), ImporterKind::TextureColor);
    meta.write(&path).unwrap();
    let sidecar = AssetMeta::sidecar_path(&path);
    let initial = fs::read(&sidecar).unwrap();
    state.refresh_assets();
    let listed = |state: &EditorState| crate::inspector_2d_actions::sprite_choices(state).iter().any(|(_, _, name)| name == "Rows.TGA");
    assert!(!listed(&state));
    let mut app = crate::build_editor_app(true);
    let count = app.world.entities().len();
    state.place_sprite_slice(&mut app, &path, None, None, 0);
    assert_eq!(count, app.world.entities().len());
    let mut worker = Worker::default();
    select(&mut state, &mut worker, &path);
    finish(&mut state, &mut worker, Instant::now());
    let ready = state.native_sprite_preview.ready(&state, &path).unwrap();
    let pixels = ready.pixels.as_ref().unwrap();
    assert_eq!((pixels.width, pixels.height), (1, 2));
    assert_eq!(pixels.data, [11, 22, 33, 128, 100, 110, 122, 65]);
    assert_eq!(fs::read(&sidecar).unwrap(), initial);

    assert_eq!(state.sprite_import.as_ref().unwrap().importer, ImporterKind::TextureColor);
    assert!(super::super::handle_command("SpriteImportPick_SpriteTexTypePickBtn_0", &mut state, &mut app));
    assert!(super::super::handle_command("SpriteImportApplyBtn", &mut state, &mut app));
    super::super::revert(&mut state);
    let reloaded = state.sprite_import.as_ref().unwrap();
    assert_eq!(reloaded.importer, ImporterKind::Sprite);
    assert_eq!(reloaded.source_size, [1, 2]);
    assert_eq!(reloaded.original_meta().unwrap().guid, meta.guid);
    assert!(listed(&state));
}

fn burst(width: u32, height: u32, selections: usize) {
    let (_stage, mut state) = fixture();
    let files = [image_file(&state, "A.png", width, height, 11),
        image_file(&state, "B.png", width, height, 22), image_file(&state, "C.png", width, height, 33)];
    let (entered, start) = mpsc::channel();
    let (release, hold) = mpsc::channel();
    let loads = Arc::new(AtomicUsize::new(0));
    let count = loads.clone();
    let ui = std::thread::current().id();
    let mut normals = Catalog::default();
    let channel = Channel::start(move |request| {
        assert_ne!(std::thread::current().id(), ui);
        if count.fetch_add(1, Ordering::Relaxed) == 0 {
            entered.send(()).unwrap();
            hold.recv().unwrap(); // Deliberately stalled before the very first disk access.
        }
        load(request, &mut normals)
    }).unwrap();
    let mut worker = Worker::default();
    worker.channel = Some(channel);
    select(&mut state, &mut worker, &files[0]);
    start.recv_timeout(Duration::from_secs(180)).unwrap();
    let started = Instant::now();
    for i in 0..selections { select(&mut state, &mut worker, &files[i % 2]); }
    select(&mut state, &mut worker, &files[2]);
    let switch_time = started.elapsed();
    assert_eq!(loads.load(Ordering::Relaxed), 1);
    assert!(state.sprite_import.is_none(), "selection must not cold-read a draft on the UI thread");
    let mut tree = UiTree::new();
    super::super::build(&mut tree, &state, &files[2], 320.0, 480.0);
    assert!(tree.iter().any(|(_, n)| n.name == "SpritePreviewLoading"));
    assert!(!tree.iter().any(|(_, n)| matches!(n.kind, WidgetKind::ViewportSlot { .. })));
    release.send(()).unwrap();
    finish(&mut state, &mut worker, Instant::now());
    let result = state.native_sprite_preview.ready(&state, &files[2]).unwrap();
    let pixels = result.pixels.as_ref().unwrap();
    assert_eq!(pixels.data[0], 33);
    assert_eq!((pixels.width, pixels.height), (width, height));
    assert!(!state.project_root.join("Library/Cache/sprites").exists());
    assert_eq!(worker.serial, 1, "the blocked result never became visible");
    assert_eq!(loads.load(Ordering::Relaxed), 2, "only the last of the waiting selections was opened");
    assert_eq!(state.sprite_import.as_ref().unwrap().path(), files[2]);
    eprintln!("Inspector burst: selections={}, worker_requests=2, decoded_images=1, published=1, retained_rgba_bytes={}, selection_time={switch_time:?}, total={:?}",
        selections + 2, pixels.data.len(), started.elapsed());
}

#[test]
fn native_inspector_texture_blocked_reader_coalesces_project_selection_and_shows_placeholder() {
    burst(12, 8, 24);
}

#[test]
#[ignore = "creates and decodes three large source images"]
fn native_inspector_texture_large_project_selection_pressure() { burst(4096, 2048, 240); }

#[test]
fn native_inspector_texture_external_change_dirty_draft_missing_and_retry() {
    let (_stage, mut state) = fixture();
    let path = image_file(&state, "Live.png", 16, 8, 42);
    let mut worker = Worker::default();
    select(&mut state, &mut worker, &path);
    let mut now = Instant::now();
    finish(&mut state, &mut worker, now);
    state.sprite_import.as_mut().unwrap().settings.pixels_per_unit = 231.0;
    fs::remove_file(&path).unwrap();
    now += CHECK;
    worker.tick(&mut state, now);
    finish(&mut state, &mut worker, now);
    let dirty = state.sprite_import.as_ref().unwrap();
    assert!(dirty.dirty() && dirty.disk_error.is_some());
    assert_eq!(dirty.settings.pixels_per_unit, 231.0);
    assert!(state.native_sprite_preview.ready(&state, &path).unwrap().pixels.is_err());
    assert!(!super::super::apply_draft(&mut state, &path));
    assert!(!AssetMeta::sidecar_path(&path).exists());
    image_file(&state, "Live.png", 32, 12, 97);
    now += CHECK;
    worker.tick(&mut state, now);
    finish(&mut state, &mut worker, now);
    let ready = state.native_sprite_preview.ready(&state, &path).unwrap();
    assert_eq!(ready.pixels.as_ref().unwrap().width, 32);
    assert!(ready.live.preview_error.get().is_none());
    assert_eq!(state.sprite_import.as_ref().unwrap().settings.pixels_per_unit, 231.0);
    super::super::revert(&mut state);
    assert!(!state.sprite_import.as_ref().unwrap().dirty());
    assert!(state.native_sprite_preview.ready(&state, &path).is_none());
}

#[cfg(any(windows, unix))]
#[test]
fn native_inspector_texture_reloads_equal_size_pixels_and_sidecar_with_restored_mtime() {
    use image::{ExtendedColorType, ImageEncoder, codecs::png::{CompressionType, FilterType, PngEncoder}};
    use std::fs::{FileTimes, OpenOptions};

    let (_stage, mut state) = fixture();
    let path = state.assets_root.join("RestoredTime.png");
    let sidecar = AssetMeta::sidecar_path(&path);
    let png = |red| {
        let mut bytes = Vec::new();
        PngEncoder::new_with_quality(&mut bytes, CompressionType::Uncompressed, FilterType::NoFilter)
            .write_image(&[red, 21, 99, 255].repeat(32 * 16), 32, 16, ExtendedColorType::Rgba8)
            .unwrap();
        bytes
    };
    let overwrite = |file: &Path, bytes: &[u8]| {
        let before = fs::metadata(file).unwrap();
        let modified = before.modified().unwrap();
        fs::write(file, bytes).unwrap();
        OpenOptions::new().write(true).open(file).unwrap()
            .set_times(FileTimes::new().set_modified(modified)).unwrap();
        let after = fs::metadata(file).unwrap();
        assert_eq!(after.len(), before.len());
        assert_eq!(after.modified().unwrap(), modified);
        assert_eq!(after.created().ok(), before.created().ok());
    };
    fs::write(&path, png(17)).unwrap();
    let mut meta = AssetMeta::for_path("assets/RestoredTime.png", me_asset::ImporterKind::Sprite);
    meta.sprite.pixels_per_unit = 31.0;
    fs::write(&sidecar, ron::to_string(&meta).unwrap()).unwrap();

    let mut worker = Worker::default();
    select(&mut state, &mut worker, &path);
    let mut now = Instant::now();
    finish(&mut state, &mut worker, now);
    let revision = state.asset_index_revision;
    let ready = state.native_sprite_preview.ready(&state, &path).unwrap();
    let first = ready.serial;
    assert_eq!(ready.pixels.as_ref().unwrap().data[0], 17);
    assert_eq!(state.sprite_import.as_ref().unwrap().settings.pixels_per_unit, 31.0);

    overwrite(&path, &png(91));
    now += CHECK;
    worker.tick(&mut state, now);
    finish(&mut state, &mut worker, now);
    let ready = state.native_sprite_preview.ready(&state, &path).unwrap();
    let changed = ready.serial;
    assert_ne!(changed, first);
    assert_eq!(ready.pixels.as_ref().unwrap().data[0], 91);

    meta.sprite.pixels_per_unit = 71.0;
    overwrite(&sidecar, ron::to_string(&meta).unwrap().as_bytes());
    now += CHECK;
    worker.tick(&mut state, now);
    finish(&mut state, &mut worker, now);
    let ready = state.native_sprite_preview.ready(&state, &path).unwrap();
    assert_ne!(ready.serial, changed);
    assert_eq!(ready.pixels.as_ref().unwrap().data[0], 91);
    assert_eq!(state.sprite_import.as_ref().unwrap().settings.pixels_per_unit, 71.0);
    assert_eq!(state.asset_index_revision, revision);
}

#[test]
fn native_inspector_texture_project_identity_and_snapshot_invalidation() {
    let (_stage, mut state) = fixture();
    let path = image_file(&state, "First.png", 8, 4, 18);
    let target = Target::new(&state, &path);
    assert!(target.current(&state, &path));
    state.native_sprite_preview.invalidate();
    assert!(!target.current(&state, &path));
    let fresh = Target::new(&state, &path);
    let remounted = EditorState::for_project(state.project_root.clone(), state.assets_root.clone());
    assert!(!fresh.current(&remounted, &path));
}

#[test]
fn native_inspector_texture_reverse_normal_index_excludes_self_and_tracks_refresh() {
    use me_asset::ImporterKind;
    let (_stage, mut state) = fixture();
    let normal = image_file(&state, "Normal.png", 4, 4, 21);
    let albedo = image_file(&state, "Albedo.png", 4, 4, 22);
    let mut n = AssetMeta::for_path("assets/Normal.png", ImporterKind::Sprite);
    n.sprite.normal_map_guid = Some(n.guid);
    n.write(&normal).unwrap();
    state.refresh_assets();
    assert!(!super::super::normal_map::referenced(&state, &normal, Some(&n)));
    let mut a = AssetMeta::for_path("assets/Albedo.png", ImporterKind::Sprite);
    a.sprite.normal_map_path = "assets/Normal.png".into();
    a.write(&albedo).unwrap();
    state.refresh_assets();
    assert!(super::super::normal_map::referenced(&state, &normal, Some(&n)));
    a.sprite.normal_map_path.clear();
    a.sprite.normal_map_guid = Some(n.guid);
    a.write(&albedo).unwrap();
    state.refresh_assets();
    assert!(super::super::normal_map::referenced(&state, &normal, Some(&n)));
}

#[test]
fn native_inspector_texture_pixel_parity_and_headless_first_frame() {
    let (_stage, mut state) = fixture();
    let path = image_file(&state, "Linear.png", 6, 3, 17);
    let mut meta = AssetMeta::for_path("assets/Linear.png", me_asset::ImporterKind::Sprite);
    meta.sprite.srgb = false;
    meta.write(&path).unwrap();
    let mut worker = Worker::default();
    select(&mut state, &mut worker, &path);
    finish(&mut state, &mut worker, Instant::now());
    let ready = state.native_sprite_preview.ready(&state, &path).unwrap();
    let background = ready.pixels.as_ref().unwrap();
    let settings = me_asset::SpriteImportSettings { srgb: false, ..Default::default() };
    let synchronous = me_render::sprite_assets::cook_source(&state.project_root, &mut None, &path, &settings).unwrap();
    assert_eq!((background.width, background.height, background.format), (synchronous.width, synchronous.height, synchronous.format));
    assert_eq!(background.data, synchronous.data);
    state.native_sprite_preview.enabled = false;
    state.sprite_import = None;
    super::super::inspect(&mut state, &path);
    let mut tree = UiTree::new();
    super::super::build(&mut tree, &state, &path, 320.0, 640.0);
    assert!(state.sprite_import.is_some());
    assert!(tree.iter().any(|(_, n)| n.name == "SpritePreviewBox"));
    assert!(!tree.iter().any(|(_, n)| n.name == "SpritePreviewLoading"));
}

#[test]
fn native_inspector_texture_static_normal_pair_uses_worker_publication() {
    use me_asset::ImporterKind;
    let (_stage, mut state) = fixture();
    let normal = image_file(&state, "Normal.png", 8, 8, 128);
    let albedo = image_file(&state, "Albedo.png", 8, 8, 32);
    let mut n = AssetMeta::for_path("assets/Normal.png", ImporterKind::Sprite);
    n.sprite.srgb = false;
    n.texture.srgb = false;
    n.write(&normal).unwrap();
    let mut a = AssetMeta::for_path("assets/Albedo.png", ImporterKind::Sprite);
    a.sprite.normal_map_guid = Some(n.guid);
    a.sprite.normal_map_path = "assets/Normal.png".into();
    a.write(&albedo).unwrap();
    let mut worker = Worker::default();
    select(&mut state, &mut worker, &albedo);
    finish(&mut state, &mut worker, Instant::now());
    let ready = state.native_sprite_preview.ready(&state, &albedo).unwrap();
    assert!(ready.binding.usable());
    assert_eq!(ready.binding.path(), Some(normal.as_path()));
    fs::remove_file(&normal).unwrap();
    let displayed = super::super::normal_map::preview_binding(&state, &albedo, &a.sprite);
    assert!(displayed.usable(), "the frame must use the published binding until the next worker check");
}
