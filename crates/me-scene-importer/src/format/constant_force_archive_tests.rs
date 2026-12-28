use super::*;
use crate::{CanvasComponentEdit, PrefabSourceRef, SceneOp, TransactionBatch, TransactionLog, TxError, instantiate_linked_prefab};
use crate::prefab_diff::PrefabFieldValue;
use crate::prefab_variant::{PrefabVariantDocument, PrefabVariantOp};

const OLD_RON: &str = include_str!("../../../me-scene/src/format/fixtures/constant_force_2d_v69.mscene.ron");
const OLD_BIN: &[u8] = include_bytes!("../../../me-scene/src/format/fixtures/constant_force_2d_v69.mscene.bin");
const AUTHORED: ConstantForce2D = ConstantForce2D { enabled: false, world_force: [384.0, -192.0], local_force: [-32.0, 64.0], torque: -256.0 };

fn edit(entity: Entity, component: CanvasComponentEdit) -> SceneOp {
    SceneOp::SetCanvasComponent { entity_bits: entity.to_bits(), component: Box::new(component) }
}

fn batch(label: &str, ops: impl Into<Vec<SceneOp>>) -> TransactionBatch {
    TransactionBatch { label: label.into(), ops: ops.into() }
}

#[test]
fn constant_force_archive_reads_frozen_v69_and_keeps_absence_on_resave() {
    let ron = decode_scene_ron(OLD_RON).unwrap();
    assert!(OLD_BIN.starts_with(b"MSCENE69"));
    assert_eq!(decode_scene_bin(OLD_BIN).unwrap(), ron);
    assert_eq!(ron.schema_version, SCENE_SCHEMA_VERSION);
    assert!(ron.entities.iter().all(|row| row.constant_force_2d.is_none()));
    let mover = ron.entities.iter().find(|row| row.stable_id == 6901).unwrap();
    assert_eq!(mover.rigid_body_2d.unwrap().linear_velocity, [1.0, 0.0]);
    assert_eq!(mover.collider_2d.as_ref().unwrap().density, 1.5);
    assert!(!ron.entities.iter().find(|row| row.stable_id == 6902).unwrap().ui_raw_image.as_ref().unwrap().raycast_target);
    let text = prepare_scene_ron_save(Path::new("Legacy.mscene.ron"), &ron).unwrap().unwrap();
    assert!(!text.contains("constant_force_2d"));
    assert_eq!(decode_scene_ron(&text).unwrap(), ron);
    let updated = encode_scene_bin(&ron).unwrap();
    assert!(updated.starts_with(SCENE_BIN_MAGIC));
    assert_eq!(decode_scene_bin(&updated).unwrap(), ron);

    let mut legacy_with_extra_field = ron.clone();
    legacy_with_extra_field.schema_version = 69;
    legacy_with_extra_field.entities[0].constant_force_2d = Some(AUTHORED);
    assert_eq!(decode_scene_ron(&ron::to_string(&legacy_with_extra_field).unwrap()).unwrap(), ron);
}

#[test]
fn constant_force_archive_canonicalizes_each_scalar_for_ron_and_binary() {
    let mut scene = decode_scene_ron(OLD_RON).unwrap();
    let raw = ConstantForce2D { enabled: false, world_force: [f32::NAN, -192.0], local_force: [-0.0, f32::INFINITY], torque: f32::NEG_INFINITY };
    let expected = ConstantForce2D { enabled: false, world_force: [0.0, -192.0], ..Default::default() };
    scene.entities[0].constant_force_2d = Some(raw);
    let check = |restored: SceneAsset| {
        let value = restored.entities[0].constant_force_2d.unwrap();
        assert_eq!(value, expected);
        assert!(value.is_normalized());
        assert!(restored.entities[1].constant_force_2d.is_none());
    };
    check(decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap());
    let text = prepare_scene_ron_save(Path::new("Normalized.mscene.ron"), &scene).unwrap().unwrap();
    assert!(!text.contains("NaN") && !text.contains("inf"));
    check(decode_scene_ron(&text).unwrap());
    check(decode_scene_bin(&encode_scene_bin(&scene).unwrap()).unwrap());
    scene.entities[0].constant_force_2d = Some(ConstantForce2D { torque: -0.0, ..expected });
    check(decode_scene_bin(&encode_scene_bin(&scene).unwrap()).unwrap());
}

#[test]
fn constant_force_archive_undo_is_atomic_and_invalid_edits_add_no_history() {
    let mut world = World::new();
    let entity = world.spawn((crate::SceneName("Empty".into()), LocalTransform::IDENTITY)).id();
    let mut history = TransactionLog::default();
    history.apply(&mut world, batch("Rename", [SceneOp::SetName { entity_bits: entity.to_bits(), name: "Renamed".into() }])).unwrap();
    let add_label = "Add Constant Force 2D and Rigidbody 2D";
    history.apply(&mut world, batch(add_label, [edit(entity, CanvasComponentEdit::RigidBody2D(Some(RigidBody2D::default()))),
        edit(entity, CanvasComponentEdit::ConstantForce2D(Some(ConstantForce2D::default())))])).unwrap();
    assert_eq!(history.undo_len(), 2);
    assert_eq!(history.undo(&mut world).unwrap(), add_label);
    assert!(world.get::<RigidBody2D>(entity).is_none() && world.get::<ConstantForce2D>(entity).is_none());
    assert_eq!(world.get::<crate::SceneName>(entity).unwrap().0, "Renamed");
    assert_eq!(history.redo(&mut world).unwrap(), add_label);
    assert_eq!(world.get::<RigidBody2D>(entity), Some(&RigidBody2D::default()));
    assert_eq!(world.get::<ConstantForce2D>(entity), Some(&ConstantForce2D::default()));
    let initial = history.undo_labels();
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let failed = batch("Invalid", [edit(entity, CanvasComponentEdit::ConstantForce2D(Some(ConstantForce2D { torque: bad, ..AUTHORED })))]);
        assert!(matches!(history.apply(&mut world, failed), Err(TxError::InvalidConstantForce2D)));
        assert_eq!(history.undo_labels(), initial);
        assert_eq!(world.get::<ConstantForce2D>(entity), Some(&ConstantForce2D::default()));
    }
    history.apply(&mut world, batch("Valid", [edit(entity, CanvasComponentEdit::ConstantForce2D(Some(AUTHORED)))])).unwrap();
    assert_eq!(history.undo_len(), 3);
    assert_eq!(world.get::<ConstantForce2D>(entity), Some(&AUTHORED));
}

#[test]
fn constant_force_archive_keeps_orphans_through_reopen_prefab_copy_and_delete_undo() {
    for enabled in [false, true] {
        let mut world = World::new();
        let mut source = decode_scene_ron(OLD_RON).unwrap();
        let authored = ConstantForce2D { enabled, ..AUTHORED };
        source.entities[0].constant_force_2d = Some(authored);
        let entity = try_restore_scene_snapshot(&mut world, &source).unwrap()[&6901];
        let mut history = TransactionLog::default();
        history.apply(&mut world, batch("Remove Rigidbody 2D", [edit(entity, CanvasComponentEdit::RigidBody2D(None))])).unwrap();
        history.undo(&mut world).unwrap();
        assert_eq!(world.get::<RigidBody2D>(entity), source.entities[0].rigid_body_2d.as_ref());
        history.redo(&mut world).unwrap();
        let document = capture_scene_document(&mut world, "Orphan");
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/task_3f46c5ed").join(format!("orphan-{}-{enabled}.mscene.ron", std::process::id()));
        save_scene_ron(&path, &document).unwrap();
        let reopened = load_scene_ron(&path).unwrap();
        let mut reopened_world = World::new();
        let restored = try_restore_scene_snapshot(&mut reopened_world, &reopened).unwrap()[&6901];
        assert!(reopened_world.get::<RigidBody2D>(restored).is_none());
        assert_eq!(reopened_world.get::<ConstantForce2D>(restored), Some(&authored));

        let row = reopened.entities.into_iter().find(|row| row.stable_id == 6901).unwrap();
        let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Orphan".into(), entities: vec![row] };
        let base = PrefabSourceRef { guid: None, path: "assets/Orphan.prefab.ron".into() };
        let copied = instantiate_prefab_with_map(&mut reopened_world, &prefab, Vec3::ZERO, &[])[&6901];
        assert_eq!(reopened_world.get::<ConstantForce2D>(copied), Some(&authored));
        let mut variant = PrefabVariantDocument { schema_version: SCENE_SCHEMA_VERSION, name: "Derived".into(), base: base.clone(), patches: Vec::new() };
        let torque = "constant_force_2d.torque".parse().unwrap();
        variant.set_patch(6901, &torque, Some(PrefabVariantOp::set(&PrefabFieldValue::new(&-128.0_f32).unwrap()).unwrap())).unwrap();
        let derived = variant.materialize(&prefab).unwrap().template;
        let instance = instantiate_linked_prefab(&mut reopened_world, &derived, base, Vec3::ZERO).unwrap()[0];
        assert_eq!(reopened_world.get::<ConstantForce2D>(instance), Some(&ConstantForce2D { torque: -128.0, ..authored }));
        assert!(reopened_world.get::<RigidBody2D>(instance).is_none());

        let mut reopened_history = TransactionLog::default();
        reopened_history.apply(&mut reopened_world, batch("Edit Prefab force", [edit(instance,
            CanvasComponentEdit::ConstantForce2D(Some(ConstantForce2D { local_force: [1.0, -2.0], torque: -128.0, ..authored })))])).unwrap();
        let overrides = &reopened_world.get::<crate::PrefabInstanceNode>(instance).unwrap().overridden_fields;
        assert_eq!(overrides.iter().map(String::as_str).collect::<Vec<_>>(), ["constant_force_2d.local_force"]);
        reopened_history.undo(&mut reopened_world).unwrap();
        assert_eq!(reopened_world.get::<ConstantForce2D>(instance), Some(&ConstantForce2D { torque: -128.0, ..authored }));
        reopened_history.apply(&mut reopened_world, batch("Delete", [SceneOp::Despawn { entity_bits: restored.to_bits() }])).unwrap();
        let (_, restored) = reopened_history.undo_with_restored(&mut reopened_world).unwrap();
        assert_eq!(restored.len(), 1);
        assert_eq!(reopened_world.get::<ConstantForce2D>(restored[0]), Some(&authored));
        assert!(reopened_world.get::<RigidBody2D>(restored[0]).is_none());
    }
}
