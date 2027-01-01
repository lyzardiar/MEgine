//! Transaction helpers for `ReflectionProbe3D`.

use super::component_op::{apply_component, restore_component, validate_if_changed};
use super::{InverseOp, TxError};
use me_ecs::{Entity, World};
use me_render::ReflectionProbe3D;

pub(super) fn changed(previous: Option<&ReflectionProbe3D>, next: Option<&ReflectionProbe3D>) -> Result<bool, TxError> {
    validate_if_changed(previous, next, ReflectionProbe3D::is_valid, TxError::InvalidReflectionProbe)
}

pub(super) fn apply(world: &mut World, bits: u64, probe: Option<&ReflectionProbe3D>) -> Result<InverseOp, TxError> {
    apply_component(world, bits, probe, changed, restore, |e, p| InverseOp::RestoreReflectionProbe(e, p.map(Box::new)))
}

pub(super) fn restore(world: &mut World, entity: Entity, probe: Option<ReflectionProbe3D>) {
    restore_component(world, entity, probe);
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
