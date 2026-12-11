use super::*;
use crate::{RectTransform, SceneName, TransactionBatch, TransactionLog, transaction::NOOP_TRANSACTION_ID};
use me_base::spline_shape_2d::{SplineShapeError, prepare_spline_shape_2d};

fn batch(ops: Vec<SceneOp>) -> TransactionBatch { TransactionBatch { label: "Sprite Shape test".into(), ops } }

fn update(entity: Entity, shape: SpriteShape2D) -> SceneOp {
    SceneOp::UpdateSpriteShape2D { entity_bits: entity.to_bits(), shape: Box::new(shape) }
}

#[test]
fn sprite_shape_batch_checks_numbers_before_any_scene_write() {
    let mut world = World::new();
    let mut log = TransactionLog::new(16);
    let entity = world.spawn(LocalTransform::IDENTITY).id();
    let other = world.spawn(LocalTransform::IDENTITY).id();
    let add = SceneOp::AddSpriteShape2D { entity_bits: entity.to_bits() };
    let invalid = SpriteShape2D { fill_pixels_per_unit_scale: f32::NAN, ..Default::default() };
    let failed = batch(vec![SceneOp::Despawn { entity_bits: other.to_bits() }, add.clone(), update(entity, invalid)]);
    assert!(!log.dry_run(&world, &failed).valid);
    assert!(matches!(log.apply(&mut world, failed), Err(TxError::InvalidSpriteShape2D(SplineShapeError::NonFiniteValue(_)))));
    assert!(world.get_entity(other).is_ok());
    assert!(world.get::<SpriteShape2D>(entity).is_none());
    assert_eq!((log.undo_len(), log.redo_len()), (0, 0));

    world.entity_mut(entity).insert(RectTransform::default());
    assert!(!log.dry_run(&world, &batch(vec![add.clone()])).valid);
    assert!(matches!(log.apply(&mut world, batch(vec![add.clone()])), Err(TxError::SpriteShapeOnRectTransform(_))));
    world.entity_mut(entity).remove::<RectTransform>();
    let default = SpriteShape2D::default();
    let changed = SpriteShape2D { edge_width: 0.75, ..default.clone() };
    let staged = batch(vec![add.clone(), update(entity, changed.clone())]);
    let preview = log.dry_run(&world, &staged);
    assert!(preview.valid, "{:?}", preview.errors);
    assert_eq!(preview.mutations, 2);
    log.apply(&mut world, staged).unwrap();
    assert_eq!(world.get::<SpriteShape2D>(entity), Some(&changed));
    assert!(matches!(log.apply(&mut world, batch(vec![add])), Err(TxError::SpriteShapeAlreadyAttached(_))));

    let remove = SceneOp::RemoveSpriteShape2D { entity_bits: entity.to_bits() };
    log.apply(&mut world, batch(vec![remove])).unwrap();
    assert!(world.get::<SpriteShape2D>(entity).is_none());
    log.undo(&mut world).unwrap();
    for no_op in [batch(vec![]), batch(vec![update(entity, changed.clone())])] {
        let preview = log.dry_run(&world, &no_op);
        assert!(preview.valid);
        assert_eq!(preview.mutations, 0);
        assert_eq!(log.apply(&mut world, no_op).unwrap().0, NOOP_TRANSACTION_ID);
    }
    assert_eq!((log.undo_len(), log.redo_len()), (1, 1));
    log.redo(&mut world).unwrap();
    assert!(world.get::<SpriteShape2D>(entity).is_none());
}

#[test]
fn sprite_shape_topology_states_can_undo_and_redo() {
    let mut world = World::new();
    let mut log = TransactionLog::new(16);
    let spawn = SceneOp::SpawnSpriteShape2D { local: LocalTransform::IDENTITY, sibling_index: 0 };
    let (_, spawned) = log.apply(&mut world, batch(vec![spawn])).unwrap();
    let entity = spawned[0];
    let default = SpriteShape2D::default();
    assert_eq!(world.get::<SceneName>(entity).unwrap().0, "Sprite Shape");
    assert_eq!(world.get::<SpriteShape2D>(entity), Some(&default));

    let mut crossing = default.clone();
    crossing.control_points.swap(1, 2);
    let mut collinear = default.clone();
    collinear.control_points.truncate(3);
    for (point, x) in collinear.control_points.iter_mut().zip([-1.0, 0.0, 1.0]) { point.position = [x, 0.0]; }
    for shape in [&crossing, &collinear] {
        assert!(prepare_spline_shape_2d(&shape.control_points, shape.spline_params()).is_err());
        let edit = batch(vec![update(entity, shape.clone())]);
        assert!(log.dry_run(&world, &edit).valid);
        log.apply(&mut world, edit).unwrap();
        assert_eq!(world.get::<SpriteShape2D>(entity), Some(shape));
    }
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<SpriteShape2D>(entity), Some(&crossing));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<SpriteShape2D>(entity), Some(&default));
    log.undo(&mut world).unwrap();
    assert!(world.get_entity(entity).is_err());
    log.redo(&mut world).unwrap();
    let restored = world.query_filtered::<Entity, bevy_ecs::query::With<SpriteShape2D>>().single(&world).unwrap();
    assert_ne!(entity, restored);
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<SpriteShape2D>(restored), Some(&crossing));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<SpriteShape2D>(restored), Some(&collinear));
}

#[test]
fn sprite_shape_deleted_entity_rebinds_history() {
    let mut world = World::new();
    let mut log = TransactionLog::new(16);
    let default = SpriteShape2D::default();
    let entity = world.spawn((LocalTransform::IDENTITY, default.clone())).id();
    let mut changed = default.clone();
    changed.control_points[0].position = [-2.0, -1.0];
    log.apply(&mut world, batch(vec![update(entity, changed.clone())])).unwrap();
    log.apply(&mut world, batch(vec![SceneOp::Despawn { entity_bits: entity.to_bits() }])).unwrap();
    let (_, restored) = log.undo_with_restored(&mut world).unwrap();
    let restored = restored[0];
    assert_ne!(entity, restored);
    assert_eq!(world.get::<SpriteShape2D>(restored), Some(&changed));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<SpriteShape2D>(restored), Some(&default));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<SpriteShape2D>(restored), Some(&changed));
    log.redo(&mut world).unwrap();
    assert!(world.get_entity(restored).is_err());
}

#[test]
fn sprite_shape_scene_snapshot_rebinds_both_stacks() {
    let mut world = World::new();
    let mut log = TransactionLog::new(16);
    let default = SpriteShape2D::default();
    let entity = world.spawn((LocalTransform::IDENTITY, default.clone())).id();
    let changed = SpriteShape2D { edge_width: 0.5, ..default.clone() };
    log.apply(&mut world, batch(vec![update(entity, changed.clone())])).unwrap();
    log.apply(&mut world, batch(vec![SceneOp::RemoveSpriteShape2D { entity_bits: entity.to_bits() }])).unwrap();
    log.undo(&mut world).unwrap();

    let snapshot = crate::format::capture_scene_snapshot(&mut world, "Sprite Shape test");
    world.entity_mut(entity).remove::<SpriteShape2D>();
    let map = crate::format::restore_scene_snapshot(&mut world, &snapshot);
    let restored = map[&entity.to_bits()];
    assert_ne!(entity, restored);
    log.rebind_scene_entities(&map);
    assert_eq!(world.get::<SpriteShape2D>(restored), Some(&changed));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<SpriteShape2D>(restored), Some(&default));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<SpriteShape2D>(restored), Some(&changed));
    log.redo(&mut world).unwrap();
    assert!(world.get::<SpriteShape2D>(restored).is_none());
}
