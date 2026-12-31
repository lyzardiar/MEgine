use super::*;
use me_asset::{AssetMeta, ImporterKind};
use std::{fs, path::Path};

fn project() -> (me_project::StagingDir, EditorState, PathBuf) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-file-import-tests");
    fs::create_dir_all(&base).unwrap();
    let stage = me_project::StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let project = stage.path().join("Game");
    let assets = project.join("assets");
    let external = stage.path().join("source");
    fs::create_dir_all(&assets).unwrap();
    fs::create_dir(&external).unwrap();
    (stage, EditorState::for_project(project, assets), external)
}

fn prepared(state: &EditorState, paths: Vec<PathBuf>) -> files::Prepared {
    let batch = Batch { sources: paths, destination: state.assets_root.clone(), received: Instant::now(), selection: None, current_dir: state.current_dir.clone(), focus: state.focus_panel, search: String::new() };
    let pins = super::super::pin_asset_parents(state, &batch.destination.join("incoming.asset")).unwrap();
    files::prepare(batch, &state.project_root, pins, &Default::default()).unwrap()
}

fn png(path: &Path) {
    image::RgbaImage::from_pixel(1, 1, image::Rgba([13, 25, 167, 255])).save(path).unwrap();
}

#[test]
fn asset_transfer_drop_opens_one_package_and_rejects_mixed_files() {
    let (_tmp, mut state, external) = project();
    let mut app = crate::build_editor_shell_app(true);
    let package = external.join("Models.MEPACKAGE");
    let incoming = external.join("other.png");
    png(&incoming);
    for sources in [vec![package.clone(), incoming], vec![package.clone(), package.clone()], vec![package]] {
        let single = sources.len() == 1;
        state.file_drops.queue.push_back(Batch {
            sources, destination: state.assets_root.clone(), received: Instant::now() - Duration::from_secs(1),
            selection: None, current_dir: state.current_dir.clone(), focus: state.focus_panel, search: String::new(),
        });
        poll(&mut state, &mut app);
        assert_eq!(state.active_modal, if single { ActiveModal::AssetTransfer } else { ActiveModal::None });
        assert!(state.file_drops.worker.is_none() && state.file_drops.queue.is_empty());
        assert_eq!(fs::read_dir(&state.assets_root).unwrap().count(), 0);
    }
}

#[test]
fn material_graph_keeps_its_selection_when_a_pending_import_finishes() {
    let (_tmp, mut state, external) = project();
    state.create_asset_file("material_graph");
    let graph = state.selected_asset.clone().unwrap();
    let image = external.join("Pending.png");
    png(&image);
    let mut staged = prepared(&state, vec![image]);
    staged.batch.selection = state.selected_asset.clone();
    let mut app = crate::build_editor_app(true);
    let mut tree = me_ui::UiTree::new();
    crate::surface_preview::build(&mut tree, &state, &graph, 372.0, 400.0);
    let open = tree.iter().find(|(_, node)| node.name.starts_with("SurfacePreviewGraph_")).unwrap().1;
    assert!(crate::surface_preview::command(&open.name, &mut state, &mut app));
    assert!(crate::surface_preview::graph::active(&state));
    assert_eq!(state.focus_panel, staged.batch.focus);
    assert_eq!(state.current_dir, staged.batch.current_dir);
    assert_eq!(state.project_search, staged.batch.search);
    publish(&mut state, &mut app, staged);
    let imported = state.assets_root.join("Pending.png");
    assert!(imported.is_file() && AssetMeta::sidecar_path(&imported).is_file());
    assert_eq!(state.selected_asset, Some(graph));
}

#[test]
fn batch_publishes_pairs_once_preserves_sources_and_reports_collisions() {
    let (_tmp, mut state, external) = project();
    let a = external.join("图标.png");
    let b = external.join("other.png");
    png(&a);
    png(&b);
    let meta = AssetMeta::for_path("source", ImporterKind::Sprite);
    meta.write(&a).unwrap();
    let contents = fs::read(&a).unwrap();
    let sidecar = fs::read(AssetMeta::sidecar_path(&a)).unwrap();
    let staged = prepared(&state, vec![a.clone(), b.clone(), AssetMeta::sidecar_path(&a)]);
    assert_eq!((staged.assets.len(), staged.errors.len()), (2, 1));
    let first = state.assets_root.join(a.file_name().unwrap());
    let other = state.assets_root.join(b.file_name().unwrap());
    assert!(!first.exists() && !AssetMeta::sidecar_path(&first).exists());
    fs::write(AssetMeta::sidecar_path(&other), b"concurrent orphan").unwrap();
    let revision = state.asset_index_revision;
    let mut app = crate::build_editor_app(true);
    publish(&mut state, &mut app, staged);
    assert_eq!(state.asset_index_revision, revision + 1);
    assert_eq!(fs::read(&first).unwrap(), contents);
    assert_eq!(fs::read(&a).unwrap(), contents);
    assert_eq!(fs::read(AssetMeta::sidecar_path(&a)).unwrap(), sidecar);
    let created = AssetMeta::read(&first, "", ImporterKind::Sprite).unwrap();
    assert_ne!(meta.guid, created.guid);
    assert_eq!(state.selected_asset.as_ref(), Some(&first));
    assert!(!other.exists());
    assert_eq!(fs::read(AssetMeta::sidecar_path(&other)).unwrap(), b"concurrent orphan");
    assert!(prepared(&state, vec![a]).assets.is_empty());
}

#[test]
fn tga_drop_imports_valid_pixels_and_rejects_truncated_or_disguised_files() {
    let (_stage, mut state, external) = project();
    let name = "Leaf.TGA";
    let good = external.join(name);
    let short = external.join("short.tga");
    let disguised = external.join("disguised.tga");
    // Uncompressed true-color, bottom-left origin, 8 alpha bits. File order is BGRA.
    let header = [0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 2, 0, 32, 8];
    let mut bytes = header.to_vec();
    bytes.extend([70, 60, 50, 40, 30, 20, 10, 0]);
    fs::write(&good, &bytes).unwrap();
    fs::write(&short, &bytes[..19]).unwrap();
    let png_file = external.join("source.png");
    png(&png_file);
    fs::copy(png_file, &disguised).unwrap();

    let staged = prepared(&state, vec![good, short, disguised]);
    assert_eq!(staged.assets.len(), 1);
    assert_eq!(staged.errors.len(), 2);
    let mut app = crate::build_editor_app(true);
    publish(&mut state, &mut app, staged);
    let path = state.assets_root.join(name);
    assert!(!state.assets_root.join("short.tga").exists());
    assert!(!state.assets_root.join("disguised.tga").exists());
    let meta = AssetMeta::read(&path, "", ImporterKind::Sprite).unwrap();
    assert_eq!(meta.importer, ImporterKind::Sprite);
    let pixels = me_asset::decode_sprite_texture_at(&path, &fs::read(&path).unwrap(), true).unwrap();
    assert_eq!((pixels.width, pixels.height), (1, 2));
    assert_eq!(pixels.data, [10, 20, 30, 0, 50, 60, 70, 40]);

    state.place_sprite_slice(&mut app, &path, None, None, 0);
    let placed = app.world.get::<me_render::SpriteRenderer>(state.selected.unwrap()).unwrap();
    assert_eq!(placed.sprite_guid, Some(meta.guid));
    assert_eq!(placed.sprite_path, state.rel_path(&path));
}

fn glb(path: &Path, doc: &str) {
    let mut json = doc.as_bytes().to_vec();
    while json.len() % 4 != 0 { json.push(b' '); }
    let mut bytes = b"glTF".to_vec();
    bytes.extend(2u32.to_le_bytes());
    bytes.extend(((json.len() + 20) as u32).to_le_bytes());
    bytes.extend((json.len() as u32).to_le_bytes());
    bytes.extend(b"JSON");
    bytes.extend(json);
    fs::write(path, bytes).unwrap();
}

#[test]
fn glb_dependency_sets_directories_and_unsupported_audio_do_not_publish() {
    let (_tmp, state, external) = project();
    let ok = external.join("self-contained.glb");
    glb(&ok, r#"{"asset":{"version":"2.0"}}"#);
    let dependency = external.join("linked.glb");
    glb(&dependency, r#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":4,"uri":"mesh.bin"}]}"#);
    let image = external.join("image.glb");
    glb(&image, r#"{"asset":{"version":"2.0"},"images":[{"uri":"texture.png"}]}"#);
    let text = external.join("model.gltf");
    fs::write(&text, "{}").unwrap();
    let music = external.join("music.mp3");
    fs::write(&music, "source").unwrap();
    let directory = external.join("folder.png");
    fs::create_dir(&directory).unwrap();
    let absent = prepared(&state, vec![ok, dependency, image, text, music, directory]);
    assert_eq!((absent.assets.len(), absent.errors.len()), (1, 5));
    assert!(absent.errors.iter().any(|e| e.contains("external buffer")));
    assert!(absent.errors.iter().any(|e| e.contains("external image")));
    drop(absent);
    assert_eq!(fs::read_dir(&state.assets_root).unwrap().count(), 0);
}

#[test]
fn real_project_grid_folder_and_stale_tree_route_differently() {
    let (_tmp, mut state, _external) = project();
    let sub = state.assets_root.join("nested");
    fs::create_dir(&sub).unwrap();
    state.refresh_assets();
    let mut tree = UiTree::new();
    let body = crate::project_panel::build_project_body(&mut tree, &state, 800.0, 430.0);
    tree.set_root(body);
    tree.compute_layout(800.0, 430.0);
    let item = crate::workspace::find_rect(&tree, "ProjItem_0").unwrap();
    let point = [item.x + item.width * 0.5, item.y + item.height * 0.5];
    assert_eq!(folder(&tree, point, &state), Some(sub));
    let grid = crate::workspace::find_rect(&tree, &crate::project_panel::project_grid_id(&state)).unwrap();
    assert_eq!(folder(&tree, [grid.x+grid.width-4.0, grid.y+grid.height-4.0], &state), Some(state.assets_root.clone()));
    assert_eq!(folder(&tree, [-5.0, -5.0], &state), None);
    state.refresh_assets();
    assert_eq!(folder(&tree, point, &state), None);
    state.is_playing = true;
    assert!(editable(&state).is_err());
    state.is_playing = false;
    state.active_modal = ActiveModal::ProjectSettings;
    assert!(editable(&state).is_err());
}

#[cfg(unix)]
#[test]
fn rejects_both_source_leaf_and_ancestor_links() {
    let (_tmp, state, external) = project();
    let source = external.join("asset.png");
    png(&source);
    let link = external.with_file_name("link");
    std::os::unix::fs::symlink(&external, &link).unwrap();
    std::os::unix::fs::symlink(&source, external.join("leaf.png")).unwrap();
    let plan = prepared(&state, vec![link.join("asset.png"), external.join("leaf.png")]);
    assert_eq!((plan.assets.len(), plan.errors.len()), (0, 2));
}

#[test]
fn wav_uses_engine_probe_and_never_publishes_a_truncated_source() {
    let (_tmp, state, external) = project();
    let good = external.join("tone.wav");
    let broken = external.join("truncated.wav");
    let mut wav = b"RIFF".to_vec();
    wav.extend(38u32.to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes()); // PCM, mono 8 kHz
    wav.extend(1u16.to_le_bytes());
    wav.extend(8000u32.to_le_bytes());
    wav.extend(16000u32.to_le_bytes());
    wav.extend(2u16.to_le_bytes());
    wav.extend(16u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(2u32.to_le_bytes());
    wav.extend(0u16.to_le_bytes());
    fs::write(&good, &wav).unwrap();
    fs::write(&broken, &wav[..31]).unwrap();
    let plan = prepared(&state, vec![good, broken]);
    assert_eq!((plan.assets.len(), plan.errors.len()), (1, 1));
    let meta = AssetMeta::read(&plan.assets[0].0, "", ImporterKind::Audio).unwrap();
    assert_eq!(meta.importer, ImporterKind::Audio);
    assert!(!meta.guid.is_zero());
}

#[test]
fn completed_worker_discards_its_stage_if_play_starts_before_publication() {
    let (_tmp, mut state, external) = project();
    let file = external.join("play.png");
    png(&file);
    let plan = prepared(&state, vec![file]);
    let revision = state.asset_index_revision;
    state.file_drops.worker = Some(std::thread::spawn(move || Ok(plan)));
    while !state.file_drops.worker.as_ref().unwrap().is_finished() { std::thread::yield_now(); }
    state.is_playing = true;
    poll(&mut state, &mut crate::build_editor_app(true));
    assert_eq!(revision, state.asset_index_revision);
    assert_eq!(fs::read_dir(&state.assets_root).unwrap().count(), 0);
}
