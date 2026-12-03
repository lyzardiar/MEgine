use super::*;
use crate::transaction::{SceneOp, TransactionBatch, TransactionLog};

fn op(entity: Entity, edit: TrailEdit) -> SceneOp { SceneOp::EditTrail2D { entity_bits: entity.to_bits(), edit } }

#[test]
fn trail_transactions_validate_and_restore_complete_component() {
    let mut world = World::new();
    let entity = world.spawn(LocalTransform::IDENTITY).id();
    let mut log = TransactionLog::new(16);
    let original = TrailRenderer2D { lifetime_seconds: 2.0, tail_color: [0.3, 0.2, 0.1, 0.5], order_in_layer: i32::MIN, ..Default::default() };
    let invalid = TrailRenderer2D { min_sample_distance: 10.0, ..original.clone() };
    let batch = |ops| TransactionBatch { label: "Trail test".into(), ops };

    let failed = batch(vec![op(entity, TrailEdit::Attach), op(entity, TrailEdit::Replace(Box::new(invalid)))]);
    assert!(!log.dry_run(&world, &failed).errors.is_empty());
    assert!(log.apply(&mut world, failed).is_err());
    assert!(world.get::<TrailRenderer2D>(entity).is_none());
    assert_eq!(log.undo_len(), 0);

    log.apply(&mut world, batch(vec![op(entity, TrailEdit::Attach)])).unwrap();
    log.apply(&mut world, batch(vec![op(entity, TrailEdit::Replace(Box::new(original.clone())))])).unwrap();
    log.apply(&mut world, batch(vec![op(entity, TrailEdit::Remove)])).unwrap();
    assert_eq!(log.undo_len(), 3);
    assert!(world.get::<TrailRenderer2D>(entity).is_none());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<TrailRenderer2D>(entity), Some(&original));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<TrailRenderer2D>(entity), Some(&TrailRenderer2D::default()));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<TrailRenderer2D>(entity), Some(&original));

    log.apply(&mut world, batch(vec![SceneOp::Despawn { entity_bits: entity.to_bits() }])).unwrap();
    let (_, restored) = log.undo_with_restored(&mut world).unwrap();
    let restored = restored[0];
    assert_eq!(world.get::<TrailRenderer2D>(restored), Some(&original));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<TrailRenderer2D>(restored), Some(&TrailRenderer2D::default()));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<TrailRenderer2D>(restored), Some(&original));
}

#[test]
fn trail_runtime_edits_preserve_author_history() {
    let mut world = World::new();
    let entity = world.spawn(LocalTransform::IDENTITY).id();
    let mut log = TransactionLog::new(16);
    log.apply(&mut world, TransactionBatch { label: "Attach".into(), ops: vec![op(entity, TrailEdit::Attach)] }).unwrap();

    let runtime = TrailRenderer2D { head_width: 4.0, enabled: false, ..Default::default() };
    TrailEdit::Replace(Box::new(runtime.clone())).apply_runtime(&mut world, entity).unwrap();
    assert_eq!(world.get::<TrailRenderer2D>(entity), Some(&runtime));
    assert_eq!((log.undo_len(), log.redo_len()), (1, 0));

    TrailEdit::Remove.apply_runtime(&mut world, entity).unwrap();
    assert!(world.get::<TrailRenderer2D>(entity).is_none());
    assert_eq!((log.undo_len(), log.redo_len()), (1, 0));
}
