
use crate::components2d::finite_or;
use me_base::{FieldConstraints, FieldKind, FieldMeta, ReflectedType, SchemaVersion, TypeMeta, TypeUuid, Vec3};
use me_ecs::{Component, LocalTransform, Resource, WorldTransform, bevy_ecs};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

pub const MIN_COLLIDER_SIZE_3D: f32 = 1e-4;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum BodyKind {
    Fixed,
    #[default]
    Dynamic,
    KinematicPosition,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct RigidBody3D {
    pub enabled: bool,
    pub kind: BodyKind,
    pub gravity_scale: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub linear_velocity: [f32; 3],
    pub angular_velocity: [f32; 3],
    pub lock_rotation: [bool; 3],
    pub ccd_enabled: bool,
    pub can_sleep: bool,
}

impl Default for RigidBody3D {
    fn default() -> Self {
        Self {
            enabled: true, kind: BodyKind::Dynamic, gravity_scale: 1.0,
            linear_damping: 0.0, angular_damping: 0.05,
            linear_velocity: [0.0; 3], angular_velocity: [0.0; 3],
            lock_rotation: [false; 3], ccd_enabled: false, can_sleep: true,
        }
    }
}

impl RigidBody3D {
    #[cfg(feature = "physics-3d")]
    pub(crate) fn sanitized(self) -> Self {
        Self {
            gravity_scale: finite_or(self.gravity_scale, 1.0),
            linear_damping: finite_or(self.linear_damping, 0.0).max(0.0),
            angular_damping: finite_or(self.angular_damping, 0.05).max(0.0),
            linear_velocity: self.linear_velocity.map(|v| finite_or(v, 0.0)),
            angular_velocity: self.angular_velocity.map(|v| finite_or(v, 0.0)),
            ..self
        }
    }
}

impl ReflectedType for RigidBody3D {
    fn type_meta() -> TypeMeta {
        const fn field(name: &'static str, kind: FieldKind, offset: usize, size: usize, range: Option<(f64, f64)>, step: Option<f64>) -> FieldMeta {
            FieldMeta { name, kind, offset, size, constraints: FieldConstraints { range, step, read_only: false } }
        }
        const FIELDS: &[FieldMeta] = &[
            field("enabled", FieldKind::Bool, std::mem::offset_of!(RigidBody3D, enabled), 1, None, None),
            field("linear_damping", FieldKind::F32, std::mem::offset_of!(RigidBody3D, linear_damping), 4, Some((0.0, 100.0)), Some(0.05)),
            field("angular_damping", FieldKind::F32, std::mem::offset_of!(RigidBody3D, angular_damping), 4, Some((0.0, 100.0)), Some(0.05)),
            field("gravity_scale", FieldKind::F32, std::mem::offset_of!(RigidBody3D, gravity_scale), 4, Some((-10.0, 10.0)), Some(0.1)),
            field("linear_velocity", FieldKind::Vec3, std::mem::offset_of!(RigidBody3D, linear_velocity), 12, None, None),
            field("angular_velocity", FieldKind::Vec3, std::mem::offset_of!(RigidBody3D, angular_velocity), 12, None, None),
            field("ccd_enabled", FieldKind::Bool, std::mem::offset_of!(RigidBody3D, ccd_enabled), 1, None, None),
            field("can_sleep", FieldKind::Bool, std::mem::offset_of!(RigidBody3D, can_sleep), 1, None, None),
        ];
        TypeMeta {
            uuid: TypeUuid::from_name("me.physics.RigidBody3D"), name: "me.physics.RigidBody3D",
            version: SchemaVersion(2), size: std::mem::size_of::<Self>(), align: std::mem::align_of::<Self>(),
            is_pod: false, fields: FIELDS,
        }
    }
}

// Keep the public glam field and archive its three scalar coordinates.
struct ArchiveVec3;

impl rkyv::with::ArchiveWith<Vec3> for ArchiveVec3 {
    type Archived = <[f32; 3] as Archive>::Archived;
    type Resolver = <[f32; 3] as Archive>::Resolver;

    fn resolve_with(field: &Vec3, resolver: Self::Resolver, out: rkyv::Place<Self::Archived>) {
        field.to_array().resolve(resolver, out);
    }
}

impl<S: rkyv::rancor::Fallible + ?Sized> rkyv::with::SerializeWith<Vec3, S> for ArchiveVec3 {
    fn serialize_with(field: &Vec3, serializer: &mut S) -> Result<Self::Resolver, S::Error> {
        RkyvSerialize::serialize(&field.to_array(), serializer)
    }
}

impl<D: rkyv::rancor::Fallible + ?Sized> rkyv::with::DeserializeWith<<Self as rkyv::with::ArchiveWith<Vec3>>::Archived, Vec3, D> for ArchiveVec3 {
    fn deserialize_with(field: &<Self as rkyv::with::ArchiveWith<Vec3>>::Archived, deserializer: &mut D) -> Result<Vec3, D::Error> {
        Ok(Vec3::from_array(field.deserialize(deserializer)?))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ColliderShape3D {
    Cuboid { #[rkyv(with = ArchiveVec3)] half_extents: Vec3 },
    Ball { radius: f32 },
    CapsuleY { half_height: f32, radius: f32 },
    CapsuleX { half_height: f32, radius: f32 },
    CapsuleZ { half_height: f32, radius: f32 },
}

impl Default for ColliderShape3D {
    fn default() -> Self { Self::Cuboid { half_extents: Vec3::splat(0.5) } }
}

impl ColliderShape3D {
    pub fn is_valid(self) -> bool {
        let size = |value: f32| value.is_finite() && value >= MIN_COLLIDER_SIZE_3D;
        match self {
            Self::Cuboid { half_extents } => half_extents.to_array().into_iter().all(size),
            Self::Ball { radius } => size(radius),
            Self::CapsuleX { half_height, radius } | Self::CapsuleY { half_height, radius } | Self::CapsuleZ { half_height, radius } => half_height.is_finite() && half_height >= 0.0 && size(radius),
        }
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct Collider3D {
    pub enabled: bool,
    pub shape: ColliderShape3D,
    pub offset: [f32; 3],
    pub friction: f32,
    pub restitution: f32,
    pub density: f32,
    pub is_sensor: bool,
    pub collision_mask: u32,
}

/// Contact rule selected per coefficient. Rapier uses the later rule when colliders disagree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum PhysicsCombineRule3D {
    #[default]
    Average,
    Min,
    Multiply,
    Max,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct PhysicsCombine3D {
    #[serde(default)]
    pub friction: PhysicsCombineRule3D,
    #[serde(default)]
    pub restitution: PhysicsCombineRule3D,
}

/// Shared contact coefficients for resting and sliding solver contacts.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct PhysicsMaterial3D {
    pub dynamic_friction: f32,
    pub static_friction: f32,
    pub bounciness: f32,
}

impl PhysicsMaterial3D {
    pub fn is_valid(self) -> bool {
        [self.dynamic_friction, self.static_friction].into_iter().all(|v| v.is_finite() && v >= 0.0)
            && (0.0..=1.0).contains(&self.bounciness)
    }
}

/// RON stores only the project-relative path. Binary scenes also carry the cooked coefficients.
/// Keep Collider3D's inline data intact for unbinding and missing-asset recovery.
#[derive(Component, Clone, Debug, Default, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct ColliderMaterial3D {
    pub path: String,
    #[serde(skip)]
    pub resolved: Option<PhysicsMaterial3D>,
}

impl ColliderMaterial3D {
    pub fn effective(&self) -> Option<PhysicsMaterial3D> {
        self.resolved.filter(|value| value.is_valid())
    }
}

impl Default for Collider3D {
    fn default() -> Self {
        Self {
            enabled: true, shape: ColliderShape3D::default(), offset: [0.0; 3],
            friction: 0.6, restitution: 0.1, density: 1.0, is_sensor: false, collision_mask: u32::MAX,
        }
    }
}

impl Collider3D {
    #[cfg(feature = "physics-3d")]
    pub(crate) fn sanitized(self) -> Self {
        Self {
            offset: self.offset.map(|value| finite_or(value, 0.0)),
            friction: finite_or(self.friction, 0.6).max(0.0),
            restitution: finite_or(self.restitution, 0.1).clamp(0.0, 1.0),
            density: if self.density.is_finite() && self.density >= MIN_COLLIDER_SIZE_3D { self.density } else { 1.0 },
            ..self
        }
    }
}

#[derive(Resource, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct PhysicsSettings3D {
    pub gravity: [f32; 3],
}

impl Default for PhysicsSettings3D {
    fn default() -> Self { Self { gravity: [0.0, -9.81, 0.0] } }
}

impl PhysicsSettings3D {
    pub fn effective_gravity(self) -> Vec3 {
        let default = Self::default().gravity;
        Vec3::from_array(std::array::from_fn(|axis| finite_or(self.gravity[axis], default[axis])))
    }
}
