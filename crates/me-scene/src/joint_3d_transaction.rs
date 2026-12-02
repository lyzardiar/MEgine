//! Authoring edits and inverses for fixed and hinge joints.

use super::{InverseOp, SceneOp, TxError, rebind_entity};
use crate::{joint_bindings, record_keys::scene_record_id};
use bevy_ecs::prelude::*;
use me_ecs::LocalTransform;
use me_physics::{FixedJoint3D, HingeJoint3D, RigidBody3D, RuntimeBodyBinding};
use std::collections::HashMap;

/// Replace the selected joint component. `None` removes that joint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Joint3DEdit {
    Fixed(Option<FixedJoint3D>),
    Hinge(Option<HingeJoint3D>),
}

impl Joint3DEdit {
    fn binding(&mut self) -> Option<&mut RuntimeBodyBinding> {
        match self {
            Self::Fixed(Some(joint)) => Some(&mut joint.connected_body),
            Self::Hinge(Some(joint)) => Some(&mut joint.connected_body),
            _ => None,
        }
    }

    fn present(self) -> bool { matches!(self, Self::Fixed(Some(_)) | Self::Hinge(Some(_))) }

    pub(super) fn validate(mut self, world: &World, owner: Entity) -> Result<(), TxError> {
        if world.get_entity(owner).is_err() { return Err(TxError::UnknownEntity(owner.to_bits())); }
        if let Some(&mut RuntimeBodyBinding::Entity { entity, stable_id }) = self.binding()
            && (entity == owner || world.get::<LocalTransform>(entity).is_none() && scene_record_id(world, owner) == Some(stable_id))
        {
            return Err(TxError::InvalidJointSelfConnection);
        }
        Ok(())
    }

    pub(super) fn rebind(&mut self, handles: &HashMap<u64, Entity>, ids: &HashMap<u64, Entity>) {
        if let Some(binding) = self.binding() { joint_bindings::rebind(binding, handles, ids); }
    }

    fn resolve(&mut self, world: &mut World) {
        if let Some(binding) = self.binding() { *binding = joint_bindings::resolve_live_binding(world, *binding); }
    }

    fn set(self, owner: &mut EntityWorldMut<'_>) {
        match self {
            Self::Fixed(Some(value)) => { owner.insert(value); }
            Self::Fixed(None) => { owner.remove::<FixedJoint3D>(); }
            Self::Hinge(Some(value)) => { owner.insert(value); }
            Self::Hinge(None) => { owner.remove::<HingeJoint3D>(); }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Joint3DBefore {
    owner: Entity,
    joint: Joint3DEdit,
    had_body: bool,
}

impl Joint3DBefore {
    pub(super) fn restore(mut self, world: &mut World) {
        self.joint.resolve(world);
        if let Ok(mut owner) = world.get_entity_mut(self.owner) {
            self.joint.set(&mut owner);
            if !self.had_body { owner.remove::<RigidBody3D>(); }
        }
    }

    pub(super) fn rebind(&mut self, handles: &HashMap<u64, Entity>, ids: &HashMap<u64, Entity>) {
        rebind_entity(handles, &mut self.owner);
        self.joint.rebind(handles, ids);
    }
}

pub(super) fn apply(world: &mut World, owner: Entity, mut edit: Joint3DEdit) -> Result<InverseOp, TxError> {
    edit.validate(world, owner)?;
    edit.resolve(world);
    let previous = match edit {
        Joint3DEdit::Fixed(_) => Joint3DEdit::Fixed(world.get::<FixedJoint3D>(owner).copied()),
        Joint3DEdit::Hinge(_) => Joint3DEdit::Hinge(world.get::<HingeJoint3D>(owner).copied()),
    };
    let had_body = world.get::<RigidBody3D>(owner).is_some();
    if previous == edit && (!edit.present() || had_body) { return Ok(InverseOp::Noop); }
    let mut entity = world.entity_mut(owner);
    if edit.present() && !had_body { entity.insert(RigidBody3D::default()); }
    edit.set(&mut entity);
    Ok(InverseOp::RestoreJoint3D(Joint3DBefore { owner, joint: previous, had_body }))
}

pub(super) fn assign_target_ids(world: &mut World, ops: &[SceneOp]) {
    let owners: Vec<_> = ops.iter().filter_map(|op| match op {
        SceneOp::EditJoint3D { entity_bits, edit } if edit.present() => Some(Entity::from_bits(*entity_bits)),
        _ => None,
    }).collect();
    joint_bindings::assign_joint_target_ids(world, &owners);
}
