use me_scene_importer::{load_scene_bin, load_scene_ron};
use me_scene_importer::format::save_scene_ron;
use bevy_ecs::world::World;
use me_base::Vec3;
use me_physics::{RelativeBodyBinding2D, RelativeJoint2D, RigidBody2D};
use me_scene::format::{SerializedRelativeBodyBinding2D as Binding, SerializedRelativeJoint2D, instantiate_prefab_with_map};
use me_scene::prefab_instance::{instantiate_linked_prefab, upgrade_prefab};
use me_scene::{EntityRecord, PrefabAsset, PrefabSourceRef, SCENE_SCHEMA_VERSION, SceneAsset, SceneOp, TransactionBatch, TransactionLog,
    capture_scene_document, restore_scene_snapshot, save_scene_bin, scene_record_id};
use std::{fs, path::{Path, PathBuf}};

fn artifacts(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_cc086385").join(format!("{name}-{}", std::process::id()));
    fs::create_dir_all(&path).unwrap();
    path
}

fn row(id: u64, name: &str, parent_id: Option<u64>) -> EntityRecord {
    let parent = ron::to_string(&parent_id).unwrap();
    ron::from_str(&format!(r#"(stable_id:{id}, name:"{name}", tag:"", parent_id:{parent},
        translation:(0.,0.,0.), rotation:(0.,0.,0.,1.), scale:(1.,1.,1.))"#)).unwrap()
}

#[test]
fn relative_joint_legacy_v69_upgrades_and_resaves_with_existing_components() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/tests/fixtures/relative-joint-rj08-v69.mscene");
    let binary = source.with_extension("mscene.bin");
    assert_eq!(&fs::read(&binary).unwrap()[..8], b"MSCENE69");
    let ron = load_scene_ron(&source.with_extension("mscene.ron")).unwrap();
    let decoded = load_scene_bin(&binary).unwrap();
    assert_eq!(ron, decoded);
    assert_eq!(decoded.schema_version, SCENE_SCHEMA_VERSION);
    let [witness] = decoded.entities.as_slice() else { panic!("expected one RJ-08 witness") };
    assert_eq!(witness.translation, [0.; 3]);
    assert_eq!(witness.rigid_body_2d.unwrap().linear_velocity, [1., 0.]);
    assert!(witness.collider_2d.is_some() && witness.relative_joint_2d.is_none());
    let output = artifacts("resaved-v69");
    let ron_path = output.join("Legacy.mscene.ron");
    let bin_path = output.join("Legacy.mscene.bin");
    save_scene_ron(&ron_path, &decoded).unwrap();
    save_scene_bin(&bin_path, &decoded).unwrap();
    assert_eq!(load_scene_ron(&ron_path).unwrap(), decoded);
    assert_eq!(load_scene_bin(&bin_path).unwrap(), decoded);
}

#[test]
fn relative_joint_scene_and_prefab_resolve_forward_references_and_keep_missing_ids() {
    let joint = SerializedRelativeJoint2D { connected_body: Binding::Entity(12), linear_offset: [3., -5.], angular_offset_deg: 45.,
        max_force: 7., max_torque: 8., correction_factor: 0.75, collide_connected: true, ..Default::default() };
    let rows = vec![
        EntityRecord { relative_joint_2d: Some(joint), rigid_body_2d: Some(Default::default()), ..row(11, "A", None) },
        EntityRecord { translation: [8., 2., 0.], rigid_body_2d: Some(Default::default()), ..row(12, "B", Some(11)) },
        EntityRecord { relative_joint_2d: Some(SerializedRelativeJoint2D {
            connected_body: Binding::Entity(19), ..joint
        }), ..row(13, "Absent", Some(11)) },
        EntityRecord { relative_joint_2d: Some(SerializedRelativeJoint2D {
            connected_body: Binding::World, ..joint
        }), ..row(14, "World", Some(11)) },
    ];
    let scene = SceneAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Relative".into(), physics_2d: Default::default(), physics_3d: Default::default(),
        audio_startup_snapshot: None, entities: rows.clone() };
    let output = artifacts("relative");
    let ron_path = output.join("Relative.mscene.ron");
    let bin_path = output.join("Relative.mscene.bin");
    save_scene_ron(&ron_path, &scene).unwrap();
    save_scene_bin(&bin_path, &scene).unwrap();
    for decoded in [load_scene_ron(&ron_path).unwrap(), load_scene_bin(&bin_path).unwrap()] {
        let mut world = World::new();
        let map = restore_scene_snapshot(&mut world, &decoded);
        let a = world.get::<RelativeJoint2D>(map[&11]).unwrap();
        assert_eq!(a.connected_body, RelativeBodyBinding2D::Entity { entity: map[&12], stable_id: 12 });
        assert_eq!(a.linear_offset, joint.linear_offset);
        assert_eq!(a.angular_offset_deg, joint.angular_offset_deg);
        assert_eq!(world.get::<RelativeJoint2D>(map[&13]).unwrap().connected_body, RelativeBodyBinding2D::Missing(19));
        assert!(world.get::<RigidBody2D>(map[&13]).is_none());
        assert_eq!(world.get::<RelativeJoint2D>(map[&14]).unwrap().connected_body, RelativeBodyBinding2D::World);
        let saved = capture_scene_document(&mut world, "Relative");
        assert_eq!(saved.entities.iter().find(|row| row.stable_id == 11).unwrap().relative_joint_2d, Some(joint));
        assert_eq!(saved.entities.iter().find(|row| row.stable_id == 13).unwrap().relative_joint_2d.unwrap().connected_body, Binding::Missing(19));

        let mut log = TransactionLog::default();
        log.apply(&mut world, TransactionBatch { label: "Remove B".into(), ops: vec![SceneOp::Despawn { entity_bits: map[&12].to_bits() }] }).unwrap();
        assert_eq!(world.get::<RelativeJoint2D>(map[&11]).unwrap().connected_body, RelativeBodyBinding2D::Missing(12));
        let restored = log.undo_with_restored(&mut world).unwrap().1[0];
        let a = world.get::<RelativeJoint2D>(map[&11]).unwrap();
        assert_eq!(a.connected_body, RelativeBodyBinding2D::Entity { entity: restored, stable_id: 12 });
        assert_eq!(a.linear_offset, joint.linear_offset);
    }

    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Relative".into(), entities: rows };
    let prefab = upgrade_prefab(ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap()).unwrap();
    let mut world = World::new();
    let source = PrefabSourceRef { guid: None, path: "Relative.prefab.ron".into() };
    let mut ids = Vec::new();
    for _ in 0..2 {
        let entities = instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::new(20., 0., 0.)).unwrap();
        let id = scene_record_id(&world, entities[1]).unwrap();
        let a = world.get::<RelativeJoint2D>(entities[0]).unwrap();
        assert_eq!(a.connected_body, RelativeBodyBinding2D::Entity { entity: entities[1], stable_id: id });
        assert_eq!(a.linear_offset, joint.linear_offset);
        assert_eq!(world.get::<RelativeJoint2D>(entities[2]).unwrap().connected_body, RelativeBodyBinding2D::Missing(19));
        ids.push(id);
    }
    assert_ne!(ids[0], ids[1]);
    assert!(!ids.contains(&12));
    let unlinked = instantiate_prefab_with_map(&mut world, &prefab, Vec3::ZERO, &[]);
    let target = unlinked[&12];
    let stable_id = scene_record_id(&world, target).unwrap();
    assert!(!ids.contains(&stable_id));
    assert_eq!(world.get::<RelativeJoint2D>(unlinked[&11]).unwrap().connected_body, RelativeBodyBinding2D::Entity { entity: target, stable_id });
}

#[test]
fn relative_joint_archives_normalize_numeric_fields() {
    let joint = SerializedRelativeJoint2D { linear_offset: [f32::INFINITY, -0.], angular_offset_deg: 180.,
        max_force: -3., max_torque: f32::INFINITY, correction_factor: f32::NAN, ..Default::default() };
    let scene = SceneAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Normalize Relative".into(), physics_2d: Default::default(),
        physics_3d: Default::default(), audio_startup_snapshot: None,
        entities: vec![EntityRecord { relative_joint_2d: Some(joint), ..row(11, "A", None) }] };
    let output = artifacts("normalize-relative");
    let raw_path = output.join("Raw.mscene.ron");
    let ron_path = output.join("Relative.mscene.ron");
    let bin_path = output.join("Relative.mscene.bin");
    fs::write(&raw_path, ron::to_string(&scene).unwrap()).unwrap();
    save_scene_ron(&ron_path, &scene).unwrap();
    save_scene_bin(&bin_path, &scene).unwrap();
    for decoded in [load_scene_ron(&raw_path).unwrap(), load_scene_ron(&ron_path).unwrap(), load_scene_bin(&bin_path).unwrap()] {
        let normalized = decoded.entities[0].relative_joint_2d.unwrap();
        assert_eq!(normalized, SerializedRelativeJoint2D {
            linear_offset: [0.; 2], angular_offset_deg: -180., max_force: 0., max_torque: 0., correction_factor: 0.3, ..joint
        });
        assert_eq!(normalized.linear_offset.map(f32::to_bits), [0; 2]);
    }
}
