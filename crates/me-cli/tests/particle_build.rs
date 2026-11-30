use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteKey};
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

fn build(project: &Path, output: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_me-cli"))
        .arg("build").arg(project).args(["--target", "windows", "--out"]).arg(output).output().unwrap()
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
