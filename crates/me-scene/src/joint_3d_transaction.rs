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

pub(crate) fn validate_configurable_joint_3d_change(
    before: Option<&SerializedConfigurableJoint3D>,
    next: &SerializedConfigurableJoint3D,
) -> Result<(), TxError> {
    let eq3 = |a: [f32; 3], b: [f32; 3]| a[0].to_bits() == b[0].to_bits() && a[1].to_bits() == b[1].to_bits() && a[2].to_bits() == b[2].to_bits();
    let eq_lin = |a: JointLinearLimit3D, b: JointLinearLimit3D| a.min.to_bits() == b.min.to_bits() && a.max.to_bits() == b.max.to_bits();
    let eq_ang = |a: JointAngularLimit3D, b: JointAngularLimit3D| a.min_deg.to_bits() == b.min_deg.to_bits() && a.max_deg.to_bits() == b.max_deg.to_bits();
    let eq_drive = |a: JointDrive3D, b: JointDrive3D| {
        a.stiffness.to_bits() == b.stiffness.to_bits()
            && a.damping.to_bits() == b.damping.to_bits()
            && a.max_force.to_bits() == b.max_force.to_bits()
    };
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

    if (before.is_none_or(|o| !eq3(o.local_anchor_a, next.local_anchor_a)) && !finite3(next.local_anchor_a))
        || (before.is_none_or(|o| !eq3(o.local_anchor_b, next.local_anchor_b)) && !finite3(next.local_anchor_b))
    {
        return Err(TxError::InvalidPhysics3DField("configurable joint anchor"));
    }
    let axis_a_check = before.is_none_or(|o| !eq3(o.local_axis_a, next.local_axis_a) || !eq3(o.local_secondary_axis_a, next.local_secondary_axis_a));
    if axis_a_check && !validate_configurable_axes(next.local_axis_a, next.local_secondary_axis_a) {
        return Err(TxError::InvalidPhysics3DField("configurable joint axes"));
    }
    let axis_b_check = match before {
        Some(o) => !eq3(o.local_axis_b, next.local_axis_b) || !eq3(o.local_secondary_axis_b, next.local_secondary_axis_b),
        None => !next.auto_configure_connected_anchor,
    };
    if axis_b_check && !validate_configurable_axes(next.local_axis_b, next.local_secondary_axis_b) {
        return Err(TxError::InvalidPhysics3DField("configurable joint axes"));
    }
    if (before.is_none_or(|o| !eq_lin(o.linear_limit_x, next.linear_limit_x)) && !valid_lin(next.linear_limit_x))
        || (before.is_none_or(|o| !eq_lin(o.linear_limit_y, next.linear_limit_y)) && !valid_lin(next.linear_limit_y))
        || (before.is_none_or(|o| !eq_lin(o.linear_limit_z, next.linear_limit_z)) && !valid_lin(next.linear_limit_z))
    {
        return Err(TxError::InvalidPhysics3DField("configurable linear limits"));
    }
    if (before.is_none_or(|o| !eq_ang(o.angular_limit_x, next.angular_limit_x)) && !valid_ang(next.angular_limit_x))
        || (before.is_none_or(|o| !eq_ang(o.angular_limit_y, next.angular_limit_y)) && !valid_ang(next.angular_limit_y))
        || (before.is_none_or(|o| !eq_ang(o.angular_limit_z, next.angular_limit_z)) && !valid_ang(next.angular_limit_z))
    {
        return Err(TxError::InvalidPhysics3DField("configurable angular limits"));
    }
    if (before.is_none_or(|o| !eq3(o.target_position, next.target_position)) && !finite3(next.target_position))
        || (before.is_none_or(|o| !eq3(o.target_velocity, next.target_velocity)) && !finite3(next.target_velocity))
        || (before.is_none_or(|o| !eq3(o.target_rotation_deg, next.target_rotation_deg)) && !finite3(next.target_rotation_deg))
        || (before.is_none_or(|o| !eq3(o.target_angular_velocity_deg, next.target_angular_velocity_deg)) && !finite3(next.target_angular_velocity_deg))
    {
        return Err(TxError::InvalidPhysics3DField("configurable target"));
    }
    if (before.is_none_or(|o| !eq_drive(o.x_drive, next.x_drive)) && !valid_drive(next.x_drive))
        || (before.is_none_or(|o| !eq_drive(o.y_drive, next.y_drive)) && !valid_drive(next.y_drive))
        || (before.is_none_or(|o| !eq_drive(o.z_drive, next.z_drive)) && !valid_drive(next.z_drive))
        || (before.is_none_or(|o| !eq_drive(o.angular_x_drive, next.angular_x_drive)) && !valid_drive(next.angular_x_drive))
        || (before.is_none_or(|o| !eq_drive(o.angular_y_drive, next.angular_y_drive)) && !valid_drive(next.angular_y_drive))
        || (before.is_none_or(|o| !eq_drive(o.angular_z_drive, next.angular_z_drive)) && !valid_drive(next.angular_z_drive))
    {
        return Err(TxError::InvalidPhysics3DField("configurable drive"));
    }
    if (before.is_none_or(|o| o.limit_stiffness.to_bits() != next.limit_stiffness.to_bits()) && !non_neg(next.limit_stiffness))
        || (before.is_none_or(|o| o.limit_damping.to_bits() != next.limit_damping.to_bits()) && !non_neg(next.limit_damping))
    {
        return Err(TxError::InvalidPhysics3DField("configurable limit softness"));
    }
    if (before.is_none_or(|o| o.break_force.to_bits() != next.break_force.to_bits()) && !non_neg(next.break_force))
        || (before.is_none_or(|o| o.break_torque.to_bits() != next.break_torque.to_bits()) && !non_neg(next.break_torque))
    {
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
            let before = world.get::<ConfigurableJoint3D>(owner).copied().map(SerializedConfigurableJoint3D::from);
            validate_configurable_joint_3d_change(before.as_ref(), &SerializedConfigurableJoint3D::from(joint))?;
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
