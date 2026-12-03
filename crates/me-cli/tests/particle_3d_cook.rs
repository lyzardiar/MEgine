use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, SpriteAtlasEntry, SpriteKey};
use me_project::StagingDir;
use me_scene::{SCENE_SCHEMA_VERSION, SceneAsset, load_scene_bin, save_scene_ron};
use std::{fs, path::Path, process::Command};

#[test]
fn particle_3d_cook_packages_sprite_region_and_preserves_output_on_invalid_references() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_1391ddbb");
    fs::create_dir_all(&base).unwrap();
    let fixture = StagingDir::new(&base).unwrap();
    let project = fixture.path().join("project");
    let package = fixture.path().join("package");
    fs::create_dir_all(project.join("assets/textures")).unwrap();
    let scene_path = "assets/scenes/Emitters.mscene.ron";
    let scene_file = project.join(scene_path);
    let archive = package.join(scene_path).with_extension("bin");
    fs::write(project.join(me_project::PROJECT_FILE), format!(r#"(
        name: "3D Particle Cook", engine_version: "2.0.0-alpha.0", startup_scene: "{scene_path}",
    )"#)).unwrap();

    let sprite_path = "assets/textures/Billboard.png";
    let png = project.join(sprite_path);
    image::RgbaImage::from_pixel(16, 8, image::Rgba([255, 80, 0, 255])).save(&png).unwrap();
    let rect = [8, 0, 8, 8];
    let mut meta = AssetMeta::for_path(sprite_path, ImporterKind::Sprite);
    let slice_id = meta.sprite.add_slice("Billboard".into(), rect).unwrap();
    let key = SpriteKey { guid: meta.guid, slice_id };
    meta.write(&png).unwrap();
    let atlas_path = "assets/Billboards.spriteatlas.ron";
    let atlas_file = project.join(atlas_path);
    SpriteAtlas { entries: vec![SpriteAtlasEntry::Sprite { guid: key.guid, path: sprite_path.into(), slice_id }], ..Default::default() }
        .write(&atlas_file).unwrap();
    AssetMeta::for_path(atlas_path, ImporterKind::SpriteAtlas).write(&atlas_file).unwrap();

    let mut scene: SceneAsset = ron::from_str(&format!(r#"(
        schema_version: {SCENE_SCHEMA_VERSION}, name: "Emitters",
        entities: [(stable_id: 41, name: "Billboard Emitter", tag: "", parent_id: None,
            translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0))],
    )"#)).unwrap();
    scene.entities[0].particle_system_3d = Some(Default::default());
    save_scene_ron(&scene_file, &scene).unwrap();
    AssetMeta::for_path(scene_path, ImporterKind::Scene).write(&scene_file).unwrap();

    let cli = || Command::new(env!("CARGO_BIN_EXE_me-cli"));
    let cook = || cli().arg("cook").arg(&project).arg("--clean").output().unwrap();
    let build = || cli().arg("build").arg(&project).args(["--target", "windows", "--out"]).arg(&package).output().unwrap();
    let white = build();
    assert!(white.status.success(), "{}", String::from_utf8_lossy(&white.stderr));
    assert_eq!(load_scene_bin(&archive).unwrap(), scene);
    for path in [sprite_path, atlas_path] {
        assert!(!package.join(path).exists(), "untextured particle staged {path}");
        assert!(!AssetMeta::sidecar_path(&package.join(path)).exists());
    }
    let sprites = SpriteAssetIndex::scan(&package).unwrap();
    assert!(SpriteAtlasCatalog::open(&package, &sprites).unwrap().lookup(key).is_none());

    let stale_path = "assets/textures/OldBillboard.png";
    let particle = scene.entities[0].particle_system_3d.as_mut().unwrap();
    particle.sprite_guid = Some(key.guid);
    particle.sprite_path = stale_path.into();
    particle.sprite_slice_id = key.slice_id;
    save_scene_ron(&scene_file, &scene).unwrap();
    let cooked = cook();
    assert!(cooked.status.success(), "{}", String::from_utf8_lossy(&cooked.stderr));
    let textured = build();
    assert!(textured.status.success(), "{}", String::from_utf8_lossy(&textured.stderr));
    assert_eq!(load_scene_bin(&archive).unwrap(), scene);
    let sprites = SpriteAssetIndex::scan(&package).unwrap();
    let source = sprites.resolve(Some(key.guid), stale_path).unwrap();
    assert_eq!(source.relative, sprite_path);
    assert_eq!(source.meta.sprite.region(source.dimensions().unwrap(), key.slice_id).unwrap().rect_px, rect);
    assert_eq!(fs::read(&source.path).unwrap(), fs::read(png).unwrap());
    let catalog = SpriteAtlasCatalog::open(&package, &sprites).unwrap();
    let (atlas, region) = catalog.lookup(key).expect("the particle slice selects the packaged atlas");
    catalog.load_page(atlas, region.page_index).unwrap();
    let page = catalog.page_path(atlas, region.page_index).unwrap();
    let published = [package.join("build-manifest.ron"), archive, source.path.clone(), AssetMeta::sidecar_path(&source.path),
        SpriteAtlasCatalog::index_path(&package), page, SpriteAtlasCatalog::index_path(&project)]
        .map(|path| { let bytes = fs::read(&path).unwrap(); (path, bytes) });

    for (guid, path, slice, reason) in [
        (None, stale_path, 0, "missing Sprite source or sidecar"),
        (Some(key.guid), sprite_path, 999, "missing slice ID 999"),
    ] {
        let particle = scene.entities[0].particle_system_3d.as_mut().unwrap();
        particle.sprite_guid = guid;
        particle.sprite_path = path.into();
        particle.sprite_slice_id = slice;
        save_scene_ron(&scene_file, &scene).unwrap();
        for (command, result) in [("cook --clean", cook()), ("build --target windows", build())] {
            let error = String::from_utf8_lossy(&result.stderr).replace('\\', "/");
            assert_eq!(result.status.code(), Some(1), "{command}: {error}");
            for context in [scene_path, "entity 41 (Billboard Emitter)", "ParticleSystem3D", path, reason] {
                assert!(error.contains(context), "{command} missing {context:?}: {error}");
            }
            for (file, bytes) in &published {
                assert!(fs::read(file).unwrap().as_slice() == bytes, "{command} modified {}", file.display());
            }
        }
    }
}
