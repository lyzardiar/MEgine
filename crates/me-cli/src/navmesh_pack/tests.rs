use crate::{android_payload::AndroidPayload, audio_mixer_pack::AudioMixerPack, build_cmd::{BuildError, build_project},
    package_scenes::PackageScenes, web_build::Profile, web_manifest::ScenePlan};
use me_asset::{AssetMeta, ImporterKind};
use me_base::AssetGuid;
use me_ecs::SceneRecordId;
use me_platform::{MemoryMount, Vfs};
use me_project::StagingDir;
use me_scene::{NavMeshAssetStatus3D, NavMeshLink3D, NavMeshRegistry3D, NavMeshSurface3D, PrefabAsset, PrefabSourceRef, SceneAsset, SceneStatic, SerializedPrefabLink,
    bake_scene_navmesh_3d, begin_navigation_play, load_scene_bin, restore_scene_from_vfs, save_scene_bin, save_scene_ron};
use std::{fs, path::{Path, PathBuf}, sync::Arc};

const SCENE: &str = "assets/scenes/Main.mscene.bin";
const DISABLED: &str = "assets/scenes/Disabled.mscene.bin";
const MOVED: &str = "assets/NavMeshes/Moved.navmesh.bin";
const ORPHAN: &str = "assets/scenes/Orphan.navmesh.bin";

struct Fixture { stage: StagingDir, project: PathBuf, guid: AssetGuid }

impl Fixture {
    fn new() -> Self { Self::with_scene("task_1f4d3923", SCENE, |_, _| {}) }

    fn with_scene(task: &str, input: &str, edit: impl FnOnce(&Path, &mut SceneAsset)) -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts").join(task);
        fs::create_dir_all(&base).unwrap();
        let stage = StagingDir::new(&base).unwrap();
        let project = stage.path().join("project");
        fs::create_dir_all(project.join("assets/scenes")).unwrap();
        let mut app = me_app::App::new();
        let world = &mut app.world;
        let surface = world.spawn((SceneRecordId(3), NavMeshSurface3D::default())).id();
        world.spawn((SceneRecordId(4), SceneStatic(true), me_ecs::LocalTransform::default(), me_ecs::WorldTransform::IDENTITY,
            me_render::MeshRenderer { mesh_id: 2, ..Default::default() }));
        let (guid, original) = bake_scene_navmesh_3d(world, &project, "Main", surface, |_| None).unwrap();
        let mut scene = me_scene::capture_scene_document(world, "Main");
        let mut inactive = scene.entities.iter().find(|row| row.stable_id == 3).unwrap().clone();
        inactive.stable_id = 5;
        inactive.parent_id = Some(6);
        inactive.navmesh_surface_3d.as_mut().unwrap().asset_path = "assets/Absent.navmesh.bin".into();
        inactive.navmesh_surface_3d.as_mut().unwrap().asset_guid = None;
        let mut parent = inactive.clone();
        parent.stable_id = 6;
        parent.parent_id = None;
        parent.active = false;
        parent.navmesh_surface_3d = None;
        scene.entities.extend([inactive, parent]);
        edit(&project, &mut scene);
        if input.ends_with(".ron") { save_scene_ron(&project.join(input), &scene).unwrap(); }
        else { save_scene_bin(&project.join(input), &scene).unwrap(); }
        let scene_meta = AssetMeta::for_path(input, ImporterKind::Scene);
        scene_meta.write(&project.join(input)).unwrap();
        let mut disabled = scene.clone();
        let surface = disabled.entities.iter_mut().find(|row| row.stable_id == 3).unwrap().navmesh_surface_3d.as_mut().unwrap();
        surface.asset_guid = None;
        surface.asset_path = "assets/DisabledMissing.navmesh.bin".into();
        save_scene_bin(&project.join(DISABLED), &disabled).unwrap();
        let disabled_meta = AssetMeta::for_path(DISABLED, ImporterKind::Scene);
        disabled_meta.write(&project.join(DISABLED)).unwrap();
        let manifest = me_project::ProjectManifest { schema_version: me_project::SCHEMA_VERSION, name: "Navigation package".into(),
            engine_version: me_project::ENGINE_VERSION.into(), engine_build: None, template: None, startup_scene: input.into(), script_entry: String::new(),
            scenes: Some(vec![me_project::ProjectSceneEntry { guid: scene_meta.guid, path: input.into(), enabled: true },
                me_project::ProjectSceneEntry { guid: disabled_meta.guid, path: DISABLED.into(), enabled: false }]) };
        me_project::atomic_ron(&project.join(me_project::PROJECT_FILE), &manifest, false).unwrap();
        fs::rename(project.join(&original), project.join(MOVED)).unwrap();
        fs::rename(project.join(format!("{original}.meta")), project.join(format!("{MOVED}.meta"))).unwrap();
        fs::copy(project.join(MOVED), project.join(ORPHAN)).unwrap();
        AssetMeta::for_path(ORPHAN, ImporterKind::NavMesh3D).write(&project.join(ORPHAN)).unwrap();
        Self { stage, project: project.canonicalize().unwrap(), guid }
    }

    fn assert_payload(&self, output: &Path) {
        for path in [MOVED.to_owned(), format!("{MOVED}.meta")] {
            assert_eq!(fs::read(output.join(&path)).unwrap(), fs::read(self.project.join(&path)).unwrap());
        }
        assert!(!output.join(ORPHAN).exists());
        assert!(!output.join(format!("{ORPHAN}.meta")).exists());
        assert!(!output.join(DISABLED).exists());
        let cooked = load_scene_bin(&output.join(SCENE)).unwrap();
        let surface = cooked.entities.iter().find(|row| row.stable_id == 3).unwrap().navmesh_surface_3d.as_ref().unwrap();
        assert_eq!(surface.asset_guid, Some(self.guid));
        assert_eq!(surface.asset_path, MOVED);
    }
}

#[test]
fn navmesh_link_cook_round_trip() {
    const PREFAB: &str = "assets/Link.prefab.ron";
    let link = NavMeshLink3D { enabled: true, start: [4.0, 0.25, 1.0], end: [8.0, 0.0, 1.0], bidirectional: false, cost_multiplier: 0.5 };
    let keys = ["navmesh_link_3d.start", "navmesh_link_3d.bidirectional", "navmesh_link_3d.cost_multiplier"];
    for input in ["assets/scenes/Main.mscene.ron", SCENE] {
        let f = Fixture::with_scene("subtask_6841b376", input, |project, scene| {
            let mut record = scene.entities.iter().find(|row| row.stable_id == 4).unwrap().clone();
            record.mesh = None;
            record.is_static = false;
            record.stable_id = 1;
            record.name = "Link".into();
            record.navmesh_link_3d = Some(NavMeshLink3D { start: [4.0, 0.0, 1.0], bidirectional: true, cost_multiplier: 1.0, ..link });
            let prefab = PrefabAsset { schema_version: scene.schema_version, name: "Navigation link".into(), entities: vec![record.clone()] };
            let meta = AssetMeta::for_path(PREFAB, ImporterKind::Prefab);
            fs::write(project.join(PREFAB), ron::to_string(&prefab).unwrap()).unwrap();
            meta.write(&project.join(PREFAB)).unwrap();
            record.stable_id = 20;
            record.navmesh_link_3d = Some(link);
            record.prefab_link = Some(SerializedPrefabLink { source: PrefabSourceRef { guid: Some(meta.guid), path: PREFAB.into() },
                instance_root_id: 20, source_entity_id: 1, overridden_fields: keys.map(str::to_string).into() });
            scene.entities.push(record);
        });
        let output = f.stage.path().join("cooked");
        let (_, manifest) = build_project(&f.project, &output, AudioMixerPack::preflight(&f.project).unwrap()).unwrap();
        assert!(fs::read_to_string(manifest).unwrap().contains("navmesh_payload"));
        f.assert_payload(&output);
        assert!(fs::read(output.join(MOVED)).unwrap().starts_with(b"MENAVM01"));
        assert!(fs::read(output.join(SCENE)).unwrap().starts_with(me_scene::format::SCENE_BIN_MAGIC));
        let scene = load_scene_bin(&output.join(SCENE)).unwrap();
        let record = scene.entities.iter().find(|row| row.stable_id == 20).unwrap();
        assert_eq!(record.navmesh_link_3d, Some(link));
        assert_eq!(record.prefab_link.as_ref().unwrap().instance_root_id, 20);
        assert_eq!(record.prefab_link.as_ref().unwrap().overridden_fields, keys.map(str::to_string).into());
    }
}

#[test]
fn navmesh_package_passes_through_all_platforms_and_prunes_previous_desktop_payload() {
    let f = Fixture::new();
    let desktop = f.stage.path().join("desktop");
    let desktop_build = || build_project(&f.project, &desktop, AudioMixerPack::preflight(&f.project).unwrap()).unwrap();
    let (_, manifest) = desktop_build();
    f.assert_payload(&desktop);
    assert!(fs::read_to_string(manifest).unwrap().contains("navmesh_payload"));
    let web = f.stage.path().join("web");
    let mut plan = ScenePlan::read(&f.project, None).unwrap();
    plan.archive(&f.project, &web, Profile::Debug).unwrap();
    f.assert_payload(&web);
    for path in [crate::toolchain_check::BINDINGS_JS, crate::toolchain_check::BINDINGS_WASM] {
        fs::create_dir_all(web.join(path).parent().unwrap()).unwrap();
        fs::write(web.join(path), b"test binding").unwrap();
    }
    let fonts = crate::font_pack::FontPack::collect(&f.project, true, plan.records()).unwrap();
    let manifest = plan.manifest(&web, &fonts, Default::default(), &Default::default(), Profile::Debug).unwrap();
    let manifest: serde_json::Value = serde_json::from_slice(&fs::read(manifest).unwrap()).unwrap();
    let mount = Arc::new(MemoryMount::new());
    for path in [SCENE.to_owned(), MOVED.to_owned(), format!("{MOVED}.meta")] {
        let entry = manifest["files"].as_array().unwrap().iter().find(|entry| entry["path"] == path).unwrap();
        assert_eq!(entry["required"], true);
        assert_eq!(entry["vfs"], true);
        mount.insert(&path, fs::read(web.join(&path)).unwrap()).unwrap();
    }
    let mut vfs = Vfs::new();
    vfs.mount(0, mount);
    let mut app = me_app::App::new();
    restore_scene_from_vfs(&mut app.world, &vfs, SCENE).unwrap();
    begin_navigation_play(&mut app.world, Path::new(""), false);
    let registry = app.world.resource::<NavMeshRegistry3D>();
    assert_eq!(registry.status, NavMeshAssetStatus3D::Ready);
    assert_eq!(registry.active_guid, Some(f.guid));
    let android = f.stage.path().join("android");
    AndroidPayload::preflight(&f.project, None, None).unwrap().stage(&f.project, &android, f.stage.path().join("cache")).unwrap();
    f.assert_payload(&android);
    let index = fs::read_to_string(android.join("asset-index.ron")).unwrap();
    assert!(index.contains(MOVED) && index.contains(&format!("{MOVED}.meta")));

    let mut scene = load_scene_bin(&f.project.join(SCENE)).unwrap();
    assert_ne!(scene.entities.iter().find(|row| row.stable_id == 3).unwrap().navmesh_surface_3d.as_ref().unwrap().asset_path, MOVED);
    for row in &mut scene.entities { row.navmesh_surface_3d = None; }
    save_scene_bin(&f.project.join(SCENE), &scene).unwrap();
    desktop_build();
    assert!(!desktop.join(MOVED).exists() && !desktop.join(format!("{MOVED}.meta")).exists());
}

#[test]
fn navmesh_package_rejects_missing_corrupt_unsupported_and_duplicate_assets() {
    let f = Fixture::new();
    let binary = f.project.join(MOVED);
    let bytes = fs::read(&binary).unwrap();
    let output = f.stage.path().join("output");
    for case in ["missing navigation asset", "corrupt navigation asset", "unsupported navigation version", "duplicate"] {
        fs::write(&binary, &bytes).unwrap();
        match case {
            "missing navigation asset" => fs::remove_file(&binary).unwrap(),
            "corrupt navigation asset" => fs::write(&binary, b"damaged").unwrap(),
            "unsupported navigation version" => {
                let mut unsupported = bytes.clone();
                unsupported[..8].copy_from_slice(b"MENAVM99");
                fs::write(&binary, unsupported).unwrap();
            }
            _ => { fs::copy(f.project.join(format!("{MOVED}.meta")), f.project.join(format!("{ORPHAN}.meta"))).unwrap(); }
        }
        let validate = |error: &str| {
            for value in [SCENE, "stable_id=3", &f.guid.to_string(), case] { assert!(error.replace('\\', "/").contains(value), "{case}: {error}"); }
        };
        let Err(BuildError::ScenePreflight(error)) = build_project(&f.project, &output, AudioMixerPack::preflight(&f.project).unwrap()) else { panic!("Desktop accepted {case}"); };
        validate(&error.to_string());
        assert!(!output.exists());
        assert!(PackageScenes::read(&f.project, false).is_ok());
        for error in [ScenePlan::read(&f.project, None).err(), AndroidPayload::preflight(&f.project, None, None).err()] {
            let error = error.expect("failed package preflight");
            assert_eq!(error.exit, 3);
            validate(&error.to_string());
        }
    }
}
