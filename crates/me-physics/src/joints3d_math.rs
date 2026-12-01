//! Shared 3D joint geometry for authoring, runtime queries, and the solver.

use crate::{FixedJoint3D, HingeJoint3D, JointAngleLimits3D, JointKind3D, JointMotor3D, PhysicsWorld3D, RigidBody3D, RuntimeBodyBinding,
    transforms3d::{TransformFrame3D, hierarchy_transform}};
use me_base::{Mat3, Quat, Vec3};
use me_ecs::{Entity, World};
use rapier3d::prelude::Pose;
use std::{collections::HashMap, f32::consts::{PI, TAU}};

pub const MIN_JOINT_SCALE_3D: f32 = 1e-4;
const MIN_DIRECTION_LENGTH: f32 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectiveJointGizmo3D {
    pub active: bool,
    pub auto_configure_connected_anchor: bool,
    pub center_a: Vec3,
    pub center_b: Option<Vec3>,
    pub world_anchor_a: Vec3,
    pub world_anchor_b: Option<Vec3>,
    pub world_frame_a: Quat,
    pub world_frame_b: Option<Quat>,
    pub world_axis_a: Vec3,
    pub world_axis_b: Option<Vec3>,
    pub local_anchor_b: [f32; 3],
    pub local_axis_b: [f32; 3],
    pub reference_rotation: [f32; 4],
    pub reference_angle_deg: f32,
    pub limits: Option<JointAngleLimits3D>,
}

/// Preview a joint using the current authored hierarchy and unlocked auto-alignment.
pub fn effective_joint_gizmo_3d(world: &World, owner: Entity, kind: JointKind3D) -> Option<EffectiveJointGizmo3D> {
    let settings = JointSettings3D::get(world, (owner, kind))?;
    let mut frames = HashMap::new();
    let frame_a = live_frame(world, owner, &mut frames)?;
    let target = match settings.connected_body {
        RuntimeBodyBinding::Entity { entity, .. } if entity != owner => Some(entity),
        _ => None,
    };
    let frame_b = target.and_then(|entity| live_frame(world, entity, &mut frames)).filter(|frame| frame.active);
    let active = settings.enabled && frame_a.active && enabled_body(world, owner) && frame_b.is_some() && target.is_some_and(|entity| enabled_body(world, entity));
    let geometry = JointGeometry3D::new(settings, frame_a, frame_b, None, &mut |_| {})?;
    Some(geometry.gizmo(settings.auto, frame_a.pose(), frame_b.map(TransformFrame3D::pose), active))
}

/// Use the locked solver frames during Play or Pause, falling back to inactive authoring geometry.
pub fn effective_runtime_joint_gizmo_3d(world: &World, owner: Entity, kind: JointKind3D) -> Option<EffectiveJointGizmo3D> {
    world.get_resource::<PhysicsWorld3D>().and_then(|physics| physics.joint_gizmo(owner, kind))
        .or_else(|| effective_joint_gizmo_3d(world, owner, kind).map(|mut gizmo| { gizmo.active = false; gizmo }))
}

pub fn joint_anchor_local_to_world_3d(world: &World, entity: Entity, anchor: [f32; 3]) -> Option<Vec3> {
    let frame = live_frame(world, entity, &mut HashMap::new())?;
    let position = frame.pose() * scaled_anchor(anchor, frame, &mut |_| {});
    position.is_finite().then_some(position)
}

pub fn joint_anchor_world_to_local_3d(world: &World, entity: Entity, position: Vec3) -> Option<[f32; 3]> {
    let frame = live_frame(world, entity, &mut HashMap::new())?;
    unscaled_anchor(frame, position)
}

pub fn wrap_joint_angle_3d(angle_rad: f32) -> f32 {
    let angle = angle_rad % TAU;
    if angle <= -PI { angle + TAU } else if angle > PI { angle - TAU } else { angle }
}

/// Signed X twist of the host joint frame relative to the connected joint frame, in (-π, π].
pub fn compute_hinge_angle_rad_3d(world_frame_b: Quat, world_frame_a: Quat) -> f32 {
    let relative = canonical_quat(world_frame_b.conjugate() * world_frame_a);
    wrap_joint_angle_3d(2.0 * relative.x.atan2(relative.w))
}

pub(crate) type JointOwner3D = (Entity, JointKind3D);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum JointDiagnosticKind3D {
    JointSelfConnection3D,
    JointConnectedBodyMissing3D,
    JointConnectedBodyNoRigidBody3D,
    JointHostNoRigidBody3D,
    DegenerateJointScale3D,
    InvalidJointAnchor3D,
    InvalidJointRotation3D,
    InvalidJointAxis3D,
    InvalidJointLimits3D,
    InvalidJointMotor3D,
}
use JointDiagnosticKind3D::*;

#[derive(Clone, Copy)]
pub(crate) enum JointSettingsKind3D {
    Fixed { reference: [f32; 4] },
    Hinge { axes: [[f32; 3]; 2], reference_deg: f32, limits: Option<JointAngleLimits3D>, motor: Option<JointMotor3D> },
}

#[derive(Clone, Copy)]
pub(crate) struct JointSettings3D {
    pub enabled: bool,
    pub connected_body: RuntimeBodyBinding,
    pub collide_connected: bool,
    pub auto: bool,
    pub anchors: [[f32; 3]; 2],
    pub kind: JointSettingsKind3D,
}

impl JointSettings3D {
    pub fn get(world: &World, (owner, kind): JointOwner3D) -> Option<Self> {
        Some(match kind {
            JointKind3D::Fixed => {
                let joint = world.get::<FixedJoint3D>(owner)?;
                Self { enabled: joint.enabled, connected_body: joint.connected_body, collide_connected: joint.collide_connected,
                    auto: joint.auto_configure_connected_anchor, anchors: [joint.local_anchor_a, joint.local_anchor_b],
                    kind: JointSettingsKind3D::Fixed { reference: joint.reference_rotation } }
            }
            JointKind3D::Hinge => {
                let joint = world.get::<HingeJoint3D>(owner)?;
                Self { enabled: joint.enabled, connected_body: joint.connected_body, collide_connected: joint.collide_connected,
                    auto: joint.auto_configure_connected_anchor, anchors: [joint.local_anchor_a, joint.local_anchor_b],
                    kind: JointSettingsKind3D::Hinge { axes: [joint.local_axis_a, joint.local_axis_b], reference_deg: joint.reference_angle_deg,
                        limits: joint.use_limits.then_some(joint.limits), motor: joint.use_motor.then_some(joint.motor) } }
            }
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct AutoAlignment3D {
    anchor_b: [f32; 3],
    axis_b: [f32; 3],
    // Fixed uses the relative reference rotation. Hinge stores its zero frame's twist.
    rotation: Quat,
}

#[derive(Clone, Copy)]
pub(crate) struct JointGeometry3D {
    pub local_a: Pose,
    pub local_b: Pose,
    pub limits: Option<JointAngleLimits3D>,
    pub motor: Option<JointMotor3D>,
    pub alignment: Option<AutoAlignment3D>,
    anchor_b: [f32; 3],
    axis_b: [f32; 3],
    reference_rotation: Quat,
    reference_deg: f32,
}

impl JointGeometry3D {
    pub fn new(settings: JointSettings3D, a: TransformFrame3D, b: Option<TransformFrame3D>, locked: Option<AutoAlignment3D>,
        warn: &mut impl FnMut(JointDiagnosticKind3D)) -> Option<Self> {
        let frame_b = b.unwrap_or_default();
        let offset_a = scaled_anchor(settings.anchors[0], a, warn);
        let world_anchor_a = a.pose() * offset_a;
        let align = |rotation, axis_b| {
            Some(AutoAlignment3D { anchor_b: unscaled_anchor(frame_b, world_anchor_a)?, axis_b, rotation })
        };
        let (rotation_a, rotation_b, axis_b, reference_rotation, reference_deg, limits, motor, alignment) = match settings.kind {
            JointSettingsKind3D::Fixed { reference } => {
                let explicit = effective_rotation(reference, warn);
                let alignment = if settings.auto && b.is_some() {
                    Some(match locked {
                        Some(alignment) => alignment,
                        None => align(canonical_quat((frame_b.rotation.conjugate() * a.rotation).normalize()), Vec3::X.to_array())?,
                    })
                } else { None };
                let reference = alignment.map_or(explicit, |alignment| alignment.rotation);
                (Quat::IDENTITY, reference, Vec3::X.to_array(), reference, 0.0, None, None, alignment)
            }
            JointSettingsKind3D::Hinge { axes, reference_deg, limits, motor } => {
                let axis_a = scaled_axis(effective_axis(axes[0], warn), a);
                let explicit_b = effective_axis(axes[1], warn);
                let rotation_a = hinge_basis(axis_a);
                let alignment = if settings.auto && b.is_some() {
                    Some(match locked {
                        Some(alignment) => alignment,
                        None => {
                            let zero_b = (frame_b.rotation.conjugate() * a.rotation * rotation_a).normalize();
                            let axis_b = zero_b * Vec3::X;
                            let authored_b = normalize_direction(axis_b / frame_b.signed_scale, 0.0)?;
                            let twist = compute_hinge_angle_rad_3d(hinge_basis(axis_b), zero_b);
                            align(Quat::from_rotation_x(twist), authored_b.to_array())?
                        }
                    })
                } else { None };
                let axis_b = alignment.map_or(explicit_b, |alignment| Vec3::from_array(alignment.axis_b));
                let rotation_b = hinge_basis(scaled_axis(axis_b, frame_b)) * alignment.map_or(Quat::IDENTITY, |alignment| alignment.rotation);
                let reference_deg = if reference_deg.is_finite() { wrap_degrees(reference_deg) }
                    else { warn(InvalidJointRotation3D); 0.0 };
                (rotation_a, (rotation_b * Quat::from_rotation_x(reference_deg.to_radians())).normalize(), axis_b.to_array(), Quat::IDENTITY, reference_deg,
                    limits.map(|limits| effective_limits(limits, warn)), motor.map(|motor| effective_motor(motor, warn)), alignment)
            }
        };
        let anchor_b = alignment.map_or(settings.anchors[1], |alignment| alignment.anchor_b);
        let offset_b = scaled_anchor(anchor_b, frame_b, warn);
        if !world_anchor_a.is_finite() || !(frame_b.pose() * offset_b).is_finite() { return None; }
        Some(Self { local_a: Pose::from_parts(offset_a, rotation_a), local_b: Pose::from_parts(offset_b, rotation_b), limits, motor, alignment,
            anchor_b: (offset_b / frame_b.signed_scale).to_array(), axis_b, reference_rotation, reference_deg })
    }

    pub fn gizmo(self, auto: bool, a: Pose, b: Option<Pose>, active: bool) -> EffectiveJointGizmo3D {
        let world_a = a * self.local_a;
        let world_b = b.map(|b| b * self.local_b);
        EffectiveJointGizmo3D { active, auto_configure_connected_anchor: auto, center_a: a.translation, center_b: b.map(|b| b.translation),
            world_anchor_a: world_a.translation, world_anchor_b: world_b.map(|frame| frame.translation),
            world_frame_a: world_a.rotation, world_frame_b: world_b.map(|frame| frame.rotation),
            world_axis_a: world_a.rotation * Vec3::X, world_axis_b: world_b.map(|frame| frame.rotation * Vec3::X),
            local_anchor_b: self.anchor_b, local_axis_b: self.axis_b, reference_rotation: self.reference_rotation.to_array(),
            reference_angle_deg: self.reference_deg, limits: self.limits }
    }
}

pub(crate) fn live_frame(world: &World, entity: Entity, cache: &mut HashMap<Entity, TransformFrame3D>) -> Option<TransformFrame3D> {
    world.get::<me_ecs::LocalTransform>(entity)?;
    let frame = hierarchy_transform(world, entity, cache);
    (frame.valid_pose() && frame.signed_scale.abs().min_element() >= MIN_JOINT_SCALE_3D && frame.signed_scale.is_finite()).then_some(frame)
}

fn enabled_body(world: &World, entity: Entity) -> bool {
    world.get::<RigidBody3D>(entity).is_some_and(|body| body.enabled)
}

fn unscaled_anchor(frame: TransformFrame3D, position: Vec3) -> Option<[f32; 3]> {
    let local = (frame.rotation.conjugate() * (position - frame.pose().translation)) / frame.signed_scale;
    local.is_finite().then(|| local.to_array())
}

fn scaled_anchor(anchor: [f32; 3], frame: TransformFrame3D, warn: &mut impl FnMut(JointDiagnosticKind3D)) -> Vec3 {
    let scaled = Vec3::from_array(anchor) * frame.signed_scale;
    if !scaled.is_finite() { warn(InvalidJointAnchor3D); }
    Vec3::from_array(scaled.to_array().map(|v| if v.is_finite() { v } else { 0.0 }))
}

fn normalize_direction(vector: Vec3, min_length: f32) -> Option<Vec3> {
    let max = vector.abs().max_element();
    if !vector.is_finite() || max == 0.0 { return None; }
    let scaled = vector / max;
    let length = scaled.length();
    (max >= min_length / length).then(|| scaled / length)
}

fn effective_axis(axis: [f32; 3], warn: &mut impl FnMut(JointDiagnosticKind3D)) -> Vec3 {
    normalize_direction(Vec3::from_array(axis), MIN_DIRECTION_LENGTH).unwrap_or_else(|| { warn(InvalidJointAxis3D); Vec3::X })
}

fn scaled_axis(axis: Vec3, frame: TransformFrame3D) -> Vec3 {
    normalize_direction(axis * frame.signed_scale, 0.0).unwrap_or(Vec3::X)
}

fn canonical_quat(rotation: Quat) -> Quat { if rotation.w < 0.0 { -rotation } else { rotation } }

fn effective_rotation(raw: [f32; 4], warn: &mut impl FnMut(JointDiagnosticKind3D)) -> Quat {
    let max = raw.iter().fold(0.0_f32, |max, component| max.max(component.abs()));
    if raw.iter().all(|component| component.is_finite()) && max > 0.0 {
        let scaled = Quat::from_array(raw.map(|component| component / max));
        if max >= MIN_DIRECTION_LENGTH / scaled.length() { return canonical_quat(scaled.normalize()); }
    }
    warn(InvalidJointRotation3D);
    Quat::IDENTITY
}

fn hinge_basis(axis: Vec3) -> Quat {
    let Vec3 { x, y, z } = axis;
    let sign = if z < 0.0 { -1.0 } else { 1.0 };
    let a = -1.0 / (sign + z);
    let b = x * y * a;
    let t1 = Vec3::new(1.0 + sign * x * x * a, sign * b, -sign * x);
    let t2 = Vec3::new(b, sign + y * y * a, -y);
    Quat::from_mat3(&Mat3::from_cols(axis, t1, t2)).normalize()
}

fn wrap_degrees(angle: f32) -> f32 {
    let angle = angle % 360.0;
    if angle <= -180.0 { angle + 360.0 } else if angle > 180.0 { angle - 360.0 } else { angle }
}

fn effective_limits(limits: JointAngleLimits3D, warn: &mut impl FnMut(JointDiagnosticKind3D)) -> JointAngleLimits3D {
    let defaults = JointAngleLimits3D::default();
    let min = if limits.min_angle_deg.is_finite() { limits.min_angle_deg.clamp(-180.0, 180.0) } else { defaults.min_angle_deg };
    let max = if limits.max_angle_deg.is_finite() { limits.max_angle_deg.clamp(-180.0, 180.0) } else { defaults.max_angle_deg };
    let effective = JointAngleLimits3D { min_angle_deg: min, max_angle_deg: max.max(min) };
    if effective != limits { warn(InvalidJointLimits3D); }
    effective
}

fn effective_motor(motor: JointMotor3D, warn: &mut impl FnMut(JointDiagnosticKind3D)) -> JointMotor3D {
    let effective = JointMotor3D {
        target_speed_deg: if motor.target_speed_deg.is_finite() { motor.target_speed_deg } else { 0.0 },
        max_torque: if motor.max_torque.is_finite() { motor.max_torque.max(0.0) } else { 0.0 },
    };
    if effective != motor { warn(InvalidJointMotor3D); }
    effective
}
