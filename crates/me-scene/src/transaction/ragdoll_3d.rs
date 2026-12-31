//! Transaction validation, apply, and rollback helpers for `Ragdoll3D`.

use super::{InverseOp, TxError, entity_from_bits};
use crate::{Ragdoll3D, RagdollRuntime3D};
use me_ecs::{Entity, World};

pub(super) fn changed(previous: Option<&Ragdoll3D>, next: Option<&Ragdoll3D>) -> Result<bool, TxError> {
    if previous == next { return Ok(false); }
    if next.is_some_and(|value| !value.is_valid()) {
        return Err(TxError::InvalidPhysics3DField("ragdoll_3d"));
    }
    Ok(true)
}

pub(super) fn apply(world: &mut World, bits: u64, next: Option<&Ragdoll3D>) -> Result<InverseOp, TxError> {
    let entity = entity_from_bits(bits)?;
    if !crate::format::authored_scene_entity(world, entity) {
        return Err(TxError::UnknownEntity(bits));
    }
    let previous = world.get::<Ragdoll3D>(entity).cloned();
    if !changed(previous.as_ref(), next)? {
        return Ok(InverseOp::Noop);
    }
    restore(world, entity, next.cloned());
    Ok(InverseOp::RestoreRagdoll3D(entity, previous))
}

pub(super) fn restore(world: &mut World, entity: Entity, value: Option<Ragdoll3D>) {
    if let Ok(mut owner) = world.get_entity_mut(entity) {
        if let Some(ragdoll) = value {
            owner.insert(ragdoll);
        } else {
            owner.remove::<(Ragdoll3D, RagdollRuntime3D)>();
        }
    }
}
