use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, SpriteAtlasEntry, SpriteKey};
use me_project::{Project, Role};
use me_render::particle_2d_assets::particle_sprite_reference;
use me_scene::{DropdownOption, SCENE_SCHEMA_VERSION, SceneAsset, SerializedUiDropdown, load_scene_bin, save_scene_ron};
use me_scene::format::try_restore_scene_snapshot;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct ArtifactDir(PathBuf);

impl Drop for ArtifactDir {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn build(project: &Path, output: &Path) -> Output { build_target(project, output, "windows") }

fn build_target(project: &Path, output: &Path, target: &str) -> Output {
    let cli = std::env::var_os("MENGINE_QA_CLI").unwrap_or_else(|| env!("CARGO_BIN_EXE_me-cli").into());
    let mut command = Command::new(cli);
    command.arg("build").arg(project).args(["--target", target, "--out"]).arg(output);
    if target == "web-wasm" { command.arg("--debug"); }
    command.output().unwrap()
}

#[test]
fn particle_build_archives_startup_and_packages_only_referenced_sprite_sources() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = ArtifactDir(root.join("../../tmp/docs-artifacts/subtask-a8117f50").join(format!("build-{}", std::process::id())));
    let project = dir.0.join("project");
    let package = dir.0.join("package");
    fs::create_dir_all(project.join("assets/Scenes2D")).unwrap();
    fs::create_dir_all(project.join("assets/Textures")).unwrap();
    fs::create_dir_all(project.join("assets/scenes")).unwrap();
    fs::write(project.join(me_project::PROJECT_FILE), r#"(
        name: "Particle Build", engine_version: "2.0.0-alpha.0",
        startup_scene: "assets/Scenes2D/Emit.mscene.ron",
    )"#).unwrap();

    let sprite_path = "assets/Textures/Actual.png";
    let png = project.join(sprite_path);
    let icon_path = "assets/Textures/Menu.png";
    let icon = project.join(icon_path);
    let unused = project.join("assets/Textures/Unused.png");
    for path in [&png, &icon, &unused] {
        image::RgbaImage::from_pixel(16, 8, image::Rgba([255, 0, 0, 255])).save(path).unwrap();
    }
    let mut meta = AssetMeta::for_path(sprite_path, ImporterKind::Sprite);
    meta.sprite.next_slice_id = 5;
    let key = SpriteKey { guid: meta.guid, slice_id: meta.sprite.add_slice("Particle".into(), [0, 0, 8, 8]).unwrap() };
    meta.write(&png).unwrap();
    let mut icon_meta = AssetMeta::for_path(icon_path, ImporterKind::Sprite);
    icon_meta.sprite.next_slice_id = 23;
    let icon_slice = icon_meta.sprite.add_slice("Dropdown".into(), [8, 0, 8, 8]).unwrap();
    icon_meta.write(&icon).unwrap();
    AssetMeta::for_path("assets/Textures/Unused.png", ImporterKind::Sprite).write(&unused).unwrap();

    let scene_path = "assets/Scenes2D/Emit.mscene.ron";
    let scene_file = project.join(scene_path);
    let mut scene: SceneAsset = ron::from_str(r#"(
        schema_version: 12, name: "Emit",
        entities: [(
            stable_id: 1, name: "Emitter", tag: "", parent_id: None,
            translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
            particle_system_2d: Some((duration: 1.25, seed: Fixed(99), shape: Box(half_extents: (2.0, 3.0)), light_mode: Lit)),
        )],
    )"#).unwrap();
    let particle = scene.entities[0].particle_system_2d.as_mut().unwrap();
    particle.sprite_guid = Some(key.guid);
    particle.sprite_slice_id = key.slice_id;
    particle.sprite_path = "assets/Textures/Stale.png".into();
    scene.entities[0].ui_dropdown = Some(SerializedUiDropdown {
        options: vec![
            DropdownOption { text: "GUID".into(), sprite_guid: Some(icon_meta.guid), sprite_path: "assets/Textures/Old.png".into(),
                sprite_slice_id: icon_slice, ..Default::default() },
            DropdownOption { text: "Path".into(), sprite_path: icon_path.into(), sprite_slice_id: icon_slice, interactable: false, ..Default::default() },
        ],
        ..Default::default()
    });
    save_scene_ron(&scene_file, &scene).unwrap();
    AssetMeta::for_path(scene_path, ImporterKind::Scene).write(&scene_file).unwrap();
    let mut secondary = scene.clone();
    let path_only = secondary.entities[0].particle_system_2d.as_mut().unwrap();
    path_only.sprite_guid = None;
    path_only.sprite_path = sprite_path.into();
    let secondary_path = "assets/scenes/Secondary.mscene.ron";
    save_scene_ron(&project.join(secondary_path), &secondary).unwrap();
    let secondary_bin = Path::new(secondary_path).with_extension("bin");
    fs::write(project.join(&secondary_bin), b"superseded by the source scene").unwrap();

    let source_ron = fs::read(&scene_file).unwrap();
    let scene_meta = AssetMeta::sidecar_path(&scene_file);
    let original_meta = fs::read(&scene_meta).unwrap();
    let legacy = fs::read(root.join("../../assets/pbr-showcase/scenes/Main.mscene")).unwrap();
    fs::write(project.join("assets/scenes/Legacy.mscene"), &legacy).unwrap();
    let legacy_bin = "assets/scenes/Frozen.mscene.bin";
    let legacy_archive = fs::read(root.join("../me-scene/tests/fixtures/particle-lighting-v14.bin")).unwrap();
    fs::write(project.join(legacy_bin), &legacy_archive).unwrap();

    let result = build(&project, &package);
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let packaged = Project::open(&package).unwrap();
    let startup = packaged.scene(None, Role::Player, false).unwrap();
    assert_eq!(startup.relative, Path::new("assets/Scenes2D/Emit.mscene.bin"));
    assert!(fs::read(&startup.absolute).unwrap().starts_with(format!("MSCENE{SCENE_SCHEMA_VERSION:02}").as_bytes()));
    assert!(fs::read_to_string(package.join("build-manifest.ron")).unwrap().contains("assets/Scenes2D/Emit.mscene.bin"));
    let loaded = load_scene_bin(&startup.absolute).unwrap();
    assert_eq!(loaded.entities, scene.entities);
    let frozen = load_scene_bin(&package.join(legacy_bin)).unwrap();
    let old_particle = frozen.entities.iter().find_map(|record| record.particle_system_2d.as_ref()).unwrap();
    assert_eq!(old_particle.light_mode, Default::default());
    assert_eq!(fs::read(package.join(legacy_bin)).unwrap(), legacy_archive);
    assert_eq!(load_scene_bin(&package.join(secondary_bin)).unwrap().entities, secondary.entities);
    let mut world = me_ecs::World::new();
    assert_eq!(try_restore_scene_snapshot(&mut world, &loaded).unwrap().len(), 1);
    let reference = particle_sprite_reference(loaded.entities[0].particle_system_2d.as_ref().unwrap());
    let sprites = SpriteAssetIndex::scan(&package).unwrap();
    let source = sprites.resolve(reference.guid, &reference.path).unwrap();
    assert_eq!(source.relative, sprite_path);
    assert_eq!(SpriteKey { guid: source.meta.guid, slice_id: reference.slice_id }, key);
    assert_eq!(source.meta.sprite.region(source.dimensions().unwrap(), reference.slice_id).unwrap().rect_px, [0, 0, 8, 8]);
    assert_eq!(fs::read(&source.path).unwrap(), fs::read(&png).unwrap());
    assert_eq!(fs::read(AssetMeta::sidecar_path(&source.path)).unwrap(), fs::read(AssetMeta::sidecar_path(&png)).unwrap());
    let dropdown = loaded.entities[0].ui_dropdown.as_ref().unwrap();
    for option in &dropdown.options {
        let source = sprites.resolve(option.sprite_guid, &option.sprite_path).unwrap();
        assert_eq!(source.relative, icon_path);
        assert_eq!(source.meta.sprite.region(source.dimensions().unwrap(), option.sprite_slice_id).unwrap().rect_px, [8, 0, 8, 8]);
        assert_eq!(fs::read(&source.path).unwrap(), fs::read(&icon).unwrap());
        assert_eq!(fs::read(AssetMeta::sidecar_path(&source.path)).unwrap(), fs::read(AssetMeta::sidecar_path(&icon)).unwrap());
    }
    assert!(!package.join("assets/Textures/Unused.png").exists());
    assert_eq!(fs::read(AssetMeta::sidecar_path(&package.join(scene_path))).unwrap(), original_meta);
    assert_eq!(fs::read(package.join(scene_path)).unwrap(), source_ron);
    assert_eq!(fs::read(&scene_file).unwrap(), source_ron);
    assert_eq!(fs::read(&scene_meta).unwrap(), original_meta);
    assert_eq!(fs::read(package.join("assets/scenes/Legacy.mscene")).unwrap(), legacy);

    scene.entities[0].particle_system_2d.as_mut().unwrap().sprite_slice_id = 999;
    save_scene_ron(&scene_file, &scene).unwrap();
    let rejected = build(&project, &dir.0.join("rejected"));
    assert!(!rejected.status.success());
    assert!(!dir.0.join("rejected/assets/Scenes2D/Emit.mscene.bin").exists());
    let error = String::from_utf8_lossy(&rejected.stderr);
    assert!(error.contains("Emitter") && error.contains("missing slice ID 999"), "{error}");
}

#[test]
fn particle_flipbook_build_stages_three_target_closures_and_rejects_bad_frames() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask-397fb94d");
    let dir = ArtifactDir(root.join(format!("flipbook-build-{}", std::process::id())));
    let project = dir.0.join("project");
    fs::create_dir_all(project.join("assets/Textures")).unwrap();
    fs::create_dir_all(project.join("assets/Scenes2D")).unwrap();
    let scene_path = "assets/Scenes2D/Emit.mscene.ron";
    let scene_file = project.join(scene_path);
    fs::write(project.join(me_project::PROJECT_FILE), format!(r#"(
        name: "Particle Flipbook", engine_version: "2.0.0-alpha.0", startup_scene: "{scene_path}",
    )"#)).unwrap();

    let frame_path = "assets/Textures/Frame.png";
    let member_path = "assets/Textures/Member.png";
    let outer_path = "assets/Textures/Outer.png";
    let scatter_path = "assets/Textures/Scatter.png";
    let dormant_path = "assets/Textures/Dormant.png";
    let wrong_importer_path = "assets/Textures/OtherImporter.png";
    let empty_outer_path = "assets/Textures/EmptyFallback.png";
    let unused_path = "assets/Textures/Unused.png";
    let make_sprite = |path: &str, sliced| {
        image::RgbaImage::from_pixel(16, 8, image::Rgba([255, 0, 0, 255])).save(project.join(path)).unwrap();
        let mut meta = AssetMeta::for_path(path, ImporterKind::Sprite);
        let slice_id = if sliced { meta.sprite.add_slice("Frame".into(), [1, 1, 8, 6]).unwrap() } else { 0 };
        meta.write(&project.join(path)).unwrap();
        SpriteKey { guid: meta.guid, slice_id }
    };
    let frame = make_sprite(frame_path, true);
    let member = make_sprite(member_path, false);
    let outer = make_sprite(outer_path, false);
    make_sprite(scatter_path, false);
    make_sprite(dormant_path, false);
    fs::copy(project.join(frame_path), project.join(wrong_importer_path)).unwrap();
    AssetMeta::for_path(wrong_importer_path, ImporterKind::TextureColor).write(&project.join(wrong_importer_path)).unwrap();
    let empty_outer = make_sprite(empty_outer_path, false);
    let unused = make_sprite(unused_path, false);
    let atlas_path = "assets/Flipbook.spriteatlas.ron";
    let unused_atlas = "assets/Unused.spriteatlas.ron";
    let make_atlas = |path, entries| {
        let file = project.join(path);
        SpriteAtlas { entries, ..Default::default() }.write(&file).unwrap();
        AssetMeta::for_path(path, ImporterKind::SpriteAtlas).write(&file).unwrap();
    };
    let member_entry = |key: SpriteKey, path: &str| SpriteAtlasEntry::Sprite { guid: key.guid, path: path.into(), slice_id: key.slice_id };
    make_atlas(atlas_path, vec![member_entry(frame, frame_path), member_entry(member, member_path)]);
    make_atlas(unused_atlas, vec![member_entry(unused, unused_path)]);

    let mut scene: SceneAsset = ron::from_str(r#"(
        schema_version: 20, name: "Flipbook",
        entities: [(stable_id: 41, name: "Flipbook Emitter", tag: "", parent_id: None,
            translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
            particle_system_2d: Some((
                sprite_path: "assets/Textures/InactiveMissing.png",
                flipbook: (enabled: true, frames: [(sprite_slice_id: 987), (
                    sprite_path: "assets/Textures/Moved.png",
                ), (sprite_path: "assets/Textures/Scatter.png")]),
            )),
        )],
    )"#).unwrap();
    scene.schema_version = SCENE_SCHEMA_VERSION;
    let table = &mut scene.entities[0].particle_system_2d.as_mut().unwrap().flipbook;
    table.frames[1].sprite_guid = Some(frame.guid);
    table.frames[1].sprite_slice_id = frame.slice_id;
    let mut disabled = scene.entities[0].clone();
    disabled.stable_id = 42;
    disabled.name = "Disabled Table".into();
    let settings = disabled.particle_system_2d.as_mut().unwrap();
    settings.sprite_guid = Some(outer.guid);
    settings.sprite_path = outer_path.into();
    settings.flipbook.enabled = false;
    settings.flipbook.frames[1].sprite_guid = None;
    settings.flipbook.frames[1].sprite_path = "assets/Textures/DisabledMissing.png".into();
    settings.flipbook.frames[2].sprite_path = dormant_path.into();
    let mut empty = disabled.clone();
    empty.stable_id = 43;
    empty.name = "Empty Table".into();
    let settings = empty.particle_system_2d.as_mut().unwrap();
    settings.sprite_guid = Some(empty_outer.guid);
    settings.sprite_path = empty_outer_path.into();
    settings.flipbook.enabled = true;
    settings.flipbook.frames.clear();
    scene.entities.extend([disabled, empty]);
    save_scene_ron(&scene_file, &scene).unwrap();
    AssetMeta::for_path(scene_path, ImporterKind::Scene).write(&scene_file).unwrap();

    let targets = ["windows", "web-wasm", "android"];
    for target in targets {
        let output = dir.0.join(target);
        let result = build_target(&project, &output, target);
        assert!(result.status.success(), "{target}: {}", String::from_utf8_lossy(&result.stderr));
        let payload = if target == "android" { output.join("app/src/main/assets") } else { output.clone() };
        if target == "windows" {
            let packaged = Project::open(&payload).unwrap();
            let startup = packaged.scene(None, Role::Player, false).unwrap();
            assert_eq!(startup.relative, Path::new("assets/Scenes2D/Emit.mscene.bin"));
            assert_eq!(load_scene_bin(&startup.absolute).unwrap(), scene);
        } else {
            assert_eq!(me_scene::load_scene_ron(&payload.join(scene_path)).unwrap(), scene);
        }
        assert_eq!(fs::read(payload.join(scene_path)).unwrap(), fs::read(&scene_file).unwrap());
        for relative in [frame_path, member_path, outer_path, empty_outer_path, scatter_path, atlas_path] {
            assert_eq!(fs::read(payload.join(relative)).unwrap(), fs::read(project.join(relative)).unwrap());
            assert_eq!(fs::read(AssetMeta::sidecar_path(&payload.join(relative))).unwrap(), fs::read(AssetMeta::sidecar_path(&project.join(relative))).unwrap());
        }
        for relative in [unused_path, unused_atlas, dormant_path, wrong_importer_path] {
            assert!(!payload.join(relative).exists(), "{target} unexpectedly staged {relative}");
            assert!(!AssetMeta::sidecar_path(&payload.join(relative)).exists());
        }
        let sprites = SpriteAssetIndex::scan(&payload).unwrap();
        let catalog = SpriteAtlasCatalog::open(&payload, &sprites).unwrap();
        assert!(catalog.warnings().is_empty(), "{:?}", catalog.warnings());
        let (atlas, region) = catalog.lookup(frame).unwrap();
        assert_eq!(catalog.lookup(member).unwrap().0.atlas_guid, atlas.atlas_guid);
        assert!(catalog.lookup(unused).is_none());
        let page = catalog.page_path(atlas, region.page_index).unwrap();
        catalog.load_page(atlas, region.page_index).unwrap();

        if target == "web-wasm" {
            let json = fs::read_to_string(output.join("mengine-web-manifest.json")).unwrap();
            let manifest: serde_json::Value = serde_json::from_str(&json).unwrap();
            assert_eq!(manifest["startup_scene"], "assets/Scenes2D/Emit.mscene.bin");
            let files = manifest["files"].as_array().unwrap();
            let page_relative = page.strip_prefix(&payload).unwrap().to_string_lossy().replace('\\', "/");
            for relative in [frame_path, member_path, scatter_path, atlas_path, "assets/Textures/Member.png.meta", "assets/Textures/Scatter.png.meta", "assets/Flipbook.spriteatlas.ron.meta", &page_relative] {
                let hash = files.iter().find(|file| file["path"] == relative).unwrap();
                let bytes = fs::read(payload.join(relative)).unwrap();
                assert_eq!(hash["blake3"], blake3::hash(&bytes).to_hex().as_str());
                assert_eq!(hash["bytes"], bytes.len());
            }
        }

        fs::remove_file(&page).unwrap();
        assert!(catalog.load_page(atlas, region.page_index).is_err());
        let source = sprites.resolve(Some(frame.guid), "").unwrap();
        assert_eq!(source.meta.sprite.region(source.dimensions().unwrap(), frame.slice_id).unwrap().rect_px, [1, 1, 8, 6]);
        if target == "windows" {
            // Web must also recover when Cook starts with a missing project atlas page.
            let sprites = SpriteAssetIndex::scan(&project).unwrap();
            let project_catalog = SpriteAtlasCatalog::open(&project, &sprites).unwrap();
            let (atlas, entry) = project_catalog.lookup(frame).unwrap();
            fs::remove_file(project_catalog.page_path(atlas, entry.page_index).unwrap()).unwrap();
        }
    }

    let check_failure = |target, reason: &str| {
        let output = dir.0.join(format!("{target}-rejected"));
        let rejected = build_target(&project, &output, target);
        assert_eq!(rejected.status.code(), Some(1));
        assert!(!output.exists(), "{target} began staging after a particle dependency failure");
        let error = String::from_utf8_lossy(&rejected.stderr);
        assert!(error.contains("Emit.mscene.ron") && error.contains("entity 41 (Flipbook Emitter)")
            && error.contains("frames[1]") && error.contains(reason), "{target}: {error}");
    };
    let flipbook = &mut scene.entities[0].particle_system_2d.as_mut().unwrap().flipbook;
    flipbook.frames[1].sprite_slice_id = 999;
    save_scene_ron(&scene_file, &scene).unwrap();
    for target in targets { check_failure(target, "missing slice ID 999"); }

    let flipbook = &mut scene.entities[0].particle_system_2d.as_mut().unwrap().flipbook;
    flipbook.frames[1].sprite_slice_id = frame.slice_id;
    flipbook.frames[1].sprite_path = member_path.into();
    save_scene_ron(&scene_file, &scene).unwrap();
    for target in targets { check_failure(target, "identity conflict"); }

    scene.entities[0].particle_system_2d.as_mut().unwrap().flipbook.frames[1].sprite_path = wrong_importer_path.into();
    save_scene_ron(&scene_file, &scene).unwrap();
    for target in targets { check_failure(target, "identity conflict"); }

    let flipbook = &mut scene.entities[0].particle_system_2d.as_mut().unwrap().flipbook;
    flipbook.frames[1].sprite_path = frame_path.into();
    save_scene_ron(&scene_file, &scene).unwrap();
    let duplicate = project.join("assets/Textures/Duplicate.png");
    fs::copy(project.join(frame_path), &duplicate).unwrap();
    fs::copy(AssetMeta::sidecar_path(&project.join(frame_path)), AssetMeta::sidecar_path(&duplicate)).unwrap();
    for target in targets { check_failure(target, "duplicate Sprite GUID"); }
    fs::remove_file(AssetMeta::sidecar_path(&duplicate)).unwrap();
    fs::remove_file(duplicate).unwrap();
    fs::remove_file(project.join(frame_path)).unwrap();
    for target in targets { check_failure(target, "missing Sprite source"); }
}
