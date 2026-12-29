use super::*;
use crate::{SceneName, SceneOp, TransactionBatch, TransactionLog, TxError, capture_scene_document, restore_scene_snapshot};
#[cfg(feature = "ron-format")]
use crate::{PrefabAsset, PrefabInstanceNode, PrefabSourceRef, SCENE_SCHEMA_VERSION, instantiate_linked_prefab};
use crate::format::{decode_scene_bin, encode_scene_bin};
use crate::play_snapshot::PlayWorldSnapshot;
#[cfg(feature = "ron-format")]
use crate::prefab_diff::{PrefabFieldValue, write_prefab_field};
use crate::transaction::NOOP_TRANSACTION_ID;
use me_base::Vec3;
use me_ecs::{LocalTransform, WorldTransform};
use me_render::SkinnedMesh3D;

fn joint(path: &[&str]) -> RigJointRef3D { RigJointRef3D { path: path.iter().map(|part| (*part).into()).collect() } }

fn authored_rig() -> SerializedRig3D {
    SerializedRig3D {
        layers: vec![RigLayer3D { clip_key: "animation#2".into(), mask: RigAvatarMask3D { roots: vec![joint(&["Root", "Mid"])], inverted: true },
            weight: 0.5, speed: -2.0, playing: true, looping: Some(false) }],
        root_motion: Some(RigRootMotion3D { enabled: true, joint: joint(&["Root"]), apply_to_transform: true }),
        two_bone_ik: Some(RigTwoBoneIk3D { enabled: true, root: joint(&["Root"]), mid: joint(&["Root", "Mid"]), tip: joint(&["Root", "Mid", "Tip"]),
            target: [1.0, 2.0, 3.0], pole: [0.0, 0.0, 1.0], weight: 0.75 }),
    }
}

fn spawn(world: &mut World) -> Entity {
    world.spawn((SceneName("Character".into()), LocalTransform::IDENTITY, WorldTransform::IDENTITY,
        SkinnedMesh3D { model_path: "assets/unloaded.glb".into(), ..Default::default() })).id()
}

fn batch(ops: Vec<SceneOp>) -> TransactionBatch { TransactionBatch { label: "3D rig authoring".into(), ops } }

fn set(entity: Entity, rig: Option<SerializedRig3D>) -> SceneOp { SceneOp::SetRig3D { entity_bits: entity.to_bits(), value: rig.map(Box::new) } }

#[test]
fn rig_3d_unloaded_bindings_round_trip_through_scene_and_play_snapshots() {
    let mut world = World::new();
    let entity = spawn(&mut world);
    let rig = authored_rig();
    TransactionLog::default().apply(&mut world, batch(vec![set(entity, Some(rig.clone()))])).unwrap();
    let scene = capture_scene_document(&mut world, "Rig");
    let bytes = encode_scene_bin(&scene).unwrap();
    assert_eq!(&bytes[..8], b"MSCENE98");
    let binary = decode_scene_bin(&bytes).unwrap();
    let play = PlayWorldSnapshot::capture(&mut world, "Rig");
    let play_scene = play.to_scene_asset();
    for scene in [&scene, &binary, &play_scene] {
        let record = &scene.entities[0];
        assert_eq!(record.rig_3d.as_ref(), Some(&rig));
        let mut restored = World::new();
        let entities = restore_scene_snapshot(&mut restored, scene);
        assert_eq!(restored.get::<SerializedRig3D>(entities[&record.stable_id]), Some(&rig));
    }
    #[cfg(feature = "ron-format")]
    {
        let ron = crate::format::prepare_scene_ron_canonical(std::path::Path::new("rig.scene.ron"), &scene).unwrap();
        let reopened = crate::format::decode_scene_ron(&ron).unwrap();
        assert_eq!(reopened.entities[0].rig_3d.as_ref(), Some(&rig));
    }
    world.get_mut::<LocalTransform>(entity).unwrap().translation = Vec3::X;
    let entities = play.restore(&mut world);
    let restored = entities[&play_scene.entities[0].stable_id];
    assert_eq!(world.get::<SerializedRig3D>(restored), Some(&rig));
    assert_eq!(world.get::<LocalTransform>(restored).unwrap().translation, Vec3::ZERO);
}

#[test]
fn rig_3d_transactions_reject_invalid_edits_and_rebind_history() {
    let mut world = World::new();
    let entity = spawn(&mut world);
    let plain = world.spawn(LocalTransform::IDENTITY).id();
    let rig = authored_rig();
    let mut log = TransactionLog::default();
    let mut invalid_layer = rig.clone();
    invalid_layer.layers[0].weight = f32::NAN;
    let mut invalid_ik = rig.clone();
    invalid_ik.two_bone_ik.as_mut().unwrap().mid.path.pop();
    for (target, value, expected) in [(entity, invalid_layer, RigEditError3D::InvalidValue("layer weight")),
        (entity, invalid_ik, RigEditError3D::InvalidValue("IK joint paths")), (plain, rig.clone(), RigEditError3D::MissingSkinnedMesh)] {
        let edit = batch(vec![set(entity, Some(rig.clone())), set(target, Some(value))]);
        assert!(!log.dry_run(&world, &edit).valid);
        assert!(matches!(log.apply(&mut world, edit), Err(TxError::Rig3D(error)) if error == expected));
        assert!(world.get::<SerializedRig3D>(entity).is_none());
        assert_eq!(log.undo_len(), 0);
    }

    let setup = batch(vec![set(entity, Some(rig.clone())), set(entity, Some(rig.clone()))]);
    let report = log.dry_run(&world, &setup);
    assert!(report.valid && report.mutations == 1, "{report:?}");
    log.apply(&mut world, setup).unwrap();
    assert_eq!(log.apply(&mut world, batch(vec![set(entity, Some(rig.clone()))])).unwrap().0, NOOP_TRANSACTION_ID);
    log.apply(&mut world, batch(vec![SceneOp::Despawn { entity_bits: entity.to_bits() }])).unwrap();
    let restored = log.undo_with_remap(&mut world).unwrap().remapped[&entity.to_bits()];
    assert_ne!(entity, restored);
    assert_eq!(world.get::<SerializedRig3D>(restored), Some(&rig));
    log.undo(&mut world).unwrap();
    assert!(world.get::<SerializedRig3D>(restored).is_none());
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<SerializedRig3D>(restored), Some(&rig));
}

#[cfg(feature = "ron-format")]
#[test]
fn rig_3d_prefab_tracks_groups_and_validates_field_edits() {
    let mut fixture = World::new();
    let source_entity = spawn(&mut fixture);
    let source_rig = authored_rig();
    fixture.entity_mut(source_entity).insert(source_rig.clone());
    let scene = capture_scene_document(&mut fixture, "Rig Prefab");
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: scene.name, entities: scene.entities };
    let source = PrefabSourceRef { guid: None, path: "assets/Rig.prefab.ron".into() };
    let mut world = World::new();
    let a = instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::ZERO).unwrap()[0];
    let b = instantiate_linked_prefab(&mut world, &prefab, source, Vec3::X).unwrap()[0];
    let mut log = TransactionLog::default();

    let mut edited = source_rig.clone();
    edited.layers[0].weight = 0.25;
    edited.root_motion.as_mut().unwrap().apply_to_transform = false;
    edited.two_bone_ik.as_mut().unwrap().target = [2.0, 1.0, 0.0];
    log.apply(&mut world, batch(vec![set(a, Some(edited.clone()))])).unwrap();
    let overrides = |world: &World| world.get::<PrefabInstanceNode>(a).unwrap().overridden_fields.clone();
    let expected = std::collections::BTreeSet::from([RIG_LAYERS_FIELD, RIG_ROOT_MOTION_FIELD, RIG_TWO_BONE_IK_FIELD].map(str::to_owned));
    assert_eq!(overrides(&world), expected);

    let bad_root = Some(RigRootMotion3D { enabled: true, joint: joint(&["Root", "Mid"]), apply_to_transform: false });
    let bad_value = PrefabFieldValue::new(&bad_root).unwrap();
    assert!(write_prefab_field(&mut prefab.entities[0].clone(), &RIG_ROOT_MOTION_FIELD.parse().unwrap(), Some(&bad_value)).is_err());
    let bad_edit = batch(vec![SceneOp::SetPrefabField { entity_bits: a.to_bits(), field_key: RIG_ROOT_MOTION_FIELD.into(), value: Some(bad_value) }]);
    assert!(!log.dry_run(&world, &bad_edit).valid);
    assert!(log.apply(&mut world, bad_edit).is_err());
    assert_eq!(world.get::<SerializedRig3D>(a), Some(&edited));

    let revert = |key: &str| SceneOp::RevertPrefabField { entity_bits: a.to_bits(), field_key: key.into() };
    let revert_ik = batch(vec![revert(RIG_TWO_BONE_IK_FIELD)]);
    assert!(log.dry_run(&world, &revert_ik).valid);
    log.apply(&mut world, revert_ik).unwrap();
    assert!(!overrides(&world).contains(RIG_TWO_BONE_IK_FIELD));
    let mut partially_reverted = edited.clone();
    partially_reverted.two_bone_ik.clone_from(&source_rig.two_bone_ik);
    assert_eq!(world.get::<SerializedRig3D>(a), Some(&partially_reverted));
    assert_eq!(world.get::<SerializedRig3D>(b), Some(&source_rig));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<SerializedRig3D>(a), Some(&edited));
    assert_eq!(overrides(&world), expected);
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<SerializedRig3D>(a), Some(&partially_reverted));
    log.apply(&mut world, batch(vec![revert(RIG_LAYERS_FIELD), revert(RIG_ROOT_MOTION_FIELD)])).unwrap();
    assert_eq!(world.get::<SerializedRig3D>(a), Some(&source_rig));
    assert!(overrides(&world).is_empty());
}
