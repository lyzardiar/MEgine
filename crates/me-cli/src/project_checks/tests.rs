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
fn validation_names_the_script_asset_list_item_for_each_invalid_reference() {
    use me_script::{ScriptAssetItem, ScriptFieldEntry, ScriptFieldValue, ScriptSlot};

    let (_folder, project) = fixture();
    let root = &project.root;
    fs::write(root.join(ENTRY), "export {};").unwrap();
    let missing = me_base::AssetGuid::from_hash(b"missing list asset");
    let mut scene = load_scene(&project, Path::new(SCENE), &mut None).unwrap();
    scene.entities[0].scripts.push(ScriptSlot {
        slot_id: 1,
        fields: vec![ScriptFieldEntry { name: "icons".into(), value: ScriptFieldValue::AssetList(vec![
            ScriptAssetItem { guid: None, path: String::new() },
            ScriptAssetItem { guid: None, path: "assets/missing.png".into() },
            ScriptAssetItem { guid: Some(missing), path: SCENE.into() },
        ]) }],
        ..Default::default()
    });
    me_scene::save_scene_ron(&root.join(SCENE), &scene).unwrap();

    let mut issues = Vec::new();
    validate(&project, &mut issues);
    let references = issues.iter().filter(|issue| issue.contains("script slot 1 field icons[")).collect::<Vec<_>>();
    assert_eq!(references.len(), 2, "{issues:?}");
    assert!(references[0].contains("icons[1]") && references[0].contains("missing.png"));
    assert!(references[1].contains("icons[2]") && references[1].contains(&format!("missing asset GUID {missing}")));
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

fn typed_data_file(root: &Path, relative: &str, schema: &str, kind: &str, value: serde_json::Value) -> me_base::AssetGuid {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, serde_json::json!({"version": 1, "schema": schema, "fields": {"value": kind}, "values": {"value": value}}).to_string()).unwrap();
    let meta = AssetMeta::for_path(relative, ImporterKind::Raw);
    meta.write(&path).unwrap();
    meta.guid
}

#[test]
fn typed_data_scene_validation_preserves_the_saved_guid_and_rewrites_only_working_hints() {
    use me_script::{ScriptFieldEntry, ScriptFieldValue, ScriptSlot};
    let (_folder, project) = fixture();
    let root = &project.root;
    let moved = "assets/Data/Moved.data.json";
    let old = "assets/Data/Old.data.json";
    let wrong = "assets/Data/Other.data.json";
    let good = typed_data_file(root, moved, "WeaponStats", "i32", 7.into());
    let other = typed_data_file(root, wrong, "EnemyStats", "i32", 8.into());
    typed_data_file(root, old, "WeaponStats", "i32", 9.into());
    let script = "assets/Reader.js";
    let script_meta = AssetMeta::for_path(script, ImporterKind::Script);
    fs::write(root.join(script), format!(r#"
        import {{ Behaviour }} from '@mengine/sdk';
        export default class Reader extends Behaviour {{
            static __mengine_component = true;
            static fields = {{ stats: {{type: 'asset', dataSchema: 'WeaponStats', default: {{guid: '{good}'}}}}, legacy: {{type: 'asset'}} }};
            constructor() {{ super(); throw Error('constructor ran'); }}
            onAwake() {{ throw Error('hook ran'); }}
        }}
    "#)).unwrap();
    script_meta.write(&root.join(script)).unwrap();
    fs::write(root.join(ENTRY), "throw Error('project entry ran');").unwrap();

    let mut scene = load_scene(&project, Path::new(SCENE), &mut None).unwrap();
    let entry = |value| ScriptFieldEntry { name: "stats".into(), value };
    let reference = |guid, path: &str| ScriptFieldValue::AssetRef { guid, path: path.to_owned() };
    let legacy = ScriptFieldEntry { name: "legacy".into(), value: reference(None, old) };
    scene.entities[0].scripts = vec![ScriptSlot { slot_id: 1, script_guid: Some(script_meta.guid), script_path: "assets/OldReader.js".into(),
        fields: vec![entry(reference(None, "")), legacy.clone()], ..Default::default() }, ScriptSlot { slot_id: 2, ..Default::default() }];
    for (value, expected) in [
        (reference(Some(me_base::AssetGuid::from_hash(b"missing typed data")), old), "is not registered"),
        (reference(Some(other), old), "expected WeaponStats"),
        (reference(None, old), "requires a GUID"),
        (ScriptFieldValue::Bool(true), "expected a structured data asset reference"),
    ] {
        scene.entities[0].scripts[0].fields[0] = entry(value);
        me_scene::save_scene_ron(&root.join(SCENE), &scene).unwrap();
        let mut issues = Vec::new();
        validate(&project, &mut issues);
        assert!(issues.iter().any(|issue| issue.contains("TypedDataBindingInvalid") && issue.contains("Subject")
            && issue.contains("slot 1 (assets/Reader.js): field stats") && issue.contains(expected)), "{issues:?}");
        for require_startup in [false, true] {
            let error = crate::package_scenes::PackageScenes::read(root, require_startup).err().expect("invalid typed scene binding");
            assert!(String::from(error).contains(expected));
        }
    }
    for hint in [old, "assets/old.pmat2d.ron"] {
        let saved = entry(reference(Some(good), hint));
        scene.entities[0].scripts[0].fields[0] = saved.clone();
        me_scene::save_scene_ron(&root.join(SCENE), &scene).unwrap();
        let original = fs::read(root.join(SCENE)).unwrap();
        let mut issues = Vec::new();
        validate(&project, &mut issues);
        assert!(issues.is_empty(), "{issues:?}");
        let package = crate::package_scenes::PackageScenes::read(root, true).unwrap();
        let (_, record) = package.iter().next().unwrap();
        assert_eq!(record.entities[0].scripts[0].fields, [entry(reference(Some(good), moved)), legacy.clone()]);
        assert_eq!(fs::read(root.join(SCENE)).unwrap(), original);
        assert!(!root.join("Library").exists());
    }
    scene.entities[0].scripts[0].fields.remove(0);
    me_scene::save_scene_ron(&root.join(SCENE), &scene).unwrap();
    let package = crate::package_scenes::PackageScenes::read(root, true).unwrap();
    assert_eq!(package.iter().next().unwrap().1.entities[0].scripts[0].fields, [legacy]);
}

#[test]
fn typed_data_runtime_prefab_errors_preserve_legacy_script_validation() {
    use me_script::ScriptSlot;
    let (_folder, project) = fixture();
    let root = &project.root;
    let asset = "assets/Data/Other.data.json";
    let guid = typed_data_file(root, asset, "EnemyStats", "bool", true.into());
    let reader = "assets/Reader.js";
    let legacy = "assets/Legacy.js";
    fs::write(root.join(ENTRY), "throw Error('project entry ran');").unwrap();
    fs::write(root.join(legacy), "const value = ME.readHostState(); export default {fields: {count: {type: 'i32', default: value}}};").unwrap();
    fs::write(root.join(reader), format!("export default {{ fields: {{ stats: {{ type: 'asset', dataSchema: 'WeaponStats', default: {{ guid: '{guid}' }} }} }} }};")).unwrap();
    for path in [reader, legacy] { AssetMeta::for_path(path, ImporterKind::Script).write(&root.join(path)).unwrap(); }

    let mut scene = load_scene(&project, Path::new(SCENE), &mut None).unwrap();
    scene.entities[0].scripts = vec![ScriptSlot { slot_id: 1, script_path: legacy.into(), ..Default::default() }];
    me_scene::save_scene_ron(&root.join(SCENE), &scene).unwrap();
    let mut issues = Vec::new();
    validate(&project, &mut issues);
    assert!(issues.is_empty(), "{issues:?}");
    let prefab = "assets/Standalone.prefab.ron";
    scene.entities[0].scripts[0].script_path = reader.into();
    let prefab_record = me_scene::PrefabAsset { schema_version: scene.schema_version, name: "Standalone".into(), entities: scene.entities };
    fs::write(root.join(prefab), ron::to_string(&prefab_record).unwrap()).unwrap();
    AssetMeta::for_path(prefab, ImporterKind::Prefab).write(&root.join(prefab)).unwrap();
    validate(&project, &mut issues);
    assert!(issues.iter().any(|issue| issue.contains("Standalone.prefab.ron") && issue.contains("field stats") && issue.contains("expected WeaponStats")), "{issues:?}");
    for require_startup in [false, true] {
        let error = crate::package_scenes::PackageScenes::read(root, require_startup).err().expect("invalid runtime Prefab default");
        assert!(String::from(error).contains("expected WeaponStats"));
    }

    fs::write(root.join(asset), r#"{"version":1,"schema":"EnemyStats","fields":{"value":"bool"},"values":{"value":7}}"#).unwrap();
    let error = String::from(crate::package_scenes::PackageScenes::read(root, true).err().expect("malformed runtime Prefab data"));
    assert!(error.contains(asset) && error.contains("field value does not match Bool"), "{error}");
    typed_data_file(root, asset, "EnemyStats", "bool", true.into());

    fs::write(root.join(reader), "export default { fields: { stats: {type: 'bool', dataSchema: 'WeaponStats'} } };").unwrap();
    issues.clear();
    validate(&project, &mut issues);
    assert!(issues.iter().any(|issue| issue.contains("Standalone.prefab.ron") && issue.contains("dataSchema requires an asset field")), "{issues:?}");
}

#[test]
fn typed_data_uninspectable_declarations_fail_without_running_the_project_entry() {
    let (_folder, project) = fixture();
    let root = &project.root;
    let script = "assets/Reader.js";
    let mut scene = load_scene(&project, Path::new(SCENE), &mut None).unwrap();
    scene.entities[0].scripts = vec![me_script::ScriptSlot { slot_id: 1, script_path: script.into(), ..Default::default() }];
    me_scene::save_scene_ron(&root.join(SCENE), &scene).unwrap();
    AssetMeta::for_path(script, ImporterKind::Script).write(&root.join(script)).unwrap();
    fs::write(root.join(ENTRY), "globalThis.entryBooted = true;").unwrap();
    for (source, expected) in [
        (format!("import '../{ENTRY}'; export default {{fields: {{stats: {{'type': 'asset', 'dataSchema': 'Stats'}}}}}};"), "cannot inspect declared dataSchema"),
        ("export default {fields: {stats: {type:'asset', get dataSchema() {throw Error('bad schema');}}}};".into(), "bad schema"),
        ("ME.readHostState(); export default {fields: {stats: {type:'asset', dataSchema:'Stats'}}};".into(), "cannot inspect declared dataSchema"),
    ] {
        fs::write(root.join(script), source).unwrap();
        let mut issues = Vec::new();
        validate(&project, &mut issues);
        assert!(issues.iter().any(|issue| issue.contains("TypedDataBindingInvalid") && issue.contains(expected)), "{issues:?}");
        for require_startup in [false, true] {
            let error = crate::package_scenes::PackageScenes::read(root, require_startup).err().expect("uninspectable typed declaration");
            assert!(String::from(error).contains(expected));
        }
    }
    fs::write(root.join(script), "ME.readHostState(); /* type: 'asset', dataSchema: 'Stats' */ export default {description: 'dataSchema', fields: {flag: {type: 'bool'}}};").unwrap();
    let mut issues = Vec::new();
    validate(&project, &mut issues);
    assert!(issues.is_empty(), "{issues:?}");
    assert!(!root.join("Library").exists());
}

#[test]
fn typed_data_cook_rejects_unreferenced_conflicting_schemas_before_writing_cache() {
    let (_folder, project) = fixture();
    typed_data_file(&project.root, "assets/Data/A.data.json", "WeaponStats", "bool", true.into());
    typed_data_file(&project.root, "assets/Data/B.data.json", "WeaponStats", "i32", 7.into());
    let error = crate::cook::cook_project(&project.root, false).err().expect("conflicting registered schemas");
    assert!(error.contains("WeaponStats"), "{error}");
    assert!(!project.root.join("Library/Cache").exists());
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

#[test]
fn validate_texture_import_reports_zero_max_size_and_normal_srgb_conflict() {
    let (_folder, project) = fixture();
    let write = |relative: &str, importer| {
        let source = project.root.join(relative);
        fs::write(&source, "source").unwrap();
        (source, AssetMeta::for_path(relative, importer))
    };

    let (normal, meta) = write("assets/authored.png", ImporterKind::TextureNormal);
    let guid = ron::to_string(&meta.guid).unwrap();
    fs::write(AssetMeta::sidecar_path(&normal), format!("(schema_version: 2, guid: {guid}, importer: TextureNormal)")).unwrap();
    let (color, meta) = write("assets/explicit_normal.png", ImporterKind::TextureColor);
    meta.write(&color).unwrap();
    let (legacy, meta) = write("assets/legacy_normal.png", ImporterKind::TextureNormal);
    fs::write(AssetMeta::sidecar_path(&legacy), format!("guid: {}\n", meta.guid)).unwrap();
    let (invalid, mut meta) = write("assets/invalid.png", ImporterKind::TextureColor);
    meta.texture.max_size = 0;
    meta.write(&invalid).unwrap();
    let (conflict, mut meta) = write("assets/conflict.png", ImporterKind::TextureColor);
    meta.texture.normal_map = true;
    meta.write(&conflict).unwrap();

    let mut issues = Vec::new();
    let inventory = assets::Inventory::scan(&project, &mut issues);
    assert!(inventory.missing.is_empty());
    assert_eq!(issues.len(), 3, "{issues:?}");
    assert!(issues.iter().any(|issue| issue.contains("legacy_normal.png.meta")), "{issues:?}");
    assert!(issues.iter().any(|issue| issue.contains("invalid.png.meta") && issue.contains("texture.max_size")), "{issues:?}");
    assert!(issues.iter().any(|issue| issue.contains("conflict.png.meta") && issue.contains("texture.srgb") && issue.contains("texture.normal_map")), "{issues:?}");
}

#[test]
fn validate_texture_import_decodes_resolved_raw_image_sources() {
    let (_folder, project) = fixture();
    let relative = "assets/preview.png";
    let source = project.root.join(relative);
    let meta = AssetMeta::for_path(relative, ImporterKind::TextureColor);
    meta.write(&source).unwrap();
    fs::write(&source, b"\x89PNG\r\n\x1a\n").unwrap();
    let mut issues = Vec::new();
    let files = assets::Inventory::scan(&project, &mut issues);
    assert!(issues.is_empty(), "{issues:?}");

    let mut scene = load_scene(&project, Path::new(SCENE), &mut None).unwrap();
    scene.entities[0].ui_raw_image = Some(me_scene::UiRawImage {
        texture: me_scene::RawImageTexture { guid: Some(meta.guid), path: "assets/moved.png".into() },
        ..Default::default()
    });
    let mut scenes = [(PathBuf::from(SCENE), scene)];
    references::check(&project, &files, &mut scenes, &mut issues);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert!(issues[0].contains("Raw Image: Unsupported Texture: assets/preview.png"), "{issues:?}");

    image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255])).save(source).unwrap();
    issues.clear();
    references::check(&project, &files, &mut scenes, &mut issues);
    assert!(issues.is_empty(), "{issues:?}");
}

#[test]
fn validate_checks_behavior_tree_agent_references_and_ron() {
    let (_folder, project) = fixture();
    let rel = "assets/ai/Guard.mbt.ron";
    let bt_path = project.root.join(rel);
    fs::create_dir_all(bt_path.parent().unwrap()).unwrap();
    let meta = AssetMeta::for_path(rel, ImporterKind::BehaviorTree);
    meta.write(&bt_path).unwrap();
    fs::write(&bt_path, "(schema_version: 1, name: \"Broken\", root: 9, nodes: [])").unwrap();
    let mut issues = Vec::new();
    let files = assets::Inventory::scan(&project, &mut issues);
    assert!(issues.is_empty(), "{issues:?}");

    let mut scene = load_scene(&project, Path::new(SCENE), &mut None).unwrap();
    scene.entities[0].behavior_tree_3d = Some(me_scene::BehaviorTreeAgent3D {
        asset_guid: Some(meta.guid),
        ..Default::default()
    });
    let mut scenes = [(PathBuf::from(SCENE), scene)];
    references::check(&project, &files, &mut scenes, &mut issues);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert!(issues[0].contains("BehaviorTreeAgent3D"), "{issues:?}");

    let valid = me_ai::BehaviorTreeAsset::patrol_and_chase_preset().to_ron_string().unwrap();
    fs::write(&bt_path, valid).unwrap();
    issues.clear();
    references::check(&project, &files, &mut scenes, &mut issues);
    assert!(issues.is_empty(), "{issues:?}");

    scenes[0].1.entities[0].behavior_tree_3d = Some(me_scene::BehaviorTreeAgent3D {
        asset_guid: None,
        asset_path: "assets/ai/Old.bt.ron".into(),
        ..Default::default()
    });
    issues.clear();
    references::check(&project, &files, &mut scenes, &mut issues);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert!(issues[0].contains(".mbt.ron"), "{issues:?}");
}
