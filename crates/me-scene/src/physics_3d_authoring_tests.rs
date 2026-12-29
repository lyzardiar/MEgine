use super::*;
use super::super::{NOOP_TRANSACTION_ID, TransactionBatch, TransactionLog};
use me_physics::CompoundColliderPart3D;

fn batch(ops: Vec<SceneOp>) -> TransactionBatch { TransactionBatch { label: "3D physics authoring".into(), ops } }
fn spawn(world: &mut World) -> Entity { world.spawn((LocalTransform::IDENTITY, me_ecs::WorldTransform::IDENTITY)).id() }
fn body(entity: Entity, kind: BodyKind) -> SceneOp {
    SceneOp::SetRigidBody3D { entity_bits: entity.to_bits(), body: Some(RigidBody3D { kind, ..Default::default() }) }
}
fn collider(entity: Entity, is_sensor: bool) -> SceneOp {
    SceneOp::SetCollider3D { entity_bits: entity.to_bits(), collider: Some(Collider3D { is_sensor, collision_mask: 0x8021, ..Default::default() }) }
}
fn character(entity: Entity, controller: Option<CharacterController3D>) -> SceneOp {
    SceneOp::SetCharacterController3D { entity_bits: entity.to_bits(), controller }
}
fn geometry(entity: Entity, value: Option<ColliderGeometry3D>) -> SceneOp {
    SceneOp::SetColliderGeometry3D { entity_bits: entity.to_bits(), geometry: value.map(Box::new) }
}
fn tetrahedron(height: f32) -> ColliderGeometry3D {
    ColliderGeometry3D::ConvexHull { points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, height]] }
}
fn triangle(indices: [u32; 3]) -> ColliderGeometry3D {
    ColliderGeometry3D::TriMesh { vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], indices: vec![indices] }
}

#[test]
fn physics_3d_extended_author_replays_combined_components_after_entity_rebinding() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let entity = spawn(&mut world);
    let controller = CharacterController3D { step_height: 0.4, ..Default::default() };
    let hull = tetrahedron(1.0);
    let setup = batch(vec![body(entity, BodyKind::KinematicPosition), collider(entity, false),
        geometry(entity, Some(hull.clone())), character(entity, Some(controller)),
        SceneOp::SetSceneLayer { entity_bits: entity.to_bits(), layer: 7 }]);
    let report = log.dry_run(&world, &setup);
    assert!(report.valid && report.mutations == 5, "{report:?}");
    assert!(world.get::<CharacterController3D>(entity).is_none());
    assert!(world.get::<ColliderGeometry3D>(entity).is_none());
    log.apply(&mut world, setup).unwrap();
    assert_eq!(log.apply(&mut world, batch(vec![geometry(entity, Some(hull.clone())), character(entity, Some(controller))])).unwrap().0, NOOP_TRANSACTION_ID);

    let revised = CharacterController3D { slope_limit_degrees: 50.0, ..controller };
    let revised_hull = tetrahedron(2.0);
    log.apply(&mut world, batch(vec![geometry(entity, Some(revised_hull.clone())), character(entity, Some(revised))])).unwrap();
    log.apply(&mut world, batch(vec![SceneOp::Despawn { entity_bits: entity.to_bits() }])).unwrap();
    let restored = log.undo_with_remap(&mut world).unwrap().remapped[&entity.to_bits()];
    assert_ne!(restored, entity);
    let check = |world: &World, shape: &ColliderGeometry3D, controller: &CharacterController3D| {
        assert_eq!(world.get::<ColliderGeometry3D>(restored), Some(shape));
        assert_eq!(world.get::<CharacterController3D>(restored), Some(controller));
        assert_eq!(world.get::<SceneLayer>(restored).unwrap().0, 7);
        assert_eq!(world.get::<Collider3D>(restored).unwrap().collision_mask, 0x8021);
    };
    check(&world, &revised_hull, &revised);
    log.undo(&mut world).unwrap();
    check(&world, &hull, &controller);
    log.undo(&mut world).unwrap();
    assert!(world.get::<CharacterController3D>(restored).is_none());
    assert!(world.get::<ColliderGeometry3D>(restored).is_none());
    log.redo(&mut world).unwrap();
    check(&world, &hull, &controller);
    log.redo(&mut world).unwrap();
    check(&world, &revised_hull, &revised);
}

#[test]
fn physics_3d_extended_author_rejects_invalid_geometry_and_dependencies() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let entity = spawn(&mut world);
    let controller = Some(CharacterController3D::default());
    let bad_compound = ColliderGeometry3D::Compound { parts: vec![CompoundColliderPart3D {
        shape: ColliderShape3D::Ball { radius: 0.5 }, translation: [0.0; 3], rotation: [0.0; 4],
    }] };
    let cases = [
        vec![geometry(entity, Some(tetrahedron(1.0)))],
        vec![collider(entity, false), geometry(entity, Some(triangle([0, 0, 1])))],
        vec![collider(entity, false), geometry(entity, Some(triangle([0, 1, 3])))],
        vec![collider(entity, false), geometry(entity, Some(tetrahedron(0.0)))],
        vec![collider(entity, false), geometry(entity, Some(bad_compound))],
        vec![body(entity, BodyKind::Dynamic), collider(entity, false), geometry(entity, Some(triangle([0, 1, 2])))],
        vec![collider(entity, false), geometry(entity, Some(triangle([0, 1, 2]))), body(entity, BodyKind::Dynamic)],
        vec![body(entity, BodyKind::Fixed), collider(entity, false), character(entity, controller)],
        vec![body(entity, BodyKind::KinematicPosition), collider(entity, true), character(entity, controller)],
        vec![body(entity, BodyKind::KinematicPosition), collider(entity, false), geometry(entity, Some(triangle([0, 1, 2]))), character(entity, controller)],
    ];
    for (index, ops) in cases.into_iter().enumerate() {
        let batch = batch(ops);
        assert!(!log.dry_run(&world, &batch).valid, "dry run accepted case {index}");
        assert!(matches!(log.apply(&mut world, batch), Err(TxError::MissingCollider3D(_) | TxError::InvalidPhysics3DField(_))), "apply accepted case {index}");
        assert!(world.get::<RigidBody3D>(entity).is_none());
        assert!(world.get::<Collider3D>(entity).is_none());
        assert!(world.get::<ColliderGeometry3D>(entity).is_none());
        assert!(world.get::<CharacterController3D>(entity).is_none());
    }
    assert_eq!(log.undo_len(), 0);
}

#[test]
fn physics_3d_extended_author_rolls_back_follow_up_without_discarding_redo() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let entity = spawn(&mut world);
    let original = CharacterController3D::default();
    let hull = tetrahedron(1.0);
    log.apply(&mut world, batch(vec![body(entity, BodyKind::KinematicPosition), collider(entity, false),
        geometry(entity, Some(hull.clone())), character(entity, Some(original))])).unwrap();
    log.apply(&mut world, batch(vec![character(entity, None), geometry(entity, None)])).unwrap();
    log.undo(&mut world).unwrap();
    let history = (log.undo_labels(), log.redo_labels());
    let revised = CharacterController3D { step_height: 0.4, ..original };
    let revised_hull = tetrahedron(2.0);
    let result = log.apply_with_follow_up(&mut world, batch(vec![character(entity, Some(revised)), geometry(entity, Some(revised_hull.clone()))]), |world| {
        assert_eq!(world.get::<CharacterController3D>(entity), Some(&revised));
        assert_eq!(world.get::<ColliderGeometry3D>(entity), Some(&revised_hull));
        vec![character(entity, Some(CharacterController3D { skin_width: -0.5, ..revised }))]
    });
    assert!(matches!(result, Err(TxError::InvalidPhysics3DField(_))));
    assert_eq!(world.get::<CharacterController3D>(entity), Some(&original));
    assert_eq!(world.get::<ColliderGeometry3D>(entity), Some(&hull));
    assert_eq!((log.undo_labels(), log.redo_labels()), history);
    log.redo(&mut world).unwrap();
    assert!(world.get::<CharacterController3D>(entity).is_none());
    assert!(world.get::<ColliderGeometry3D>(entity).is_none());
}

#[test]
fn physics_3d_extended_author_protects_dependencies_and_repairs_dormant_components() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let entity = spawn(&mut world);
    let original = CharacterController3D::default();
    let hull = tetrahedron(1.0);
    let bits = entity.to_bits();
    let remove_collider = SceneOp::SetCollider3D { entity_bits: bits, collider: None };
    let remove_body = SceneOp::SetRigidBody3D { entity_bits: bits, body: None };
    let disable_collider = SceneOp::SetCollider3D { entity_bits: bits, collider: Some(Collider3D { enabled: false, ..Default::default() }) };
    log.apply(&mut world, batch(vec![body(entity, BodyKind::KinematicPosition), collider(entity, false),
        geometry(entity, Some(hull.clone())), character(entity, Some(original))])).unwrap();
    for op in [remove_collider.clone(), remove_body, disable_collider, body(entity, BodyKind::Fixed),
        collider(entity, true), geometry(entity, Some(triangle([0, 1, 2])))] {
        let edits = batch(vec![op]);
        assert!(!log.dry_run(&world, &edits).valid);
        assert!(log.apply(&mut world, edits).is_err());
    }
    assert_eq!(world.get::<CharacterController3D>(entity), Some(&original));
    assert_eq!(world.get::<ColliderGeometry3D>(entity), Some(&hull));

    let disabled = CharacterController3D { enabled: false, ..original };
    let remove = batch(vec![character(entity, Some(disabled)), geometry(entity, None), remove_collider]);
    assert!(log.dry_run(&world, &remove).valid);
    log.apply(&mut world, remove).unwrap();
    assert!(world.get::<Collider3D>(entity).is_none());
    assert!(world.get::<ColliderGeometry3D>(entity).is_none());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<CharacterController3D>(entity), Some(&original));
    assert_eq!(world.get::<ColliderGeometry3D>(entity), Some(&hull));
    assert!(world.get::<Collider3D>(entity).is_some());

    let dormant = spawn(&mut world);
    world.entity_mut(dormant).insert(original);
    let refined = CharacterController3D { step_height: 0.2, ..original };
    let repair = batch(vec![character(dormant, Some(refined)), body(dormant, BodyKind::KinematicPosition), collider(dormant, false)]);
    assert!(log.dry_run(&world, &repair).valid);
    log.apply(&mut world, repair).unwrap();
    assert_eq!(world.get::<CharacterController3D>(dormant), Some(&refined));
}
