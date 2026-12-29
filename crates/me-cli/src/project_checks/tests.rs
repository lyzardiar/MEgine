use super::*;
use me_asset::{AssetMeta, ImporterKind};
use me_project::StagingDir;
use std::fs;

const SCENE: &str = "assets/scenes/Main.mscene.ron";
const ENTRY: &str = "scripts/main.ts";

pub(crate) fn fixture() -> (StagingDir, Project) {
    let folder = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = folder.path();
    fs::create_dir_all(root.join("assets/scenes")).unwrap();
    fs::create_dir_all(root.join("scripts")).unwrap();
    let mut app = App::new();
    app.add_plugin(CorePlugin);
    app.world.spawn((me_scene::SceneName("Subject".into()), me_ecs::LocalTransform::default(), me_ecs::WorldTransform::IDENTITY));
    let scene = me_scene::capture_scene_document(&mut app.world, "Main");
    me_scene::save_scene_ron(&root.join(SCENE), &scene).unwrap();
    let scene_meta = AssetMeta::for_path(SCENE, ImporterKind::Scene);
    scene_meta.write(&root.join(SCENE)).unwrap();
    let manifest = me_project::ProjectManifest {
        schema_version: me_project::SCHEMA_VERSION, name: "CLI checks".into(), engine_version: me_project::ENGINE_VERSION.into(),
        engine_build: None, template: None, startup_scene: SCENE.into(), script_entry: ENTRY.into(),
        scenes: Some(vec![me_project::ProjectSceneEntry { guid: scene_meta.guid, path: SCENE.into(), enabled: true }]),
    };
    fs::write(root.join(me_project::PROJECT_FILE), ron::to_string(&manifest).unwrap()).unwrap();
    let project = Project::open(root).unwrap();
    (folder, project)
}

#[test]
fn migrate_meta_previews_missing_media_and_preserves_authored_identity() {
    let (_folder, project) = fixture();
    let root = &project.root;
    fs::write(root.join(ENTRY), "export {};").unwrap();
    let scene = AssetMeta::sidecar_path(&root.join(SCENE));
    let authored = fs::read(&scene).unwrap();
    for name in ["ship.glb", "brick_normal.png", "brick_orm.png", "sun.hdr"] {
        fs::write(root.join("assets").join(name), "source").unwrap();
    }
    assert_eq!(migrate_meta::migrate(&project, false).unwrap(), 4);
    assert!(!root.join("Library").exists());
    assert!(!root.join("assets/ship.glb.meta").exists());
    assert_eq!(migrate_meta::migrate(&project, true).unwrap(), 4);
    assert_eq!(migrate_meta::migrate(&project, true).unwrap(), 0);
    assert_eq!(fs::read(scene).unwrap(), authored);
    let read = |name: &str| AssetMeta::read(&root.join(name), name, ImporterKind::Raw).unwrap();
    let model = "assets/ship.glb";
    assert_eq!(read(model).guid, AssetMeta::for_path(model, ImporterKind::GltfMesh).guid);
    assert!(read("assets/brick_normal.png").texture.normal_map);
    assert!(!read("assets/brick_orm.png").texture.srgb);
    assert!(!read("assets/sun.hdr").texture.srgb);
}

#[test]
fn migrate_meta_preflights_all_guids_and_rejects_unrecoverable_identity() {
    let (_folder, project) = fixture();
    let root = &project.root;
    fs::write(root.join(ENTRY), "export {};").unwrap();
    for name in ["assets/a.glb", "assets/b.glb", "assets/z.glb"] { fs::write(root.join(name), "model").unwrap(); }
    AssetMeta::for_path("assets/z.glb", ImporterKind::GltfMesh).write(&root.join("assets/b.glb")).unwrap();
    assert!(migrate_meta::migrate(&project, true).unwrap_err().contains("already used"));
    assert!(!root.join("assets/a.glb.meta").exists());
    fs::write(root.join("assets/b.glb.meta"), "corrupt metadata").unwrap();
    assert!(migrate_meta::migrate(&project, true).is_err());
    assert_eq!(fs::read_to_string(root.join("assets/b.glb.meta")).unwrap(), "corrupt metadata");
    assert!(!root.join("assets/a.glb.meta").exists());
}

#[test]
fn validate_checks_typescript_imports_and_asset_metadata_without_evaluation() {
    let (_folder, project) = fixture();
    let root = &project.root;
    let script = root.join(ENTRY);
    fs::write(&script, "import { answer } from './dep.js'; const value: number = answer; throw Error('validate must not execute');").unwrap();
    let mut issues = Vec::new();
    validate(&project, &mut issues);
    assert!(issues.iter().any(|issue| issue.contains("import") && issue.contains("dep.js")), "{issues:?}");
    fs::write(root.join("scripts/dep.js"), "export const answer = 42;").unwrap();
    issues.clear();
    assert_eq!(validate(&project, &mut issues), (1, 1, 2));
    assert!(issues.is_empty(), "{issues:?}");
    assert!(!root.join("Library").exists());

    fs::write(root.join("assets/missing.png.meta"), "orphan").unwrap();
    fs::write(root.join("assets/mesh.glb"), "no sidecar").unwrap();
    fs::write(root.join("assets/bad.mscene.ron"), "invalid scene").unwrap();
    fs::write(root.join("scripts/dep.js"), "export const answer = ;").unwrap();
    validate(&project, &mut issues);
    assert!(issues.iter().any(|issue| issue.contains("orphan asset sidecar")), "{issues:?}");
    assert!(issues.iter().any(|issue| issue.contains("mesh.glb.meta")), "{issues:?}");
    assert!(issues.iter().any(|issue| issue.contains("bad.mscene.ron") && !issue.contains(".meta")), "{issues:?}");
    assert!(issues.iter().any(|issue| issue.contains("dep.js:1:") && issue.contains("syntax")), "{issues:?}");
}

#[test]
fn validate_resolves_only_the_exact_builtin_sdk_specifier() {
    let (_folder, project) = fixture();
    let script = project.root.join(ENTRY);
    let args = [project.root.as_os_str().to_owned()];
    fs::write(&script, "import { GameObject } from '@mengine/sdk'; export const sdk = () => import('@mengine/sdk');").unwrap();
    assert_eq!(validate_command(&args), Ok(()));
    let mut issues = Vec::new();
    assert_eq!(validate(&project, &mut issues), (1, 1, 1));
    assert!(issues.is_empty(), "{issues:?}");
    assert!(!project.root.join("Library").exists());

    for specifier in ["@mengine/SDK", "@mengine/sdk.js", "@mengine/sdk/extra"] {
        fs::write(&script, format!("import '{specifier}';")).unwrap();
        issues.clear();
        validate(&project, &mut issues);
        assert!(issues.iter().any(|issue| issue.contains("expected a relative module import") && issue.contains(specifier)), "{issues:?}");
    }
}

#[test]
fn missing_particle_mesh_guid_is_reported_by_validate_and_exports() {
    let (_folder, project) = fixture();
    let root = &project.root;
    let model = "assets/particles.gltf";
    let meta = AssetMeta::for_path(model, ImporterKind::GltfMesh);
    fs::write(root.join(ENTRY), "export {};").unwrap();
    let mut scene = load_scene(&project, Path::new(SCENE), &mut None).unwrap();
    let entity = &mut scene.entities[0];
    entity.particle_system_3d = Some(Default::default());
    entity.particle_modules_3d.insert(Default::default()).mesh_guid = Some(meta.guid);
    me_scene::save_scene_ron(&root.join(SCENE), &scene).unwrap();

    let expected = format!("cannot resolve model GUID {}", meta.guid);
    let mut issues = Vec::new();
    validate(&project, &mut issues);
    assert!(issues.iter().any(|issue| issue.contains("Subject") && issue.contains("3D particle mesh") && issue.contains(&expected)), "{issues:?}");

    let output = StagingDir::new(&std::env::temp_dir()).unwrap();
    let mixer = crate::audio_mixer_pack::AudioMixerPack::preflight(root).unwrap();
    let desktop = crate::build_cmd::build_project(root, &output.path().join("desktop"), mixer).err().expect("missing desktop particle mesh");
    let desktop = String::from(desktop);
    assert!(desktop.contains("NativeModelPreflightFailed") && desktop.contains("Subject") && desktop.contains(&expected), "{desktop}");
    let web = crate::web_build::run(&[root.to_string_lossy().into_owned(), "--target".into(), "web-wasm".into(), "--out".into(),
        output.path().join("web").to_string_lossy().into_owned()]).unwrap_err();
    assert_eq!(web.code, "StaticMeshPreflightFailed", "{web}");
    let web = web.to_string();
    assert!(web.contains("Subject") && web.contains("cannot resolve model") && web.contains(&meta.guid.to_string()), "{web}");

    fs::write(root.join(model), br#"{"asset":{"version":"2.0"}}"#).unwrap();
    meta.write(&root.join(model)).unwrap();
    issues.clear();
    validate(&project, &mut issues);
    assert!(issues.is_empty(), "{issues:?}");
}

#[test]
fn headless_test_runs_frames_and_propagates_script_faults() {
    let (_folder, project) = fixture();
    let script = project.root.join(ENTRY);
    let args = [project.root.as_os_str().to_owned(), "--frames".into(), "2".into()];
    fs::write(&script, "globalThis.onBatchUpdate = () => 0;").unwrap();
    assert_eq!(test_command(&args), Ok(()));
    fs::write(&script, "globalThis.onBatchUpdate = () => { throw Error('frame assertion'); };").unwrap();
    let scene = load_scene(&project, Path::new(SCENE), &mut None).unwrap();
    assert!(run_scene(&project, &scene, 2, &[]).unwrap_err().contains("frame assertion"));
    assert_eq!(test_command(&args).unwrap_err().0, 5);
}

#[test]
fn headless_test_indexes_data_without_requiring_valid_contents() {
    let (_folder, project) = fixture();
    let relative = "assets/Data/Invalid.json";
    let source = project.root.join(relative);
    fs::create_dir_all(source.parent().unwrap()).unwrap();
    fs::write(&source, b"{").unwrap();
    AssetMeta::for_path(relative, ImporterKind::Raw).write(&source).unwrap();
    fs::write(project.root.join(ENTRY), "globalThis.onBatchUpdate = () => 0;").unwrap();

    let mut issues = Vec::new();
    validate(&project, &mut issues);
    assert!(issues.iter().any(|issue| issue.contains(relative) && issue.contains("invalid JSON")), "{issues:?}");
    assert_eq!(test_command(&[project.root.as_os_str().to_owned()]), Ok(()));
}

#[test]
fn doctor_rejects_invalid_combinations_before_probing() {
    for args in [
        vec!["--target", "desktop"], vec!["--target"], vec!["--abi", "armv7"],
        vec!["--target", "web-wasm", "--abi", "x86_64"],
    ] {
        assert_eq!(doctor(&args.into_iter().map(OsString::from).collect::<Vec<_>>()).unwrap_err().0, 2);
    }
}
