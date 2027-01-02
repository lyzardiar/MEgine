use me_asset::{AssetMeta, ImporterKind, SpriteFilterMode};
use me_base::AssetGuid;
use me_project::{BUILD_ID, ENGINE_VERSION, PROJECT_FILE, Project, ProjectTemplate, Role, SCHEMA_VERSION, SceneAddress, StagingDir};
use me_render::{CameraClearFlags, CameraProjection};
use me_scene::{SCENE_SCHEMA_VERSION, SceneAsset, load_scene_bin, load_scene_ron};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

const STARTUP: &str = "assets/scenes/Main.mscene.ron";
const COMMON_FILES: [&str; 3] = [PROJECT_FILE, STARTUP, "assets/scenes/Main.mscene.ron.meta"];
const SCRIPT_FILES: [&str; 3] = ["scripts/main.js", "scripts/sdk/mengine.d.ts", "tsconfig.json"];
const PIXEL_TEXTURES: [&str; 4] = ["px_sky_hills.png", "px_hero_knight.png", "px_coin_gem.png", "px_hud_frame.png"];
const CANVAS_TEXTURES: [&str; 4] = ["bg_checker.png", "prop_crate.png", "hero_sentinel.png", "fg_shield_badge.png"];

fn test_dir() -> StagingDir {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/testing-batches/native-hub-extra-templates");
    fs::create_dir_all(&base).unwrap();
    StagingDir::new(&base).unwrap()
}

fn cli() -> Command { Command::new(env!("CARGO_BIN_EXE_me-cli")) }

fn assert_exit(output: Output, code: i32) -> Output {
    assert_eq!(output.status.code(), Some(code), "{}", String::from_utf8_lossy(&output.stderr));
    output
}

fn create(path: &Path, flags: &[&str]) -> Project {
    assert_exit(cli().arg("new").arg(path).args(flags).output().unwrap(), 0);
    Project::open(path).unwrap()
}

fn native_package(path: &Path) -> (Project, me_project::RuntimeSceneCatalog) {
    let output = path.with_file_name(if cfg!(target_os = "macos") { "Package.app" } else { "Package" });
    assert_exit(cli().arg("cook").arg(path).output().unwrap(), 0);
    assert_exit(cli().arg("build").arg(path).args(["--target", std::env::consts::OS, "--out"]).arg(&output).output().unwrap(), 0);
    let root = if cfg!(target_os = "macos") { output.join("Contents/Resources") } else { output };
    let project = Project::open(&root).unwrap();
    let catalog = me_project::RuntimeSceneCatalog::from_build(&project).unwrap().unwrap();
    assert_eq!(catalog.startup().unwrap().load_path(), project.manifest.startup_scene);
    (project, catalog)
}

fn layout(project: &Path) -> BTreeSet<String> {
    fn collect(root: &Path, dir: &Path, paths: &mut BTreeSet<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let relative = path.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/");
            if entry.file_type().unwrap().is_dir() {
                paths.insert(format!("{relative}/"));
                collect(root, &path, paths);
            } else {
                assert!(entry.file_type().unwrap().is_file());
                paths.insert(relative);
            }
        }
    }

    let mut actual = BTreeSet::new();
    collect(project, project, &mut actual);
    actual
}

fn assert_layout(project: &Path, dirs: &[&str], scripts: bool, textures: &[&str]) {
    let mut expected: BTreeSet<_> = ["assets/", "assets/scenes/"].into_iter().chain(dirs.iter().copied()).chain(COMMON_FILES).map(str::to_owned).collect();
    if scripts { expected.extend(["scripts/", "scripts/sdk/"].into_iter().chain(SCRIPT_FILES).map(str::to_owned)); }
    for texture in textures {
        expected.extend([format!("assets/textures/{texture}"), format!("assets/textures/{texture}.meta")]);
    }
    assert_eq!(layout(project), expected);
}

fn assert_scene_guid(guid: AssetGuid) {
    assert!(!guid.is_zero());
    assert_eq!(guid.as_bytes()[6] & 0xf0, 0x40);
    assert_eq!(guid.as_bytes()[8] & 0xc0, 0x80);
}

fn read_scene(project: &Project) -> SceneAsset {
    let startup = project.scene(None, Role::Editor, true).unwrap();
    assert_eq!(startup.relative, Path::new(STARTUP));
    load_scene_ron(&startup.absolute).unwrap()
}

#[test]
fn canvas_and_default_basic_3d_keep_their_initial_layouts_and_scenes() {
    let root = test_dir();
    let name = "工程 默认";
    for (folder, flags, template, entities, textures) in [
        (name, &[][..], ProjectTemplate::Basic3D, 4, &[][..]),
        ("Explicit 3D", &["--template", "3d"][..], ProjectTemplate::Basic3D, 4, &[][..]),
        ("Canvas", &["--template", "2d"][..], ProjectTemplate::Canvas2D, 12, &CANVAS_TEXTURES[..]),
    ] {
        let path = root.path().join(folder);
        let project = create(&path, flags);
        assert_layout(&path, &["assets/models/", "assets/textures/"], true, textures);
        assert_eq!(project.manifest.name, folder);
        assert_eq!(project.manifest.template, Some(template));
        assert_eq!(project.manifest.script_entry, "scripts/main.js");
        assert!(project.script_warning().is_none());
        let scene = read_scene(&project);
        assert_eq!(scene.entities.len(), entities);
        let camera = scene.entities.iter().find_map(|entity| entity.camera).unwrap();
        if template == ProjectTemplate::Basic3D {
            assert_eq!(camera.projection, CameraProjection::Perspective);
            assert!(scene.entities.iter().any(|entity| entity.name == "HeroCube" && entity.mesh.is_some()));
        } else {
            assert_eq!(camera.projection, CameraProjection::Orthographic);
            assert_eq!(scene.entities.iter().filter(|entity| entity.sprite.is_some()).count(), 4);
            assert!(scene.entities.iter().any(|entity| entity.ui_button.is_some()));
        }
    }
}

#[test]
fn pixel_template_preserves_source_imports_and_rebinds_every_scene_sprite() {
    let root = test_dir();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/pixel-2d-template");
    let source_scene_file = source.join("scenes/Main.mscene.ron");
    let raw: SceneAsset = ron::from_str(&fs::read_to_string(&source_scene_file).unwrap()).unwrap();
    assert_eq!(raw.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(raw.entities.len(), 10);
    let source_scene = me_scene_importer::load_scene_ron(&source_scene_file).unwrap();
    assert_eq!(source_scene.schema_version, SCENE_SCHEMA_VERSION);

    let mut source_paths = vec![(STARTUP.to_owned(), source_scene_file, ImporterKind::Scene)];
    source_paths.extend(PIXEL_TEXTURES.map(|texture| (format!("assets/textures/{texture}"), source.join("Textures").join(texture), ImporterKind::Sprite)));
    let sources: Vec<_> = source_paths.into_iter().map(|(relative, path, importer)| {
        let meta = AssetMeta::read(&path, &relative, importer).unwrap();
        (relative, path, meta)
    }).collect();
    let source_guids: HashSet<_> = sources.iter().map(|(_, _, meta)| meta.guid).collect();
    assert_eq!(source_guids.len(), 5);
    let mut guids = HashSet::new();

    let parent = root.path().join("含 空格的上级");
    fs::create_dir(&parent).unwrap();
    for folder in ["像素 一", "像素 二"] {
        let path = parent.join(folder);
        let project = create(&path, &["--template", "pixel-2d", "--name", "像素 工程"]);
        assert_layout(&path, &["assets/textures/"], true, &PIXEL_TEXTURES);
        assert_eq!(project.manifest.template, Some(ProjectTemplate::Pixel2D));
        assert_eq!(project.manifest.script_entry, "scripts/main.js");
        assert_eq!(project.manifest.name, "像素 工程");
        assert!(project.script_warning().is_none());

        let mut rebinding = HashMap::new();
        for (relative, source_path, source_meta) in &sources {
            let file = path.join(relative);
            let meta = AssetMeta::read(&file, relative, source_meta.importer).unwrap();
            assert_eq!(meta.schema_version, 2);
            assert_eq!(meta.schema_version, source_meta.schema_version);
            assert_eq!(meta.importer, source_meta.importer);
            assert_eq!(meta.texture, source_meta.texture);
            assert_eq!(meta.sprite, source_meta.sprite);
            assert_scene_guid(meta.guid);
            assert!(!source_guids.contains(&meta.guid));
            assert!(guids.insert(meta.guid), "duplicate GUID at {relative}");
            if meta.importer == ImporterKind::Sprite {
                assert_eq!(meta.sprite.pixels_per_unit, 32.0);
                assert_eq!(meta.sprite.filter_mode, SpriteFilterMode::Nearest);
                assert!(meta.sprite.srgb);
                assert_eq!(fs::read(&file).unwrap(), fs::read(source_path).unwrap());
                rebinding.insert(source_meta.guid, (meta.guid, relative));
            }
        }

        let mut expected = source_scene.clone();
        expected.name = "像素 工程 Main".into();
        for record in &mut expected.entities {
            if let Some(sprite) = &mut record.sprite {
                let (guid, relative) = rebinding[&sprite.sprite_guid.unwrap()];
                sprite.sprite_guid = Some(guid);
                sprite.sprite_path = relative.to_string();
            }
            if let Some(image) = &mut record.ui_image && let Some(source_guid) = image.sprite_guid {
                let (guid, relative) = rebinding[&source_guid];
                image.sprite_guid = Some(guid);
                image.sprite_path = relative.to_string();
            }
        }
        assert_eq!(read_scene(&project), expected);
        let serialized: SceneAsset = ron::from_str(&fs::read_to_string(path.join(STARTUP)).unwrap()).unwrap();
        assert_eq!(serialized.schema_version, SCENE_SCHEMA_VERSION);
    }
    assert_eq!(guids.len(), 10);
}

#[test]
fn cavern_lantern_embeds_the_original_sample_and_enables_only_main() {
    const SAMPLE: &str = "assets/canvas-platformer-sample";
    const MAIN: &str = "scenes/Main.mscene.ron";
    const BENCHMARK: &str = "scenes/BenchmarkRun.mscene.ron";
    const NOTICE: &str = "SAMPLE-NOTICE.txt";
    let root = test_dir();
    let folder = "萤石 样例";
    let name = "灯火 工程";
    let path = root.path().join(folder);
    let new = |target: &str, name: &str| cli().current_dir(root.path()).arg("new").arg(target)
        .args(["--template", "cavern-lantern", "--name", name]).output().unwrap();
    let help = assert_exit(cli().arg("--help").output().unwrap(), 0);
    assert!(String::from_utf8_lossy(&help.stdout).contains("--template 2d|pixel-2d|3d|empty|cavern-lantern"));
    assert_exit(new(folder, name), 0);
    let project = Project::open(&path).unwrap();
    let manifest = &project.manifest;
    assert_eq!(manifest.schema_version, SCHEMA_VERSION);
    assert_eq!(manifest.name, name);
    assert_eq!(manifest.template, Some(ProjectTemplate::CavernLantern));
    assert_eq!(manifest.engine_version, ENGINE_VERSION);
    assert_eq!(manifest.engine_build.as_deref(), Some(BUILD_ID));
    assert!(manifest.script_entry.is_empty());
    assert!(project.script_warning().is_none());

    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(SAMPLE);
    let mut expected: BTreeSet<_> = ["assets/".to_owned(), format!("{SAMPLE}/"), PROJECT_FILE.into(), NOTICE.into()].into();
    for dir in ["Animations", "Atlases", "Scripts", "Textures", "Tiles", "scenes"] { expected.insert(format!("{SAMPLE}/{dir}/")); }
    for asset in [
        "Animations/Hero.controller.ron", "Animations/Hero_Idle.anim2d.ron", "Animations/Hero_Jump.anim2d.ron",
        "Animations/Hero_Run.anim2d.ron", "Animations/Portal_Spin.anim2d.ron", "Atlases/Platformer.spriteatlas.ron",
        "Scripts/PlayerController.js", "Scripts/StageManager.js", "Scripts/UiPanels.js", "Textures/CavernTiles.png",
        "Textures/HeroSheet.png", "Textures/PropsAndUi.png", "Tiles/BackBrick.tile.ron", "Tiles/CavernStone.ruletile.ron", MAIN, BENCHMARK,
    ] {
        for file in [asset.to_owned(), format!("{asset}.meta")] {
            let relative = format!("{SAMPLE}/{file}");
            assert_eq!(fs::read(path.join(&relative)).unwrap(), fs::read(source.join(&file)).unwrap(), "{relative}");
            assert!(expected.insert(relative));
        }
    }
    assert_eq!(layout(&path), expected);

    let [main, benchmark] = manifest.scenes.as_deref().unwrap() else { panic!("expected two sample scenes"); };
    assert_eq!(manifest.startup_scene, main.path);
    for (entry, relative, enabled) in [(main, MAIN, true), (benchmark, BENCHMARK, false)] {
        assert_eq!(entry.path, format!("{SAMPLE}/{relative}"));
        assert_eq!(entry.enabled, enabled);
        let original = AssetMeta::read(&source.join(relative), &entry.path, ImporterKind::Scene).unwrap();
        assert_eq!(entry.guid, original.guid);
        let location = project.scene(Some(Path::new(&entry.path)), Role::Editor, true).unwrap();
        let scene = me_scene_importer::load_scene_ron(&location.absolute).unwrap();
        assert_eq!(scene.name, "Cavern Lantern");
        assert!(scene.entities.iter().any(|entity| entity.name == "MainCamera2D"));
    }
    assert_eq!(project.scene(None, Role::Editor, true).unwrap().relative, Path::new(&main.path));
    let list = project.scene_list().unwrap();
    assert!(list.warnings.is_empty() && list.issues.is_empty());
    assert_eq!(list.catalog.startup().unwrap().guid, main.guid);
    assert_eq!(list.catalog.enabled().len(), 1);
    assert_eq!(list.catalog.resolve(&SceneAddress::Guid(benchmark.guid)).unwrap_err().code, "SceneDisabled");

    let notice = fs::read_to_string(path.join(NOTICE)).unwrap();
    for text in [SAMPLE, "generate_scenes.py", "Textures/generate_sheets.py", "Cargo.toml", "MIT", "Infuse Lantern"] {
        assert!(notice.contains(text), "{text}");
    }
    let manifest_bytes = fs::read(path.join(PROJECT_FILE)).unwrap();
    let conflict = assert_exit(new(folder, "different name"), 3);
    assert!(String::from_utf8_lossy(&conflict.stderr).contains("DestinationExists"));
    assert_eq!(fs::read(path.join(PROJECT_FILE)).unwrap(), manifest_bytes);
    assert_exit(new("missing/child", name), 3);
    #[cfg(windows)]
    {
        let failure = assert_exit(new(&"x".repeat(300), name), 3);
        assert!(String::from_utf8_lossy(&failure.stderr).contains("PublishFailed"));
    }
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    assert_eq!(layout(&path), expected);
}

#[test]
fn cavern_lantern_native_package_preserves_notice_and_loads_only_the_enabled_scene() {
    let root = test_dir();
    let source = create(&root.path().join("Cavern Lantern"), &["--template", "cavern-lantern"]);
    let scenes = source.manifest.scenes.as_ref().unwrap();
    let (package, catalog) = native_package(&source.root);
    assert_eq!(package.manifest.template, Some(ProjectTemplate::CavernLantern));
    assert_eq!(fs::read(package.root.join("SAMPLE-NOTICE.txt")).unwrap(), fs::read(source.root.join("SAMPLE-NOTICE.txt")).unwrap());
    let [entry] = catalog.enabled() else { panic!("expected only Main in the native package"); };
    assert_eq!((entry.guid, &entry.path), (scenes[0].guid, &scenes[0].path));
    assert_eq!(catalog.resolve(&SceneAddress::Guid(scenes[1].guid)).unwrap_err().code, "SceneDisabled");
    let startup = package.player_scene(Some(Path::new(entry.load_path()))).unwrap();
    assert_eq!(startup.relative, Path::new(&entry.path).with_extension("bin"));
    assert_eq!(load_scene_bin(&startup.absolute).unwrap().name, "Cavern Lantern");
}

#[test]
fn script_sdk_initializes_empty_projects_without_changing_their_entry_or_custom_files() {
    use me_project::active_lock::{ActiveRole, SharedProjectLock};
    let base = test_dir();
    let empty = create(&base.path().join("Empty SDK"), &["--template", "empty"]);
    let standard = create(&base.path().join("Starter SDK"), &["--template", "3d"]);
    let manifest = fs::read(empty.root.join(PROJECT_FILE)).unwrap();
    let sdk = empty.root.join("scripts/sdk/mengine.d.ts");
    let config = empty.root.join("tsconfig.json");
    let refresh = || cli().arg("script-sdk").arg(&empty.root).output().unwrap();

    let editor = SharedProjectLock::acquire(&empty.root, ActiveRole::Editor, "Run").unwrap();
    assert_exit(refresh(), 3);
    assert!(!sdk.exists() && !config.exists());
    drop(editor);
    assert_exit(refresh(), 0);
    assert_exit(refresh(), 0);
    for file in ["scripts/sdk/mengine.d.ts", "tsconfig.json"] {
        assert_eq!(fs::read(empty.root.join(file)).unwrap(), fs::read(standard.root.join(file)).unwrap());
    }
    assert_eq!(fs::read(empty.root.join(PROJECT_FILE)).unwrap(), manifest);
    assert!(!empty.root.join("scripts/main.js").exists());
    fs::write(&config, "// custom\n{}").unwrap();
    fs::write(&sdk, "export interface UserSettings {}").unwrap();
    let failed = assert_exit(refresh(), 3);
    assert!(String::from_utf8_lossy(&failed.stderr).contains("scripts/sdk/mengine.d.ts"));
    assert_eq!(fs::read_to_string(sdk).unwrap(), "export interface UserSettings {}");
    assert_eq!(fs::read_to_string(config).unwrap(), "// custom\n{}");
}

#[test]
fn empty_template_is_camera_only_and_cooks_and_builds_without_scripts() {
    let root = test_dir();
    let mut guids = HashSet::new();
    for folder in ["Empty A", "Empty B"] {
        let path = root.path().join(folder);
        let project = create(&path, &["--template", "empty"]);
        assert_layout(&path, &[], false, &[]);
        assert_eq!(project.manifest.template, Some(ProjectTemplate::Empty));
        assert_eq!(project.manifest.script_entry, "");
        assert!(project.script_warning().is_none());
        assert_eq!(project.assets, project.root.join("assets"));

        let scene = read_scene(&project);
        let [camera] = scene.entities.as_slice() else { panic!("expected a single camera"); };
        assert_eq!(camera.stable_id, 1);
        assert_eq!(camera.name, "MainCamera");
        assert_eq!(camera.parent_id, None);
        assert_eq!(camera.translation, [0.0, 0.0, 10.0]);
        assert_eq!(camera.rotation, [0.0, 0.0, 0.0, 1.0]);
        assert!(camera.active);
        assert!(camera.mesh.is_none() && camera.sprite.is_none() && camera.ui_canvas.is_none());
        assert!(camera.dir_light.is_none() && camera.point_light.is_none());
        let camera = camera.camera.unwrap();
        assert!(camera.active);
        assert_eq!(camera.projection, CameraProjection::Orthographic);
        assert_eq!(camera.orthographic_size, 5.0);
        assert_eq!(camera.clear_flags, CameraClearFlags::SolidColor);
        assert_eq!(camera.clear_color, [0.13, 0.16, 0.20, 1.0]);
        assert_eq!(camera.pixel_perfect_2d, None);

        let meta = AssetMeta::read(&path.join(STARTUP), STARTUP, ImporterKind::Scene).unwrap();
        assert_eq!(meta.schema_version, 2);
        assert_eq!(meta.importer, ImporterKind::Scene);
        assert_scene_guid(meta.guid);
        assert!(guids.insert(meta.guid));
    }

    let path = root.path().join("Empty A");
    let (packaged, catalog) = native_package(&path);
    assert!(!path.join("scripts").exists() && !packaged.root.join("scripts").exists());
    let report = fs::read_to_string(packaged.root.join("build-manifest.ron")).unwrap();
    for count in ["textures_cooked: 0", "meshes_cooked: 0", "total_triangles: 0"] { assert!(report.contains(count)); }
    assert_eq!(packaged.manifest.script_entry, "");
    assert!(packaged.script_warning().is_none());
    let entry = catalog.startup().unwrap();
    assert_eq!(entry.path, STARTUP);
    let startup = packaged.player_scene(Some(Path::new(entry.load_path()))).unwrap();
    assert_eq!(startup.relative, Path::new(STARTUP).with_extension("bin"));
    assert_eq!(load_scene_bin(&startup.absolute).unwrap(), read_scene(&Project::open(&path).unwrap()));
}

#[test]
fn activity_modes_block_only_incompatible_cli_operations() {
    use me_project::active_lock::{ActiveRole, ExclusiveProjectLock, HUB_LOCK_TX, SharedProjectLock};

    let base = test_dir();
    let project = create(&base.path().join("Activity"), &["--template", "empty"]);
    let cook = |clean: bool| {
        let mut command = cli();
        command.arg("cook").arg(&project.root).env_remove(HUB_LOCK_TX);
        if clean { command.arg("--clean"); }
        command
    };
    let out = base.path().join("package");
    let build = || cli().arg("build").arg(&project.root).arg("--out").arg(&out).output().unwrap();
    let expect = |output, code, diagnostic| {
        let output = assert_exit(output, code);
        assert!(String::from_utf8_lossy(&output.stderr).contains(diagnostic), "{output:?}");
    };
    let editor = SharedProjectLock::acquire(&project.root, ActiveRole::Editor, "Run").unwrap();
    let marker = project.root.join("Library/Cache/preserve.txt");
    fs::create_dir_all(marker.parent().unwrap()).unwrap();
    fs::write(&marker, b"warm cache").unwrap();
    expect(cook(true).output().unwrap(), 5, "CacheInUse");
    assert_eq!(fs::read(&marker).unwrap(), b"warm cache");
    assert_exit(cook(false).output().unwrap(), 0);
    assert_exit(build(), 0);
    drop(editor);

    let hub = ExclusiveProjectLock::acquire(&project.root, ActiveRole::Hub, "Clean", None).unwrap();
    expect(cook(false).output().unwrap(), 5, "CacheMaintenanceInProgress");
    expect(build(), 5, "CacheMaintenanceInProgress");
    expect(cook(true).output().unwrap(), 5, "CacheInUse");
    assert_eq!(fs::read(&marker).unwrap(), b"warm cache");
    drop(hub);
    assert_exit(cook(true).output().unwrap(), 0);
    assert!(!marker.exists());
}

#[test]
fn activity_delegated_clean_requires_a_live_matching_rebuild_and_reports_required_failures() {
    use me_project::{active_lock::{ActiveRole, ExclusiveProjectLock, HUB_LOCK_TX}, cache_journal::{CacheJournal, CacheTxMode, CacheTxStage}, unique_id};

    let base = test_dir();
    let project = create(&base.path().join("Delegation"), &["--template", "empty"]);
    let tx = unique_id().unwrap();
    let mut journal = CacheJournal::new(tx.clone(), CacheTxMode::Rebuild, false, false, None);
    let lock = ExclusiveProjectLock::acquire(&project.root, ActiveRole::Hub, "Rebuild", Some(&tx)).unwrap();
    let cook = |id: &str, parent: u32| cli().arg("cook").arg(&project.root).arg("--clean")
        .env(HUB_LOCK_TX, format!("{id}:{parent}")).output().unwrap();
    let parent = std::process::id();
    journal.publish(&project.root).unwrap();
    assert_exit(cook(&tx, parent), 5);
    journal.transition(&project.root, CacheTxStage::Rebuilding).unwrap();
    assert_exit(cook(&unique_id().unwrap(), parent), 5);
    assert_exit(cook(&tx, 0), 5);
    assert_exit(cook(&tx, parent), 0);

    let texture = project.assets.join("bad.png");
    let mesh = project.assets.join("bad.gltf");
    let sprite = project.assets.join("bad-sprite.png");
    fs::write(&texture, b"truncated texture").unwrap();
    fs::write(&mesh, b"truncated mesh").unwrap();
    fs::write(&sprite, b"truncated sprite").unwrap();
    AssetMeta::for_path("assets/bad-sprite.png", ImporterKind::Sprite).write(&sprite).unwrap();
    let external = || cli().arg("cook").arg(&project.root).arg("--clean").env_remove(HUB_LOCK_TX).output().unwrap();
    let delegated_failure = assert_exit(cook(&tx, parent), 1);
    assert_exit(external(), 5);
    drop(lock);
    assert_exit(cook(&tx, parent), 5);
    let external_failure = assert_exit(external(), 1);
    for output in [delegated_failure, external_failure] {
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(["bad.png", "bad.gltf", "bad-sprite.png"].iter().all(|path| errors.contains(path)), "{errors}");
    }
}

#[test]
fn invalid_arguments_and_conflicting_or_invalid_paths_have_distinct_exit_codes() {
    let root = test_dir();
    let path = root.path().join("existing");
    fs::create_dir(&path).unwrap();
    let missing_dir = assert_exit(cli().arg("new").output().unwrap(), 2);
    assert!(String::from_utf8_lossy(&missing_dir.stderr).contains("InvalidArgument"));

    for args in [
        &["--template", "2D"][..], &["--template", "pixel2d"], &["--template", "future-vr"], &["--template"],
        &["--template", "2d", "--template", "3d"], &["--name", " "], &["--name", "a", "--name", "b"], &["--bogus", "value"],
    ] {
        let output = assert_exit(cli().arg("new").arg(&path).args(args).output().unwrap(), 2);
        assert!(String::from_utf8_lossy(&output.stderr).contains("InvalidArgument"));
    }

    let first = assert_exit(cli().arg("new").arg(&path).args(["--template", "empty"]).output().unwrap(), 3);
    assert!(String::from_utf8_lossy(&first.stderr).contains("DestinationExists"));
    assert_eq!(fs::read_dir(&path).unwrap().count(), 0);
    let marker = path.join("user.txt");
    fs::write(&marker, b"keep me").unwrap();
    let second = assert_exit(cli().arg("new").arg(&path).args(["--template", "empty"]).output().unwrap(), 3);
    assert!(String::from_utf8_lossy(&second.stderr).contains("DestinationExists"));
    assert_eq!(fs::read_dir(&path).unwrap().count(), 1);
    assert_eq!(fs::read(&marker).unwrap(), b"keep me");
    let invalid = root.path().join("missing parent").join("project");
    assert_exit(cli().arg("new").arg(&invalid).output().unwrap(), 3);
    assert_exit(cli().arg("new").arg(path.join("..")).output().unwrap(), 3);
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
}

#[test]
fn concurrent_new_commands_publish_once_and_leave_no_stage() {
    let root = test_dir();
    let path = root.path().join("concurrent");
    let children = ["First", "Second"].map(|name| {
        cli().arg("new").arg(&path).args(["--template", "empty", "--name", name])
            .stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap()
    });
    let outputs = children.map(|child| child.wait_with_output().unwrap());
    let mut codes = outputs.each_ref().map(|output| output.status.code().unwrap());
    codes.sort_unstable();
    assert_eq!(codes, [0, 3]);
    let conflict = outputs.iter().find(|output| !output.status.success()).unwrap();
    assert!(String::from_utf8_lossy(&conflict.stderr).contains("DestinationExists"));
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    assert_layout(&path, &[], false, &[]);
    assert_eq!(read_scene(&Project::open(&path).unwrap()).entities.len(), 1);
}

#[test]
fn build_help_shows_web_options_without_building() {
    let root = test_dir();
    for name in ["--help", "-h", "Project"] {
        fs::create_dir(root.path().join(name)).unwrap();
    }
    for args in [
        &["--help"][..],
        &["-h"],
        &["Project", "--target", "web-wasm", "--single-js", "--out", "game.js", "--help"],
        &["Project", "--target", "web-wasm", "--single-js", "--help"],
    ] {
        let output = assert_exit(cli().current_dir(root.path()).arg("build").args(args).output().unwrap(), 0);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("web-wasm") && stdout.contains("--single-js"), "{args:?}: {stdout}");
    }
    for path in ["tmp", "game.js", "--help/Library", "-h/Library", "Project/Library"] {
        assert!(!root.path().join(path).exists(), "Build help created {path}");
    }
}
