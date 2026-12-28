//! Authoring and archive tests with distinct document IDs and ECS generations.
use super::*;
use crate::{SceneOp, TransactionBatch, TransactionLog, bind_sprite_ik_target, capture_scene_subtree, scene_record_id};
use me_base::Vec3;
use me_ecs::{LocalTransform, ParentEntity, SceneRecordId};
use me_render::{RuntimeIkTargetBinding, SerializedIkTargetBinding, SpriteIk2D};

fn binding(world: &World, host: Entity, slot: usize) -> RuntimeIkTargetBinding {
    world.get::<SpriteIk2D>(host).unwrap().solvers[slot].target
}

fn set_ik(world: &mut World, log: &mut TransactionLog, host: Entity, targets: &[Entity]) {
    let solvers = targets.iter().enumerate().map(|(slot, &entity)| SerializedTwoBoneIkChain2D {
        id: slot as u32 + 1, target: bind_sprite_ik_target(world, Some(entity)).unwrap(), ..Default::default()
    }).collect();
    let value = Some(SerializedSpriteIk2D { solvers, ..Default::default() });
    log.apply(world, TransactionBatch { label: "Set IK".into(), ops: vec![SceneOp::SetSpriteIk2D { entity_bits: host.to_bits(), value }] }).unwrap();
}

fn create_target(host: Entity, solver_id: u32, local: LocalTransform) -> SceneOp {
    SceneOp::CreateSpriteIkTarget2D { host_bits: host.to_bits(), solver_id, name: "Arm_Hand_Target".into(), local }
}

#[test]
fn sprite_ik_2d_create_target_undo_redo_preserves_slot_and_document_id() {
    for previous in [SerializedIkTargetBinding::Unassigned, SerializedIkTargetBinding::Entity(303), SerializedIkTargetBinding::Missing(404)] {
        let mut world = World::new();
        let parent = world.spawn((LocalTransform::IDENTITY, SceneRecordId(101))).id();
        let host = world.spawn((LocalTransform::IDENTITY, ParentEntity(parent), SceneRecordId(202))).id();
        let old_target = world.spawn((LocalTransform::IDENTITY, ParentEntity(parent), SceneRecordId(303))).id();
        let mut log = TransactionLog::default();
        let value = SerializedSpriteIk2D {
            solvers: vec![
                SerializedTwoBoneIkChain2D { id: 9, target: SerializedIkTargetBinding::Entity(303), ..Default::default() },
                SerializedTwoBoneIkChain2D { id: 4, target: previous, ..Default::default() },
            ],
            ..Default::default()
        };
        let local = LocalTransform { translation: [3.0, -2.0, 0.0], rotation: [0.0, 0.0, 1.0, 0.0], ..LocalTransform::IDENTITY };
        let batch = TransactionBatch { label: "Create IK target".into(), ops: vec![
            SceneOp::SetSpriteIk2D { entity_bits: host.to_bits(), value: Some(value) },
            create_target(host, 4, local),
        ] };
        let preview = log.dry_run(&world, &batch);
        assert!(preview.valid, "{:?}", preview.errors);
        assert_eq!(preview.spawns, 1);
        log.apply(&mut world, TransactionBatch { label: "Set IK".into(), ops: vec![batch.ops[0].clone()] }).unwrap();
        let original = binding(&world, host, 1);
        let (_, spawned) = log.apply(&mut world, TransactionBatch { label: batch.label, ops: vec![batch.ops[1].clone()] }).unwrap();
        let [target] = spawned[..] else { panic!("expected one spawned target") };
        let id = scene_record_id(&world, target).unwrap();
        assert_eq!(world.get::<ParentEntity>(target), Some(&ParentEntity(parent)));
        assert_eq!(world.get::<LocalTransform>(target), Some(&local));
        assert_eq!(world.get::<SceneName>(target).unwrap().0, "Arm_Hand_Target");
        assert_eq!(binding(&world, host, 1), RuntimeIkTargetBinding::Entity { entity: target, stable_id: id });
        assert_eq!(binding(&world, host, 0), RuntimeIkTargetBinding::Entity { entity: old_target, stable_id: 303 });
        log.undo(&mut world).unwrap();
        assert!(world.get_entity(target).is_err());
        assert_eq!(binding(&world, host, 1), original);
        log.redo(&mut world).unwrap();
        let RuntimeIkTargetBinding::Entity { entity: recreated, stable_id } = binding(&world, host, 1) else { panic!("expected a live binding") };
        assert_ne!(target, recreated);
        assert_eq!(stable_id, id);
        assert_eq!(scene_record_id(&world, recreated), Some(id));
        assert_eq!(world.get::<ParentEntity>(recreated), Some(&ParentEntity(parent)));
        assert_eq!(world.get::<LocalTransform>(recreated), Some(&local));

        log.apply(&mut world, TransactionBatch { label: "Delete target".into(), ops: vec![SceneOp::Despawn { entity_bits: recreated.to_bits() }] }).unwrap();
        assert_eq!(binding(&world, host, 1), RuntimeIkTargetBinding::Missing(id));
        let (_, restored) = log.undo_with_restored(&mut world).unwrap();
        assert_ne!(restored[0], recreated);
        assert_eq!(binding(&world, host, 1), RuntimeIkTargetBinding::Entity { entity: restored[0], stable_id: id });
        log.undo(&mut world).unwrap();
        assert!(world.get_entity(restored[0]).is_err());
        assert_eq!(binding(&world, host, 1), original);
        log.redo(&mut world).unwrap();
        log.redo(&mut world).unwrap();
        assert_eq!(binding(&world, host, 1), RuntimeIkTargetBinding::Missing(id));
    }
}

#[test]
fn sprite_ik_2d_create_target_rejects_invalid_input_and_rolls_back_batch() {
    let mut world = World::new();
    let host = world.spawn(LocalTransform::IDENTITY).id();
    let target = world.spawn(LocalTransform::IDENTITY).id();
    let mut log = TransactionLog::default();
    set_ik(&mut world, &mut log, host, &[target]);
    let original = binding(&world, host, 0);
    let parent = world.spawn_empty().id();
    world.entity_mut(host).insert(ParentEntity(parent));
    let bad_parent = TransactionBatch { label: "Invalid parent".into(), ops: vec![create_target(host, 1, LocalTransform::IDENTITY)] };
    assert!(!log.dry_run(&world, &bad_parent).valid);
    assert!(matches!(log.apply(&mut world, bad_parent), Err(crate::TxError::UnknownEntity(bits)) if bits == parent.to_bits()));
    world.entity_mut(host).remove::<ParentEntity>();
    let baseline = world.entities().count_spawned();
    let depth = log.undo_len();
    let bad_local = LocalTransform { translation: [f32::NAN, 0.0, 0.0], ..LocalTransform::IDENTITY };
    let batch = TransactionBatch { label: "Roll back IK target".into(), ops: vec![
        create_target(host, 1, LocalTransform::IDENTITY),
        create_target(host, 99, LocalTransform::IDENTITY),
    ] };
    assert!(!log.dry_run(&world, &batch).valid);
    assert!(matches!(log.apply(&mut world, batch), Err(crate::TxError::InvalidSpriteIkTarget { .. })));
    let bad_transform = TransactionBatch { label: "Invalid transform".into(), ops: vec![create_target(host, 1, bad_local)] };
    assert!(matches!(log.apply(&mut world, bad_transform), Err(crate::TxError::InvalidSpriteIkTarget { .. })));
    assert_eq!(world.entities().count_spawned(), baseline);
    assert_eq!(log.undo_len(), depth);
    assert_eq!(binding(&world, host, 0), original);
}

#[test]
fn sprite_ik_2d_binary_and_ron_restore_without_runtime_state() {
    let mut world = World::new();
    let host = world.spawn((LocalTransform::IDENTITY, SceneRecordId(101))).id();
    let target = world.spawn((LocalTransform::IDENTITY, SceneRecordId(909))).id();
    set_ik(&mut world, &mut TransactionLog::default(), host, &[target]);
    assert_eq!(world.get::<SpriteIk2D>(host).unwrap().next_solver_id, 2);

    let doc = capture_scene_document(&mut world, "IK");
    let old = include_str!("../../../me-scene/src/format/fixtures/sprite_skin_v20.ron");
    let upgraded = super::decode_scene_ron(old).unwrap();
    assert!(upgraded.entities.iter().all(|record| record.sprite_ik_2d.is_none()));
    let bytes = binary::encode_scene_bin(&doc).unwrap();
    assert!(bytes.starts_with(super::binary::SCENE_BIN_MAGIC));
    let binary = binary::decode_scene_bin(&bytes).unwrap();
    let reopened = super::decode_scene_ron(&ron::to_string(&doc).unwrap()).unwrap();
    assert_eq!(reopened, binary);
    let ids = restore_scene_snapshot(&mut world, &reopened);
    assert_ne!(ids[&909], target);
    assert_eq!(binding(&world, ids[&101], 0), RuntimeIkTargetBinding::Entity { entity: ids[&909], stable_id: 909 });
    assert!(world.get::<me_render::sprite_ik::SpriteIkReadout2D>(ids[&101]).is_none());
}

#[test]
fn sprite_ik_2d_delete_undo_redo_and_batch_restore() {
    for delete_host_first in [false, true] {
        let mut world = World::new();
        let host = world.spawn((LocalTransform::IDENTITY, SceneRecordId(101))).id();
        let target = world.spawn((LocalTransform::IDENTITY, SceneRecordId(909))).id();
        let mut log = TransactionLog::default();
        set_ik(&mut world, &mut log, host, &[target]);
        let delete = |entity: Entity| SceneOp::Despawn { entity_bits: entity.to_bits() };
        log.apply(&mut world, TransactionBatch { label: "Delete target".into(), ops: vec![delete(target)] }).unwrap();
        assert_eq!(binding(&world, host, 0), RuntimeIkTargetBinding::Missing(909));
        let first = log.undo_with_restored(&mut world).unwrap().1[0];
        assert_ne!(first, target);
        assert_eq!(binding(&world, host, 0), RuntimeIkTargetBinding::Entity { entity: first, stable_id: 909 });
        log.redo(&mut world).unwrap();
        assert_eq!(binding(&world, host, 0), RuntimeIkTargetBinding::Missing(909));
        let second = log.undo_with_restored(&mut world).unwrap().1[0];

        let order = if delete_host_first { [host, second] } else { [second, host] };
        log.apply(&mut world, TransactionBatch { label: "Delete both".into(), ops: order.map(delete).into() }).unwrap();
        let restored: HashMap<_, _> = log.undo_with_restored(&mut world).unwrap().1.into_iter()
            .map(|entity| (scene_record_id(&world, entity).unwrap(), entity)).collect();
        assert_eq!(binding(&world, restored[&101], 0), RuntimeIkTargetBinding::Entity { entity: restored[&909], stable_id: 909 });
    }
}

#[test]
fn sprite_ik_2d_copy_and_prefab_remap_internal_and_external_targets() {
    let mut world = World::new();
    let host = world.spawn((LocalTransform::IDENTITY, SceneRecordId(101))).id();
    let internal = world.spawn((LocalTransform::IDENTITY, ParentEntity(host), SceneRecordId(202))).id();
    let external = world.spawn((LocalTransform::IDENTITY, SceneRecordId(303))).id();
    let mut log = TransactionLog::default();
    set_ik(&mut world, &mut log, host, &[internal, external]);
    let subtree = capture_scene_subtree(&mut world, host).unwrap();
    let (_, copied) = log.apply(&mut world, TransactionBatch { label: "Copy IK".into(),
        ops: vec![SceneOp::PasteSubtree { subtree: Box::new(subtree.clone()), parent: None, root_offset: [0.0; 3] }] }).unwrap();
    assert_eq!(binding(&world, copied[0], 0), RuntimeIkTargetBinding::Entity { entity: copied[1], stable_id: record_id(&world, copied[1]) });
    assert_eq!(binding(&world, copied[0], 1), RuntimeIkTargetBinding::Entity { entity: external, stable_id: 303 });

    let mut other = World::new();
    let same_number = other.spawn((LocalTransform::IDENTITY, SceneRecordId(303))).id();
    let (_, pasted) = TransactionLog::default().apply(&mut other, TransactionBatch { label: "Paste IK".into(),
        ops: vec![SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: None, root_offset: [0.0; 3] }] }).unwrap();
    assert_eq!(binding(&other, pasted[0], 0), RuntimeIkTargetBinding::Entity { entity: pasted[1], stable_id: record_id(&other, pasted[1]) });
    assert_eq!(binding(&other, pasted[0], 1), RuntimeIkTargetBinding::Missing(303));
    assert_eq!(scene_record_id(&other, same_number), Some(303));

    let entities = capture_scene_document(&mut world, "IK").entities.into_iter().filter(|row| [101, 202].contains(&row.stable_id)).collect();
    let prefab = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "IK".into(), entities };
    let instance = instantiate_prefab_with_map(&mut world, &prefab, Vec3::ZERO, &[]);
    assert_eq!(binding(&world, instance[&101], 0), RuntimeIkTargetBinding::Entity { entity: instance[&202], stable_id: record_id(&world, instance[&202]) });
    assert_eq!(binding(&world, instance[&101], 1), RuntimeIkTargetBinding::Missing(303));
    let snapshot = capture_scene_document(&mut world, "IK");
    let instance_host = snapshot.entities.iter().find(|row| row.stable_id == record_id(&world, instance[&101])).unwrap();
    assert_eq!(instance_host.sprite_ik_2d.as_ref().unwrap().solvers[1].target, SerializedIkTargetBinding::Missing(303));
}
