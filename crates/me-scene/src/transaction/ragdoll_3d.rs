//! Transaction validation, apply, and rollback helpers for `Ragdoll3D`.

use super::component_op::{apply_component, restore_component, validate_if_changed};
use super::{InverseOp, TxError};
use crate::{Ragdoll3D, RagdollRuntime3D};
use me_ecs::{Entity, World};

pub(super) fn changed(previous: Option<&Ragdoll3D>, next: Option<&Ragdoll3D>) -> Result<bool, TxError> {
    validate_if_changed(previous, next, Ragdoll3D::is_valid, TxError::InvalidPhysics3DField("ragdoll_3d"))
}

pub(super) fn apply(world: &mut World, bits: u64, next: Option<&Ragdoll3D>) -> Result<InverseOp, TxError> {
    apply_component(world, bits, next, changed, restore, InverseOp::RestoreRagdoll3D)
}

pub(super) fn restore(world: &mut World, entity: Entity, value: Option<Ragdoll3D>) {
    if value.is_some() {
        restore_component(world, entity, value);
    } else if let Ok(mut owner) = world.get_entity_mut(entity) {
        owner.remove::<(Ragdoll3D, RagdollRuntime3D)>();
    }
}
