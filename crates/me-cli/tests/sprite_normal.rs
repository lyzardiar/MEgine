use me_anim::anim2d::ClipRef;
use me_asset::{AssetMeta, CookCache, CookKey, CookedTextureFormat, ImporterKind, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, SpriteAtlasEntry, SpriteKey, SpriteMode, SpriteNormalIssue, TileAsset, load_cooked_texture};
use me_project::StagingDir;
use me_render::SpriteRenderer;
use me_scene::animation_2d::{AnimationDriver2D, SerializedAnimationPlayer2D};
use me_scene::{SceneAsset, save_scene_ron};
use std::{fs, path::Path, process::Command};

fn stage() -> StagingDir {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask-628cab7a");
    fs::create_dir_all(&root).unwrap();
    StagingDir::new(&root).unwrap()
}

fn command(project: &Path, args: &[&str]) -> (i32, String) {
    let cli = std::env::var_os("MENGINE_QA_CLI").unwrap_or_else(|| env!("CARGO_BIN_EXE_me-cli").into());
    let result = Command::new(cli).arg(args[0]).arg(project).args(&args[1..]).output().unwrap();
    (result.status.code().unwrap(), format!("{}{}", String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr)))
}

fn maintenance_cook(project: &Path) -> (i32, String) {
    use me_project::{ENGINE_VERSION, PROJECT_FILE, ProjectManifest, SCHEMA_VERSION, active_lock::{ActiveRole, ExclusiveProjectLock, HUB_LOCK_TX},
        atomic_ron, cache_journal::{CacheJournal, CacheTxMode, CacheTxStage}, unique_id};

    let project = project.canonicalize().unwrap();
    let manifest = project.join(PROJECT_FILE);
    atomic_ron(&manifest, &ProjectManifest {
        schema_version: SCHEMA_VERSION, name: "Sprite normal recovery".into(), engine_version: ENGINE_VERSION.into(),
        engine_build: None, template: None, startup_scene: "assets/scenes/Missing.mscene.ron".into(), script_entry: String::new(),
    }, false).unwrap();
    let tx = unique_id().unwrap();
    let _lock = ExclusiveProjectLock::acquire(&project, ActiveRole::Hub, "Rebuild", Some(&tx)).unwrap();
    let mut journal = CacheJournal::new(tx.clone(), CacheTxMode::Rebuild, false, false, None);
    journal.transition(&project, CacheTxStage::Rebuilding).unwrap();
    let cli = std::env::var_os("MENGINE_QA_CLI").unwrap_or_else(|| env!("CARGO_BIN_EXE_me-cli").into());
    let output = Command::new(cli).arg("cook").arg(&project).arg("--clean")
        .env(HUB_LOCK_TX, format!("{tx}:{}", std::process::id())).output().unwrap();
    CacheJournal::clear(&project).unwrap();
    fs::remove_file(manifest).unwrap();
    (output.status.code().unwrap(), format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)))
}

fn build(project: &Path, output: &Path, target: &str) -> (i32, String) {
    command(project, &["build", "--target", target, "--out", output.to_str().unwrap()])
}

fn write_sprite(project: &Path, path: &str, size: [u32; 2], pixel: [u8; 4], srgb: bool) -> AssetMeta {
    let file = project.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    image::RgbaImage::from_pixel(size[0], size[1], image::Rgba(pixel)).save(&file).unwrap();
    let mut meta = AssetMeta::for_path(path, ImporterKind::Sprite);
    meta.sprite.srgb = srgb;
    meta.write(&file).unwrap();
    meta
}

const SCENE: &str = "assets/scenes/Main.mscene.ron";
const ALBEDO: &str = "assets/Scatter/Bevel.png";
const NORMAL: &str = "assets/Atlas/Bevel_normal.png";
const PIXEL: [u8; 4] = [171, 126, 239, 255];

fn scene(project: &Path, key: SpriteKey) -> SceneAsset {
    fs::create_dir_all(project.join("assets/scenes")).unwrap();
    fs::write(project.join(me_project::PROJECT_FILE), format!(r#"(name: "Sprite normals", engine_version: "2.0.0-alpha.0", startup_scene: "{SCENE}")"#)).unwrap();
    let mut scene: SceneAsset = ron::from_str(r#"(schema_version: 12, name: "Normals", entities: [(
        stable_id: 1, name: "Sprite", tag: "", parent_id: None,
        translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
    )])"#).unwrap();
    scene.entities[0].sprite = Some(SpriteRenderer { sprite_guid: Some(key.guid), sprite_path: ALBEDO.into(), sprite_slice_id: key.slice_id, ..Default::default() });
    scene
}

fn pair(project: &Path) -> (SpriteKey, AssetMeta) {
    let normal = write_sprite(project, NORMAL, [16, 8], PIXEL, false);
    let mut albedo = write_sprite(project, ALBEDO, [16, 8], [181, 92, 55, 255], true);
    albedo.sprite.normal_map_guid = Some(normal.guid);
    albedo.sprite.normal_map_path = "assets/Atlas/BeforeRename.png".into();
    albedo.sprite.mode = SpriteMode::Multiple;
    let slice_id = albedo.sprite.add_slice("Right".into(), [8, 0, 8, 8]).unwrap();
    albedo.write(&project.join(ALBEDO)).unwrap();
    (SpriteKey { guid: albedo.guid, slice_id }, normal)
}

fn assert_original(project: &Path, output: &Path, relative: &str) {
    let source = project.join(relative);
    let target = output.join(relative);
    assert_eq!(fs::read(&target).unwrap(), fs::read(&source).unwrap(), "{relative}");
    assert_eq!(fs::read(AssetMeta::sidecar_path(&target)).unwrap(), fs::read(AssetMeta::sidecar_path(&source)).unwrap(), "{relative}.meta");
}

#[test]
fn sprite_normal_cook_and_three_payloads_preserve_guid_sources_and_linear_atlas() {
    let stage = stage();
    let project = stage.path().join("project");
    let (key, normal) = pair(&project);
    let mut scene = scene(&project, key);
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/sprite-canvas-animation");
    let clip_relative = "assets/sprite-canvas-animation/Animations/Loop.anim2d.ron";
    let frame_relative = "assets/sprite-canvas-animation/Textures/AnimationFrames.png";
    for relative in [clip_relative, frame_relative] {
        let source = fixture.join(relative.strip_prefix("assets/sprite-canvas-animation/").unwrap());
        let target = project.join(relative);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::copy(&source, &target).unwrap();
        fs::copy(AssetMeta::sidecar_path(&source), AssetMeta::sidecar_path(&target)).unwrap();
    }
    let clip = AssetMeta::read(&project.join(clip_relative), clip_relative, ImporterKind::Animation2DClip).unwrap();
    scene.entities[0].animation_player_2d = Some(SerializedAnimationPlayer2D {
        driver: AnimationDriver2D::Timeline(ClipRef { guid: clip.guid, path: clip_relative.into() }), ..Default::default()
    });
    save_scene_ron(&project.join(SCENE), &scene).unwrap();
    let frame_normal = "assets/Scatter/FrameNormal.png";
    let (w, h) = image::image_dimensions(project.join(frame_relative)).unwrap();
    let frame_map = write_sprite(&project, frame_normal, [w, h], PIXEL, false);
    let mut frames = AssetMeta::read(&project.join(frame_relative), frame_relative, ImporterKind::Sprite).unwrap();
    frames.sprite.normal_map_guid = Some(frame_map.guid);
    frames.write(&project.join(frame_relative)).unwrap();
    let tile_path = "assets/Scatter/Tile.png";
    let tile_normal = "assets/Scatter/TileNormal.png";
    let tile_map = write_sprite(&project, tile_normal, [8, 8], PIXEL, false);
    let mut tile = write_sprite(&project, tile_path, [8, 8], [80, 120, 70, 255], true);
    tile.sprite.normal_map_guid = Some(tile_map.guid);
    tile.write(&project.join(tile_path)).unwrap();
    TileAsset::new(SpriteKey { guid: tile.guid, slice_id: 0 }, tile_path).create(&project, "assets/Wall.tile.ron").unwrap();

    let external_path = "assets/Scatter/External.png";
    let mut external = write_sprite(&project, external_path, [16, 8], [60, 40, 20, 255], true);
    external.sprite.mode = SpriteMode::Multiple;
    external.sprite.next_slice_id = 42;
    external.sprite.add_slice("Left".into(), [0, 0, 8, 8]).unwrap();
    external.sprite.normal_map_guid = Some(normal.guid);
    external.write(&project.join(external_path)).unwrap();

    let atlas_relative = "assets/Atlas/Linear.spriteatlas.ron";
    let atlas_path = project.join(atlas_relative);
    SpriteAtlas { entries: vec![SpriteAtlasEntry::Folder { path: "assets/Atlas".into() },
        SpriteAtlasEntry::Sprite { guid: tile.guid, path: tile_path.into(), slice_id: 0 }], ..Default::default() }.write(&atlas_path).unwrap();
    AssetMeta::for_path(atlas_relative, ImporterKind::SpriteAtlas).write(&atlas_path).unwrap();
    let (exit, log) = command(&project, &["cook"]);
    assert_eq!(exit, 0, "{log}");
    let cache = CookCache::new(&project.join("Library/Cache"), 100_000_000).unwrap();
    let raw = fs::read(project.join(NORMAL)).unwrap();
    let cooked = load_cooked_texture(&cache.path_for(CookKey::compute(&raw, &[], b"sprite_rgba8_unorm"))).unwrap();
    assert_eq!((cooked.format, cooked.mips.len(), &cooked.data[..4]), (CookedTextureFormat::Rgba8Unorm, 1, &PIXEL[..]));
    assert!(!cache.path_for(CookKey::compute(&raw, &[], b"bc5_mips")).exists());

    for target in ["windows", "web-wasm", "android"] {
        let output = stage.path().join(target);
        let (exit, log) = build(&project, &output, target);
        assert_eq!(exit, 0, "{target}: {log}");
        let assets = if target == "android" { output.join("app/src/main/assets") } else { output.clone() };
        for relative in [ALBEDO, NORMAL, atlas_relative, clip_relative, frame_relative, frame_normal, tile_path, tile_normal, external_path] {
            assert_original(&project, &assets, relative);
        }
        let sprites = SpriteAssetIndex::scan(&assets).unwrap();
        let pair = sprites.resolve_normal_pair(key).unwrap().unwrap();
        assert_eq!(pair.key.guid, normal.guid);
        assert_eq!(pair.region.rect_px, [8, 0, 8, 8]);
        assert_eq!(sprites.resolve_normal_pair(SpriteKey { guid: frames.guid, slice_id: 3 }).unwrap().unwrap().key.guid, frame_map.guid);
        assert_eq!(sprites.resolve_normal_pair(SpriteKey { guid: tile.guid, slice_id: 0 }).unwrap().unwrap().key.guid, tile_map.guid);
        let catalog = SpriteAtlasCatalog::open(&assets, &sprites).unwrap();
        let (manifest, entry) = catalog.lookup(pair.atlas_key().unwrap()).unwrap();
        assert_eq!(catalog.load_page(manifest, entry.page_index).unwrap().format, CookedTextureFormat::Rgba8Unorm);
        let (tile_manifest, tile_entry) = catalog.lookup(SpriteKey { guid: tile.guid, slice_id: 0 }).unwrap();
        assert_eq!(catalog.load_page(tile_manifest, tile_entry.page_index).unwrap().format, CookedTextureFormat::Rgba8Srgb);
        if target == "web-wasm" {
            let web = fs::read_to_string(output.join("mengine-web-manifest.json")).unwrap();
            for relative in [NORMAL, "assets/Atlas/Bevel_normal.png.meta", "Library/Cache/sprite-atlas/catalog.ron"] { assert!(web.contains(relative)); }
        }
        let page = catalog.page_path(manifest, entry.page_index).unwrap();
        fs::remove_file(page).unwrap();
        assert!(catalog.load_page(manifest, entry.page_index).is_err());
        assert_eq!(image::open(&pair.source.path).unwrap().to_rgba8().get_pixel(8, 0).0, PIXEL);
        image::RgbaImage::from_pixel(16, 8, image::Rgba([128, 158, 240, 255])).save(assets.join(NORMAL)).unwrap();
        let catalog = SpriteAtlasCatalog::open(&assets, &sprites).unwrap();
        assert!(catalog.stale_entry(pair.key).is_some());
        assert!(sprites.resolve_normal_pair(key).unwrap().is_some());
    }
}

#[test]
fn sprite_normal_build_keeps_main_failure_strict_and_secondary_failures_nonblocking() {
    let stage = stage();
    let project = stage.path().join("project");
    let (key, mut normal) = pair(&project);
    let mut albedo = AssetMeta::read(&project.join(ALBEDO), ALBEDO, ImporterKind::Sprite).unwrap();
    albedo.sprite.normal_map_path = NORMAL.into();
    albedo.write(&project.join(ALBEDO)).unwrap();
    save_scene_ron(&project.join(SCENE), &scene(&project, key)).unwrap();
    let normal_atlas = "assets/Atlas/Optional.spriteatlas.ron";
    SpriteAtlas { entries: vec![SpriteAtlasEntry::Folder { path: "assets/Atlas".into() }], ..Default::default() }.write(&project.join(normal_atlas)).unwrap();
    AssetMeta::for_path(normal_atlas, ImporterKind::SpriteAtlas).write(&project.join(normal_atlas)).unwrap();
    let color_atlas = "assets/Scatter/Main.spriteatlas.ron";
    SpriteAtlas { entries: vec![SpriteAtlasEntry::Sprite { guid: key.guid, path: ALBEDO.into(), slice_id: key.slice_id }], ..Default::default() }.write(&project.join(color_atlas)).unwrap();
    AssetMeta::for_path(color_atlas, ImporterKind::SpriteAtlas).write(&project.join(color_atlas)).unwrap();
    let normal_path = project.join(NORMAL);
    let meta_path = AssetMeta::sidecar_path(&normal_path);
    let good_png = fs::read(&normal_path).unwrap();
    let good_meta = fs::read(&meta_path).unwrap();
    for (case, code) in [("missing", "SpriteNormalMissing"), ("corrupt", "SpriteNormalMissing"), ("sidecar", "SpriteNormalMissing"),
        ("bc5", "SpriteNormalMissing"), ("srgb", "SpriteNormalColorSpaceMismatch"), ("size", "SpriteNormalSizeMismatch")]
    {
        fs::write(&normal_path, &good_png).unwrap();
        fs::write(&meta_path, &good_meta).unwrap();
        match case {
            "missing" => fs::remove_file(&normal_path).unwrap(),
            "corrupt" => fs::write(&normal_path, b"truncated normal").unwrap(),
            "sidecar" => fs::remove_file(&meta_path).unwrap(),
            "bc5" => { normal.importer = ImporterKind::TextureNormal; normal.write(&normal_path).unwrap(); }
            "srgb" => { normal.importer = ImporterKind::Sprite; normal.sprite.srgb = true; normal.write(&normal_path).unwrap(); }
            "size" => image::RgbaImage::from_pixel(8, 8, image::Rgba(PIXEL)).save(&normal_path).unwrap(),
            _ => unreachable!(),
        }
        let (exit, log) = command(&project, &["cook", "--clean"]);
        assert_eq!(exit, 0, "{case}: {log}");
        assert_eq!(log.matches(code).count(), 1, "{case}: {log}");
        if case == "corrupt" {
            let (exit, log) = maintenance_cook(&project);
            assert_eq!(exit, 0, "{case} during Hub maintenance: {log}");
            assert!(log.contains("MENGINE_HUB_COOK ") && log.matches(code).count() == 1, "{log}");
        }
        let cache = CookCache::new(&project.join("Library/Cache"), 100_000_000).unwrap();
        assert!(!cache.path_for(CookKey::compute(&good_png, &[], b"bc5_mips")).exists(), "{case}");
        let output = stage.path().join(case);
        let (exit, log) = build(&project, &output, "windows");
        assert_eq!(exit, 0, "{case}: {log}");
        assert_eq!(log.matches(code).count(), 1, "{case}: {log}");
        let index = SpriteAssetIndex::scan(&output).unwrap();
        let catalog = SpriteAtlasCatalog::open(&output, &index).unwrap();
        assert!(catalog.lookup(key).is_some(), "{case}: the independent color atlas must remain current");
        let error = index.resolve_normal_pair(key).unwrap_err();
        assert!(error.to_string().starts_with(code), "{case}: {error}");
        if matches!(error, SpriteNormalIssue::ColorSpaceMismatch { .. } | SpriteNormalIssue::SizeMismatch { .. }) {
            assert_original(&project, &output, NORMAL);
        } else {
            assert!(!output.join(NORMAL).exists());
        }
    }
    let original_scene = scene(&project, key);
    let mut required = original_scene.clone();
    let mut primary = required.entities[0].clone();
    primary.stable_id = 2;
    primary.name = "Main use of the normal source".into();
    primary.sprite = Some(SpriteRenderer { sprite_guid: Some(normal.guid), sprite_path: NORMAL.into(), ..Default::default() });
    required.entities.push(primary);
    fs::write(&normal_path, b"truncated primary").unwrap();
    save_scene_ron(&project.join(SCENE), &required).unwrap();
    let (exit, log) = build(&project, &stage.path().join("corrupt-main"), "windows");
    assert_eq!(exit, 1, "{log}");
    assert!(log.contains("Main use of the normal source") && !log.contains("SpriteNormal"), "{log}");

    save_scene_ron(&project.join(SCENE), &original_scene).unwrap();
    fs::remove_file(project.join(ALBEDO)).unwrap();
    let (exit, log) = build(&project, &stage.path().join("missing-main"), "windows");
    assert_eq!(exit, 1, "{log}");
    assert!(log.contains("SpriteRenderer") && !log.contains("SpriteNormal"), "{log}");
}
