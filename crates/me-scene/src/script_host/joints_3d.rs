//! The script host reads the live solver and writes only authored component values.

use bevy_ecs::prelude::*;
use me_ecs::LocalTransform;
use me_physics::{FixedJoint3D, HingeJoint3D, PhysicsWorld3D, RuntimeBodyBinding};
use me_script::{ScriptFixedJoint3D, ScriptHingeJoint3D, ScriptJoint3DCommand, ScriptJoint3DState};

pub(super) fn connected_entity(world: &World, binding: RuntimeBodyBinding) -> Option<Entity> {
    match binding {
        RuntimeBodyBinding::Entity { entity, .. } if world.get_entity(entity).is_ok() => Some(entity),
        _ => None,
    }
}

pub(super) fn fixed(world: &World, entity: Entity) -> Option<ScriptFixedJoint3D> {
    let joint = world.get::<FixedJoint3D>(entity)?;
    let is_active = world.get_resource::<PhysicsWorld3D>().is_some_and(|physics| physics.fixed_joint_handle(entity).is_some());
    Some(ScriptFixedJoint3D {
        joint: ScriptJoint3DState { enabled: joint.enabled, connected_entity: connected_entity(world, joint.connected_body),
            collide_connected: joint.collide_connected, auto_configure: joint.auto_configure_connected_anchor,
            local_anchor_a: joint.local_anchor_a, local_anchor_b: joint.local_anchor_b, is_active },
        reference_rotation: joint.reference_rotation,
    })
}

pub(super) fn hinge(world: &World, entity: Entity) -> Option<ScriptHingeJoint3D> {
    let joint = world.get::<HingeJoint3D>(entity)?;
    let physics = world.get_resource::<PhysicsWorld3D>();
    Some(ScriptHingeJoint3D {
        joint: ScriptJoint3DState { enabled: joint.enabled, connected_entity: connected_entity(world, joint.connected_body),
            collide_connected: joint.collide_connected, auto_configure: joint.auto_configure_connected_anchor,
            local_anchor_a: joint.local_anchor_a, local_anchor_b: joint.local_anchor_b,
            is_active: physics.is_some_and(|physics| physics.hinge_joint_handle(entity).is_some()) },
        local_axis_a: joint.local_axis_a, local_axis_b: joint.local_axis_b, reference_angle_deg: joint.reference_angle_deg,
        use_limits: joint.use_limits, min_angle_deg: joint.limits.min_angle_deg, max_angle_deg: joint.limits.max_angle_deg,
        use_motor: joint.use_motor, motor_speed_deg: joint.motor.target_speed_deg, max_torque: joint.motor.max_torque,
        current_angle_deg: physics.and_then(|physics| physics.hinge_angle_deg(entity)),
        current_speed_deg: physics.and_then(|physics| physics.hinge_angular_speed_deg(entity)),
    })
}

pub(super) fn binding(world: &mut World, owner: Entity, target: Option<(Entity, u64)>) -> Option<RuntimeBodyBinding> {
    let Some((entity, _)) = target else { return Some(RuntimeBodyBinding::Unassigned); };
    if entity == owner || world.get::<LocalTransform>(entity).is_none() || !crate::format::authored_scene_entity(world, entity) {
        return None;
    }
    #[cfg(not(target_arch = "wasm32"))]
    if super::entity_edits::owner(world, Some(owner)) != super::entity_edits::owner(world, Some(entity)) {
        return None;
    }
    if crate::scene_record_id(world, entity).is_none() { crate::record_keys::assign_document_ids(world); }
    Some(RuntimeBodyBinding::Entity { entity, stable_id: crate::record_keys::record_id(world, entity) })
}

pub(super) fn apply(world: &mut World, entity: Entity, command: ScriptJoint3DCommand) {
    use ScriptJoint3DCommand::*;
    match command {
        FixedBody(body) => {
            if world.get::<FixedJoint3D>(entity).is_some() && let Some(binding) = binding(world, entity, body) {
                world.get_mut::<FixedJoint3D>(entity).unwrap().connected_body = binding;
            }
        }
        HingeBody(body) => {
            if world.get::<HingeJoint3D>(entity).is_some() && let Some(binding) = binding(world, entity, body) {
                world.get_mut::<HingeJoint3D>(entity).unwrap().connected_body = binding;
            }
        }
        FixedEnabled(value) => {
            if let Some(mut joint) = world.get_mut::<FixedJoint3D>(entity) { joint.enabled = value; }
        }
        FixedCollideConnected(value) => {
            if let Some(mut joint) = world.get_mut::<FixedJoint3D>(entity) { joint.collide_connected = value; }
        }
        HingeEnabled(value) => {
            if let Some(mut joint) = world.get_mut::<HingeJoint3D>(entity) { joint.enabled = value; }
        }
        HingeCollideConnected(value) => {
            if let Some(mut joint) = world.get_mut::<HingeJoint3D>(entity) { joint.collide_connected = value; }
        }
        HingeLimits { enabled, min_deg, max_deg } => {
            if let Some(mut joint) = world.get_mut::<HingeJoint3D>(entity) {
                joint.use_limits = enabled;
                joint.limits.min_angle_deg = min_deg;
                joint.limits.max_angle_deg = max_deg;
            }
        }
        HingeMotor { enabled, speed_deg, max_torque } => {
            if let Some(mut joint) = world.get_mut::<HingeJoint3D>(entity) {
                joint.use_motor = enabled;
                joint.motor.target_speed_deg = speed_deg;
                joint.motor.max_torque = max_torque;
            }
        }
        other => super::joints_extended::apply_3d_extended(world, entity, other),
    }
}
