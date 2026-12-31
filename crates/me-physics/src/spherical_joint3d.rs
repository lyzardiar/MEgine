//! Spherical (ball-and-socket) 3D joint limits and Rapier builder helpers.
//!
//! Uses Rapier's coupled angular axes (`ANG_Y | ANG_Z`) for a symmetric cone
//! swing limit around the joint's local `+X` axis, paired with an uncoupled
//! `ANG_X` limit for twist around local `+X`.

use crate::components2d::finite_or;
use crate::wrap_joint_angle_3d;
use me_base::{
    FieldConstraints, FieldKind, FieldMeta, Mat3, Quat, ReflectedType, SchemaVersion, TypeMeta,
    TypeUuid, Vec3,
};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
#[cfg(feature = "physics-3d")]
use std::f32::consts::PI;

#[cfg(feature = "physics-3d")]
use rapier3d::prelude::{GenericJoint, GenericJointBuilder, JointAxesMask, JointAxis, Pose};

#[repr(C)]
#[derive(
    Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[serde(default)]
pub struct ConeTwistLimits3D {
    pub use_cone_limit: bool,
    /// Maximum swing half-angle away from the parent joint's local `+X` axis, in degrees `[0, 180]`.
    pub cone_half_angle_deg: f32,
    pub use_twist_limit: bool,
    /// Minimum signed twist angle around local `+X`, in degrees `[-180, 180]`.
    pub twist_min_angle_deg: f32,
    /// Maximum signed twist angle around local `+X`, in degrees `[-180, 180]`.
    pub twist_max_angle_deg: f32,
}

impl Default for ConeTwistLimits3D {
    fn default() -> Self {
        Self {
            use_cone_limit: true,
            cone_half_angle_deg: 45.0,
            use_twist_limit: true,
            twist_min_angle_deg: -35.0,
            twist_max_angle_deg: 35.0,
        }
    }
}

impl ConeTwistLimits3D {
    pub fn unconstrained() -> Self {
        Self {
            use_cone_limit: false,
            cone_half_angle_deg: 180.0,
            use_twist_limit: false,
            twist_min_angle_deg: -180.0,
            twist_max_angle_deg: 180.0,
        }
    }

    pub fn sanitized(self) -> Self {
        let defaults = Self::default();
        let cone_half_angle_deg =
            finite_or(self.cone_half_angle_deg, defaults.cone_half_angle_deg).clamp(0.0, 180.0);
        let twist_min =
            finite_or(self.twist_min_angle_deg, defaults.twist_min_angle_deg).clamp(-180.0, 180.0);
        let twist_max = finite_or(self.twist_max_angle_deg, defaults.twist_max_angle_deg)
            .clamp(-180.0, 180.0)
            .max(twist_min);
        Self {
            use_cone_limit: self.use_cone_limit,
            cone_half_angle_deg,
            use_twist_limit: self.use_twist_limit,
            twist_min_angle_deg: twist_min,
            twist_max_angle_deg: twist_max,
        }
    }
}

impl ReflectedType for ConeTwistLimits3D {
    fn type_meta() -> TypeMeta {
        const NAME: &str = "me.physics.ConeTwistLimits3D";
        const FIELDS: &[FieldMeta] = &[
            FieldMeta {
                name: "use_cone_limit",
                kind: FieldKind::Bool,
                offset: std::mem::offset_of!(ConeTwistLimits3D, use_cone_limit),
                size: std::mem::size_of::<bool>(),
                constraints: FieldConstraints { range: None, step: None, read_only: false },
            },
            FieldMeta {
                name: "cone_half_angle_deg",
                kind: FieldKind::F32,
                offset: std::mem::offset_of!(ConeTwistLimits3D, cone_half_angle_deg),
                size: std::mem::size_of::<f32>(),
                constraints: FieldConstraints {
                    range: Some((0.0, 180.0)),
                    step: Some(1.0),
                    read_only: false,
                },
            },
            FieldMeta {
                name: "use_twist_limit",
                kind: FieldKind::Bool,
                offset: std::mem::offset_of!(ConeTwistLimits3D, use_twist_limit),
                size: std::mem::size_of::<bool>(),
                constraints: FieldConstraints { range: None, step: None, read_only: false },
            },
            FieldMeta {
                name: "twist_min_angle_deg",
                kind: FieldKind::F32,
                offset: std::mem::offset_of!(ConeTwistLimits3D, twist_min_angle_deg),
                size: std::mem::size_of::<f32>(),
                constraints: FieldConstraints {
                    range: Some((-180.0, 180.0)),
                    step: Some(1.0),
                    read_only: false,
                },
            },
            FieldMeta {
                name: "twist_max_angle_deg",
                kind: FieldKind::F32,
                offset: std::mem::offset_of!(ConeTwistLimits3D, twist_max_angle_deg),
                size: std::mem::size_of::<f32>(),
                constraints: FieldConstraints {
                    range: Some((-180.0, 180.0)),
                    step: Some(1.0),
                    read_only: false,
                },
            },
        ];
        TypeMeta {
            name: NAME,
            uuid: TypeUuid::from_name(NAME),
            version: SchemaVersion(1),
            size: std::mem::size_of::<Self>(),
            align: std::mem::align_of::<Self>(),
            is_pod: true,
            fields: FIELDS,
        }
    }
}

/// Orthonormal joint basis whose local `+X` axis matches normalized `axis`.
pub fn cone_twist_basis_3d(axis: Vec3) -> Quat {
    let x_axis = if axis.is_finite() && axis.length_squared() > 1e-12 {
        axis.normalize()
    } else {
        Vec3::X
    };
    let Vec3 { x, y, z } = x_axis;
    let sign = if z < 0.0 { -1.0 } else { 1.0 };
    let a = -1.0 / (sign + z);
    let b = x * y * a;
    let t1 = Vec3::new(1.0 + sign * x * x * a, sign * b, -sign * x);
    let t2 = Vec3::new(b, sign + y * y * a, -y);
    Quat::from_mat3(&Mat3::from_cols(x_axis, t1, t2)).normalize()
}

/// Measure `(cone_angle_rad, twist_angle_rad)` of a child joint frame relative to its parent.
///
/// `cone_angle_rad` is in `[0, PI]` (angle between local `+X` axes).
/// `twist_angle_rad` is in `(-PI, PI]` (signed quaternion twist around local `+X`).
pub fn measure_cone_twist_angles_rad_3d(
    world_frame_parent: Quat,
    world_frame_child: Quat,
) -> (f32, f32) {
    let parent_axis = world_frame_parent * Vec3::X;
    let child_axis = world_frame_child * Vec3::X;
    let cone = parent_axis.dot(child_axis).clamp(-1.0, 1.0).acos();
    let mut relative = world_frame_parent.conjugate() * world_frame_child;
    if relative.w < 0.0 {
        relative = -relative;
    }
    let twist = wrap_joint_angle_3d(2.0 * relative.x.atan2(relative.w));
    (cone, twist)
}

#[cfg(feature = "physics-3d")]
pub fn build_spherical_joint_3d(
    local_frame_parent: Pose,
    local_frame_child: Pose,
    collide_connected: bool,
    limits: ConeTwistLimits3D,
) -> GenericJoint {
    let limits = limits.sanitized();
    let mut builder = GenericJointBuilder::new(JointAxesMask::LOCKED_SPHERICAL_AXES)
        .local_frame1(local_frame_parent)
        .local_frame2(local_frame_child)
        .contacts_enabled(collide_connected);

    if limits.use_cone_limit {
        let cone_half = limits.cone_half_angle_deg.to_radians();
        if cone_half < PI - 1e-4 {
            // Rapier's `limit_angular_coupled` checks `ang_coupled_axes.trailing_ones()`
            // to pick the cone axis. `ANG_Y | ANG_Z` yields local X (index 0) and reads
            // the bound from `JointAxis::AngY`. Symmetric `[-cone, cone]` avoids a
            // spurious lower-bound activation when angle == 0.
            builder = builder
                .coupled_axes(JointAxesMask::ANG_Y | JointAxesMask::ANG_Z)
                .limits(JointAxis::AngY, [-cone_half, cone_half]);
        }
    }

    if limits.use_twist_limit {
        let min_rad = limits.twist_min_angle_deg.to_radians();
        let max_rad = limits.twist_max_angle_deg.to_radians();
        if max_rad - min_rad < std::f32::consts::TAU - 1e-4 {
            builder = builder.limits(JointAxis::AngX, [min_rad, max_rad]);
        }
    }

    builder.build()
}
