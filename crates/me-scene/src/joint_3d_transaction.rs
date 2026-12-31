//! Authoring edits and inverses for 3D joints.

use super::{InverseOp, SceneOp, TxError, rebind_entity};
use crate::{joint_bindings, record_keys::scene_record_id};
use bevy_ecs::prelude::*;
use me_ecs::LocalTransform;
use me_physics::{
    ConfigurableJoint3D, DistanceJoint3D, FixedJoint3D, HingeJoint3D, JointAngularLimit3D,
    JointDrive3D, JointLinearLimit3D, PrismaticJoint3D, RigidBody3D, RuntimeBodyBinding,
    SerializedConfigurableJoint3D, SpringJoint3D, validate_configurable_axes,
};
use std::collections::HashMap;

/// Replace the selected joint component. `None` removes that joint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Joint3DEdit {
    Fixed(Option<FixedJoint3D>),
    Hinge(Option<HingeJoint3D>),
    Distance(Option<DistanceJoint3D>),
    Spring(Option<SpringJoint3D>),
    Prismatic(Option<PrismaticJoint3D>),
    Configurable(Option<ConfigurableJoint3D>),
}

pub(crate) fn validate_configurable_joint_3d(j: &SerializedConfigurableJoint3D) -> Result<(), TxError> {
    let finite3 = |v: [f32; 3]| v.into_iter().all(f32::is_finite);
    let non_neg = |v: f32| v.is_finite() && v >= 0.0;
    let valid_lin = |l: JointLinearLimit3D| l.min.is_finite() && l.max.is_finite() && l.min <= l.max;
    let valid_ang = |l: JointAngularLimit3D| {
        l.min_deg.is_finite()
            && l.max_deg.is_finite()
            && (-180.0..=180.0).contains(&l.min_deg)
            && (-180.0..=180.0).contains(&l.max_deg)
            && l.min_deg <= l.max_deg
    };
    let valid_drive = |d: JointDrive3D| non_neg(d.stiffness) && non_neg(d.damping) && non_neg(d.max_force);
    if !finite3(j.local_anchor_a) || !finite3(j.local_anchor_b) {
        return Err(TxError::InvalidPhysics3DField("configurable joint anchor"));
    }
    if !validate_configurable_axes(j.local_axis_a, j.local_secondary_axis_a)
        || !validate_configurable_axes(j.local_axis_b, j.local_secondary_axis_b)
    {
        return Err(TxError::InvalidPhysics3DField("configurable joint axes"));
    }
    if !valid_lin(j.linear_limit_x) || !valid_lin(j.linear_limit_y) || !valid_lin(j.linear_limit_z) {
        return Err(TxError::InvalidPhysics3DField("configurable linear limits"));
    }
    if !valid_ang(j.angular_limit_x) || !valid_ang(j.angular_limit_y) || !valid_ang(j.angular_limit_z) {
        return Err(TxError::InvalidPhysics3DField("configurable angular limits"));
    }
    if !finite3(j.target_position)
        || !finite3(j.target_velocity)
        || !finite3(j.target_rotation_deg)
        || !finite3(j.target_angular_velocity_deg)
    {
        return Err(TxError::InvalidPhysics3DField("configurable target"));
    }
    if !valid_drive(j.x_drive)
        || !valid_drive(j.y_drive)
        || !valid_drive(j.z_drive)
        || !valid_drive(j.angular_x_drive)
        || !valid_drive(j.angular_y_drive)
        || !valid_drive(j.angular_z_drive)
    {
        return Err(TxError::InvalidPhysics3DField("configurable drive"));
    }
    if !non_neg(j.limit_stiffness) || !non_neg(j.limit_damping) {
        return Err(TxError::InvalidPhysics3DField("configurable limit softness"));
    }
    if !non_neg(j.break_force) || !non_neg(j.break_torque) {
        return Err(TxError::InvalidPhysics3DField("configurable break threshold"));
    }
    Ok(())
}

impl Joint3DEdit {
    fn binding(&mut self) -> Option<&mut RuntimeBodyBinding> {
        match self {
            Self::Fixed(Some(joint)) => Some(&mut joint.connected_body),
            Self::Hinge(Some(joint)) => Some(&mut joint.connected_body),
            Self::Distance(Some(joint)) => Some(&mut joint.connected_body),
            Self::Spring(Some(joint)) => Some(&mut joint.connected_body),
            Self::Prismatic(Some(joint)) => Some(&mut joint.connected_body),
            Self::Configurable(Some(joint)) => Some(&mut joint.connected_body),
            _ => None,
        }
    }

    fn present(self) -> bool {
        matches!(
            self,
            Self::Fixed(Some(_))
                | Self::Hinge(Some(_))
                | Self::Distance(Some(_))
                | Self::Spring(Some(_))
                | Self::Prismatic(Some(_))
                | Self::Configurable(Some(_))
        )
    }

    pub(super) fn validate(mut self, world: &World, owner: Entity) -> Result<(), TxError> {
        if world.get_entity(owner).is_err() { return Err(TxError::UnknownEntity(owner.to_bits())); }
        if let Some(&mut RuntimeBodyBinding::Entity { entity, stable_id }) = self.binding()
            && (entity == owner || world.get::<LocalTransform>(entity).is_none() && scene_record_id(world, owner) == Some(stable_id))
        {
            return Err(TxError::InvalidJointSelfConnection);
        }
        if let Self::Configurable(Some(joint)) = self {
            validate_configurable_joint_3d(&SerializedConfigurableJoint3D::from(joint))?;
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
            Self::Distance(Some(value)) => { owner.insert(value); }
            Self::Distance(None) => { owner.remove::<DistanceJoint3D>(); }
            Self::Spring(Some(value)) => { owner.insert(value); }
            Self::Spring(None) => { owner.remove::<SpringJoint3D>(); }
            Self::Prismatic(Some(value)) => { owner.insert(value); }
            Self::Prismatic(None) => { owner.remove::<PrismaticJoint3D>(); }
            Self::Configurable(Some(value)) => { owner.insert(value); }
            Self::Configurable(None) => { owner.remove::<ConfigurableJoint3D>(); }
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
        Joint3DEdit::Distance(_) => Joint3DEdit::Distance(world.get::<DistanceJoint3D>(owner).copied()),
        Joint3DEdit::Spring(_) => Joint3DEdit::Spring(world.get::<SpringJoint3D>(owner).copied()),
        Joint3DEdit::Prismatic(_) => Joint3DEdit::Prismatic(world.get::<PrismaticJoint3D>(owner).copied()),
        Joint3DEdit::Configurable(_) => Joint3DEdit::Configurable(world.get::<ConfigurableJoint3D>(owner).copied()),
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
