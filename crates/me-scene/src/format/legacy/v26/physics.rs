//! Frozen 3D physics payloads for MSCENE26.

use me_base::Vec3;
use me_physics::{BodyKind, Collider3D, ColliderShape3D, RigidBody3D};
use rkyv::{Archive, Deserialize};

#[derive(Archive, Deserialize)]
pub(super) enum BodyKindV26 {
    Fixed,
    Dynamic,
    KinematicPosition,
}

impl From<BodyKindV26> for BodyKind {
    fn from(value: BodyKindV26) -> Self {
        match value {
            BodyKindV26::Fixed => Self::Fixed,
            BodyKindV26::Dynamic => Self::Dynamic,
            BodyKindV26::KinematicPosition => Self::KinematicPosition,
        }
    }
}

#[derive(Archive, Deserialize)]
pub(super) struct BodyV26 {
    enabled: bool,
    kind: BodyKindV26,
    gravity_scale: f32,
    linear_damping: f32,
    angular_damping: f32,
    linear_velocity: [f32; 3],
    angular_velocity: [f32; 3],
    lock_rotation: [bool; 3],
    ccd_enabled: bool,
    can_sleep: bool,
}

impl From<BodyV26> for RigidBody3D {
    fn from(value: BodyV26) -> Self {
        Self {
            enabled: value.enabled, kind: value.kind.into(), gravity_scale: value.gravity_scale,
            linear_damping: value.linear_damping, angular_damping: value.angular_damping, linear_velocity: value.linear_velocity,
            angular_velocity: value.angular_velocity, lock_rotation: value.lock_rotation, ccd_enabled: value.ccd_enabled,
            can_sleep: value.can_sleep,
        }
    }
}

#[derive(Archive, Deserialize)]
pub(super) enum ShapeV26 {
    Cuboid { half_extents: [f32; 3] },
    Ball { radius: f32 },
    CapsuleY { half_height: f32, radius: f32 },
    CapsuleX { half_height: f32, radius: f32 },
    CapsuleZ { half_height: f32, radius: f32 },
}

impl From<ShapeV26> for ColliderShape3D {
    fn from(value: ShapeV26) -> Self {
        match value {
            ShapeV26::Cuboid { half_extents } => Self::Cuboid { half_extents: Vec3::from_array(half_extents) },
            ShapeV26::Ball { radius } => Self::Ball { radius },
            ShapeV26::CapsuleY { half_height, radius } => Self::CapsuleY { half_height, radius },
            ShapeV26::CapsuleX { half_height, radius } => Self::CapsuleX { half_height, radius },
            ShapeV26::CapsuleZ { half_height, radius } => Self::CapsuleZ { half_height, radius },
        }
    }
}

#[derive(Archive, Deserialize)]
pub(super) struct ColliderV26 {
    enabled: bool,
    shape: ShapeV26,
    offset: [f32; 3],
    friction: f32,
    restitution: f32,
    density: f32,
    is_sensor: bool,
    collision_mask: u32,
}

impl From<ColliderV26> for Collider3D {
    fn from(value: ColliderV26) -> Self {
        Self {
            enabled: value.enabled, shape: value.shape.into(), offset: value.offset,
            friction: value.friction, restitution: value.restitution, density: value.density,
            is_sensor: value.is_sensor, collision_mask: value.collision_mask,
        }
    }
}

#[derive(Archive, Deserialize)]
pub(super) struct PhysicsSettingsV26 {
    pub gravity: [f32; 3],
}
