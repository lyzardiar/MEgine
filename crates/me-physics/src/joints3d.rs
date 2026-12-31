//! Authored 3D joint components and their scene-independent archive types.

use crate::{RigidBody3D, RuntimeBodyBinding, SerializedBodyBinding};
use me_base::{FieldConstraints, FieldKind, FieldMeta, ReflectedType, SchemaVersion, TypeMeta, TypeUuid};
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

// The live and archived representations share field order and defaults. The
// scene loader supplies the binding after resolving all stable IDs.
macro_rules! joint_types {
    ($live:ident, $archive:ident, $( $field:ident: $ty:ty = $default:expr ),* $(,)?) => {
        #[derive(Component, Clone, Copy, Debug, PartialEq)]
        #[require(RigidBody3D, LocalTransform, WorldTransform)]
        pub struct $live {
            pub enabled: bool,
            pub connected_body: RuntimeBodyBinding,
            pub collide_connected: bool,
            pub auto_configure_connected_anchor: bool,
            pub local_anchor_a: [f32; 3],
            pub local_anchor_b: [f32; 3],
            $(pub $field: $ty,)*
        }

        impl Default for $live {
            fn default() -> Self {
                Self { enabled: true, connected_body: RuntimeBodyBinding::Unassigned, collide_connected: false,
                    auto_configure_connected_anchor: true, local_anchor_a: [0.0; 3], local_anchor_b: [0.0; 3], $($field: $default,)* }
            }
        }

        #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
        #[serde(default)]
        pub struct $archive {
            pub enabled: bool,
            pub connected_body: SerializedBodyBinding,
            pub collide_connected: bool,
            pub auto_configure_connected_anchor: bool,
            pub local_anchor_a: [f32; 3],
            pub local_anchor_b: [f32; 3],
            $(pub $field: $ty,)*
        }

        impl Default for $archive {
            fn default() -> Self { $live::default().into() }
        }

        impl From<$live> for $archive {
            fn from(joint: $live) -> Self {
                Self { enabled: joint.enabled, connected_body: joint.connected_body.into(), collide_connected: joint.collide_connected,
                    auto_configure_connected_anchor: joint.auto_configure_connected_anchor, local_anchor_a: joint.local_anchor_a,
                    local_anchor_b: joint.local_anchor_b, $($field: joint.$field,)* }
            }
        }

        impl $archive {
            pub fn with_resolved_body(self, connected_body: RuntimeBodyBinding) -> $live {
                $live { enabled: self.enabled, connected_body, collide_connected: self.collide_connected,
                    auto_configure_connected_anchor: self.auto_configure_connected_anchor, local_anchor_a: self.local_anchor_a,
                    local_anchor_b: self.local_anchor_b, $($field: self.$field,)* }
            }
        }
    };
}

joint_types!(FixedJoint3D, SerializedFixedJoint3D, reference_rotation: [f32; 4] = [0.0, 0.0, 0.0, 1.0]);
joint_types!(HingeJoint3D, SerializedHingeJoint3D,
    local_axis_a: [f32; 3] = [1.0, 0.0, 0.0],
    local_axis_b: [f32; 3] = [1.0, 0.0, 0.0],
    reference_angle_deg: f32 = 0.0,
    use_limits: bool = false,
    limits: JointAngleLimits3D = JointAngleLimits3D::default(),
    use_motor: bool = false,
    motor: JointMotor3D = JointMotor3D::default(),
);

macro_rules! reflected_field {
    ($owner:ty, $field:ident, $ty:ty, $kind:expr, $range:expr) => {
        FieldMeta { name: stringify!($field), kind: $kind, offset: std::mem::offset_of!($owner, $field), size: std::mem::size_of::<$ty>(),
            constraints: FieldConstraints { range: $range, step: None, read_only: false } }
    };
}

macro_rules! reflect_type {
    ($owner:ident, $pod:expr, [$($field:ident: $ty:ty => $kind:expr, $range:expr);* $(;)?]) => {
        impl ReflectedType for $owner {
            fn type_meta() -> TypeMeta {
                const NAME: &str = concat!("me.physics.", stringify!($owner));
                const FIELDS: &[FieldMeta] = &[$(reflected_field!($owner, $field, $ty, $kind, $range),)*];
                TypeMeta { name: NAME, uuid: TypeUuid::from_name(NAME), version: SchemaVersion(1),
                    size: std::mem::size_of::<Self>(), align: std::mem::align_of::<Self>(), is_pod: $pod, fields: FIELDS }
            }
        }
    };
}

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
