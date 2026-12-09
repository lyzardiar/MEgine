use crate::{RuntimeBodyBinding, components2d::finite_or, transforms2d::{TransformFrame, hierarchy_transform}};
use me_base::{DVec2, Vec2};
use me_ecs::{Component, Entity, LocalTransform, Resource, World, bevy_ecs};
use std::collections::HashMap;

/// Supplies scene ownership when a world contains more than one scene instance.
#[derive(Resource)]
pub struct WheelJointSceneFilter2D(pub fn(&World, Entity, Entity) -> bool);

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct WheelJoint2D {
    pub enabled: bool,
    pub connected_body: RuntimeBodyBinding,
    pub local_anchor_a: [f32; 2],
    pub auto_configure_connected_anchor: bool,
    pub local_anchor_b: [f32; 2],
    pub suspension_axis_deg: f32,
    pub frequency_hz: f32,
    pub damping_ratio: f32,
    pub motor_enabled: bool,
    pub target_speed_deg_per_sec: f32,
    pub max_motor_torque: f32,
    pub collide_connected: bool,
}

impl Default for WheelJoint2D {
    fn default() -> Self {
        Self { enabled: true, connected_body: RuntimeBodyBinding::Unassigned, local_anchor_a: [0.0; 2],
            auto_configure_connected_anchor: true, local_anchor_b: [0.0; 2], suspension_axis_deg: 90.0,
            frequency_hz: 2.0, damping_ratio: 0.7, motor_enabled: false, target_speed_deg_per_sec: 0.0,
            max_motor_torque: 100.0, collide_connected: false }
    }
}

impl WheelJoint2D {
    pub fn normalized(self) -> Self {
        let mut angle = finite_or(self.suspension_axis_deg, 90.0) % 360.0;
        if angle >= 180.0 { angle -= 360.0; }
        if angle < -180.0 { angle += 360.0; }
        Self { local_anchor_a: self.local_anchor_a.map(|value| canonical(finite_or(value, 0.0))),
            local_anchor_b: self.local_anchor_b.map(|value| canonical(finite_or(value, 0.0))), suspension_axis_deg: canonical(angle),
            frequency_hz: canonical(finite_or(self.frequency_hz, 0.0).max(0.0)), damping_ratio: canonical(finite_or(self.damping_ratio, 0.7).clamp(0.0, 1.0)),
            target_speed_deg_per_sec: canonical(finite_or(self.target_speed_deg_per_sec, 0.0)), max_motor_torque: canonical(finite_or(self.max_motor_torque, 0.0).max(0.0)), ..self }
    }

    pub fn needs_normalization(self, normalized: Self) -> bool {
        self != normalized || self.numbers().any(|value| value.to_bits() == (-0.0f32).to_bits())
    }

    fn numbers(self) -> impl Iterator<Item = f32> {
        self.local_anchor_a.into_iter().chain(self.local_anchor_b).chain([self.suspension_axis_deg, self.frequency_hz,
            self.damping_ratio, self.target_speed_deg_per_sec, self.max_motor_torque])
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelJointFrame2D {
    pub position: Vec2,
    pub angle_rad: f32,
    pub signed_scale: Vec2,
}

impl WheelJointFrame2D {
    pub(crate) fn from_transform(frame: TransformFrame) -> Option<Self> {
        (frame.valid_pose() && frame.valid_scale()).then_some(Self {
            position: frame.pose.translation, angle_rad: frame.pose.rotation.angle(), signed_scale: frame.signed_scale })
    }

    pub(crate) fn world_anchor_wide(self, anchor: [f32; 2]) -> DVec2 {
        self.position.as_dvec2() + DVec2::from_angle(f64::from(self.angle_rad))
            .rotate(self.signed_scale.as_dvec2() * DVec2::from_array(anchor.map(f64::from)))
    }

    pub fn world_anchor(self, anchor: [f32; 2]) -> Option<Vec2> {
        let point = self.world_anchor_wide(anchor).as_vec2();
        point.is_finite().then_some(point)
    }

    pub fn local_anchor(self, point: Vec2) -> Option<[f32; 2]> { self.local_anchor_wide(point.as_dvec2()) }

    fn local_anchor_wide(self, point: DVec2) -> Option<[f32; 2]> {
        let anchor = (DVec2::from_angle(-f64::from(self.angle_rad)).rotate(point - self.position.as_dvec2()) / self.signed_scale.as_dvec2()).as_vec2();
        anchor.is_finite().then(|| anchor.to_array().map(canonical))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelJointGeometry2D {
    pub anchor_a: Vec2,
    pub anchor_b: Vec2,
    pub axis: Vec2,
}

pub fn wheel_joint_frame_2d(world: &World, entity: Entity) -> Option<WheelJointFrame2D> {
    let local = world.get::<LocalTransform>(entity)?;
    let node = hierarchy_transform(world, entity, &mut HashMap::new());
    if !node.complete { return None; }
    WheelJointFrame2D::from_transform(TransformFrame::new(node.matrix, local))
}

pub fn capture_wheel_joint_anchor_2d(a: WheelJointFrame2D, b: WheelJointFrame2D, local_anchor_a: [f32; 2]) -> Option<[f32; 2]> {
    b.local_anchor_wide(a.world_anchor_wide(local_anchor_a))
}

pub(crate) fn suspension_axis(b: WheelJointFrame2D, joint: WheelJoint2D) -> DVec2 {
    DVec2::from_angle(f64::from(b.angle_rad) + f64::from(joint.suspension_axis_deg).to_radians())
}

pub fn wheel_joint_geometry_2d(a: WheelJointFrame2D, b: WheelJointFrame2D, joint: WheelJoint2D) -> Option<WheelJointGeometry2D> {
    let joint = joint.normalized();
    let axis = suspension_axis(b, joint).as_vec2();
    axis.is_finite().then_some(WheelJointGeometry2D { anchor_a: a.world_anchor(joint.local_anchor_a)?, anchor_b: b.world_anchor(joint.local_anchor_b)?, axis })
}

fn canonical(value: f32) -> f32 { if value == 0.0 { 0.0 } else { value } }
