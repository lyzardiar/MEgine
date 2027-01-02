use crate::BodyKind;
use me_base::Vec2;
use me_ecs::{Component, LocalTransform, Resource, WorldTransform, bevy_ecs};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

pub const MIN_COLLIDER_SIZE_2D: f32 = 1e-4;

pub use me_ecs::SceneLayer;

/// Selects the presentation pose between committed 2D physics steps.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum RigidBodyInterpolation2D {
    #[default]
    None,
    Interpolate,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct RigidBody2D {
    pub enabled: bool,
    pub kind: BodyKind,
    pub gravity_scale: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub linear_velocity: [f32; 2],
    pub angular_velocity: f32,
    pub lock_rotation: bool,
    pub ccd_enabled: bool,
    pub can_sleep: bool,
    pub interpolation: RigidBodyInterpolation2D,
}

impl Default for RigidBody2D {
    fn default() -> Self {
        Self {
            enabled: true,
            kind: BodyKind::Dynamic,
            gravity_scale: 1.0,
            linear_damping: 0.0,
            angular_damping: 0.05,
            linear_velocity: [0.0; 2],
            angular_velocity: 0.0,
            lock_rotation: false,
            ccd_enabled: false,
            can_sleep: true,
            interpolation: RigidBodyInterpolation2D::None,
        }
    }
}

impl RigidBody2D {
    #[cfg(feature = "physics-2d")]
    pub(crate) fn sanitized(self) -> Self {
        Self {
            gravity_scale: finite_or(self.gravity_scale, 1.0),
            linear_damping: finite_or(self.linear_damping, 0.0).max(0.0),
            angular_damping: finite_or(self.angular_damping, 0.05).max(0.0),
            linear_velocity: self.linear_velocity.map(|v| finite_or(v, 0.0)),
            angular_velocity: finite_or(self.angular_velocity, 0.0),
            // The solver compares sanitized configs to decide whether to wake a body.
            interpolation: RigidBodyInterpolation2D::None,
            ..self
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ColliderShape2D {
    Cuboid { half_extents: [f32; 2] },
    Ball { radius: f32 },
    CapsuleY { half_height: f32, radius: f32 },
    CapsuleX { half_height: f32, radius: f32 },
    Polygon { vertices: Vec<[f32; 2]> },
    MultiPolygon { paths: Vec<Vec<[f32; 2]>> },
    Edge { vertices: Vec<[f32; 2]> },
}

impl Default for ColliderShape2D {
    fn default() -> Self {
        Self::Cuboid { half_extents: [0.5; 2] }
    }
}

impl ColliderShape2D {
    pub fn is_polygon_like(&self) -> bool {
        matches!(self, Self::Polygon { .. } | Self::MultiPolygon { .. })
    }

    pub fn polygon_paths(&self) -> Option<Vec<&[[f32; 2]]>> {
        match self {
            Self::Polygon { vertices } => Some(vec![vertices.as_slice()]),
            Self::MultiPolygon { paths } => Some(paths.iter().map(Vec::as_slice).collect()),
            _ => None,
        }
    }

    pub fn from_polygon_paths(mut paths: Vec<Vec<[f32; 2]>>) -> Self {
        match paths.len() {
            0 => Self::Polygon { vertices: Vec::new() },
            1 => Self::Polygon { vertices: paths.pop().unwrap() },
            _ => Self::MultiPolygon { paths },
        }
    }

    pub fn is_valid(&self) -> bool {
        let size = |value: f32| value.is_finite() && value >= MIN_COLLIDER_SIZE_2D;
        match *self {
            Self::Cuboid { half_extents } => half_extents.into_iter().all(size),
            Self::Ball { radius } => size(radius),
            Self::CapsuleY { half_height, radius } | Self::CapsuleX { half_height, radius } => half_height.is_finite() && half_height >= 0.0 && size(radius),
            #[cfg(feature = "physics-2d")]
            Self::Polygon { ref vertices } => crate::polygon2d::validate_polygon(vertices).is_ok(),
            #[cfg(not(feature = "physics-2d"))]
            Self::Polygon { ref vertices } => (3..=64).contains(&vertices.len()) && vertices.iter().all(|v| v[0].is_finite() && v[1].is_finite()),
            #[cfg(feature = "physics-2d")]
            Self::MultiPolygon { ref paths } => crate::polygon2d::validate_multi_polygon(paths).is_ok(),
            #[cfg(not(feature = "physics-2d"))]
            Self::MultiPolygon { ref paths } => (1..=16).contains(&paths.len())
                && paths.iter().all(|p| (3..=64).contains(&p.len()) && p.iter().all(|v| v[0].is_finite() && v[1].is_finite())),
            #[cfg(feature = "physics-2d")]
            Self::Edge { ref vertices } => crate::edge2d::validate_edge(vertices).is_ok(),
            #[cfg(not(feature = "physics-2d"))]
            Self::Edge { ref vertices } => (2..=64).contains(&vertices.len()) && vertices.iter().all(|v| v[0].is_finite() && v[1].is_finite()),
        }
    }

    #[cfg(feature = "physics-2d")]
    pub(crate) fn same_size(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Cuboid { half_extents: a }, Self::Cuboid { half_extents: b }) => same_dimension(a[0], b[0]) && same_dimension(a[1], b[1]),
            (Self::Ball { radius: a }, Self::Ball { radius: b }) => same_dimension(*a, *b),
            (Self::CapsuleY { half_height: ah, radius: ar }, Self::CapsuleY { half_height: bh, radius: br })
            | (Self::CapsuleX { half_height: ah, radius: ar }, Self::CapsuleX { half_height: bh, radius: br }) => same_dimension(*ah, *bh) && same_dimension(*ar, *br),
            (Self::Polygon { vertices: a }, Self::Polygon { vertices: b }) | (Self::Edge { vertices: a }, Self::Edge { vertices: b }) => a == b,
            (Self::MultiPolygon { paths: a }, Self::MultiPolygon { paths: b }) => a == b,
            _ => false,
        }
    }

    #[cfg(feature = "physics-2d")]
    pub(crate) fn scaled(&self, scale: Vec2) -> Option<Self> {
        if matches!(self, Self::Polygon { .. } | Self::MultiPolygon { .. } | Self::Edge { .. }) || !self.is_valid() {
            return None;
        }
        let result = match *self {
            Self::Cuboid { half_extents } => Self::Cuboid { half_extents: (Vec2::from_array(half_extents) * scale).to_array() },
            Self::Ball { radius } => Self::Ball { radius: radius * scale.max_element() },
            Self::CapsuleY { half_height, radius } => Self::CapsuleY { half_height: half_height * scale.y, radius: radius * scale.x },
            Self::CapsuleX { half_height, radius } => Self::CapsuleX { half_height: half_height * scale.x, radius: radius * scale.y },
            Self::Polygon { .. } | Self::MultiPolygon { .. } | Self::Edge { .. } => return None,
        };
        let positive = |value: f32| value.is_finite() && value > 0.0;
        let finite = match result {
            Self::Cuboid { half_extents } => half_extents.into_iter().all(positive),
            Self::Ball { radius } => positive(radius),
            Self::CapsuleY { half_height, radius } | Self::CapsuleX { half_height, radius } => half_height.is_finite() && positive(radius),
            Self::Polygon { .. } | Self::MultiPolygon { .. } | Self::Edge { .. } => return None,
        };
        finite.then_some(result)
    }
}

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(LocalTransform, WorldTransform)]
#[cfg_attr(feature = "physics-2d", component(on_remove = crate::world2d::ignore_collision::remove_collider_publication))]
#[serde(default)]
pub struct Collider2D {
    pub enabled: bool,
    pub shape: ColliderShape2D,
    pub offset: [f32; 2],
    pub friction: f32,
    pub restitution: f32,
    pub density: f32,
    pub is_sensor: bool,
    pub collision_mask: u32,
    /// The scene archive stores this alongside the legacy collider layout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[rkyv(with = rkyv::with::Skip)]
    pub material: Option<me_base::AssetGuid>,
}

impl Default for Collider2D {
    fn default() -> Self {
        Self {
            enabled: true,
            shape: ColliderShape2D::default(),
            offset: [0.0; 2],
            friction: 0.5,
            restitution: 0.1,
            density: 1.0,
            is_sensor: false,
            collision_mask: u32::MAX,
            material: None,
        }
    }
}

#[derive(Resource, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct PhysicsSettings2D {
    pub gravity: [f32; 2],
}

impl Default for PhysicsSettings2D {
    fn default() -> Self {
        Self { gravity: [0.0, -9.81] }
    }
}

impl PhysicsSettings2D {
    pub fn effective_gravity(self) -> Vec2 {
        let [x, y] = self.gravity;
        let [default_x, default_y] = Self::default().gravity;
        Vec2::new(finite_or(x, default_x), finite_or(y, default_y))
    }
}

pub(crate) fn finite_or(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

// Measuring the length of rotated matrix columns introduces rounding even
// when author scale and geometry did not change.
#[cfg(feature = "physics-2d")]
pub(crate) fn same_dimension(a: f32, b: f32) -> bool {
    (a - b).abs() <= 8.0 * f32::EPSILON * a.abs().max(b.abs())
}
