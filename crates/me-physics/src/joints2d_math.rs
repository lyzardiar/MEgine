//! Shared authoring and simulation geometry for the right-handed XY plane.

use crate::{
    DistanceJoint2D, FixedJoint2D, HingeJoint2D, JointAngleLimits2D, JointKind2D,
    JointLinearLimits2D, JointLinearMotor2D, JointMotor2D, JointSpringModel, PhysicsWorld2D,
    PrismaticJoint2D, RigidBody2D, RuntimeBodyBinding, SpringJoint2D,
    components2d::finite_or, live_physics_transform_2d, transforms2d::TransformFrame,
};
use me_base::Vec2;
use me_ecs::{Entity, LocalTransform, World};
use std::f32::consts::{PI, TAU};

const MIN_AXIS_LENGTH_SQ: f32 = 1e-12;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectiveJointGizmo2D {
    pub active: bool,
    pub auto_configure_connected_anchor: bool,
    pub center_a: Vec2,
    pub center_b: Option<Vec2>,
    pub world_anchor_a: Vec2,
    pub world_anchor_b: Option<Vec2>,
    pub local_anchor_b: [f32; 2],
    pub reference_angle_deg: f32,
    pub angle_a_rad: f32,
    /// World direction of hinge zero or prismatic slide axis on B, measured from +X in counterclockwise radians.
    pub base_angle_rad: f32,
    pub limits: Option<JointAngleLimits2D>,
    pub world_axis_a: Vec2,
    pub world_axis_b: Option<Vec2>,
    pub linear_limits: Option<JointLinearLimits2D>,
    pub target_distance: Option<f32>,
    pub max_distance_only: bool,
}

/// Preview authoring geometry. Auto anchors, auto distances, and fixed/prismatic reference angles follow live edits.
pub fn effective_joint_gizmo_2d(world: &World, owner: Entity, kind: JointKind2D) -> Option<EffectiveJointGizmo2D> {
    let settings = JointSettings::get(world, owner, kind)?;
    let (frame_a, active_a) = live_frame(world, owner)?;
    let frame_b = match settings.base.connected_body {
        RuntimeBodyBinding::Entity { entity, .. } if owner != entity && enabled_body(world, entity) => {
            live_frame(world, entity).filter(|(_, active)| *active).map(|(frame, _)| frame)
        }
        _ => None,
    };
    let active = settings.base.enabled && active_a && enabled_body(world, owner) && frame_b.is_some();
    let geometry = JointGeometry::new(settings, frame_a, frame_b, None)?;
    Some(geometry.gizmo(settings, frame_a, frame_b, active))
}

/// Show the locked runtime anchors in Play or Pause, with authoring geometry for inactive joints.
pub fn effective_runtime_joint_gizmo_2d(world: &World, owner: Entity, kind: JointKind2D) -> Option<EffectiveJointGizmo2D> {
    world.get_resource::<PhysicsWorld2D>().and_then(|physics| physics.joint_gizmo(owner, kind))
        .or_else(|| effective_joint_gizmo_2d(world, owner, kind).map(|mut gizmo| { gizmo.active = false; gizmo }))
}

/// Convert an unscaled authoring anchor to world coordinates using the live hierarchy.
pub fn joint_anchor_local_to_world_2d(world: &World, entity: Entity, anchor: [f32; 2]) -> Option<Vec2> {
    let (frame, _) = live_frame(world, entity)?;
    let position = frame.pose * frame.scaled_offset(anchor);
    position.is_finite().then_some(position)
}

/// Convert a world-space drag target to an unscaled authoring anchor.
pub fn joint_anchor_world_to_local_2d(world: &World, entity: Entity, position: Vec2) -> Option<[f32; 2]> {
    let (frame, _) = live_frame(world, entity)?;
    unscaled_anchor(frame, position)
}

fn live_frame(world: &World, entity: Entity) -> Option<(TransformFrame, bool)> {
    let local = world.get::<LocalTransform>(entity)?;
    let (matrix, active) = live_physics_transform_2d(world, entity);
    let frame = TransformFrame::new(matrix, local);
    (frame.valid_pose() && frame.valid_scale()).then_some((frame, active))
}

fn enabled_body(world: &World, entity: Entity) -> bool {
    world.get::<RigidBody2D>(entity).is_some_and(|body| body.enabled)
}

fn unscaled_anchor(frame: TransformFrame, position: Vec2) -> Option<[f32; 2]> {
    let local = (frame.pose.rotation.inverse() * (position - frame.pose.translation)) / frame.signed_scale;
    local.is_finite().then(|| local.to_array())
}

/// Wrap a right-handed relative angle to (-π, π].
pub fn wrap_joint_angle_2d(angle_rad: f32) -> f32 {
    let angle = angle_rad % TAU;
    if angle <= -PI { angle + TAU } else if angle > PI { angle - TAU } else { angle }
}

pub(crate) fn effective_limits(limits: JointAngleLimits2D) -> JointAngleLimits2D {
    let defaults = JointAngleLimits2D::default();
    let min_angle_deg = finite_or(limits.min_angle_deg, defaults.min_angle_deg);
    let max_angle_deg = finite_or(limits.max_angle_deg, defaults.max_angle_deg).max(min_angle_deg);
    JointAngleLimits2D { min_angle_deg, max_angle_deg }
}

pub(crate) fn effective_motor(motor: JointMotor2D) -> JointMotor2D {
    JointMotor2D {
        target_speed_deg: finite_or(motor.target_speed_deg, 0.0),
        max_torque: finite_or(motor.max_torque, JointMotor2D::default().max_torque).max(0.0),
    }
}

pub(crate) fn effective_linear_limits(limits: JointLinearLimits2D) -> JointLinearLimits2D {
    let defaults = JointLinearLimits2D::default();
    let min_distance = finite_or(limits.min_distance, defaults.min_distance);
    let max_distance = finite_or(limits.max_distance, defaults.max_distance).max(min_distance);
    JointLinearLimits2D { min_distance, max_distance }
}

pub(crate) fn effective_linear_motor(motor: JointLinearMotor2D) -> JointLinearMotor2D {
    JointLinearMotor2D {
        target_speed: finite_or(motor.target_speed, 0.0),
        max_force: finite_or(motor.max_force, JointLinearMotor2D::default().max_force).max(0.0),
    }
}

pub(crate) fn effective_distance_2d(value: f32) -> f32 {
    finite_or(value, 1.0).max(0.0)
}

pub(crate) fn effective_axis_2d(axis: [f32; 2]) -> Vec2 {
    let v = Vec2::from_array(axis);
    if v.is_finite() && v.length_squared() > MIN_AXIS_LENGTH_SQ {
        v.normalize()
    } else {
        Vec2::X
    }
}

pub(crate) fn scaled_axis_2d(axis: [f32; 2], frame: TransformFrame) -> Vec2 {
    let scaled = frame.signed_scale * effective_axis_2d(axis);
    if scaled.is_finite() && scaled.length_squared() > MIN_AXIS_LENGTH_SQ {
        scaled.normalize()
    } else {
        Vec2::X
    }
}

pub(crate) fn effective_spring_stiffness(value: f32) -> f32 {
    finite_or(value, SpringJoint2D::default().stiffness).max(0.0)
}

pub(crate) fn effective_spring_damping(value: f32) -> f32 {
    finite_or(value, SpringJoint2D::default().damping).max(0.0)
}

#[derive(Clone, Copy)]
pub(crate) struct SpringSettings2D {
    pub stiffness: f32,
    pub damping: f32,
    pub model: JointSpringModel,
}

#[derive(Clone, Copy)]
pub(crate) struct JointSettings {
    pub kind: JointKind2D,
    pub base: FixedJoint2D,
    pub limits: Option<JointAngleLimits2D>,
    pub motor: Option<JointMotor2D>,
    pub linear_limits: Option<JointLinearLimits2D>,
    pub linear_motor: Option<JointLinearMotor2D>,
    pub local_axis: [f32; 2],
    pub auto_configure_distance: bool,
    pub target_distance: Option<f32>,
    pub max_distance_only: bool,
    pub spring: Option<SpringSettings2D>,
}

impl JointSettings {
    fn plain(kind: JointKind2D, base: FixedJoint2D) -> Self {
        Self {
            kind,
            base,
            limits: None,
            motor: None,
            linear_limits: None,
            linear_motor: None,
            local_axis: [1.0, 0.0],
            auto_configure_distance: false,
            target_distance: None,
            max_distance_only: false,
            spring: None,
        }
    }

    pub fn get(world: &World, owner: Entity, kind: JointKind2D) -> Option<Self> {
        Some(match kind {
            JointKind2D::Fixed => Self::plain(kind, *world.get::<FixedJoint2D>(owner)?),
            JointKind2D::Hinge => {
                let j = world.get::<HingeJoint2D>(owner)?;
                let mut s = Self::plain(kind, FixedJoint2D {
                    enabled: j.enabled,
                    connected_body: j.connected_body,
                    collide_connected: j.collide_connected,
                    auto_configure_connected_anchor: j.auto_configure_connected_anchor,
                    local_anchor_a: j.local_anchor_a,
                    local_anchor_b: j.local_anchor_b,
                    reference_angle_deg: j.reference_angle_deg,
                });
                s.limits = j.use_limits.then_some(j.limits);
                s.motor = j.use_motor.then_some(j.motor);
                s
            }
            JointKind2D::Distance => {
                let j = world.get::<DistanceJoint2D>(owner)?;
                let mut s = Self::plain(kind, FixedJoint2D {
                    enabled: j.enabled,
                    connected_body: j.connected_body,
                    collide_connected: j.collide_connected,
                    auto_configure_connected_anchor: j.auto_configure_connected_anchor,
                    local_anchor_a: j.local_anchor_a,
                    local_anchor_b: j.local_anchor_b,
                    reference_angle_deg: 0.0,
                });
                s.auto_configure_distance = j.auto_configure_distance;
                s.target_distance = Some(j.distance);
                s.max_distance_only = j.max_distance_only;
                s
            }
            JointKind2D::Spring => {
                let j = world.get::<SpringJoint2D>(owner)?;
                let mut s = Self::plain(kind, FixedJoint2D {
                    enabled: j.enabled,
                    connected_body: j.connected_body,
                    collide_connected: j.collide_connected,
                    auto_configure_connected_anchor: j.auto_configure_connected_anchor,
                    local_anchor_a: j.local_anchor_a,
                    local_anchor_b: j.local_anchor_b,
                    reference_angle_deg: 0.0,
                });
                s.auto_configure_distance = j.auto_configure_distance;
                s.target_distance = Some(j.rest_length);
                s.spring = Some(SpringSettings2D {
                    stiffness: j.stiffness,
                    damping: j.damping,
                    model: j.spring_model,
                });
                s
            }
            JointKind2D::Prismatic => {
                let j = world.get::<PrismaticJoint2D>(owner)?;
                let mut s = Self::plain(kind, FixedJoint2D {
                    enabled: j.enabled,
                    connected_body: j.connected_body,
                    collide_connected: j.collide_connected,
                    auto_configure_connected_anchor: j.auto_configure_connected_anchor,
                    local_anchor_a: j.local_anchor_a,
                    local_anchor_b: j.local_anchor_b,
                    reference_angle_deg: j.reference_angle_deg,
                });
                s.local_axis = j.local_axis;
                s.linear_limits = j.use_limits.then_some(j.limits);
                s.linear_motor = j.use_motor.then_some(j.motor);
                s
            }
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct AutoJointAlignment {
    pub local_anchor_b: Option<[f32; 2]>,
    pub reference_angle_deg: Option<f32>,
    pub distance: Option<f32>,
}

#[derive(Clone, Copy)]
pub(crate) struct JointGeometry {
    pub scaled_anchor_a: Vec2,
    pub scaled_anchor_b: Vec2,
    pub local_anchor_b: [f32; 2],
    pub reference_angle_deg: f32,
    pub frame1_angle: f32,
    pub frame2_angle: f32,
    pub target_distance: Option<f32>,
    pub alignment: Option<AutoJointAlignment>,
}

impl JointGeometry {
    pub fn new(settings: JointSettings, a: TransformFrame, b: Option<TransformFrame>, locked: Option<AutoJointAlignment>) -> Option<Self> {
        let base = settings.base;
        let scaled_anchor_a = a.scaled_offset(base.local_anchor_a);
        let anchor_a = a.pose * scaled_anchor_a;

        let (locked_anchor_b, locked_ref_angle) = if let Some(b_frame) = b.filter(|_| base.auto_configure_connected_anchor) {
            let anchor_b = match locked.and_then(|l| l.local_anchor_b) {
                Some(anchor) => anchor,
                None => unscaled_anchor(b_frame, anchor_a)?,
            };
            let ref_angle = match locked.and_then(|l| l.reference_angle_deg) {
                Some(angle) => angle,
                None => wrap_joint_angle_2d((b_frame.pose.rotation.inverse() * a.pose.rotation).angle()).to_degrees(),
            };
            (Some(anchor_b), Some(ref_angle))
        } else {
            (None, None)
        };

        let local_anchor_b = locked_anchor_b
            .unwrap_or_else(|| base.local_anchor_b.map(|value| finite_or(value, 0.0)));
        let reference_angle_deg = match (settings.kind, locked_ref_angle) {
            (JointKind2D::Fixed | JointKind2D::Prismatic, Some(angle)) => angle,
            _ => finite_or(base.reference_angle_deg, 0.0),
        };
        let scaled_anchor_b = b.map_or(Vec2::ZERO, |frame| frame.scaled_offset(local_anchor_b));
        let world_anchor_b = b.map(|frame| frame.pose * scaled_anchor_b);
        if !anchor_a.is_finite() || world_anchor_b.is_some_and(|pos| !pos.is_finite()) {
            return None;
        }

        let (target_distance, locked_distance) = if let Some(authored) = settings.target_distance {
            if settings.auto_configure_distance {
                if let Some(pos_b) = world_anchor_b {
                    let dist = locked.and_then(|l| l.distance)
                        .unwrap_or_else(|| anchor_a.distance(pos_b));
                    let dist = effective_distance_2d(dist);
                    (Some(dist), Some(dist))
                } else {
                    (Some(effective_distance_2d(authored)), None)
                }
            } else {
                (Some(effective_distance_2d(authored)), None)
            }
        } else {
            (None, None)
        };

        let (frame2_angle, frame1_angle) = if settings.kind == JointKind2D::Prismatic {
            let axis_a = scaled_axis_2d(settings.local_axis, a);
            let axis_angle_a = axis_a.y.atan2(axis_a.x);
            (axis_angle_a, wrap_joint_angle_2d(reference_angle_deg.to_radians() + axis_angle_a))
        } else {
            (0.0, wrap_joint_angle_2d(reference_angle_deg.to_radians()))
        };

        let alignment = (locked_anchor_b.is_some() || locked_distance.is_some()).then_some(AutoJointAlignment {
            local_anchor_b: locked_anchor_b,
            reference_angle_deg: locked_ref_angle,
            distance: locked_distance,
        });

        Some(Self {
            scaled_anchor_a,
            scaled_anchor_b,
            local_anchor_b,
            reference_angle_deg,
            frame1_angle,
            frame2_angle,
            target_distance,
            alignment,
        })
    }

    pub fn gizmo(self, settings: JointSettings, a: TransformFrame, b: Option<TransformFrame>, active: bool) -> EffectiveJointGizmo2D {
        let angle_a_rad = a.pose.rotation.angle();
        let angle_b_rad = b.map_or(0.0, |frame| frame.pose.rotation.angle());
        let is_prismatic = settings.kind == JointKind2D::Prismatic;
        let is_distance_like = matches!(settings.kind, JointKind2D::Distance | JointKind2D::Spring);
        EffectiveJointGizmo2D {
            active,
            auto_configure_connected_anchor: settings.base.auto_configure_connected_anchor,
            center_a: a.pose.translation,
            center_b: b.map(|frame| frame.pose.translation),
            world_anchor_a: a.pose * self.scaled_anchor_a,
            world_anchor_b: b.map(|frame| frame.pose * self.scaled_anchor_b),
            local_anchor_b: self.local_anchor_b,
            reference_angle_deg: self.reference_angle_deg,
            angle_a_rad,
            base_angle_rad: wrap_joint_angle_2d(angle_b_rad + self.frame1_angle),
            limits: settings.limits.map(effective_limits),
            world_axis_a: if is_prismatic { Vec2::from_angle(angle_a_rad + self.frame2_angle) } else { Vec2::X },
            world_axis_b: if is_prismatic { b.map(|frame| Vec2::from_angle(frame.pose.rotation.angle() + self.frame1_angle)) } else { None },
            linear_limits: settings.linear_limits.map(effective_linear_limits),
            target_distance: if is_distance_like { self.target_distance } else { None },
            max_distance_only: settings.kind == JointKind2D::Distance && settings.max_distance_only,
        }
    }
}
