//! Transaction helpers for `DecalProjector`.

use super::component_op::{apply_component, restore_component, validate_if_changed};
use super::{InverseOp, TxError};
use me_ecs::{Entity, World};
use me_render::DecalProjector;

pub(super) fn changed(previous: Option<&DecalProjector>, next: Option<&DecalProjector>) -> Result<bool, TxError> {
    validate_if_changed(previous, next, DecalProjector::is_valid, TxError::InvalidDecalProjector)
}

pub(super) fn apply(world: &mut World, bits: u64, decal: Option<&DecalProjector>) -> Result<InverseOp, TxError> {
    apply_component(world, bits, decal, changed, restore, |e, p| InverseOp::RestoreDecalProjector(e, p.map(Box::new)))
}

pub(super) fn restore(world: &mut World, entity: Entity, decal: Option<DecalProjector>) {
    restore_component(world, entity, decal);
}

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
