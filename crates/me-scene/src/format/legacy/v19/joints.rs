//! Archived authoring fields introduced by MSCENE19.

use crate::{SerializedFixedJoint2D, SerializedHingeJoint2D};
use me_physics::{JointAngleLimits2D, JointMotor2D, SerializedBodyBinding};
use rkyv::{Archive, Deserialize};

#[derive(Archive, Deserialize)]
enum BodyBindingV19 {
    Unassigned,
    Entity(u64),
    Missing(u64),
}

impl From<BodyBindingV19> for SerializedBodyBinding {
    fn from(binding: BodyBindingV19) -> Self {
        match binding {
            BodyBindingV19::Unassigned => Self::Unassigned,
            BodyBindingV19::Entity(id) => Self::Entity(id),
            BodyBindingV19::Missing(id) => Self::Missing(id),
        }
    }
}

#[derive(Archive, Deserialize)]
pub(in crate::format::legacy) struct FixedJointV19 {
    enabled: bool,
    connected_body: BodyBindingV19,
    collide_connected: bool,
    auto_configure_connected_anchor: bool,
    local_anchor_a: [f32; 2],
    local_anchor_b: [f32; 2],
    reference_angle_deg: f32,
}

impl From<FixedJointV19> for SerializedFixedJoint2D {
    fn from(joint: FixedJointV19) -> Self {
        Self { enabled: joint.enabled, connected_body: joint.connected_body.into(), collide_connected: joint.collide_connected,
            auto_configure_connected_anchor: joint.auto_configure_connected_anchor, local_anchor_a: joint.local_anchor_a,
            local_anchor_b: joint.local_anchor_b, reference_angle_deg: joint.reference_angle_deg }
    }
}

#[derive(Archive, Deserialize)]
struct JointLimitsV19 {
    min_angle_deg: f32,
    max_angle_deg: f32,
}

#[derive(Archive, Deserialize)]
struct JointMotorV19 {
    target_speed_deg: f32,
    max_torque: f32,
}

#[derive(Archive, Deserialize)]
pub(in crate::format::legacy) struct HingeJointV19 {
    enabled: bool,
    connected_body: BodyBindingV19,
    collide_connected: bool,
    auto_configure_connected_anchor: bool,
    local_anchor_a: [f32; 2],
    local_anchor_b: [f32; 2],
    reference_angle_deg: f32,
    use_limits: bool,
    limits: JointLimitsV19,
    use_motor: bool,
    motor: JointMotorV19,
}

impl From<HingeJointV19> for SerializedHingeJoint2D {
    fn from(joint: HingeJointV19) -> Self {
        let JointLimitsV19 { min_angle_deg, max_angle_deg } = joint.limits;
        let JointMotorV19 { target_speed_deg, max_torque } = joint.motor;
        Self { enabled: joint.enabled, connected_body: joint.connected_body.into(), collide_connected: joint.collide_connected,
            auto_configure_connected_anchor: joint.auto_configure_connected_anchor, local_anchor_a: joint.local_anchor_a,
            local_anchor_b: joint.local_anchor_b, reference_angle_deg: joint.reference_angle_deg,
            use_limits: joint.use_limits, limits: JointAngleLimits2D { min_angle_deg, max_angle_deg },
            use_motor: joint.use_motor, motor: JointMotor2D { target_speed_deg, max_torque } }
    }
}
