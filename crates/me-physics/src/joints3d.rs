//! Authored 3D joint components and their scene-independent archive types.

use crate::reflect_macros::{joint_types_3d, reflect_type};
use me_base::{FieldKind, TypeUuid};
use me_ecs::{Component, LocalTransform, WorldTransform, bevy_ecs};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum JointKind3D { Fixed, Hinge, Distance, Spring, Prismatic, Configurable }

pub use crate::joint_binding::JointSpringModel;
pub use crate::joints3d_configurable::{
    ConfigurableJoint3D, JointAngularLimit3D, JointDrive3D, JointLinearLimit3D, JointMotion3D,
    JointReaction3D, SerializedConfigurableJoint3D, orthonormal_frame_3d,
    validate_configurable_axes,
};
pub use crate::joints3d_extended::{
    DistanceJoint3D, JointLinearLimits3D, JointLinearMotor3D, PrismaticJoint3D,
    SerializedDistanceJoint3D, SerializedPrismaticJoint3D, SerializedSpringJoint3D,
    SpringJoint3D,
};

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct JointAngleLimits3D {
    pub min_angle_deg: f32,
    pub max_angle_deg: f32,
}

impl Default for JointAngleLimits3D {
    fn default() -> Self { Self { min_angle_deg: -45.0, max_angle_deg: 45.0 } }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct JointMotor3D {
    /// Right-handed angular speed of the host relative to the connected body.
    pub target_speed_deg: f32,
    pub max_torque: f32,
}

impl Default for JointMotor3D {
    fn default() -> Self { Self { target_speed_deg: 0.0, max_torque: 1000.0 } }
}

joint_types_3d!(FixedJoint3D, SerializedFixedJoint3D, auto: true,
    reference_rotation: [f32; 4] = [0.0, 0.0, 0.0, 1.0],
);
joint_types_3d!(HingeJoint3D, SerializedHingeJoint3D, auto: true,
    local_axis_a: [f32; 3] = [1.0, 0.0, 0.0],
    local_axis_b: [f32; 3] = [1.0, 0.0, 0.0],
    reference_angle_deg: f32 = 0.0,
    use_limits: bool = false,
    limits: JointAngleLimits3D = JointAngleLimits3D::default(),
    use_motor: bool = false,
    motor: JointMotor3D = JointMotor3D::default(),
);

reflect_type!(JointAngleLimits3D, true, [
    min_angle_deg: f32 => FieldKind::F32, Some((-180.0, 180.0));
    max_angle_deg: f32 => FieldKind::F32, Some((-180.0, 180.0));
]);
reflect_type!(JointMotor3D, true, [
    target_speed_deg: f32 => FieldKind::F32, None;
    max_torque: f32 => FieldKind::F32, None;
]);
reflect_type!(FixedJoint3D, false, [
    enabled: bool => FieldKind::Bool, None;
    collide_connected: bool => FieldKind::Bool, None;
    auto_configure_connected_anchor: bool => FieldKind::Bool, None;
    local_anchor_a: [f32; 3] => FieldKind::Vec3, None;
    local_anchor_b: [f32; 3] => FieldKind::Vec3, None;
    reference_rotation: [f32; 4] => FieldKind::Quat, None;
]);
reflect_type!(HingeJoint3D, false, [
    enabled: bool => FieldKind::Bool, None;
    collide_connected: bool => FieldKind::Bool, None;
    auto_configure_connected_anchor: bool => FieldKind::Bool, None;
    local_anchor_a: [f32; 3] => FieldKind::Vec3, None;
    local_anchor_b: [f32; 3] => FieldKind::Vec3, None;
    local_axis_a: [f32; 3] => FieldKind::Vec3, None;
    local_axis_b: [f32; 3] => FieldKind::Vec3, None;
    reference_angle_deg: f32 => FieldKind::F32, None;
    use_limits: bool => FieldKind::Bool, None;
    limits: JointAngleLimits3D => FieldKind::Struct(TypeUuid::from_name("me.physics.JointAngleLimits3D")), None;
    use_motor: bool => FieldKind::Bool, None;
    motor: JointMotor3D => FieldKind::Struct(TypeUuid::from_name("me.physics.JointMotor3D")), None;
]);
