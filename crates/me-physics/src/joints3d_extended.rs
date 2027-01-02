//! Extended authored 3D joints (Distance, Spring, Prismatic) and archive types.

use crate::joint_binding::JointSpringModel;
use crate::reflect_macros::{joint_types_3d, reflect_type};
use me_base::{FieldKind, TypeUuid};
use me_ecs::{Component, LocalTransform, WorldTransform, bevy_ecs};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[repr(C)]
#[derive(
    Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[serde(default)]
pub struct JointLinearLimits3D {
    pub min_distance: f32,
    pub max_distance: f32,
}

impl Default for JointLinearLimits3D {
    fn default() -> Self {
        Self { min_distance: -1.0, max_distance: 1.0 }
    }
}

#[repr(C)]
#[derive(
    Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[serde(default)]
pub struct JointLinearMotor3D {
    pub target_speed: f32,
    pub max_force: f32,
}

impl Default for JointLinearMotor3D {
    fn default() -> Self {
        Self { target_speed: 0.0, max_force: 1000.0 }
    }
}

joint_types_3d!(
    DistanceJoint3D,
    SerializedDistanceJoint3D,
    auto: false,
    auto_configure_distance: bool = true,
    distance: f32 = 1.0,
    max_distance_only: bool = false,
);

joint_types_3d!(
    SpringJoint3D,
    SerializedSpringJoint3D,
    auto: false,
    auto_configure_distance: bool = true,
    rest_length: f32 = 1.0,
    stiffness: f32 = 100.0,
    damping: f32 = 10.0,
    spring_model: JointSpringModel = JointSpringModel::ForceBased,
);

joint_types_3d!(
    PrismaticJoint3D,
    SerializedPrismaticJoint3D,
    auto: true,
    local_axis_a: [f32; 3] = [1.0, 0.0, 0.0],
    local_axis_b: [f32; 3] = [1.0, 0.0, 0.0],
    reference_angle_deg: f32 = 0.0,
    use_limits: bool = false,
    limits: JointLinearLimits3D = JointLinearLimits3D::default(),
    use_motor: bool = false,
    motor: JointLinearMotor3D = JointLinearMotor3D::default(),
);

reflect_type!(JointLinearLimits3D, true, [
    min_distance: f32 => FieldKind::F32, None;
    max_distance: f32 => FieldKind::F32, None;
]);

reflect_type!(JointLinearMotor3D, true, [
    target_speed: f32 => FieldKind::F32, None;
    max_force: f32 => FieldKind::F32, None;
]);

reflect_type!(DistanceJoint3D, false, [
    enabled: bool => FieldKind::Bool, None;
    collide_connected: bool => FieldKind::Bool, None;
    auto_configure_connected_anchor: bool => FieldKind::Bool, None;
    local_anchor_a: [f32; 3] => FieldKind::Vec3, None;
    local_anchor_b: [f32; 3] => FieldKind::Vec3, None;
    auto_configure_distance: bool => FieldKind::Bool, None;
    distance: f32 => FieldKind::F32, None;
    max_distance_only: bool => FieldKind::Bool, None;
]);

reflect_type!(SpringJoint3D, false, [
    enabled: bool => FieldKind::Bool, None;
    collide_connected: bool => FieldKind::Bool, None;
    auto_configure_connected_anchor: bool => FieldKind::Bool, None;
    local_anchor_a: [f32; 3] => FieldKind::Vec3, None;
    local_anchor_b: [f32; 3] => FieldKind::Vec3, None;
    auto_configure_distance: bool => FieldKind::Bool, None;
    rest_length: f32 => FieldKind::F32, None;
    stiffness: f32 => FieldKind::F32, None;
    damping: f32 => FieldKind::F32, None;
    spring_model: JointSpringModel => FieldKind::Struct(TypeUuid::from_name("me.physics.JointSpringModel")), None;
]);

reflect_type!(PrismaticJoint3D, false, [
    enabled: bool => FieldKind::Bool, None;
    collide_connected: bool => FieldKind::Bool, None;
    auto_configure_connected_anchor: bool => FieldKind::Bool, None;
    local_anchor_a: [f32; 3] => FieldKind::Vec3, None;
    local_anchor_b: [f32; 3] => FieldKind::Vec3, None;
    local_axis_a: [f32; 3] => FieldKind::Vec3, None;
    local_axis_b: [f32; 3] => FieldKind::Vec3, None;
    reference_angle_deg: f32 => FieldKind::F32, None;
    use_limits: bool => FieldKind::Bool, None;
    limits: JointLinearLimits3D => FieldKind::Struct(TypeUuid::from_name("me.physics.JointLinearLimits3D")), None;
    use_motor: bool => FieldKind::Bool, None;
    motor: JointLinearMotor3D => FieldKind::Struct(TypeUuid::from_name("me.physics.JointLinearMotor3D")), None;
]);
