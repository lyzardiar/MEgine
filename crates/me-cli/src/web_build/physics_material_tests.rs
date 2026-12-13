use super::*;
use crate::{android_payload::AndroidPayload, build_cmd::{BuildError, build_project}, cook::cook_project,
    toolchain_check::{BINDINGS_JS, BINDINGS_WASM}, web_cook};
use me_asset::{AssetMeta, ImporterKind, physics_material_2d::{self, PhysicsMaterial2DAsset, cook::{TABLE_PATH, decode_table}}};
use me_base::AssetGuid;
use me_scene::{PrefabAsset, PrefabSourceRef, SceneAsset, SerializedPrefabLink, load_scene_bin, save_scene_bin, save_scene_ron};
use me_script::{ScriptFieldEntry, ScriptFieldValue, ScriptSlot};

const BIN: &str = "assets/scenes/Main.mscene.bin";
const RON: &str = "assets/scenes/Main.mscene.ron";
const SURFACE: &str = "assets/scenes/Ice.pmat2d.ron";
const SCRIPT_MAT: &str = "assets/ScriptOnly.pmat2d.ron";
const TILE: &str = "assets/Tile.pmat2d.ron";
const UNUSED: &str = "assets/scenes/Unused.pmat2d.ron";
const PREFAB: &str = "assets/Tile.prefab.ron";

struct Fixture { temp: me_project::StagingDir, root: PathBuf }

impl Fixture {
    fn new() -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/physics-material-2d");
        fs::create_dir_all(&base).unwrap();
        let temp = me_project::StagingDir::new(&base).unwrap();
        let root = temp.path().join("project");
        fs::create_dir_all(root.join("assets/scenes")).unwrap();
        let root = root.canonicalize().unwrap();
        Self { temp, root }
    }

    fn material(&self, relative: &str, friction: f32) -> AssetGuid {
        let file = self.root.join(relative);
        let asset = PhysicsMaterial2DAsset { friction, ..Default::default() };
        fs::write(&file, physics_material_2d::encode(&asset).unwrap()).unwrap();
        self.meta(relative, ImporterKind::PhysicsMaterial2D)
    }

    fn meta(&self, relative: &str, importer: ImporterKind) -> AssetGuid {
        let meta = AssetMeta::for_path(relative, importer);
        meta.write(&self.root.join(relative)).unwrap();
        meta.guid
    }

    fn write_scene(&self, relative: &str, scene: &SceneAsset) {
        if relative == BIN { save_scene_bin(&self.root.join(relative), scene).unwrap(); }
        else { save_scene_ron(&self.root.join(relative), scene).unwrap(); }
        let scene_guid = self.meta(relative, ImporterKind::Scene);
        let disabled = "assets/scenes/Disabled.mscene.ron";
        fs::write(self.root.join(disabled), b"disabled scene").unwrap();
        let disabled_guid = self.meta(disabled, ImporterKind::Scene);
        let settings = [(relative, scene_guid, true), (disabled, disabled_guid, false)].map(|(path, guid, enabled)|
            me_project::ProjectSceneEntry { path: path.into(), guid, enabled });
        fs::write(self.root.join(me_project::PROJECT_FILE), format!(
            r#"(name:"PMat",engine_version:"2.0.0-alpha.0",startup_scene:"{relative}",scenes:Some({}))"#,
            ron::to_string(&settings.to_vec()).unwrap())).unwrap();
    }

    fn web_args(&self) -> Vec<String> {
        vec![self.root.to_string_lossy().into_owned(), "--target".into(), "web-wasm".into(), "--out".into(),
            self.temp.path().join("web").to_string_lossy().into_owned()]
    }
}

fn blank_scene() -> SceneAsset {
    let mut world = me_ecs::World::new();
    world.spawn((me_ecs::SceneRecordId(17), me_scene::SceneName("Body".into()), me_ecs::LocalTransform::default()));
    me_scene::capture_scene_document(&mut world, "Materials")
}

#[test]
fn physics_material_package_resolves_binary_scene_and_scripts_on_all_targets() {
    let f = Fixture::new();
    let ice = f.material(SURFACE, 0.1);
    let tile = f.material(TILE, 0.7);
    let script = f.material(SCRIPT_MAT, 0.9);
    f.material(UNUSED, 0.5);
    let mut scene = blank_scene();
    let row = &mut scene.entities[0];
    row.collider_2d = Some(me_physics::Collider2D::default());
    row.collider_2d_material_path = SURFACE.into();
    row.tilemap_collider_2d = Some(me_physics::TilemapCollider2D { material: Some(AssetGuid::from_hash(b"retired")),
        ..Default::default() });
    row.tilemap_collider_2d_material_path = TILE.into();
    row.scripts.push(ScriptSlot { fields: vec![ScriptFieldEntry { name: "surface".into(),
        value: ScriptFieldValue::AssetRef { guid: Some(script), path: String::new() } }], ..Default::default() });
    f.write_scene(BIN, &scene);
    let original = fs::read(f.root.join(BIN)).unwrap();
    fs::create_dir_all(f.root.join("scripts")).unwrap();
    fs::write(f.root.join("scripts/Stray.PMAT2D.RON.META"), "loose sidecar").unwrap();
    let cache = f.root.join("Library/Cache");
    fs::create_dir_all(&cache).unwrap();
    fs::write(cache.join("Stray.pmat2d.ron"), "loose source").unwrap();
    let stale = cache.join(TABLE_PATH).parent().unwrap().join("stale.bin");
    fs::create_dir_all(stale.parent().unwrap()).unwrap();
    fs::write(&stale, "old material").unwrap();

    cook_project(&f.root, false).unwrap();
    let desktop = f.temp.path().join("windows");
    build_project(&f.root, &desktop, AudioMixerPack::preflight(&f.root).unwrap()).unwrap();
    run_with_bindings(&f.web_args(), |_| Ok(|stage: &Path| {
        fs::create_dir_all(stage.join("pkg")).map_err(WebBuildError::io)?;
        fs::write(stage.join(BINDINGS_WASM), b"wasm fixture").map_err(WebBuildError::io)?;
        fs::write(stage.join(BINDINGS_JS), "export {};").map_err(WebBuildError::io)
    })).unwrap();
    let web = f.temp.path().join("web");
    let android = f.temp.path().join("android/assets/mengine");
    let android_cache = web_cook::raw_cache_root(&f.root, "AndroidCache").unwrap();
    AndroidPayload::preflight(&f.root, None, None).unwrap().stage(&f.root, &android, android_cache.clone()).unwrap();

    let vfs = format!("Library/Cache/{TABLE_PATH}");
    let bytes = fs::read(f.root.join(&vfs)).unwrap();
    let table = decode_table(&bytes).unwrap();
    assert_eq!(table.len(), 3);
    for (guid, friction) in [(ice, 0.1), (tile, 0.7), (script, 0.9)] { assert_eq!(table[&guid].friction, friction); }
    for cache in [web_cook::web_cache_root(&f.root).unwrap(), android_cache] {
        assert_eq!(fs::read(cache.join(TABLE_PATH)).unwrap(), bytes);
    }
    for output in [&desktop, &web, &android] {
        assert_eq!(fs::read(output.join(&vfs)).unwrap(), bytes);
        let packaged = load_scene_bin(&output.join(BIN)).unwrap();
        let row = &packaged.entities[0];
        assert_eq!(row.collider_2d.as_ref().unwrap().material, Some(ice));
        assert_eq!(row.tilemap_collider_2d.as_ref().unwrap().material, Some(tile));
        assert_eq!(row.scripts[0].fields[0].value, ScriptFieldValue::AssetRef { guid: Some(script), path: SCRIPT_MAT.into() });
        for loose in [SURFACE, TILE, SCRIPT_MAT, UNUSED, "scripts/Stray.PMAT2D.RON.META", "Library/Cache/Stray.pmat2d.ron"] {
            assert!(!output.join(loose).exists() && !output.join(format!("{loose}.meta")).exists());
        }
        assert!(!output.join("Library/Cache/physics_materials_2d/stale.bin").exists());
    }
    let manifest: serde_json::Value = serde_json::from_slice(&fs::read(web.join("mengine-web-manifest.json")).unwrap()).unwrap();
    let item = manifest["files"].as_array().unwrap().iter().find(|entry| entry["path"] == vfs).unwrap();
    let hash = blake3::hash(&bytes).to_hex().to_string();
    assert_eq!(item["blake3"], hash);
    assert_eq!(item["required"], true);
    assert_eq!(item["vfs"], true);
    let index = fs::read_to_string(android.join("asset-index.ron")).unwrap();
    assert!(index.contains(&vfs) && index.contains(&hash));
    assert_eq!(fs::read(f.root.join(BIN)).unwrap(), original);

    f.write_scene(BIN, &blank_scene());
    build_project(&f.root, &desktop, AudioMixerPack::preflight(&f.root).unwrap()).unwrap();
    assert!(decode_table(&fs::read(desktop.join(&vfs)).unwrap()).unwrap().is_empty());
    fs::write(desktop.join("User.pmat2d.ron"), "user-owned source").unwrap();
    assert!(matches!(build_project(&f.root, &desktop, AudioMixerPack::preflight(&f.root).unwrap()),
        Err(BuildError::Other(message)) if message.contains("PhysicsMaterial2DSourceInPackage")));
    assert_eq!(fs::read(desktop.join("User.pmat2d.ron")).unwrap(), b"user-owned source");
}

#[test]
fn physics_material_package_validates_effective_prefab_and_keeps_previous_export() {
    let f = Fixture::new();
    let guid = f.material(SURFACE, 1.5);
    let mut scene = blank_scene();
    let row = &mut scene.entities[0];
    row.collider_2d = Some(me_physics::Collider2D::default());
    let mut template = row.clone();
    template.stable_id = 1;
    template.collider_2d.as_mut().unwrap().material = Some(guid);
    template.collider_2d_material_path = "assets/Old.pmat2d.ron".into();
    fs::write(f.root.join(PREFAB), ron::to_string(&PrefabAsset { schema_version: scene.schema_version,
        name: "Tile".into(), entities: vec![template] }).unwrap()).unwrap();
    let prefab = f.meta(PREFAB, ImporterKind::Prefab);
    row.prefab_link = Some(SerializedPrefabLink { source: PrefabSourceRef { guid: Some(prefab), path: PREFAB.into() },
        instance_root_id: row.stable_id, source_entity_id: 1, overridden_fields: Default::default() });
    f.write_scene(RON, &scene);
    let out = f.temp.path().join("windows");
    let build = || build_project(&f.root, &out, AudioMixerPack::preflight(&f.root).unwrap());
    build().unwrap();
    let retained = fs::read(out.join("Library/Cache").join(TABLE_PATH)).unwrap();
    let mut web = ScenePlan::read(&f.root, None).unwrap();
    let debug = f.temp.path().join("debug");
    web.archive(&f.root, &debug, Profile::Debug).unwrap();
    for root in [&out, &debug] {
        let packaged = me_scene::load_scene_ron(&root.join(RON)).unwrap();
        assert_eq!(packaged.entities[0].collider_2d.as_ref().unwrap().material, Some(guid));
        assert_eq!(packaged.entities[0].collider_2d_material_path, SURFACE);
    }
    assert_eq!(decode_table(&retained).unwrap()[&guid].friction, 1.5);
    let data = fs::read(f.root.join(SURFACE)).unwrap();
    for fault in ["unsupported", "corrupt", "missing", "duplicate"] {
        match fault {
            "unsupported" => fs::write(f.root.join(SURFACE), "(schema_version:999)").unwrap(),
            "corrupt" => fs::write(f.root.join(SURFACE), "invalid material").unwrap(),
            "missing" => fs::remove_file(f.root.join(SURFACE)).unwrap(),
            _ => {
                fs::write(f.root.join(SURFACE), &data).unwrap();
                fs::copy(f.root.join(SURFACE), f.root.join(UNUSED)).unwrap();
                fs::copy(AssetMeta::sidecar_path(&f.root.join(SURFACE)), AssetMeta::sidecar_path(&f.root.join(UNUSED))).unwrap();
            }
        }
        let Err(BuildError::ScenePreflight(desk)) = build() else { panic!("desktop accepted {fault}"); };
        let web = run_with_bindings(&f.web_args(), |_| -> Result<fn(&Path) -> Result<(), WebBuildError>, _> {
            panic!("material preflight must precede Web compilation")
        }).unwrap_err();
        let android = AndroidPayload::preflight(&f.root, None, None).err().unwrap();
        for error in [desk.to_string(), web.to_string(), android.to_string(), cook_project(&f.root, false).unwrap_err()] {
            for context in ["PhysicsMaterial2DPreflightFailed", RON, PREFAB, "entity 17", "Collider2D.material"] {
                assert!(error.replace('\\', "/").contains(context), "{fault}: {error}");
            }
        }
        assert_eq!(fs::read(out.join("Library/Cache").join(TABLE_PATH)).unwrap(), retained);
    }
}

#[test]
fn physics_material_package_rejects_escaping_script_material_and_preserves_untyped_refs() {
    let f = Fixture::new();
    let mut scene = blank_scene();
    let unknown = ScriptFieldValue::AssetRef { guid: Some(AssetGuid::from_hash(b"untyped reference")), path: String::new() };
    scene.entities[0].scripts.push(ScriptSlot { slot_id: 3, fields: vec![
        ScriptFieldEntry { name: "untyped".into(), value: unknown.clone() },
        ScriptFieldEntry { name: "surface".into(), value: ScriptFieldValue::AssetRef {
            guid: None, path: "../Outside.pmat2d.ron".into() } },
    ], ..Default::default() });
    f.write_scene(RON, &scene);
    let error = ScenePlan::read(&f.root, None).err().unwrap();
    for context in ["PhysicsMaterial2DPreflightFailed", "entity 17", "script[3].surface", "../Outside.pmat2d.ron"] {
        assert!(error.to_string().contains(context), "{error}");
    }
    scene.entities[0].scripts[0].fields.pop();
    f.write_scene(RON, &scene);
    let mut plan = ScenePlan::read(&f.root, None).unwrap();
    let out = f.temp.path().join("web");
    plan.archive(&f.root, &out, Profile::Release).unwrap();
    assert!(decode_table(&fs::read(out.join("Library/Cache").join(TABLE_PATH)).unwrap()).unwrap().is_empty());
    assert_eq!(load_scene_bin(&out.join(BIN)).unwrap().entities[0].scripts[0].fields[0].value, unknown);
}
