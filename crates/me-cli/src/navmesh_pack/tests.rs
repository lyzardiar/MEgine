use crate::{android_payload::AndroidPayload, audio_mixer_pack::AudioMixerPack, build_cmd::{BuildError, build_project},
    package_scenes::PackageScenes, web_build::Profile, web_manifest::ScenePlan};
use me_asset::{AssetMeta, ImporterKind};
use me_base::AssetGuid;
use me_ecs::SceneRecordId;
use me_project::StagingDir;
use me_scene::{NavMeshSurface3D, SceneStatic, bake_scene_navmesh_3d, load_scene_bin, save_scene_bin};
use std::{fs, path::{Path, PathBuf}};

const SCENE: &str = "assets/scenes/Main.mscene.bin";
const DISABLED: &str = "assets/scenes/Disabled.mscene.bin";
const MOVED: &str = "assets/NavMeshes/Moved.navmesh.bin";
const ORPHAN: &str = "assets/scenes/Orphan.navmesh.bin";

struct Fixture { stage: StagingDir, project: PathBuf, guid: AssetGuid }

impl Fixture {
    fn new() -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_1f4d3923");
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
        save_scene_bin(&project.join(SCENE), &scene).unwrap();
        let scene_meta = AssetMeta::for_path(SCENE, ImporterKind::Scene);
        scene_meta.write(&project.join(SCENE)).unwrap();
        let mut disabled = scene.clone();
        let surface = disabled.entities.iter_mut().find(|row| row.stable_id == 3).unwrap().navmesh_surface_3d.as_mut().unwrap();
        surface.asset_guid = None;
        surface.asset_path = "assets/DisabledMissing.navmesh.bin".into();
        save_scene_bin(&project.join(DISABLED), &disabled).unwrap();
        let disabled_meta = AssetMeta::for_path(DISABLED, ImporterKind::Scene);
        disabled_meta.write(&project.join(DISABLED)).unwrap();
        let manifest = me_project::ProjectManifest { schema_version: me_project::SCHEMA_VERSION, name: "Navigation package".into(),
            engine_version: me_project::ENGINE_VERSION.into(), engine_build: None, template: None, startup_scene: SCENE.into(), script_entry: String::new(),
            scenes: Some(vec![me_project::ProjectSceneEntry { guid: scene_meta.guid, path: SCENE.into(), enabled: true },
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
    for path in [MOVED.to_owned(), format!("{MOVED}.meta")] {
        let entry = manifest["files"].as_array().unwrap().iter().find(|entry| entry["path"] == path).unwrap();
        assert_eq!(entry["required"], true);
        assert_eq!(entry["vfs"], true);
    }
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
                unsupported[..8].copy_from_slice(b"MENAVM02");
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
