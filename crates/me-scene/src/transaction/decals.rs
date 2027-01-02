//! Transaction helpers for `DecalProjector`.

use super::component_op::simple_component_tx;
use super::{InverseOp, TxError};
use me_ecs::{Entity, World};
use me_render::DecalProjector;

simple_component_tx!(changed_boxed changed, apply, restore, DecalProjector, RestoreDecalProjector, TxError::InvalidDecalProjector, DecalProjector::is_valid);

#[cfg(test)]
mod tests {
    use super::super::{SceneOp, TransactionBatch, TransactionLog};
    use me_ecs::{LocalTransform, World, WorldTransform};
    use me_render::DecalProjector;

    #[test]
    fn decal_projector_transaction_supports_apply_undo_redo_and_validation() {
        let mut world = World::new();
        let mut log = TransactionLog::default();
        let e = world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
        let decal = DecalProjector { sort_order: 3, opacity: 0.6, ..Default::default() };

        log.apply(&mut world, TransactionBatch {
            label: "Add Decal".into(),
            ops: vec![SceneOp::SetDecalProjector { entity_bits: e.to_bits(), decal: Some(Box::new(decal.clone())) }],
        }).expect("apply");
        assert_eq!(world.get::<DecalProjector>(e), Some(&decal));

        log.undo(&mut world).expect("undo");
        assert!(world.get::<DecalProjector>(e).is_none());

        log.redo(&mut world).expect("redo");
        assert_eq!(world.get::<DecalProjector>(e), Some(&decal));

        let invalid = DecalProjector { size: [0.0, 1.0, 1.0], ..Default::default() };
        assert!(log.apply(&mut world, TransactionBatch {
            label: "Invalid Decal".into(),
            ops: vec![SceneOp::SetDecalProjector { entity_bits: e.to_bits(), decal: Some(Box::new(invalid)) }],
        }).is_err());
    }
}
