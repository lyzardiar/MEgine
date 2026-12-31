//! Extended authored 3D joints (Distance, Spring, Prismatic) and archive types.

use crate::joint_binding::JointSpringModel;
use crate::{RigidBody3D, RuntimeBodyBinding, SerializedBodyBinding};
use me_base::{
    FieldConstraints, FieldKind, FieldMeta, ReflectedType, SchemaVersion, TypeMeta, TypeUuid,
};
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

macro_rules! extended_joint_types {
    (
        $live:ident, $archive:ident, auto: $auto_default:expr,
        $( $field:ident: $ty:ty = $default:expr ),* $(,)?
    ) => {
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
                Self {
                    enabled: true,
                    connected_body: RuntimeBodyBinding::Unassigned,
                    collide_connected: false,
                    auto_configure_connected_anchor: $auto_default,
                    local_anchor_a: [0.0; 3],
                    local_anchor_b: [0.0; 3],
                    $($field: $default,)*
                }
            }
        }

        #[derive(
            Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize,
            RkyvDeserialize,
        )]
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
            fn default() -> Self {
                $live::default().into()
            }
        }

        impl From<$live> for $archive {
            fn from(joint: $live) -> Self {
                Self {
                    enabled: joint.enabled,
                    connected_body: joint.connected_body.into(),
                    collide_connected: joint.collide_connected,
                    auto_configure_connected_anchor: joint.auto_configure_connected_anchor,
                    local_anchor_a: joint.local_anchor_a,
                    local_anchor_b: joint.local_anchor_b,
                    $($field: joint.$field,)*
                }
            }
        }

        impl $archive {
            pub fn with_resolved_body(self, connected_body: RuntimeBodyBinding) -> $live {
                $live {
                    enabled: self.enabled,
                    connected_body,
                    collide_connected: self.collide_connected,
                    auto_configure_connected_anchor: self.auto_configure_connected_anchor,
                    local_anchor_a: self.local_anchor_a,
                    local_anchor_b: self.local_anchor_b,
                    $($field: self.$field,)*
                }
            }
        }
    };
}

extended_joint_types!(
    DistanceJoint3D,
    SerializedDistanceJoint3D,
    auto: false,
    auto_configure_distance: bool = true,
    distance: f32 = 1.0,
    max_distance_only: bool = false,
);

extended_joint_types!(
    SpringJoint3D,
    SerializedSpringJoint3D,
    auto: false,
    auto_configure_distance: bool = true,
    rest_length: f32 = 1.0,
    stiffness: f32 = 100.0,
    damping: f32 = 10.0,
    spring_model: JointSpringModel = JointSpringModel::ForceBased,
);

extended_joint_types!(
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

macro_rules! reflected_field {
    ($owner:ty, $field:ident, $ty:ty, $kind:expr, $range:expr) => {
        FieldMeta {
            name: stringify!($field),
            kind: $kind,
            offset: std::mem::offset_of!($owner, $field),
            size: std::mem::size_of::<$ty>(),
            constraints: FieldConstraints { range: $range, step: None, read_only: false },
        }
    };
}

macro_rules! reflect_type {
    ($owner:ident, $pod:expr, [$($field:ident: $ty:ty => $kind:expr, $range:expr);* $(;)?]) => {
        impl ReflectedType for $owner {
            fn type_meta() -> TypeMeta {
                const NAME: &str = concat!("me.physics.", stringify!($owner));
                const FIELDS: &[FieldMeta] = &[
                    $(reflected_field!($owner, $field, $ty, $kind, $range),)*
                ];
                TypeMeta {
                    name: NAME,
                    uuid: TypeUuid::from_name(NAME),
                    version: SchemaVersion(1),
                    size: std::mem::size_of::<Self>(),
                    align: std::mem::align_of::<Self>(),
                    is_pod: $pod,
                    fields: FIELDS,
                }
            }
        }
    };
}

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
