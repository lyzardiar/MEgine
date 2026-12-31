//! Script host readers and writers for 2D/3D joints (extended & legacy 2D) and 3D Animator state.

use super::{joints_3d, live_joint_body};
use me_anim::AnimatorController;
use me_ecs::{Entity, World};
use me_physics::{
    ConfigurableJoint3D, DistanceJoint2D, DistanceJoint3D, FixedJoint2D, HingeJoint2D,
    JointDrive3D, JointKind2D, JointKind3D, JointMotion3D, JointSpringModel, PhysicsWorld2D,
    PhysicsWorld3D, PrismaticJoint2D, PrismaticJoint3D, RuntimeBodyBinding, SpringJoint2D,
    SpringJoint3D, effective_joint_gizmo_2d,
};
use me_script::{
    ScriptAnimatorState3D, ScriptConfigurableAxis3D, ScriptConfigurableJoint3D,
    ScriptDistanceJoint2D, ScriptDistanceJoint3D, ScriptFixedJoint2D, ScriptHingeJoint2D,
    ScriptJoint2DExtendedCommand, ScriptJoint3DCommand, ScriptJoint3DState, ScriptJointDrive3D,
    ScriptJointMotion3D, ScriptJointSpringModel, ScriptPrismaticJoint2D, ScriptPrismaticJoint3D,
    ScriptSpringJoint2D, ScriptSpringJoint3D,
};

fn spring_model_to_script(model: JointSpringModel) -> ScriptJointSpringModel {
    match model {
        JointSpringModel::ForceBased => ScriptJointSpringModel::ForceBased,
        JointSpringModel::AccelerationBased => ScriptJointSpringModel::AccelerationBased,
    }
}

fn spring_model_from_script(model: ScriptJointSpringModel) -> JointSpringModel {
    match model {
        ScriptJointSpringModel::ForceBased => JointSpringModel::ForceBased,
        ScriptJointSpringModel::AccelerationBased => JointSpringModel::AccelerationBased,
    }
}

fn motion_to_script(motion: JointMotion3D) -> ScriptJointMotion3D {
    match motion {
        JointMotion3D::Locked => ScriptJointMotion3D::Locked,
        JointMotion3D::Limited => ScriptJointMotion3D::Limited,
        JointMotion3D::Free => ScriptJointMotion3D::Free,
    }
}

fn motion_from_script(motion: ScriptJointMotion3D) -> JointMotion3D {
    match motion {
        ScriptJointMotion3D::Locked => JointMotion3D::Locked,
        ScriptJointMotion3D::Limited => JointMotion3D::Limited,
        ScriptJointMotion3D::Free => JointMotion3D::Free,
    }
}

fn drive_to_script(drive: JointDrive3D) -> ScriptJointDrive3D {
    ScriptJointDrive3D {
        stiffness: drive.stiffness,
        damping: drive.damping,
        max_force: drive.max_force,
        model: spring_model_to_script(drive.model),
    }
}

fn drive_from_script(drive: ScriptJointDrive3D) -> JointDrive3D {
    JointDrive3D {
        stiffness: drive.stiffness,
        damping: drive.damping,
        max_force: drive.max_force,
        model: spring_model_from_script(drive.model),
    }
}

fn rotate_axis_2d(axis: [f32; 2], angle_deg: f32) -> [f32; 2] {
    let (sin, cos) = angle_deg.to_radians().sin_cos();
    [axis[0] * cos - axis[1] * sin, axis[0] * sin + axis[1] * cos]
}

fn joint_state_3d(
    world: &World,
    enabled: bool,
    connected_body: RuntimeBodyBinding,
    collide_connected: bool,
    auto_configure: bool,
    local_anchor_a: [f32; 3],
    local_anchor_b: [f32; 3],
    is_active: bool,
) -> ScriptJoint3DState {
    ScriptJoint3DState {
        enabled,
        connected_entity: joints_3d::connected_entity(world, connected_body),
        collide_connected,
        auto_configure,
        local_anchor_a,
        local_anchor_b,
        is_active,
    }
}

pub(super) fn fixed_2d(world: &World, entity: Entity) -> Option<ScriptFixedJoint2D> {
    let joint = world.get::<FixedJoint2D>(entity)?;
    Some(ScriptFixedJoint2D {
        enabled: joint.enabled,
        connected_entity: live_joint_body(world, joint.connected_body),
        collide_connected: joint.collide_connected,
        auto_configure: joint.auto_configure_connected_anchor,
        local_anchor_a: joint.local_anchor_a,
        local_anchor_b: joint.local_anchor_b,
        reference_angle_deg: joint.reference_angle_deg,
        is_active: world.get_resource::<PhysicsWorld2D>().is_some_and(|p| p.fixed_joint_handle(entity).is_some()),
    })
}

pub(super) fn hinge_2d(world: &World, entity: Entity) -> Option<ScriptHingeJoint2D> {
    let joint = world.get::<HingeJoint2D>(entity)?;
    let physics = world.get_resource::<PhysicsWorld2D>();
    Some(ScriptHingeJoint2D {
        joint: ScriptFixedJoint2D {
            enabled: joint.enabled,
            connected_entity: live_joint_body(world, joint.connected_body),
            collide_connected: joint.collide_connected,
            auto_configure: joint.auto_configure_connected_anchor,
            local_anchor_a: joint.local_anchor_a,
            local_anchor_b: joint.local_anchor_b,
            reference_angle_deg: joint.reference_angle_deg,
            is_active: physics.is_some_and(|p| p.hinge_joint_handle(entity).is_some()),
        },
        use_limits: joint.use_limits,
        min_angle_deg: joint.limits.min_angle_deg,
        max_angle_deg: joint.limits.max_angle_deg,
        use_motor: joint.use_motor,
        motor_speed_deg: joint.motor.target_speed_deg,
        max_torque: joint.motor.max_torque,
        current_angle_deg: physics.and_then(|p| p.hinge_angle_deg(entity)),
        current_speed_deg: physics.and_then(|p| p.hinge_angular_speed_deg(entity)),
    })
}

pub(super) fn distance_2d(world: &World, entity: Entity) -> Option<ScriptDistanceJoint2D> {
    let joint = world.get::<DistanceJoint2D>(entity)?;
    let physics = world.get_resource::<PhysicsWorld2D>();
    Some(ScriptDistanceJoint2D {
        enabled: joint.enabled,
        connected_entity: live_joint_body(world, joint.connected_body),
        collide_connected: joint.collide_connected,
        auto_configure_connected_anchor: joint.auto_configure_connected_anchor,
        local_anchor_a: joint.local_anchor_a,
        local_anchor_b: joint.local_anchor_b,
        auto_configure_distance: joint.auto_configure_distance,
        distance: joint.distance,
        max_distance_only: joint.max_distance_only,
        current_distance: physics.and_then(|p| p.joint_distance(entity, JointKind2D::Distance)),
        is_active: physics.is_some_and(|p| p.distance_joint_handle(entity).is_some()),
    })
}

pub(super) fn spring_2d(world: &World, entity: Entity) -> Option<ScriptSpringJoint2D> {
    let joint = world.get::<SpringJoint2D>(entity)?;
    let physics = world.get_resource::<PhysicsWorld2D>();
    Some(ScriptSpringJoint2D {
        enabled: joint.enabled,
        connected_entity: live_joint_body(world, joint.connected_body),
        collide_connected: joint.collide_connected,
        auto_configure_connected_anchor: joint.auto_configure_connected_anchor,
        local_anchor_a: joint.local_anchor_a,
        local_anchor_b: joint.local_anchor_b,
        auto_configure_distance: joint.auto_configure_distance,
        rest_length: joint.rest_length,
        stiffness: joint.stiffness,
        damping: joint.damping,
        spring_model: spring_model_to_script(joint.spring_model),
        current_distance: physics.and_then(|p| p.joint_distance(entity, JointKind2D::Spring)),
        is_active: physics.is_some_and(|p| p.spring_joint_handle(entity).is_some()),
    })
}

pub(super) fn prismatic_2d(world: &World, entity: Entity) -> Option<ScriptPrismaticJoint2D> {
    let joint = world.get::<PrismaticJoint2D>(entity)?;
    let physics = world.get_resource::<PhysicsWorld2D>();
    Some(ScriptPrismaticJoint2D {
        enabled: joint.enabled,
        connected_entity: live_joint_body(world, joint.connected_body),
        collide_connected: joint.collide_connected,
        auto_configure_connected_anchor: joint.auto_configure_connected_anchor,
        local_anchor_a: joint.local_anchor_a,
        local_anchor_b: joint.local_anchor_b,
        local_axis_a: joint.local_axis,
        local_axis_b: rotate_axis_2d(joint.local_axis, joint.reference_angle_deg),
        reference_angle_deg: joint.reference_angle_deg,
        use_limits: joint.use_limits,
        min_distance: joint.limits.min_distance,
        max_distance: joint.limits.max_distance,
        use_motor: joint.use_motor,
        motor_speed: joint.motor.target_speed,
        max_force: joint.motor.max_force,
        current_position: physics.and_then(|p| p.prismatic_position(entity)),
        current_speed: physics.and_then(|p| p.prismatic_speed(entity)),
        is_active: physics.is_some_and(|p| p.prismatic_joint_handle(entity).is_some()),
    })
}

fn joint_binding_2d(world: &World, entity: Entity, body: Option<(Entity, u64)>) -> Option<RuntimeBodyBinding> {
    let Some((body, stable_id)) = body else { return Some(RuntimeBodyBinding::Unassigned); };
    if body == entity || !crate::format::authored_scene_entity(world, body) {
        return None;
    }
    #[cfg(not(target_arch = "wasm32"))]
    if super::entity_edits::owner(world, Some(entity)) != super::entity_edits::owner(world, Some(body)) {
        return None;
    }
    let binding = RuntimeBodyBinding::Entity { entity: body, stable_id };
    live_joint_body(world, binding).map(|_| binding)
}

pub(super) fn apply_2d(world: &mut World, entity: Entity, command: ScriptJoint2DExtendedCommand) {
    use ScriptJoint2DExtendedCommand::*;
    match command {
        DistanceEnabled(value) => {
            if let Some(mut joint) = world.get_mut::<DistanceJoint2D>(entity) { joint.enabled = value; }
        }
        DistanceBody(body) => {
            let Some(binding) = joint_binding_2d(world, entity, body) else { return; };
            let Some(mut joint) = world.get_mut::<DistanceJoint2D>(entity).filter(|j| j.connected_body != binding) else { return; };
            joint.connected_body = binding;
            let auto_anchor = joint.auto_configure_connected_anchor;
            let auto_dist = joint.auto_configure_distance;
            if (auto_anchor || auto_dist) && matches!(binding, RuntimeBodyBinding::Entity { .. })
                && let Some(geometry) = effective_joint_gizmo_2d(world, entity, JointKind2D::Distance)
                && geometry.world_anchor_b.is_some()
            {
                let mut joint = world.get_mut::<DistanceJoint2D>(entity).unwrap();
                if auto_anchor { joint.local_anchor_b = geometry.local_anchor_b; }
                if auto_dist && let Some(dist) = geometry.target_distance { joint.distance = dist; }
            }
        }
        DistanceCollideConnected(value) => {
            if let Some(mut joint) = world.get_mut::<DistanceJoint2D>(entity).filter(|j| j.collide_connected != value) {
                joint.collide_connected = value;
            }
        }
        DistanceSettings { auto_configure_distance, distance, max_distance_only } => {
            if let Some(mut joint) = world.get_mut::<DistanceJoint2D>(entity) {
                if let Some(auto) = auto_configure_distance { joint.auto_configure_distance = auto; }
                joint.distance = distance;
                joint.max_distance_only = max_distance_only;
            }
        }
        SpringEnabled(value) => {
            if let Some(mut joint) = world.get_mut::<SpringJoint2D>(entity) { joint.enabled = value; }
        }
        SpringBody(body) => {
            let Some(binding) = joint_binding_2d(world, entity, body) else { return; };
            let Some(mut joint) = world.get_mut::<SpringJoint2D>(entity).filter(|j| j.connected_body != binding) else { return; };
            joint.connected_body = binding;
            let auto_anchor = joint.auto_configure_connected_anchor;
            let auto_dist = joint.auto_configure_distance;
            if (auto_anchor || auto_dist) && matches!(binding, RuntimeBodyBinding::Entity { .. })
                && let Some(geometry) = effective_joint_gizmo_2d(world, entity, JointKind2D::Spring)
                && geometry.world_anchor_b.is_some()
            {
                let mut joint = world.get_mut::<SpringJoint2D>(entity).unwrap();
                if auto_anchor { joint.local_anchor_b = geometry.local_anchor_b; }
                if auto_dist && let Some(dist) = geometry.target_distance { joint.rest_length = dist; }
            }
        }
        SpringCollideConnected(value) => {
            if let Some(mut joint) = world.get_mut::<SpringJoint2D>(entity).filter(|j| j.collide_connected != value) {
                joint.collide_connected = value;
            }
        }
        SpringSettings { auto_configure_distance, rest_length, stiffness, damping, spring_model } => {
            if let Some(mut joint) = world.get_mut::<SpringJoint2D>(entity) {
                if let Some(auto) = auto_configure_distance { joint.auto_configure_distance = auto; }
                joint.rest_length = rest_length;
                joint.stiffness = stiffness;
                joint.damping = damping;
                if let Some(model) = spring_model { joint.spring_model = spring_model_from_script(model); }
            }
        }
        PrismaticEnabled(value) => {
            if let Some(mut joint) = world.get_mut::<PrismaticJoint2D>(entity) { joint.enabled = value; }
        }
        PrismaticBody(body) => {
            let Some(binding) = joint_binding_2d(world, entity, body) else { return; };
            let Some(mut joint) = world.get_mut::<PrismaticJoint2D>(entity).filter(|j| j.connected_body != binding) else { return; };
            joint.connected_body = binding;
            if joint.auto_configure_connected_anchor && matches!(binding, RuntimeBodyBinding::Entity { .. })
                && let Some(geometry) = effective_joint_gizmo_2d(world, entity, JointKind2D::Prismatic)
                && geometry.world_anchor_b.is_some()
            {
                let mut joint = world.get_mut::<PrismaticJoint2D>(entity).unwrap();
                joint.local_anchor_b = geometry.local_anchor_b;
                joint.reference_angle_deg = geometry.reference_angle_deg;
            }
        }
        PrismaticCollideConnected(value) => {
            if let Some(mut joint) = world.get_mut::<PrismaticJoint2D>(entity).filter(|j| j.collide_connected != value) {
                joint.collide_connected = value;
            }
        }
        PrismaticLimits { enabled, min_distance, max_distance } => {
            if let Some(mut joint) = world.get_mut::<PrismaticJoint2D>(entity) {
                joint.use_limits = enabled;
                joint.limits.min_distance = min_distance;
                joint.limits.max_distance = max_distance;
            }
        }
        PrismaticMotor { enabled, speed, max_force } => {
            if let Some(mut joint) = world.get_mut::<PrismaticJoint2D>(entity) {
                joint.use_motor = enabled;
                joint.motor.target_speed = speed;
                joint.motor.max_force = max_force;
            }
        }
    }
}

pub(super) fn distance_3d(world: &World, entity: Entity) -> Option<ScriptDistanceJoint3D> {
    let joint = world.get::<DistanceJoint3D>(entity)?;
    let physics = world.get_resource::<PhysicsWorld3D>();
    let is_active = physics.is_some_and(|p| p.distance_joint_handle(entity).is_some());
    Some(ScriptDistanceJoint3D {
        joint: joint_state_3d(world, joint.enabled, joint.connected_body, joint.collide_connected, joint.auto_configure_connected_anchor, joint.local_anchor_a, joint.local_anchor_b, is_active),
        auto_configure_distance: joint.auto_configure_distance,
        distance: joint.distance,
        max_distance_only: joint.max_distance_only,
        current_distance: physics.and_then(|p| p.joint_distance(entity, JointKind3D::Distance)),
    })
}

pub(super) fn spring_3d(world: &World, entity: Entity) -> Option<ScriptSpringJoint3D> {
    let joint = world.get::<SpringJoint3D>(entity)?;
    let physics = world.get_resource::<PhysicsWorld3D>();
    let is_active = physics.is_some_and(|p| p.spring_joint_handle(entity).is_some());
    Some(ScriptSpringJoint3D {
        joint: joint_state_3d(world, joint.enabled, joint.connected_body, joint.collide_connected, joint.auto_configure_connected_anchor, joint.local_anchor_a, joint.local_anchor_b, is_active),
        auto_configure_distance: joint.auto_configure_distance,
        rest_length: joint.rest_length,
        stiffness: joint.stiffness,
        damping: joint.damping,
        spring_model: spring_model_to_script(joint.spring_model),
        current_distance: physics.and_then(|p| p.joint_distance(entity, JointKind3D::Spring)),
    })
}

pub(super) fn prismatic_3d(world: &World, entity: Entity) -> Option<ScriptPrismaticJoint3D> {
    let joint = world.get::<PrismaticJoint3D>(entity)?;
    let physics = world.get_resource::<PhysicsWorld3D>();
    let is_active = physics.is_some_and(|p| p.prismatic_joint_handle(entity).is_some());
    Some(ScriptPrismaticJoint3D {
        joint: joint_state_3d(world, joint.enabled, joint.connected_body, joint.collide_connected, joint.auto_configure_connected_anchor, joint.local_anchor_a, joint.local_anchor_b, is_active),
        local_axis_a: joint.local_axis_a,
        local_axis_b: joint.local_axis_b,
        reference_angle_deg: joint.reference_angle_deg,
        use_limits: joint.use_limits,
        min_distance: joint.limits.min_distance,
        max_distance: joint.limits.max_distance,
        use_motor: joint.use_motor,
        motor_speed: joint.motor.target_speed,
        max_force: joint.motor.max_force,
        current_position: physics.and_then(|p| p.prismatic_position(entity)),
        current_speed: physics.and_then(|p| p.prismatic_speed(entity)),
    })
}

pub(super) fn configurable_3d(world: &World, entity: Entity) -> Option<ScriptConfigurableJoint3D> {
    let joint = world.get::<ConfigurableJoint3D>(entity)?;
    let physics = world.get_resource::<PhysicsWorld3D>();
    let is_active = physics.is_some_and(|p| p.configurable_joint_handle(entity).is_some());
    let reaction = physics.and_then(|p| p.configurable_reaction(entity));
    Some(ScriptConfigurableJoint3D {
        joint: joint_state_3d(world, joint.enabled, joint.connected_body, joint.collide_connected, joint.auto_configure_connected_anchor, joint.local_anchor_a, joint.local_anchor_b, is_active),
        local_axis_a: joint.local_axis_a,
        local_secondary_axis_a: joint.local_secondary_axis_a,
        local_axis_b: joint.local_axis_b,
        local_secondary_axis_b: joint.local_secondary_axis_b,
        x_motion: motion_to_script(joint.x_motion),
        y_motion: motion_to_script(joint.y_motion),
        z_motion: motion_to_script(joint.z_motion),
        angular_x_motion: motion_to_script(joint.angular_x_motion),
        angular_y_motion: motion_to_script(joint.angular_y_motion),
        angular_z_motion: motion_to_script(joint.angular_z_motion),
        linear_limit_x: [joint.linear_limit_x.min, joint.linear_limit_x.max],
        linear_limit_y: [joint.linear_limit_y.min, joint.linear_limit_y.max],
        linear_limit_z: [joint.linear_limit_z.min, joint.linear_limit_z.max],
        angular_limit_x_deg: [joint.angular_limit_x.min_deg, joint.angular_limit_x.max_deg],
        angular_limit_y_deg: [joint.angular_limit_y.min_deg, joint.angular_limit_y.max_deg],
        angular_limit_z_deg: [joint.angular_limit_z.min_deg, joint.angular_limit_z.max_deg],
        target_position: joint.target_position,
        target_velocity: joint.target_velocity,
        target_rotation_deg: joint.target_rotation_deg,
        target_angular_velocity_deg: joint.target_angular_velocity_deg,
        x_drive: drive_to_script(joint.x_drive),
        y_drive: drive_to_script(joint.y_drive),
        z_drive: drive_to_script(joint.z_drive),
        angular_x_drive: drive_to_script(joint.angular_x_drive),
        angular_y_drive: drive_to_script(joint.angular_y_drive),
        angular_z_drive: drive_to_script(joint.angular_z_drive),
        limit_stiffness: joint.limit_stiffness,
        limit_damping: joint.limit_damping,
        break_force: joint.break_force,
        break_torque: joint.break_torque,
        current_linear_offset: physics.and_then(|p| p.configurable_linear_offset(entity)),
        current_angular_offset_deg: physics.and_then(|p| p.configurable_angular_offset_deg(entity)),
        current_force: reaction.map_or(0.0, |r| r.force),
        current_torque: reaction.map_or(0.0, |r| r.torque),
        is_broken: reaction.is_some_and(|r| r.broken),
    })
}

pub(super) fn apply_3d_extended(world: &mut World, entity: Entity, command: ScriptJoint3DCommand) {
    use ScriptJoint3DCommand::*;
    match command {
        DistanceEnabled(value) => {
            if let Some(mut joint) = world.get_mut::<DistanceJoint3D>(entity) { joint.enabled = value; }
        }
        DistanceBody(body) => {
            if world.get::<DistanceJoint3D>(entity).is_some() && let Some(binding) = joints_3d::binding(world, entity, body) {
                world.get_mut::<DistanceJoint3D>(entity).unwrap().connected_body = binding;
            }
        }
        DistanceCollideConnected(value) => {
            if let Some(mut joint) = world.get_mut::<DistanceJoint3D>(entity) { joint.collide_connected = value; }
        }
        DistanceSettings { auto_configure_distance, distance, max_distance_only } => {
            if let Some(mut joint) = world.get_mut::<DistanceJoint3D>(entity) {
                if let Some(auto) = auto_configure_distance { joint.auto_configure_distance = auto; }
                joint.distance = distance;
                joint.max_distance_only = max_distance_only;
            }
        }
        SpringEnabled(value) => {
            if let Some(mut joint) = world.get_mut::<SpringJoint3D>(entity) { joint.enabled = value; }
        }
        SpringBody(body) => {
            if world.get::<SpringJoint3D>(entity).is_some() && let Some(binding) = joints_3d::binding(world, entity, body) {
                world.get_mut::<SpringJoint3D>(entity).unwrap().connected_body = binding;
            }
        }
        SpringCollideConnected(value) => {
            if let Some(mut joint) = world.get_mut::<SpringJoint3D>(entity) { joint.collide_connected = value; }
        }
        SpringSettings { auto_configure_distance, rest_length, stiffness, damping, spring_model } => {
            if let Some(mut joint) = world.get_mut::<SpringJoint3D>(entity) {
                if let Some(auto) = auto_configure_distance { joint.auto_configure_distance = auto; }
                joint.rest_length = rest_length;
                joint.stiffness = stiffness;
                joint.damping = damping;
                if let Some(model) = spring_model { joint.spring_model = spring_model_from_script(model); }
            }
        }
        PrismaticEnabled(value) => {
            if let Some(mut joint) = world.get_mut::<PrismaticJoint3D>(entity) { joint.enabled = value; }
        }
        PrismaticBody(body) => {
            if world.get::<PrismaticJoint3D>(entity).is_some() && let Some(binding) = joints_3d::binding(world, entity, body) {
                world.get_mut::<PrismaticJoint3D>(entity).unwrap().connected_body = binding;
            }
        }
        PrismaticCollideConnected(value) => {
            if let Some(mut joint) = world.get_mut::<PrismaticJoint3D>(entity) { joint.collide_connected = value; }
        }
        PrismaticLimits { enabled, min_distance, max_distance } => {
            if let Some(mut joint) = world.get_mut::<PrismaticJoint3D>(entity) {
                joint.use_limits = enabled;
                joint.limits.min_distance = min_distance;
                joint.limits.max_distance = max_distance;
            }
        }
        PrismaticMotor { enabled, speed, max_force } => {
            if let Some(mut joint) = world.get_mut::<PrismaticJoint3D>(entity) {
                joint.use_motor = enabled;
                joint.motor.target_speed = speed;
                joint.motor.max_force = max_force;
            }
        }
        ConfigurableEnabled(value) => {
            let Some(mut joint) = world.get_mut::<ConfigurableJoint3D>(entity) else { return; };
            joint.enabled = value;
            if value && world.get_resource::<PhysicsWorld3D>().is_some_and(|p| p.configurable_reaction(entity).is_some_and(|r| r.broken)) {
                world.resource_mut::<PhysicsWorld3D>().reset_broken_joint_3d(entity, JointKind3D::Configurable);
            }
        }
        ConfigurableBody(body) => {
            if world.get::<ConfigurableJoint3D>(entity).is_some() && let Some(binding) = joints_3d::binding(world, entity, body) {
                let changed = world.get::<ConfigurableJoint3D>(entity).unwrap().connected_body != binding;
                world.get_mut::<ConfigurableJoint3D>(entity).unwrap().connected_body = binding;
                if changed && let Some(mut physics) = world.get_resource_mut::<PhysicsWorld3D>() {
                    physics.reset_broken_joint_3d(entity, JointKind3D::Configurable);
                }
            }
        }
        ConfigurableCollideConnected(value) => {
            if let Some(mut joint) = world.get_mut::<ConfigurableJoint3D>(entity) { joint.collide_connected = value; }
        }
        ConfigurableMotion { x, y, z, angular_x, angular_y, angular_z } => {
            if let Some(mut joint) = world.get_mut::<ConfigurableJoint3D>(entity) {
                if let Some(m) = x { joint.x_motion = motion_from_script(m); }
                if let Some(m) = y { joint.y_motion = motion_from_script(m); }
                if let Some(m) = z { joint.z_motion = motion_from_script(m); }
                if let Some(m) = angular_x { joint.angular_x_motion = motion_from_script(m); }
                if let Some(m) = angular_y { joint.angular_y_motion = motion_from_script(m); }
                if let Some(m) = angular_z { joint.angular_z_motion = motion_from_script(m); }
            }
        }
        ConfigurableLimits { linear_x, linear_y, linear_z, angular_x_deg, angular_y_deg, angular_z_deg } => {
            if let Some(mut joint) = world.get_mut::<ConfigurableJoint3D>(entity) {
                if let Some([min, max]) = linear_x { joint.linear_limit_x.min = min; joint.linear_limit_x.max = max; }
                if let Some([min, max]) = linear_y { joint.linear_limit_y.min = min; joint.linear_limit_y.max = max; }
                if let Some([min, max]) = linear_z { joint.linear_limit_z.min = min; joint.linear_limit_z.max = max; }
                if let Some([min_deg, max_deg]) = angular_x_deg { joint.angular_limit_x.min_deg = min_deg; joint.angular_limit_x.max_deg = max_deg; }
                if let Some([min_deg, max_deg]) = angular_y_deg { joint.angular_limit_y.min_deg = min_deg; joint.angular_limit_y.max_deg = max_deg; }
                if let Some([min_deg, max_deg]) = angular_z_deg { joint.angular_limit_z.min_deg = min_deg; joint.angular_limit_z.max_deg = max_deg; }
            }
        }
        ConfigurableDrive { axis, drive } => {
            if let Some(mut joint) = world.get_mut::<ConfigurableJoint3D>(entity) {
                let converted = drive_from_script(drive);
                match axis {
                    ScriptConfigurableAxis3D::LinearX => joint.x_drive = converted,
                    ScriptConfigurableAxis3D::LinearY => joint.y_drive = converted,
                    ScriptConfigurableAxis3D::LinearZ => joint.z_drive = converted,
                    ScriptConfigurableAxis3D::AngularX => joint.angular_x_drive = converted,
                    ScriptConfigurableAxis3D::AngularY => joint.angular_y_drive = converted,
                    ScriptConfigurableAxis3D::AngularZ => joint.angular_z_drive = converted,
                }
            }
        }
        ConfigurableTarget { position, velocity, rotation_deg, angular_velocity_deg } => {
            if let Some(mut joint) = world.get_mut::<ConfigurableJoint3D>(entity) {
                if let Some(v) = position { joint.target_position = v; }
                if let Some(v) = velocity { joint.target_velocity = v; }
                if let Some(v) = rotation_deg { joint.target_rotation_deg = v; }
                if let Some(v) = angular_velocity_deg { joint.target_angular_velocity_deg = v; }
            }
        }
        ConfigurableBreak { break_force, break_torque } => {
            if let Some(mut joint) = world.get_mut::<ConfigurableJoint3D>(entity) {
                joint.break_force = break_force;
                joint.break_torque = break_torque;
            }
        }
        _ => {}
    }
}

pub(super) fn animator_state_3d(world: &World, entity: Entity) -> Option<ScriptAnimatorState3D> {
    let ctrl = world.get::<AnimatorController>(entity)?;
    Some(ScriptAnimatorState3D {
        current_state: ctrl.current_state.clone(),
        state_time: ctrl.state_time,
        normalized_time: ctrl.normalized_time,
        sub_state_path: ctrl.active_sub_state_path_3d(),
    })
}
