use super::*;
use crate::{SceneName, SceneOp, TransactionBatch, TransactionLog, TransientSceneEntity};
use me_ecs::{LocalTransform, SiblingIndex};
use me_physics::{FixedJoint3D, HingeJoint3D, RigidBody3D, RuntimeBodyBinding};

fn node(world: &mut World, name: &str, index: u32, parent: Option<Entity>) -> Entity {
    let mut e = world.spawn((SceneName(name.into()), LocalTransform::IDENTITY, SiblingIndex(index)));
    if let Some(parent) = parent { e.insert(ParentEntity(parent)); }
    e.id()
}

fn paste(subtree: &SceneSubtree, parent: Option<Entity>) -> TransactionBatch {
    TransactionBatch { label: "Duplicate".into(), ops: vec![SceneOp::PasteSubtree { subtree: Box::new(subtree.clone()), parent, root_offset: [2.0, 0.0, 0.0] }] }
}

fn binding(world: &World, entity: Entity) -> RuntimeBodyBinding {
    RuntimeBodyBinding::Entity { entity, stable_id: record_id(world, entity) }
}

#[test]
fn clipboard_copies_selected_roots_once_and_remaps_cross_root_and_external_joints() {
    let mut world = World::new();
    let left = node(&mut world, "left", 0, None);
    let right = node(&mut world, "right", 1, None);
    let a = node(&mut world, "a", 0, Some(left));
    let child = node(&mut world, "child", 0, Some(a));
    let b = node(&mut world, "b", 0, Some(right));
    world.entity_mut(right).insert(RigidBody3D::default());
    world.entity_mut(b).insert(RigidBody3D::default());
    assign_document_ids(&mut world);
    let fixed = FixedJoint3D { connected_body: binding(&world, b), ..Default::default() };
    let hinge = HingeJoint3D { connected_body: binding(&world, right), ..Default::default() };
    world.entity_mut(child).insert((fixed, hinge));
    let subtree = SceneSubtree::capture_selection(&mut world, &[child, b, a, a]).unwrap();
    assert_eq!(subtree.root_indices().collect::<Vec<_>>(), [2, 0]);
    let mut log = TransactionLog::default();
    let tx = paste(&subtree, None);
    let report = log.dry_run(&world, &tx);
    assert!(report.valid && report.spawns == 3);
    let (_, copy) = log.apply(&mut world, tx).unwrap();
    let check = |world: &World, copy: &[Entity], p: Entity, q: Entity| {
        assert_eq!(copy.len(), 3);
        for (&e, (parent, x)) in copy.iter().zip([(p, 2.0), (copy[0], 0.0), (q, 2.0)]) {
            assert_eq!(world.get::<ParentEntity>(e).unwrap().0, parent);
            assert_eq!(world.get::<LocalTransform>(e).unwrap().translation[0], x);
        }
        assert_eq!(world.get::<FixedJoint3D>(copy[1]).unwrap().connected_body, binding(world, copy[2]));
        assert_eq!(world.get::<HingeJoint3D>(copy[1]).unwrap().connected_body, binding(world, right));
    };
    check(&world, &copy, left, right);
    assert_eq!(log.undo_len(), 1);
    log.undo(&mut world).unwrap();
    assert!(copy.iter().all(|&e| world.get_entity(e).is_err()));
    log.redo(&mut world).unwrap();
    let redone: Vec<_> = crate::scene_preorder(&mut world).into_iter().filter(|e| ![left, right, a, child, b].contains(e)).collect();
    check(&world, &redone, left, right);
    let (_, pasted) = log.apply(&mut world, paste(&subtree, Some(left))).unwrap();
    check(&world, &pasted, left, left);
    assert_eq!(world.get::<FixedJoint3D>(child).unwrap().connected_body, binding(&world, b));
}

#[test]
fn clipboard_invalid_parent_or_partial_selection_never_spawns_half_a_copy() {
    let mut world = World::new();
    let parent = node(&mut world, "parent", 0, None);
    let a = node(&mut world, "a", 0, Some(parent));
    let b = node(&mut world, "b", 1, None);
    let transient = world.spawn((LocalTransform::IDENTITY, TransientSceneEntity)).id();
    assert!(SceneSubtree::capture_selection(&mut world, &[a, transient]).is_none());
    assert!(SceneSubtree::capture_selection(&mut world, &[]).is_none());
    let mut subtree = SceneSubtree::capture_selection(&mut world, &[a, b]).unwrap();
    world.despawn(parent);
    let existing = crate::scene_preorder(&mut world);
    let mut log = TransactionLog::default();
    for target in [None, Some(transient)] {
        let batch = paste(&subtree, target);
        assert!(!log.dry_run(&world, &batch).valid);
        assert!(log.apply(&mut world, batch).is_err());
        assert_eq!(crate::scene_preorder(&mut world), existing);
        assert_eq!(log.undo_len(), 0);
    }
    subtree.detach_scene();
    let (_, copies) = log.apply(&mut world, paste(&subtree, None)).unwrap();
    assert_eq!(copies.len(), 2);
    assert!(copies.iter().all(|&e| world.get::<ParentEntity>(e).is_none()));
}
