//! Configurable 6-DOF 3D joint component, motion/limit/drive types, and archive representation.

use crate::joint_binding::JointSpringModel;
use crate::{RigidBody3D, RuntimeBodyBinding, SerializedBodyBinding};
use me_base::{
    FieldConstraints, FieldKind, FieldMeta, Mat3, Quat, ReflectedType, SchemaVersion, TypeMeta,
    TypeUuid, Vec3,
};
use me_ecs::{Component, LocalTransform, WorldTransform, bevy_ecs};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

const MIN_AXIS_LENGTH: f32 = 1e-6;

/// Per-axis degree-of-freedom mode for [`ConfigurableJoint3D`].
#[repr(u8)]
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize,
    RkyvDeserialize,
)]
pub enum JointMotion3D {
    Locked = 0,
    Limited = 1,
    #[default]
    Free = 2,
}

impl JointMotion3D {
    pub fn is_locked(self) -> bool {
        self == Self::Locked
    }

    pub fn is_limited(self) -> bool {
        self == Self::Limited
    }

    pub fn is_free(self) -> bool {
        self == Self::Free
    }
}

/// Linear `[min, max]` limit bounds along one axis of a [`ConfigurableJoint3D`].
#[repr(C)]
#[derive(
    Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[serde(default)]
pub struct JointLinearLimit3D {
    pub min: f32,
    pub max: f32,
}

impl Default for JointLinearLimit3D {
    fn default() -> Self {
        Self { min: -1.0, max: 1.0 }
    }
}

/// Angular `[min_deg, max_deg]` limit bounds around one axis of a [`ConfigurableJoint3D`].
#[repr(C)]
#[derive(
    Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[serde(default)]
pub struct JointAngularLimit3D {
    pub min_deg: f32,
    pub max_deg: f32,
}

impl Default for JointAngularLimit3D {
    fn default() -> Self {
        Self { min_deg: -45.0, max_deg: 45.0 }
    }
}

/// Per-axis PD spring / velocity drive configuration for [`ConfigurableJoint3D`].
#[repr(C)]
#[derive(
    Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[serde(default)]
pub struct JointDrive3D {
    pub stiffness: f32,
    pub damping: f32,
    pub max_force: f32,
    pub model: JointSpringModel,
}

impl Default for JointDrive3D {
    fn default() -> Self {
        Self {
            stiffness: 0.0,
            damping: 0.0,
            max_force: 1000.0,
            model: JointSpringModel::ForceBased,
        }
    }
}

impl JointDrive3D {
    pub fn is_active(self) -> bool {
        self.stiffness > 0.0 || self.damping > 0.0
    }
}

/// Post-step solver reaction telemetry and breakage status for a 3D joint.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct JointReaction3D {
    pub force: f32,
    pub torque: f32,
    pub broken: bool,
}

/// Authored 6-DOF configurable physics joint with per-axis lock/limit/free modes,
/// independent linear and angular limits, PD drives, orthonormal primary/secondary axes,
/// softness coefficients, and break force/torque thresholds.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[require(RigidBody3D, LocalTransform, WorldTransform)]
pub struct ConfigurableJoint3D {
    pub enabled: bool,
    pub connected_body: RuntimeBodyBinding,
    pub collide_connected: bool,
    pub auto_configure_connected_anchor: bool,
    pub local_anchor_a: [f32; 3],
    pub local_anchor_b: [f32; 3],
    pub local_axis_a: [f32; 3],
    pub local_secondary_axis_a: [f32; 3],
    pub local_axis_b: [f32; 3],
    pub local_secondary_axis_b: [f32; 3],
    pub x_motion: JointMotion3D,
    pub y_motion: JointMotion3D,
    pub z_motion: JointMotion3D,
    pub angular_x_motion: JointMotion3D,
    pub angular_y_motion: JointMotion3D,
    pub angular_z_motion: JointMotion3D,
    pub linear_limit_x: JointLinearLimit3D,
    pub linear_limit_y: JointLinearLimit3D,
    pub linear_limit_z: JointLinearLimit3D,
    pub angular_limit_x: JointAngularLimit3D,
    pub angular_limit_y: JointAngularLimit3D,
    pub angular_limit_z: JointAngularLimit3D,
    pub target_position: [f32; 3],
    pub target_velocity: [f32; 3],
    pub target_rotation_deg: [f32; 3],
    pub target_angular_velocity_deg: [f32; 3],
    pub x_drive: JointDrive3D,
    pub y_drive: JointDrive3D,
    pub z_drive: JointDrive3D,
    pub angular_x_drive: JointDrive3D,
    pub angular_y_drive: JointDrive3D,
    pub angular_z_drive: JointDrive3D,
    pub limit_stiffness: f32,
    pub limit_damping: f32,
    pub break_force: f32,
    pub break_torque: f32,
}

impl Default for ConfigurableJoint3D {
    fn default() -> Self {
        Self {
            enabled: true,
            connected_body: RuntimeBodyBinding::Unassigned,
            collide_connected: false,
            auto_configure_connected_anchor: true,
            local_anchor_a: [0.0; 3],
            local_anchor_b: [0.0; 3],
            local_axis_a: [1.0, 0.0, 0.0],
            local_secondary_axis_a: [0.0, 1.0, 0.0],
            local_axis_b: [1.0, 0.0, 0.0],
            local_secondary_axis_b: [0.0, 1.0, 0.0],
            x_motion: JointMotion3D::Free,
            y_motion: JointMotion3D::Free,
            z_motion: JointMotion3D::Free,
            angular_x_motion: JointMotion3D::Free,
            angular_y_motion: JointMotion3D::Free,
            angular_z_motion: JointMotion3D::Free,
            linear_limit_x: JointLinearLimit3D::default(),
            linear_limit_y: JointLinearLimit3D::default(),
            linear_limit_z: JointLinearLimit3D::default(),
            angular_limit_x: JointAngularLimit3D::default(),
            angular_limit_y: JointAngularLimit3D::default(),
            angular_limit_z: JointAngularLimit3D::default(),
            target_position: [0.0; 3],
            target_velocity: [0.0; 3],
            target_rotation_deg: [0.0; 3],
            target_angular_velocity_deg: [0.0; 3],
            x_drive: JointDrive3D::default(),
            y_drive: JointDrive3D::default(),
            z_drive: JointDrive3D::default(),
            angular_x_drive: JointDrive3D::default(),
            angular_y_drive: JointDrive3D::default(),
            angular_z_drive: JointDrive3D::default(),
            limit_stiffness: 0.0,
            limit_damping: 0.0,
            break_force: 0.0,
            break_torque: 0.0,
        }
    }
}

/// Scene-independent archive representation of [`ConfigurableJoint3D`].
#[derive(
    Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[serde(default)]
pub struct SerializedConfigurableJoint3D {
    pub enabled: bool,
    pub connected_body: SerializedBodyBinding,
    pub collide_connected: bool,
    pub auto_configure_connected_anchor: bool,
    pub local_anchor_a: [f32; 3],
    pub local_anchor_b: [f32; 3],
    pub local_axis_a: [f32; 3],
    pub local_secondary_axis_a: [f32; 3],
    pub local_axis_b: [f32; 3],
    pub local_secondary_axis_b: [f32; 3],
    pub x_motion: JointMotion3D,
    pub y_motion: JointMotion3D,
    pub z_motion: JointMotion3D,
    pub angular_x_motion: JointMotion3D,
    pub angular_y_motion: JointMotion3D,
    pub angular_z_motion: JointMotion3D,
    pub linear_limit_x: JointLinearLimit3D,
    pub linear_limit_y: JointLinearLimit3D,
    pub linear_limit_z: JointLinearLimit3D,
    pub angular_limit_x: JointAngularLimit3D,
    pub angular_limit_y: JointAngularLimit3D,
    pub angular_limit_z: JointAngularLimit3D,
    pub target_position: [f32; 3],
    pub target_velocity: [f32; 3],
    pub target_rotation_deg: [f32; 3],
    pub target_angular_velocity_deg: [f32; 3],
    pub x_drive: JointDrive3D,
    pub y_drive: JointDrive3D,
    pub z_drive: JointDrive3D,
    pub angular_x_drive: JointDrive3D,
    pub angular_y_drive: JointDrive3D,
    pub angular_z_drive: JointDrive3D,
    pub limit_stiffness: f32,
    pub limit_damping: f32,
    pub break_force: f32,
    pub break_torque: f32,
}

impl Default for SerializedConfigurableJoint3D {
    fn default() -> Self {
        ConfigurableJoint3D::default().into()
    }
}

impl From<ConfigurableJoint3D> for SerializedConfigurableJoint3D {
    fn from(j: ConfigurableJoint3D) -> Self {
        Self {
            enabled: j.enabled,
            connected_body: j.connected_body.into(),
            collide_connected: j.collide_connected,
            auto_configure_connected_anchor: j.auto_configure_connected_anchor,
            local_anchor_a: j.local_anchor_a,
            local_anchor_b: j.local_anchor_b,
            local_axis_a: j.local_axis_a,
            local_secondary_axis_a: j.local_secondary_axis_a,
            local_axis_b: j.local_axis_b,
            local_secondary_axis_b: j.local_secondary_axis_b,
            x_motion: j.x_motion,
            y_motion: j.y_motion,
            z_motion: j.z_motion,
            angular_x_motion: j.angular_x_motion,
            angular_y_motion: j.angular_y_motion,
            angular_z_motion: j.angular_z_motion,
            linear_limit_x: j.linear_limit_x,
            linear_limit_y: j.linear_limit_y,
            linear_limit_z: j.linear_limit_z,
            angular_limit_x: j.angular_limit_x,
            angular_limit_y: j.angular_limit_y,
            angular_limit_z: j.angular_limit_z,
            target_position: j.target_position,
            target_velocity: j.target_velocity,
            target_rotation_deg: j.target_rotation_deg,
            target_angular_velocity_deg: j.target_angular_velocity_deg,
            x_drive: j.x_drive,
            y_drive: j.y_drive,
            z_drive: j.z_drive,
            angular_x_drive: j.angular_x_drive,
            angular_y_drive: j.angular_y_drive,
            angular_z_drive: j.angular_z_drive,
            limit_stiffness: j.limit_stiffness,
            limit_damping: j.limit_damping,
            break_force: j.break_force,
            break_torque: j.break_torque,
        }
    }
}

impl SerializedConfigurableJoint3D {
    pub fn with_resolved_body(self, connected_body: RuntimeBodyBinding) -> ConfigurableJoint3D {
        ConfigurableJoint3D {
            enabled: self.enabled,
            connected_body,
            collide_connected: self.collide_connected,
            auto_configure_connected_anchor: self.auto_configure_connected_anchor,
            local_anchor_a: self.local_anchor_a,
            local_anchor_b: self.local_anchor_b,
            local_axis_a: self.local_axis_a,
            local_secondary_axis_a: self.local_secondary_axis_a,
            local_axis_b: self.local_axis_b,
            local_secondary_axis_b: self.local_secondary_axis_b,
            x_motion: self.x_motion,
            y_motion: self.y_motion,
            z_motion: self.z_motion,
            angular_x_motion: self.angular_x_motion,
            angular_y_motion: self.angular_y_motion,
            angular_z_motion: self.angular_z_motion,
            linear_limit_x: self.linear_limit_x,
            linear_limit_y: self.linear_limit_y,
            linear_limit_z: self.linear_limit_z,
            angular_limit_x: self.angular_limit_x,
            angular_limit_y: self.angular_limit_y,
            angular_limit_z: self.angular_limit_z,
            target_position: self.target_position,
            target_velocity: self.target_velocity,
            target_rotation_deg: self.target_rotation_deg,
            target_angular_velocity_deg: self.target_angular_velocity_deg,
            x_drive: self.x_drive,
            y_drive: self.y_drive,
            z_drive: self.z_drive,
            angular_x_drive: self.angular_x_drive,
            angular_y_drive: self.angular_y_drive,
            angular_z_drive: self.angular_z_drive,
            limit_stiffness: self.limit_stiffness,
            limit_damping: self.limit_damping,
            break_force: self.break_force,
            break_torque: self.break_torque,
        }
    }
}

/// Compact runtime representation of a configurable joint's constraint settings.
#[cfg(feature = "physics-3d")]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ConfigurableSettings3D {
    pub axes: [[f32; 3]; 2],
    pub secondary_axes: [[f32; 3]; 2],
    pub linear_motions: [JointMotion3D; 3],
    pub angular_motions: [JointMotion3D; 3],
    pub linear_limits: [JointLinearLimit3D; 3],
    pub angular_limits: [JointAngularLimit3D; 3],
    pub target_position: [f32; 3],
    pub target_velocity: [f32; 3],
    pub target_rotation_deg: [f32; 3],
    pub target_angular_velocity_deg: [f32; 3],
    pub linear_drives: [JointDrive3D; 3],
    pub angular_drives: [JointDrive3D; 3],
    pub limit_stiffness: f32,
    pub limit_damping: f32,
    pub break_force: f32,
    pub break_torque: f32,
}

#[cfg(feature = "physics-3d")]
impl From<&ConfigurableJoint3D> for ConfigurableSettings3D {
    fn from(j: &ConfigurableJoint3D) -> Self {
        Self {
            axes: [j.local_axis_a, j.local_axis_b],
            secondary_axes: [j.local_secondary_axis_a, j.local_secondary_axis_b],
            linear_motions: [j.x_motion, j.y_motion, j.z_motion],
            angular_motions: [j.angular_x_motion, j.angular_y_motion, j.angular_z_motion],
            linear_limits: [j.linear_limit_x, j.linear_limit_y, j.linear_limit_z],
            angular_limits: [j.angular_limit_x, j.angular_limit_y, j.angular_limit_z],
            target_position: j.target_position,
            target_velocity: j.target_velocity,
            target_rotation_deg: j.target_rotation_deg,
            target_angular_velocity_deg: j.target_angular_velocity_deg,
            linear_drives: [j.x_drive, j.y_drive, j.z_drive],
            angular_drives: [j.angular_x_drive, j.angular_y_drive, j.angular_z_drive],
            limit_stiffness: j.limit_stiffness,
            limit_damping: j.limit_damping,
            break_force: j.break_force,
            break_torque: j.break_torque,
        }
    }
}

fn normalize_checked(v: Vec3) -> Option<Vec3> {
    let max = v.abs().max_element();
    if !v.is_finite() || max == 0.0 {
        return None;
    }
    let scaled = v / max;
    let len = scaled.length();
    (max >= MIN_AXIS_LENGTH / len).then(|| scaled / len)
}

/// Returns `true` when `primary` and `secondary` are finite, non-zero, and non-collinear.
pub fn validate_configurable_axes(primary: [f32; 3], secondary: [f32; 3]) -> bool {
    let Some(x) = normalize_checked(Vec3::from_array(primary)) else {
        return false;
    };
    let Some(sec) = normalize_checked(Vec3::from_array(secondary)) else {
        return false;
    };
    let projected = sec - x * sec.dot(x);
    normalize_checked(projected).is_some()
}

/// Builds a right-handed orthonormal frame quaternion with `+X` aligned to `primary`
/// and `+Y` Gram-Schmidt projected from `secondary` (falling back to an arbitrary
/// orthonormal vector only when `secondary` is zero or collinear with `primary`).
pub fn orthonormal_frame_3d(primary: [f32; 3], secondary: [f32; 3]) -> Option<Quat> {
    let x = normalize_checked(Vec3::from_array(primary))?;
    let sec = Vec3::from_array(secondary);
    let projected = if sec.is_finite() { sec - x * sec.dot(x) } else { Vec3::ZERO };
    let y = normalize_checked(projected).unwrap_or_else(|| x.any_orthonormal_vector());
    let z = normalize_checked(x.cross(y))?;
    let y = z.cross(x).normalize();
    Some(Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize())
}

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

reflect_type!(JointMotion3D, true, []);

reflect_type!(JointLinearLimit3D, true, [
    min: f32 => FieldKind::F32, None;
    max: f32 => FieldKind::F32, None;
]);

reflect_type!(JointAngularLimit3D, true, [
    min_deg: f32 => FieldKind::F32, Some((-180.0, 180.0));
    max_deg: f32 => FieldKind::F32, Some((-180.0, 180.0));
]);

reflect_type!(JointDrive3D, true, [
    stiffness: f32 => FieldKind::F32, None;
    damping: f32 => FieldKind::F32, None;
    max_force: f32 => FieldKind::F32, None;
    model: JointSpringModel => FieldKind::Struct(TypeUuid::from_name("me.physics.JointSpringModel")), None;
]);

reflect_type!(ConfigurableJoint3D, false, [
    enabled: bool => FieldKind::Bool, None;
    collide_connected: bool => FieldKind::Bool, None;
    auto_configure_connected_anchor: bool => FieldKind::Bool, None;
    local_anchor_a: [f32; 3] => FieldKind::Vec3, None;
    local_anchor_b: [f32; 3] => FieldKind::Vec3, None;
    local_axis_a: [f32; 3] => FieldKind::Vec3, None;
    local_secondary_axis_a: [f32; 3] => FieldKind::Vec3, None;
    local_axis_b: [f32; 3] => FieldKind::Vec3, None;
    local_secondary_axis_b: [f32; 3] => FieldKind::Vec3, None;
    x_motion: JointMotion3D => FieldKind::Struct(TypeUuid::from_name("me.physics.JointMotion3D")), None;
    y_motion: JointMotion3D => FieldKind::Struct(TypeUuid::from_name("me.physics.JointMotion3D")), None;
    z_motion: JointMotion3D => FieldKind::Struct(TypeUuid::from_name("me.physics.JointMotion3D")), None;
    angular_x_motion: JointMotion3D => FieldKind::Struct(TypeUuid::from_name("me.physics.JointMotion3D")), None;
    angular_y_motion: JointMotion3D => FieldKind::Struct(TypeUuid::from_name("me.physics.JointMotion3D")), None;
    angular_z_motion: JointMotion3D => FieldKind::Struct(TypeUuid::from_name("me.physics.JointMotion3D")), None;
    linear_limit_x: JointLinearLimit3D => FieldKind::Struct(TypeUuid::from_name("me.physics.JointLinearLimit3D")), None;
    linear_limit_y: JointLinearLimit3D => FieldKind::Struct(TypeUuid::from_name("me.physics.JointLinearLimit3D")), None;
    linear_limit_z: JointLinearLimit3D => FieldKind::Struct(TypeUuid::from_name("me.physics.JointLinearLimit3D")), None;
    angular_limit_x: JointAngularLimit3D => FieldKind::Struct(TypeUuid::from_name("me.physics.JointAngularLimit3D")), None;
    angular_limit_y: JointAngularLimit3D => FieldKind::Struct(TypeUuid::from_name("me.physics.JointAngularLimit3D")), None;
    angular_limit_z: JointAngularLimit3D => FieldKind::Struct(TypeUuid::from_name("me.physics.JointAngularLimit3D")), None;
    target_position: [f32; 3] => FieldKind::Vec3, None;
    target_velocity: [f32; 3] => FieldKind::Vec3, None;
    target_rotation_deg: [f32; 3] => FieldKind::Vec3, None;
    target_angular_velocity_deg: [f32; 3] => FieldKind::Vec3, None;
    x_drive: JointDrive3D => FieldKind::Struct(TypeUuid::from_name("me.physics.JointDrive3D")), None;
    y_drive: JointDrive3D => FieldKind::Struct(TypeUuid::from_name("me.physics.JointDrive3D")), None;
    z_drive: JointDrive3D => FieldKind::Struct(TypeUuid::from_name("me.physics.JointDrive3D")), None;
    angular_x_drive: JointDrive3D => FieldKind::Struct(TypeUuid::from_name("me.physics.JointDrive3D")), None;
    angular_y_drive: JointDrive3D => FieldKind::Struct(TypeUuid::from_name("me.physics.JointDrive3D")), None;
    angular_z_drive: JointDrive3D => FieldKind::Struct(TypeUuid::from_name("me.physics.JointDrive3D")), None;
    limit_stiffness: f32 => FieldKind::F32, None;
    limit_damping: f32 => FieldKind::F32, None;
    break_force: f32 => FieldKind::F32, None;
    break_torque: f32 => FieldKind::F32, None;
]);
