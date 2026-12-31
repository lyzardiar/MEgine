//! Transaction helpers for `DecalProjector`.

use super::{InverseOp, TxError, entity_from_bits};
use me_ecs::{Entity, World};
use me_render::DecalProjector;

pub(super) fn changed(previous: Option<&DecalProjector>, next: Option<&DecalProjector>) -> Result<bool, TxError> {
    if previous == next { return Ok(false); }
    if next.is_some_and(|value| !value.is_valid()) {
        return Err(TxError::InvalidDecalProjector);
    }
    Ok(true)
}

pub(super) fn apply(world: &mut World, bits: u64, decal: Option<&DecalProjector>) -> Result<InverseOp, TxError> {
    let entity = entity_from_bits(bits)?;
    if !crate::format::authored_scene_entity(world, entity) {
        return Err(TxError::UnknownEntity(bits));
    }
    let previous = world.get::<DecalProjector>(entity);
    if !changed(previous, decal)? { return Ok(InverseOp::Noop); }
    let previous = previous.cloned().map(Box::new);
    restore(world, entity, decal.cloned());
    Ok(InverseOp::RestoreDecalProjector(entity, previous))
}

pub(super) fn restore(world: &mut World, entity: Entity, decal: Option<DecalProjector>) {
    if let Ok(mut owner) = world.get_entity_mut(entity) {
        if let Some(decal) = decal { owner.insert(decal); } else { owner.remove::<DecalProjector>(); }
    }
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
