//! Transaction helpers for `ReflectionProbe3D`.

use super::{InverseOp, TxError, entity_from_bits};
use me_ecs::{Entity, World};
use me_render::ReflectionProbe3D;

pub(super) fn changed(previous: Option<&ReflectionProbe3D>, next: Option<&ReflectionProbe3D>) -> Result<bool, TxError> {
    if previous == next { return Ok(false); }
    if next.is_some_and(|value| !value.is_valid()) {
        return Err(TxError::InvalidReflectionProbe);
    }
    Ok(true)
}

pub(super) fn apply(world: &mut World, bits: u64, probe: Option<&ReflectionProbe3D>) -> Result<InverseOp, TxError> {
    let entity = entity_from_bits(bits)?;
    if !crate::format::authored_scene_entity(world, entity) {
        return Err(TxError::UnknownEntity(bits));
    }
    let previous = world.get::<ReflectionProbe3D>(entity);
    if !changed(previous, probe)? { return Ok(InverseOp::Noop); }
    let previous = previous.copied().map(Box::new);
    restore(world, entity, probe.copied());
    Ok(InverseOp::RestoreReflectionProbe(entity, previous))
}

pub(super) fn restore(world: &mut World, entity: Entity, probe: Option<ReflectionProbe3D>) {
    if let Ok(mut owner) = world.get_entity_mut(entity) {
        if let Some(probe) = probe { owner.insert(probe); } else { owner.remove::<ReflectionProbe3D>(); }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{SceneOp, TransactionBatch, TransactionLog};
    use me_ecs::{LocalTransform, World, WorldTransform};
    use me_render::{ReflectionProbe3D, ReflectionProbeMode, ReflectionProbeRefreshMode, ReflectionProbeTimeSlicing};

    #[test]
    fn reflection_probe_transaction_supports_apply_undo_redo_and_validation() {
        let mut world = World::new();
        let mut log = TransactionLog::default();
        let e = world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
        let probe = ReflectionProbe3D {
            enabled: true,
            mode: ReflectionProbeMode::Realtime,
            refresh_mode: ReflectionProbeRefreshMode::ViaScripting,
            time_slicing: ReflectionProbeTimeSlicing::IndividualFaces,
            resolution: 128,
            radius: 18.0,
            box_projection: true,
            box_size: [12.0, 6.0, 14.0],
            blend_distance: 2.0,
            importance: 5,
            near_clip: 0.2,
            far_clip: 180.0,
            slot: 2,
        };

        log.apply(&mut world, TransactionBatch {
            label: "Add Reflection Probe".into(),
            ops: vec![SceneOp::SetReflectionProbe { entity_bits: e.to_bits(), probe: Some(Box::new(probe)) }],
        }).expect("apply");
        assert_eq!(world.get::<ReflectionProbe3D>(e), Some(&probe));

        log.undo(&mut world).expect("undo");
        assert!(world.get::<ReflectionProbe3D>(e).is_none());

        log.redo(&mut world).expect("redo");
        assert_eq!(world.get::<ReflectionProbe3D>(e), Some(&probe));

        let invalid = ReflectionProbe3D { resolution: 48, ..probe };
        assert!(log.apply(&mut world, TransactionBatch {
            label: "Invalid Reflection Probe".into(),
            ops: vec![SceneOp::SetReflectionProbe { entity_bits: e.to_bits(), probe: Some(Box::new(invalid)) }],
        }).is_err());
    }
}
