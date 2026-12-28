use me_scene_importer::{load_scene_bin, load_scene_ron};
use me_scene_importer::format::save_scene_ron;
use bevy_ecs::world::World;
use me_base::Vec3;
use me_ecs::{LocalTransform, SceneRecordId};
use me_project::StagingDir;
use me_scene::prefab_diff::{PrefabFieldId, diff_prefab_instance, read_prefab_field, write_prefab_field};
use me_scene::prefab_instance::instantiate_linked_prefab;
use me_scene::transaction::NOOP_TRANSACTION_ID;
use me_scene::{EntityRecord, NavMeshLink3D, PrefabAsset, PrefabInstanceNode, PrefabSourceRef, SCENE_SCHEMA_VERSION,
    SceneOp, TransactionBatch, TransactionLog, capture_scene_document, capture_scene_snapshot,
    capture_scene_subtree, restore_scene_snapshot, save_scene_bin, scene_record_id};
use std::{fs, path::Path};

fn staging() -> StagingDir {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_6841b376");
    fs::create_dir_all(&base).unwrap();
    StagingDir::new(&base).unwrap()
}

fn l20() -> NavMeshLink3D {
    NavMeshLink3D { enabled: true, start: [4.0, 0.25, 1.0], end: [8.0, 0.0, 1.0], bidirectional: false, cost_multiplier: 0.5 }
}

#[test]
fn navmesh_link_archive_migrates_frozen_v72_and_round_trips_author_values() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/tests/fixtures");
    let old_bin = fixtures.join("navmesh-link-baseline-v72.mscene.bin");
    let old_ron = fixtures.join("navmesh-link-baseline-v72.mscene.ron");
    assert!(fs::read(&old_bin).unwrap().starts_with(b"MSCENE72"));
    let mut scene = load_scene_bin(&old_bin).unwrap();
    assert_eq!(scene, load_scene_ron(&old_ron).unwrap());
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert!(scene.entities.iter().all(|row| row.navmesh_link_3d.is_none()));
    assert_eq!(scene.entities[1].parent_id, Some(10));
    assert_eq!(scene.entities[1].relative_joint_2d.unwrap().max_force, 7.0);
    assert!(scene.entities[1].particle_system_2d.as_ref().unwrap().prewarm);
    assert_eq!(scene.entities[0].navmesh_surface_3d.as_ref().unwrap().asset_path, "assets/NavMeshes/Legacy.navmesh.bin");

    let stage = staging();
    let bin = stage.path().join("Nav.mscene.bin");
    let ron = stage.path().join("Nav.mscene.ron");
    for link in [None, Some(l20()), Some(NavMeshLink3D { enabled: false, cost_multiplier: 101.0, ..l20() })] {
        scene.entities[1].navmesh_link_3d = link;
        save_scene_bin(&bin, &scene).unwrap();
        save_scene_ron(&ron, &scene).unwrap();
        assert!(fs::read(&bin).unwrap().starts_with(format!("MSCENE{SCENE_SCHEMA_VERSION:02}").as_bytes()));
        assert_eq!(fs::read_to_string(&ron).unwrap().contains("navmesh_link_3d"), link.is_some());
        for reopened in [load_scene_bin(&bin).unwrap(), load_scene_ron(&ron).unwrap()] {
            assert_eq!(reopened, scene);
            let mut world = World::new();
            let entities = restore_scene_snapshot(&mut world, &reopened);
            assert_eq!(world.get::<NavMeshLink3D>(entities[&20]).copied(), link);
            assert_eq!(scene_record_id(&world, entities[&20]), Some(20));
        }
    }
}

#[test]
fn navmesh_link_archive_transactions_keep_ids_history_and_snapshot() {
    let mut world = World::new();
    let entity = world.spawn(LocalTransform::IDENTITY).id();
    world.spawn((LocalTransform::IDENTITY, SceneRecordId(entity.to_bits())));
    let mut history = TransactionLog::default();
    let edit = |link| SceneOp::SetNavMeshLink3D { entity_bits: entity.to_bits(), link };
    let batch = |op| TransactionBatch { label: "Edit link".into(), ops: vec![op] };
    let failed = TransactionBatch { label: "Failed link edit".into(), ops: vec![edit(Some(l20())),
        SceneOp::SetNavMeshLink3D { entity_bits: u64::MAX, link: Some(l20()) }] };
    assert!(history.apply(&mut world, failed).is_err());
    assert!(scene_record_id(&world, entity).is_none());
    assert!(world.get::<NavMeshLink3D>(entity).is_none());

    history.apply(&mut world, batch(edit(Some(l20())))).unwrap();
    let id = scene_record_id(&world, entity).unwrap();
    assert_ne!(id, entity.to_bits());
    history.undo(&mut world).unwrap();
    assert!(world.get::<NavMeshLink3D>(entity).is_none());
    assert_eq!(history.apply(&mut world, batch(edit(None))).unwrap().0, NOOP_TRANSACTION_ID);
    assert_eq!((history.undo_len(), history.redo_len()), (0, 1));
    history.redo(&mut world).unwrap();
    assert_eq!(world.get::<NavMeshLink3D>(entity), Some(&l20()));
    assert_eq!(scene_record_id(&world, entity), Some(id));

    let snapshot = capture_scene_snapshot(&mut world, "Play/Stop");
    assert_eq!(snapshot.entities.iter().find(|row| row.stable_id == entity.to_bits()).unwrap().snapshot_record_id, Some(id));
    let mut reopened = World::new();
    let restored = restore_scene_snapshot(&mut reopened, &snapshot)[&entity.to_bits()];
    assert_eq!(scene_record_id(&reopened, restored), Some(id));
    assert_eq!(reopened.get::<NavMeshLink3D>(restored), Some(&l20()));
    let subtree = capture_scene_subtree(&mut world, entity).unwrap();
    let copied = history.apply(&mut world, batch(SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: None, root_offset: [0.0; 3] })).unwrap().1[0];
    let copy_id = scene_record_id(&world, copied).unwrap();
    assert_ne!(copy_id, id);
    history.undo(&mut world).unwrap();
    history.redo(&mut world).unwrap();
    let document = capture_scene_document(&mut world, "Copied");
    assert_eq!(document.entities.iter().find(|row| row.stable_id == copy_id).unwrap().navmesh_link_3d, Some(l20()));
}

#[test]
fn navmesh_link_archive_prefab_can_edit_and_restore_invalid_author_data() {
    let invalid = NavMeshLink3D { cost_multiplier: f32::from_bits(0x7fc0_0001), ..l20() };
    let mut world = World::new();
    world.spawn((SceneRecordId(20), invalid));
    let scene = capture_scene_document(&mut world, "Invalid link");
    let mut record = scene.entities[0].clone();
    let field: PrefabFieldId = "navmesh_link_3d.cost_multiplier".parse().unwrap();
    let previous = read_prefab_field(&record, &field).unwrap().unwrap();
    record.navmesh_link_3d.as_mut().unwrap().cost_multiplier = 0.5;
    write_prefab_field(&mut record, &field, Some(&previous)).unwrap();
    assert_eq!(record.navmesh_link_3d.unwrap().cost_multiplier.to_bits(), invalid.cost_multiplier.to_bits());

    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Invalid link".into(), entities: vec![record] };
    let source = PrefabSourceRef { guid: None, path: "assets/InvalidLink.prefab.ron".into() };
    let entity = instantiate_linked_prefab(&mut world, &prefab, source, Vec3::ZERO).unwrap()[0];
    let mut history = TransactionLog::default();
    let edit = SceneOp::SetNavMeshLink3D { entity_bits: entity.to_bits(), link: Some(l20()) };
    history.apply(&mut world, TransactionBatch { label: "Repair link".into(), ops: vec![edit] }).unwrap();
    assert_eq!(world.get::<NavMeshLink3D>(entity), Some(&l20()));
    history.undo(&mut world).unwrap();
    assert_eq!(world.get::<NavMeshLink3D>(entity).unwrap().cost_multiplier.to_bits(), invalid.cost_multiplier.to_bits());
    let noop = SceneOp::SetNavMeshLink3D { entity_bits: entity.to_bits(), link: Some(invalid) };
    assert_eq!(history.apply(&mut world, TransactionBatch { label: "Same invalid link".into(), ops: vec![noop] }).unwrap().0, NOOP_TRANSACTION_ID);
    assert_eq!((history.undo_len(), history.redo_len()), (0, 1));
}

#[test]
fn navmesh_link_archive_prefab_overrides_preserve_fields_and_instance_id() {
    let source_value = NavMeshLink3D { enabled: false, start: [4.0, 0.0, 1.0], end: [8.0, 0.0, 2.0], bidirectional: true, cost_multiplier: 1.0 };
    let mut row: EntityRecord = ron::from_str(r#"(stable_id: 20, name: "L20", tag: "", parent_id: None,
        translation: (0.0,0.0,0.0), rotation: (0.0,0.0,0.0,1.0), scale: (1.0,1.0,1.0))"#).unwrap();
    row.navmesh_link_3d = Some(source_value);
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Link".into(), entities: vec![row.clone()] };
    let source = PrefabSourceRef { guid: None, path: "assets/Link.prefab.ron".into() };
    let mut world = World::new();
    let entity = instantiate_linked_prefab(&mut world, &prefab, source, Vec3::ZERO).unwrap()[0];
    let id = scene_record_id(&world, entity).unwrap();
    let unlinked = me_scene::format::instantiate_prefab_with_map(&mut world, &prefab, Vec3::ZERO, &[])[&20];
    assert_ne!(id, 20);
    assert_ne!(scene_record_id(&world, unlinked).unwrap(), id);

    let mut history = TransactionLog::default();
    let op = SceneOp::SetNavMeshLink3D { entity_bits: entity.to_bits(), link: Some(l20()) };
    history.apply(&mut world, TransactionBatch { label: "Override link".into(), ops: vec![op.clone()] }).unwrap();
    history.undo(&mut world).unwrap();
    assert_eq!(world.get::<NavMeshLink3D>(entity), Some(&source_value));
    assert!(world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields.is_empty());
    history.redo(&mut world).unwrap();
    assert_eq!(history.apply(&mut world, TransactionBatch { label: "Same link".into(), ops: vec![op] }).unwrap().0, NOOP_TRANSACTION_ID);
    let scene = capture_scene_document(&mut world, "Prefab link");
    let record = scene.entities.iter().find(|row| row.stable_id == id).unwrap();
    let keys = ["bidirectional", "cost_multiplier", "enabled", "end", "start"].map(|key| format!("navmesh_link_3d.{key}"));
    assert_eq!(record.prefab_link.as_ref().unwrap().overridden_fields.iter().cloned().collect::<Vec<_>>(), keys);
    assert_eq!(diff_prefab_instance(record, Some(&row), &[(20, id)].into()).unwrap().len(), keys.len());
    let mut updated = row.clone();
    for key in keys {
        let key: PrefabFieldId = key.parse().unwrap();
        let value = read_prefab_field(record, &key).unwrap().unwrap();
        write_prefab_field(&mut updated, &key, Some(&value)).unwrap();
    }
    assert_eq!(updated.navmesh_link_3d, Some(l20()));

    let stage = staging();
    let bin = stage.path().join("Instance.mscene.bin");
    let ron = stage.path().join("Instance.mscene.ron");
    save_scene_bin(&bin, &scene).unwrap();
    save_scene_ron(&ron, &scene).unwrap();
    for reopened in [load_scene_bin(&bin).unwrap(), load_scene_ron(&ron).unwrap()] {
        let restored = reopened.entities.iter().find(|row| row.stable_id == id).unwrap();
        assert_eq!(restored.navmesh_link_3d, Some(l20()));
        assert_eq!(restored.prefab_link, record.prefab_link);
    }
    let remove = SceneOp::SetNavMeshLink3D { entity_bits: entity.to_bits(), link: None };
    history.apply(&mut world, TransactionBatch { label: "Remove link".into(), ops: vec![remove] }).unwrap();
    assert!(world.get::<NavMeshLink3D>(entity).is_none());
    assert_eq!(world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields, ["navmesh_link_3d".into()].into());
    history.undo(&mut world).unwrap();
    assert_eq!(world.get::<NavMeshLink3D>(entity), Some(&l20()));
    assert_eq!(world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields, record.prefab_link.as_ref().unwrap().overridden_fields);
    assert_eq!(scene_record_id(&world, entity), Some(id));
}
