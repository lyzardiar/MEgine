use super::*;
use crate::{PrefabSourceRef, SceneOp, TransactionBatch, TransactionLog, capture_prefab_subtree, capture_scene_subtree, instantiate_linked_prefab, scene_record_id};
use crate::transaction::NOOP_TRANSACTION_ID;
use me_physics::{RuntimeBodyBinding, SerializedBodyBinding};

const LEGACY_RON: &str = r#"(schema_version:41,name:"Composite",entities:[
    (stable_id:10,name:"Group",tag:"",translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0)),
    (stable_id:20,parent_id:Some(10),name:"A",tag:"",translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0)),
    (stable_id:30,parent_id:Some(10),name:"B",tag:"",translation:(2.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0)),
])"#;

fn authored_scene() -> SceneAsset {
    let mut scene = decode_scene_ron(LEGACY_RON).unwrap();
    scene.entities[0].composite_collider_2d = Some(CompositeCollider2D { friction: 0.7, restitution: 0.2, collision_mask: 7, ..Default::default() });
    for member in &mut scene.entities[1..] {
        member.collider_2d = Some(Collider2D::default());
        member.composite_member_2d = Some(SerializedCompositeMember2D { group: SerializedBodyBinding::Entity(10) });
    }
    scene
}

fn batch(ops: Vec<SceneOp>) -> TransactionBatch { TransactionBatch { label: "Composite edit".into(), ops } }

fn set_group(entity: Entity, value: Option<CompositeCollider2D>) -> SceneOp { SceneOp::SetCompositeCollider2D { entity_bits: entity.to_bits(), value } }

fn set_members(group: Option<Entity>, members: &[Entity]) -> SceneOp {
    SceneOp::SetCompositeMembers2D { group_bits: group.map(Entity::to_bits), members: members.iter().map(|entity| entity.to_bits()).collect() }
}

fn binding(world: &World, entity: Entity) -> RuntimeBodyBinding {
    world.get::<CompositeMember2D>(entity).copied().unwrap_or_default().group
}

fn bound(world: &World, entity: Entity) -> RuntimeBodyBinding {
    RuntimeBodyBinding::Entity { entity, stable_id: scene_record_id(world, entity).unwrap() }
}

#[test]
fn composite_archive_ron_bin_and_play_snapshot_keep_author_identity() {
    let legacy = decode_scene_ron(LEGACY_RON).unwrap();
    assert!(!ron::to_string(&legacy).unwrap().contains("composite_"));
    let mut scene = authored_scene();
    scene.entities[2].composite_member_2d.as_mut().unwrap().group = SerializedBodyBinding::Missing(10);
    let bytes = encode_scene_bin(&scene).unwrap();
    assert_eq!(&bytes[..8], format!("MSCENE{SCENE_SCHEMA_VERSION:02}").as_bytes());
    for decoded in [decode_scene_bin(&bytes).unwrap(), decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap()] {
        assert_eq!(decoded, scene);
        let mut world = World::new();
        world.spawn_empty();
        let ids = restore_scene_snapshot(&mut world, &decoded);
        assert_eq!(binding(&world, ids[&20]), bound(&world, ids[&10]));
        assert_eq!(binding(&world, ids[&30]), RuntimeBodyBinding::Missing(10));
        let mut log = TransactionLog::default();
        let group = CompositeCollider2D { enabled: false, ..*world.get::<CompositeCollider2D>(ids[&10]).unwrap() };
        log.apply(&mut world, batch(vec![set_group(ids[&10], Some(group))])).unwrap();
        let snapshot = capture_scene_snapshot(&mut world, "Composite");
        world.entity_mut(ids[&10]).remove::<CompositeCollider2D>();
        world.entity_mut(ids[&20]).remove::<(CompositeMember2D, Collider2D)>();
        let restored = restore_scene_snapshot(&mut world, &snapshot);
        let group = restored[&ids[&10].to_bits()];
        assert_ne!(group, ids[&10]);
        assert_eq!(binding(&world, restored[&ids[&20].to_bits()]), bound(&world, group));
        assert_eq!(binding(&world, restored[&ids[&30].to_bits()]), RuntimeBodyBinding::Missing(10));
        assert!(!world.get::<CompositeCollider2D>(group).unwrap().enabled);
        log.rebind_scene_entities(&restored);
        assert_eq!(log.undo_len(), 1);
        log.undo(&mut world).unwrap();
        assert_eq!(capture_scene_document(&mut world, "Composite"), scene);
    }
}

#[test]
fn composite_archive_batch_attach_switch_clear_reject_and_replay() {
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &decode_scene_ron(LEGACY_RON).unwrap());
    let (group, a, b) = (ids[&10], ids[&20], ids[&30]);
    let other = world.spawn((LocalTransform::IDENTITY, CompositeCollider2D::default())).id();
    let invalid = world.spawn(LocalTransform::IDENTITY).id();
    let source = Collider2D { density: 2.0, friction: 0.8, ..Default::default() };
    world.entity_mut(a).insert(source.clone());
    world.entity_mut(b).insert(Collider2D::default());
    let mut log = TransactionLog::default();

    let rejected = batch(vec![set_group(group, Some(Default::default())), set_members(Some(group), &[a, invalid])]);
    assert!(!log.dry_run(&world, &rejected).errors.is_empty());
    assert!(log.apply(&mut world, rejected).is_err());
    assert!(world.get::<CompositeCollider2D>(group).is_none());
    assert_eq!(binding(&world, a), RuntimeBodyBinding::Unassigned);
    assert_eq!(log.undo_len(), 0);

    let attach = batch(vec![set_group(group, Some(Default::default())), set_members(Some(group), &[a, a, b])]);
    assert!(log.dry_run(&world, &attach).errors.is_empty());
    log.apply(&mut world, attach).unwrap();
    assert_eq!(log.undo_len(), 1);
    assert_eq!(binding(&world, a), bound(&world, group));
    assert_eq!(binding(&world, b), bound(&world, group));
    let noop = log.apply(&mut world, batch(vec![set_members(Some(group), &[a, b])])).unwrap().0;
    assert_eq!(noop, NOOP_TRANSACTION_ID);
    log.apply(&mut world, batch(vec![set_members(Some(other), &[a]), set_members(None, &[b])])).unwrap();
    assert_eq!(log.undo_len(), 2);
    assert_eq!(binding(&world, a), bound(&world, other));
    assert!(world.get::<CompositeMember2D>(b).is_none());
    log.undo(&mut world).unwrap();
    assert_eq!(binding(&world, a), bound(&world, group));
    assert_eq!(binding(&world, b), bound(&world, group));
    log.redo(&mut world).unwrap();
    assert_eq!(binding(&world, a), bound(&world, other));
    assert_eq!(binding(&world, b), RuntimeBodyBinding::Unassigned);
    assert_eq!(world.get::<Collider2D>(a), Some(&source));
}

#[test]
fn composite_archive_deletion_reconnects_only_the_members_actually_detached() {
    let mut scene = authored_scene();
    scene.entities[2].composite_member_2d.as_mut().unwrap().group = SerializedBodyBinding::Missing(10);
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &scene);
    let (group, a, b) = (ids[&10], ids[&20], ids[&30]);
    let mut log = TransactionLog::default();
    log.apply(&mut world, batch(vec![SceneOp::Despawn { entity_bits: group.to_bits() }])).unwrap();
    assert_eq!(binding(&world, a), RuntimeBodyBinding::Missing(10));
    let replacement = world.spawn((LocalTransform::IDENTITY, SceneName("Group".into()), CompositeCollider2D::default())).id();
    let deleted = capture_scene_document(&mut world, "Deleted");
    assert_ne!(scene_record_id(&world, replacement), Some(10));
    let reopened = decode_scene_bin(&encode_scene_bin(&deleted).unwrap()).unwrap();
    assert_eq!(reopened.entities.iter().find(|record| record.stable_id == 20).unwrap().composite_member_2d.unwrap().group, SerializedBodyBinding::Missing(10));
    let (_, restored) = log.undo_with_restored(&mut world).unwrap();
    assert_eq!(restored.len(), 1);
    assert_ne!(restored[0], replacement);
    assert_eq!(binding(&world, a), bound(&world, restored[0]));
    assert_eq!(binding(&world, b), RuntimeBodyBinding::Missing(10));
    log.redo(&mut world).unwrap();
    assert_eq!(binding(&world, a), RuntimeBodyBinding::Missing(10));
    let (_, restored) = log.undo_with_restored(&mut world).unwrap();
    log.apply(&mut world, batch(vec![set_group(restored[0], None)])).unwrap();
    assert_eq!(binding(&world, a), RuntimeBodyBinding::Missing(10));
    log.undo(&mut world).unwrap();
    assert_eq!(binding(&world, a), bound(&world, restored[0]));
    assert_eq!(binding(&world, b), RuntimeBodyBinding::Missing(10));
}

#[test]
fn composite_archive_copy_uses_own_group_and_keeps_only_live_same_world_external_group() {
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &authored_scene());
    let member = capture_scene_subtree(&mut world, ids[&20]).unwrap();
    let group = capture_scene_subtree(&mut world, ids[&10]).unwrap();
    let paste = |world: &mut World, subtree| TransactionLog::default().apply(world, batch(vec![SceneOp::PasteSubtree {
        subtree: Box::new(subtree), parent: None, root_offset: [0.0; 3],
    }])).unwrap().1;
    let external = paste(&mut world, member.clone());
    assert_eq!(binding(&world, external[0]), bound(&world, ids[&10]));
    let internal = paste(&mut world, group.clone());
    assert_ne!(scene_record_id(&world, internal[0]), Some(10));
    assert_eq!(binding(&world, internal[1]), bound(&world, internal[0]));

    let mut other = World::new();
    let same_id = restore_scene_snapshot(&mut other, &authored_scene());
    let external = paste(&mut other, member);
    assert_eq!(scene_record_id(&other, same_id[&10]), Some(10));
    assert_eq!(binding(&other, external[0]), RuntimeBodyBinding::Missing(10));
    let internal = paste(&mut other, group);
    assert_eq!(binding(&other, internal[2]), bound(&other, internal[0]));
}

#[test]
fn composite_archive_prefab_links_remap_and_batch_member_overrides_replay() {
    let mut world = World::new();
    let ids = restore_scene_snapshot(&mut world, &authored_scene());
    let external = capture_prefab_subtree(&mut world, ids[&20]).unwrap().prefab;
    assert_eq!(external.entities[0].composite_member_2d.unwrap().group, SerializedBodyBinding::Missing(10));
    let prefab = capture_prefab_subtree(&mut world, ids[&10]).unwrap().prefab;
    let prefab: PrefabAsset = ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap();
    let source = PrefabSourceRef { guid: None, path: "assets/Composite.prefab.ron".into() };
    let first = instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::ZERO).unwrap();
    let second = instantiate_linked_prefab(&mut world, &prefab, source, Vec3::ZERO).unwrap();
    assert_eq!(binding(&world, first[1]), bound(&world, first[0]));
    assert_eq!(binding(&world, second[1]), bound(&world, second[0]));
    let mut log = TransactionLog::default();
    log.apply(&mut world, batch(vec![set_members(None, &first[1..])])).unwrap();
    for &source in &first[1..] {
        assert_eq!(binding(&world, source), RuntimeBodyBinding::Unassigned);
        assert!(world.get::<crate::PrefabInstanceNode>(source).unwrap().overridden_fields.contains("composite_member_2d"));
    }
    assert_eq!(log.undo_len(), 1);
    log.undo(&mut world).unwrap();
    for &source in &first[1..] {
        assert_eq!(binding(&world, source), bound(&world, first[0]));
        assert!(world.get::<crate::PrefabInstanceNode>(source).unwrap().overridden_fields.is_empty());
    }
    log.redo(&mut world).unwrap();
    assert_eq!(binding(&world, first[2]), RuntimeBodyBinding::Unassigned);
    assert_eq!(binding(&world, second[2]), bound(&world, second[0]));
}
