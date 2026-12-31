//! Transaction helpers for `PostProcessVolume3D`.

use super::{InverseOp, TxError, entity_from_bits};
use crate::format::post_process_volume::is_valid_post_process_volume;
use me_ecs::{Entity, World};
use me_render::PostProcessVolume3D;

pub(super) fn changed(
    previous: Option<&PostProcessVolume3D>,
    next: Option<&PostProcessVolume3D>,
) -> Result<bool, TxError> {
    if previous == next {
        return Ok(false);
    }
    if next.is_some_and(|value| !is_valid_post_process_volume(value)) {
        return Err(TxError::InvalidPostProcessVolume3D);
    }
    Ok(true)
}

pub(super) fn apply(
    world: &mut World,
    bits: u64,
    volume: Option<&PostProcessVolume3D>,
) -> Result<InverseOp, TxError> {
    let entity = entity_from_bits(bits)?;
    if !crate::format::authored_scene_entity(world, entity) {
        return Err(TxError::UnknownEntity(bits));
    }
    let previous = world.get::<PostProcessVolume3D>(entity);
    if !changed(previous, volume)? {
        return Ok(InverseOp::Noop);
    }
    let previous = previous.copied().map(Box::new);
    restore(world, entity, volume.copied());
    Ok(InverseOp::RestorePostProcessVolume3D(entity, previous))
}

pub(super) fn restore(world: &mut World, entity: Entity, volume: Option<PostProcessVolume3D>) {
    if let Ok(mut owner) = world.get_entity_mut(entity) {
        if let Some(volume) = volume {
            owner.insert(volume);
        } else {
            owner.remove::<PostProcessVolume3D>();
        }
    }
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
