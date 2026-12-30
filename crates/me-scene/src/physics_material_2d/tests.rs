use super::*;
use crate::PhysicsMaterial2DPaths;
use me_asset::{AssetMeta, ImporterKind, physics_material_2d::{PhysicsMaterial2DAsset, cook::{TABLE_PATH, encode_table}, encode}};
use me_physics::{Collider2D, TilemapCollider2D};
use me_platform::{MemoryMount, Vfs};
use me_script::{ScriptAssetItem, ScriptAssetSources, ScriptComponents, ScriptFieldEntry, ScriptFieldValue, ScriptSlot};
use std::{fs, path::PathBuf, sync::Arc};

const ICE: &str = "assets/Ice.pmat2d.ron";
const MOVED: &str = "assets/IceMoved.pmat2d.ron";
const SCENE: &str = "assets/World.mscene.bin";
const GUID: AssetGuid = AssetGuid([11; 16]);
const OTHER: AssetGuid = AssetGuid([22; 16]);

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("mengine-physics-material2d-{name}-{}-{}",
            std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir_all(root.join("assets")).unwrap();
        Self(root)
    }

    fn material(&self, path: &str, guid: AssetGuid, friction: f32) {
        let source = self.0.join(path);
        let asset = PhysicsMaterial2DAsset { friction, ..Default::default() };
        fs::write(&source, encode(&asset).unwrap()).unwrap();
        let mut meta = AssetMeta::for_path(path, ImporterKind::PhysicsMaterial2D);
        meta.guid = guid;
        meta.write(&source).unwrap();
    }
}

impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

#[test]
fn physics_material_2d_refresh_recovers_identities_without_writing_source() {
    let project = Project::new("recover");
    project.material(ICE, GUID, 0.8);
    let mut world = World::new();
    let entity = world.spawn((Collider2D { friction: 0.22, ..Default::default() },
        TilemapCollider2D { material: Some(OTHER), friction: 0.37, ..Default::default() },
        PhysicsMaterial2DPaths { collider: ICE.into(), tilemap: ICE.into() })).id();
    let before = crate::capture_scene_document(&mut world, "Author");
    let source = project.0.join("assets/World.mscene.ron");
    crate::save_scene_ron(&source, &before).unwrap();
    let unchanged = fs::read(&source).unwrap();
    let warnings = refresh_world(&mut world, &project.0);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("PhysicsMaterial2DReboundByPath"));
    assert_eq!(world.get::<Collider2D>(entity).unwrap().material, Some(GUID));
    assert_eq!(world.get::<TilemapCollider2D>(entity).unwrap().material, Some(GUID));
    assert_eq!(world.resource::<PhysicsMaterial2DRegistry>().get(GUID).unwrap().friction, 0.8);
    assert!(refresh_world(&mut world, &project.0).is_empty());
    fs::rename(project.0.join(ICE), project.0.join(MOVED)).unwrap();
    fs::rename(AssetMeta::sidecar_path(&project.0.join(ICE)), AssetMeta::sidecar_path(&project.0.join(MOVED))).unwrap();
    assert!(refresh_world(&mut world, &project.0).is_empty());
    let paths = world.get::<PhysicsMaterial2DPaths>(entity).unwrap();
    assert_eq!((&*paths.collider, &*paths.tilemap), (MOVED, MOVED));
    assert_eq!(world.get::<Collider2D>(entity).unwrap().friction, 0.22);
    assert_eq!(world.get::<TilemapCollider2D>(entity).unwrap().friction, 0.37);
    assert_eq!(fs::read(source).unwrap(), unchanged);
}

#[test]
fn physics_material_2d_refresh_duplicate_invalid_and_removed_materials() {
    let project = Project::new("invalid");
    project.material(ICE, GUID, 0.7);
    let mut world = World::new();
    let entity = world.spawn(Collider2D { material: Some(GUID), ..Default::default() }).id();
    world.get_resource_or_insert_with(PhysicsMaterial2DRegistry::default).insert(OTHER, Default::default());
    assert!(refresh_world(&mut world, &project.0).is_empty());
    project.material(MOVED, GUID, 0.3);
    let warnings = refresh_world(&mut world, &project.0);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("DuplicateGuid") && warnings[0].contains(ICE) && warnings[0].contains(MOVED));
    assert!(world.resource::<PhysicsMaterial2DRegistry>().get(GUID).is_none());
    assert!(refresh_world(&mut world, &project.0).is_empty());
    fs::remove_file(project.0.join(MOVED)).unwrap();
    fs::remove_file(AssetMeta::sidecar_path(&project.0.join(MOVED))).unwrap();
    fs::write(project.0.join(ICE), b"invalid").unwrap();
    assert_eq!(refresh_world(&mut world, &project.0).len(), 1);
    assert_eq!(world.get::<Collider2D>(entity).unwrap().material, Some(GUID));
    assert_eq!(world.get::<PhysicsMaterial2DPaths>(entity).unwrap().collider, ICE);
    project.material(ICE, GUID, 0.12);
    assert!(refresh_world(&mut world, &project.0).is_empty());
    assert_eq!(world.resource::<PhysicsMaterial2DRegistry>().get(GUID).unwrap().friction, 0.12);
    fs::remove_file(project.0.join(ICE)).unwrap();
    assert_eq!(refresh_world(&mut world, &project.0).len(), 1);
    assert!(world.resource::<PhysicsMaterial2DRegistry>().get(GUID).is_none());
    world.entity_mut(entity).remove::<Collider2D>();
    assert!(!has_bindings(&mut world));
    // A nonexistent project would fail immediately if a scan occurred.
    assert!(refresh_world(&mut world, &project.0.join("absent")).is_empty());
    assert!(world.resource::<PhysicsMaterial2DRegistry>().get(OTHER).is_some());
}

#[test]
fn physics_material_2d_refresh_checks_script_references_and_keeps_untyped_assets() {
    let project = Project::new("scripts");
    project.material(ICE, GUID, 0.9);
    let mut world = World::new();
    let mut slot = ScriptSlot::default();
    for (name, guid, path) in [("material", Some(GUID), ""), ("untyped", Some(OTHER), ""), ("by_path", None, ICE),
        ("old_hint", Some(GUID), "assets/old.asset"), ("image", Some(OTHER), "assets/Untouched.png")] {
        slot.fields.push(ScriptFieldEntry { name: name.into(), value: ScriptFieldValue::AssetRef { guid, path: path.into() } });
    }
    let item = |guid, path: &str| ScriptAssetItem { guid, path: path.into() };
    slot.fields.push(ScriptFieldEntry { name: "materials".into(), value: ScriptFieldValue::AssetList(vec![
        item(None, ICE), item(None, ""), item(Some(OTHER), "assets/Untouched.png"), item(Some(GUID), "assets/old.asset"),
    ]) });
    let entity = world.spawn(ScriptComponents::from_slots(vec![slot], 2)).id();
    assert!(refresh_world(&mut world, &project.0).is_empty());
    let fields = &world.get::<ScriptComponents>(entity).unwrap().slots[0].fields;
    let material = ScriptFieldValue::AssetRef { guid: Some(GUID), path: ICE.into() };
    assert_eq!(fields[0].value, material);
    assert_eq!(fields[1].value, ScriptFieldValue::AssetRef { guid: Some(OTHER), path: String::new() });
    assert_eq!(fields[2].value, material);
    assert_eq!(fields[3].value, material);
    assert_eq!(fields[4].value, ScriptFieldValue::AssetRef { guid: Some(OTHER), path: "assets/Untouched.png".into() });
    assert_eq!(fields[5].value, ScriptFieldValue::AssetList(vec![
        item(Some(GUID), ICE), item(None, ""), item(Some(OTHER), "assets/Untouched.png"), item(Some(GUID), ICE),
    ]));
    assert_eq!(world.resource::<PhysicsMaterial2DRegistry>().get(GUID).unwrap().friction, 0.9);
}

#[test]
fn typed_data_guid_survives_a_physics_material_path_hint() {
    const DATA: &str = "assets/Data/stats.data.json";
    const DATA_GUID: AssetGuid = AssetGuid([33; 16]);
    let project = Project::new("typed-data-hint");
    project.material(ICE, GUID, 0.9);
    let source = project.0.join(DATA);
    fs::create_dir_all(source.parent().unwrap()).unwrap();
    fs::write(&source, r#"{"version":1,"schema":"Stats","fields":{"count":"i32"},"values":{"count":1}}"#).unwrap();
    let meta = AssetMeta { guid: DATA_GUID, ..AssetMeta::for_path(DATA, ImporterKind::Raw) };
    meta.write(&source).unwrap();
    let data = ScriptAssetSources::from_project(&project.0).unwrap();
    let broken = project.0.join("assets/Data/broken.data.json");
    fs::write(&broken, "{").unwrap();
    AssetMeta::for_path("assets/Data/broken.data.json", ImporterKind::Raw).write(&broken).unwrap();

    for snapshot in [None, Some(data)] {
        let mut world = World::new();
        if let Some(data) = snapshot {
            fs::remove_file(&source).unwrap();
            world.insert_resource(data);
        }
        let reference = |guid| ScriptFieldValue::AssetRef { guid, path: ICE.into() };
        let mut slot = ScriptSlot::default();
        for (name, guid) in [("data", Some(DATA_GUID)), ("oldMaterial", Some(OTHER)), ("pathMaterial", None)] {
            slot.fields.push(ScriptFieldEntry { name: name.into(), value: reference(guid) });
        }
        let entity = world.spawn((ScriptComponents::from_slots(vec![slot], 2), Collider2D { material: Some(DATA_GUID), ..Default::default() },
            PhysicsMaterial2DPaths { collider: ICE.into(), ..Default::default() })).id();
        assert_eq!(refresh_world(&mut world, &project.0).len(), 2);
        let fields = &world.get::<ScriptComponents>(entity).unwrap().slots[0].fields;
        assert_eq!(fields[0].value, reference(Some(DATA_GUID)));
        assert_eq!(fields[1].value, reference(Some(GUID)));
        assert_eq!(fields[2].value, reference(Some(GUID)));
        assert_eq!(world.get::<Collider2D>(entity).unwrap().material, Some(GUID));
    }
}

#[test]
fn typed_data_index_failure_retains_script_guid_during_material_recovery() {
    let project = Project::new("typed-index-failure");
    project.material(ICE, GUID, 0.9);
    let source = project.0.join("assets/Data/stats.data.json");
    fs::create_dir_all(source.parent().unwrap()).unwrap();
    fs::write(&source, "{}").unwrap();
    fs::write(AssetMeta::sidecar_path(&source), "{").unwrap();
    let mut world = World::new();
    let reference = ScriptFieldValue::AssetRef { guid: Some(OTHER), path: ICE.into() };
    let mut slot = ScriptSlot::default();
    slot.fields.push(ScriptFieldEntry { name: "data".into(), value: reference.clone() });
    let entity = world.spawn(ScriptComponents::from_slots(vec![slot], 2)).id();
    let warnings = refresh_world(&mut world, &project.0);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("retaining script GUID"));
    assert_eq!(world.get::<ScriptComponents>(entity).unwrap().slots[0].fields[0].value, reference);
}

#[test]
fn physics_material_2d_refresh_freezes_play_index_across_scene_switches() {
    let project = Project::new("play");
    project.material(ICE, GUID, 0.25);
    project.material(MOVED, OTHER, 0.5);
    let mut world = World::new();
    let owner = world.spawn(Collider2D { material: Some(GUID), ..Default::default() }).id();
    let snapshot = MaterialIndex::scan(&project.0).unwrap();
    begin_editor_play(&mut world, Ok(snapshot));
    project.material(ICE, GUID, 0.7);
    project.material(MOVED, OTHER, 0.8);
    // The later scene's material was not referenced when Play started.
    let additive = world.spawn(TilemapCollider2D { material: Some(OTHER), ..Default::default() }).id();
    let switch = |world: &mut World| {
        let scene = crate::capture_scene_document(world, "Switch");
        RuntimeSource::prepare_switch(world, &project.0, Some(&scene)).unwrap().apply(world, &project.0);
    };
    switch(&mut world);
    assert_eq!(world.resource::<PhysicsMaterial2DRegistry>().get(GUID).unwrap().friction, 0.25);
    assert_eq!(world.resource::<PhysicsMaterial2DRegistry>().get(OTHER).unwrap().friction, 0.5);
    world.despawn(owner);
    switch(&mut world);
    assert!(world.resource::<PhysicsMaterial2DRegistry>().get(GUID).is_none());
    assert_eq!(world.get::<TilemapCollider2D>(additive).unwrap().material, Some(OTHER));
    assert_eq!(world.resource::<PhysicsMaterial2DRegistry>().get(OTHER).unwrap().friction, 0.5);
    end_editor_play(&mut world);
    assert!(!editor_play_active(&world));
    assert!(refresh_world(&mut world, &project.0).is_empty());
    assert_eq!(world.resource::<PhysicsMaterial2DRegistry>().get(OTHER).unwrap().friction, 0.8);
}

#[test]
fn physics_material_2d_packaged_restore_validates_before_replacing_world() {
    let mut world = World::new();
    world.spawn((Collider2D { material: Some(GUID), ..Default::default() },
        PhysicsMaterial2DPaths { collider: ICE.into(), ..Default::default() }));
    let scene = crate::capture_scene_document(&mut world, "Packaged");
    let bytes = crate::format::encode_scene_bin(&scene).unwrap();
    let mount = Arc::new(MemoryMount::new());
    mount.insert(SCENE, bytes).unwrap();
    let mut vfs = Vfs::new();
    vfs.mount(0, mount.clone());
    let rel = format!("Library/Cache/{TABLE_PATH}");
    let table = encode_table(&BTreeMap::from([(GUID, PhysicsMaterial2DData::default())])).unwrap();
    mount.insert(&rel, table.clone()).unwrap();
    let entities = crate::restore_scene_from_vfs(&mut world, &vfs, SCENE).unwrap();
    let entity = entities[&scene.entities[0].stable_id];
    assert_eq!(world.resource::<PhysicsMaterial2DRegistry>().get(GUID), Some(PhysicsMaterial2DData::default()));
    for invalid in [vec![0; 8], encode_table(&BTreeMap::new()).unwrap()] {
        mount.insert(&rel, invalid).unwrap();
        assert!(crate::restore_scene_from_vfs(&mut world, &vfs, SCENE).is_err());
        assert_eq!(world.get::<Collider2D>(entity).unwrap().material, Some(GUID));
        assert!(world.resource::<PhysicsMaterial2DRegistry>().get(GUID).is_some());
    }
    let project = Project::new("package");
    fs::write(project.0.join("build-manifest.ron"), b"()").unwrap();
    fs::create_dir_all(project.0.join(&rel).parent().unwrap()).unwrap();
    fs::write(project.0.join(&rel), table).unwrap();
    let mut player = World::new();
    RuntimeSource::prepare(&project.0, Some(&scene)).unwrap().apply(&mut player, &project.0);
    assert_eq!(player.resource::<PhysicsMaterial2DRegistry>().get(GUID), Some(PhysicsMaterial2DData::default()));
}
