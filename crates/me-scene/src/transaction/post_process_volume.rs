//! Transaction helpers for `PostProcessVolume3D`.

use super::component_op::{apply_component, restore_component, validate_if_changed};
use super::{InverseOp, TxError};
use crate::format::post_process_volume::is_valid_post_process_volume;
use me_ecs::{Entity, World};
use me_render::PostProcessVolume3D;

pub(super) fn changed(previous: Option<&PostProcessVolume3D>, next: Option<&PostProcessVolume3D>) -> Result<bool, TxError> {
    validate_if_changed(previous, next, is_valid_post_process_volume, TxError::InvalidPostProcessVolume3D)
}

pub(super) fn apply(world: &mut World, bits: u64, volume: Option<&PostProcessVolume3D>) -> Result<InverseOp, TxError> {
    apply_component(world, bits, volume, changed, restore, |e, p| InverseOp::RestorePostProcessVolume3D(e, p.map(Box::new)))
}

pub(super) fn restore(world: &mut World, entity: Entity, volume: Option<PostProcessVolume3D>) {
    restore_component(world, entity, volume);
}

#[cfg(test)]
mod tests {
    use super::super::{SceneOp, TransactionBatch, TransactionLog};
    use me_ecs::{LocalTransform, World, WorldTransform};
    use me_render::{PostProcessVolume3D, PostProcessVolumeShape};

    #[test]
    fn post_process_volume_transaction_supports_apply_undo_redo_and_validation() {
        let mut world = World::new();
        let mut log = TransactionLog::default();
        let e = world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
        let vol = PostProcessVolume3D {
            priority: 4,
            blend_distance: 3.5,
            shape: PostProcessVolumeShape::Sphere { radius: 8.0 },
            exposure_ev: Some(0.5),
            ..Default::default()
        };

        log.apply(&mut world, TransactionBatch {
            label: "Add Post-Process Volume".into(),
            ops: vec![SceneOp::SetPostProcessVolume3D {
                entity_bits: e.to_bits(),
                volume: Some(Box::new(vol)),
            }],
        }).expect("apply");
        assert_eq!(world.get::<PostProcessVolume3D>(e), Some(&vol));

        log.undo(&mut world).expect("undo");
        assert!(world.get::<PostProcessVolume3D>(e).is_none());

        log.redo(&mut world).expect("redo");
        assert_eq!(world.get::<PostProcessVolume3D>(e), Some(&vol));

        let invalid = PostProcessVolume3D { weight: 1.5, ..Default::default() };
        assert!(log.apply(&mut world, TransactionBatch {
            label: "Invalid Volume".into(),
            ops: vec![SceneOp::SetPostProcessVolume3D {
                entity_bits: e.to_bits(),
                volume: Some(Box::new(invalid)),
            }],
        }).is_err());
    }
}
