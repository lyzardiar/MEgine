//! Transaction helpers for `PostProcessVolume3D`.

use super::component_op::simple_component_tx;
use super::{InverseOp, TxError};
use crate::format::post_process_volume::is_valid_post_process_volume;
use me_ecs::{Entity, World};
use me_render::PostProcessVolume3D;

simple_component_tx!(changed_boxed changed, apply, restore, PostProcessVolume3D, RestorePostProcessVolume3D, TxError::InvalidPostProcessVolume3D, is_valid_post_process_volume);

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
