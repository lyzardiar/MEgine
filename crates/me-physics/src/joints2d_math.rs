//! Shared authoring and simulation geometry for the right-handed XY plane.

use crate::{FixedJoint2D, HingeJoint2D, JointAngleLimits2D, JointKind2D, JointMotor2D, PhysicsWorld2D, RigidBody2D, RuntimeBodyBinding,
    components2d::finite_or, live_physics_transform_2d, transforms2d::TransformFrame};
use me_base::Vec2;
use me_ecs::{Entity, LocalTransform, World};
use std::f32::consts::{PI, TAU};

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
    /// World direction of hinge zero, measured from +X in counterclockwise radians.
    pub base_angle_rad: f32,
    pub limits: Option<JointAngleLimits2D>,
}

/// Preview authoring geometry. Auto anchors and fixed reference angles follow live edits.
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
    let geometry = JointGeometry::new(settings.base, kind, frame_a, frame_b, None)?;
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

#[derive(Clone, Copy)]
pub(crate) struct JointSettings {
    pub base: FixedJoint2D,
    pub limits: Option<JointAngleLimits2D>,
    pub motor: Option<JointMotor2D>,
}

impl JointSettings {
    pub fn get(world: &World, owner: Entity, kind: JointKind2D) -> Option<Self> {
        Some(match kind {
            JointKind2D::Fixed => Self { base: *world.get::<FixedJoint2D>(owner)?, limits: None, motor: None },
            JointKind2D::Hinge => {
                let hinge = world.get::<HingeJoint2D>(owner)?;
                let base = FixedJoint2D {
                    enabled: hinge.enabled,
                    connected_body: hinge.connected_body,
                    collide_connected: hinge.collide_connected,
                    auto_configure_connected_anchor: hinge.auto_configure_connected_anchor,
                    local_anchor_a: hinge.local_anchor_a,
                    local_anchor_b: hinge.local_anchor_b,
                    reference_angle_deg: hinge.reference_angle_deg,
                };
                Self { base, limits: hinge.use_limits.then_some(hinge.limits), motor: hinge.use_motor.then_some(hinge.motor) }
            }
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct AutoJointAlignment {
    pub local_anchor_b: [f32; 2],
    pub reference_angle_deg: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct JointGeometry {
    pub scaled_anchor_a: Vec2,
    pub scaled_anchor_b: Vec2,
    pub local_anchor_b: [f32; 2],
    pub reference_angle_deg: f32,
    pub alignment: Option<AutoJointAlignment>,
}

impl JointGeometry {
    pub fn new(base: FixedJoint2D, kind: JointKind2D, a: TransformFrame, b: Option<TransformFrame>, locked: Option<AutoJointAlignment>) -> Option<Self> {
        let scaled_anchor_a = a.scaled_offset(base.local_anchor_a);
        let anchor_a = a.pose * scaled_anchor_a;
        let alignment = if let Some(b) = b.filter(|_| base.auto_configure_connected_anchor) {
            Some(match locked {
                Some(alignment) => alignment,
                None => AutoJointAlignment {
                    local_anchor_b: unscaled_anchor(b, anchor_a)?,
                    reference_angle_deg: wrap_joint_angle_2d((b.pose.rotation.inverse() * a.pose.rotation).angle()).to_degrees(),
                },
            })
        } else {
            None
        };
        let local_anchor_b = alignment.map_or_else(|| base.local_anchor_b.map(|value| finite_or(value, 0.0)), |alignment| alignment.local_anchor_b);
        let reference_angle_deg = match (kind, alignment) {
            (JointKind2D::Fixed, Some(alignment)) => alignment.reference_angle_deg,
            _ => finite_or(base.reference_angle_deg, 0.0),
        };
        let scaled_anchor_b = b.map_or(Vec2::ZERO, |frame| frame.scaled_offset(local_anchor_b));
        (anchor_a.is_finite() && b.is_none_or(|frame| (frame.pose * scaled_anchor_b).is_finite()))
            .then_some(Self { scaled_anchor_a, scaled_anchor_b, local_anchor_b, reference_angle_deg, alignment })
    }

    pub fn gizmo(self, settings: JointSettings, a: TransformFrame, b: Option<TransformFrame>, active: bool) -> EffectiveJointGizmo2D {
        let angle_a_rad = a.pose.rotation.angle();
        let angle_b_rad = b.map_or(0.0, |frame| frame.pose.rotation.angle());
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
            base_angle_rad: wrap_joint_angle_2d(angle_b_rad + wrap_joint_angle_2d(self.reference_angle_deg.to_radians())),
            limits: settings.limits.map(effective_limits),
        }
    }
}
