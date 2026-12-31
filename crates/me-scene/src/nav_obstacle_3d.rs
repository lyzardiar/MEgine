//! Local authoring for dynamic navigation obstacles (AABB overlay or carved footprint).
use bevy_ecs::prelude::Component;
use me_ecs::{LocalTransform, WorldTransform};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum NavObstacleShape3D {
    #[default]
    Box,
    Cylinder,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct NavMeshObstacle3D {
    pub enabled: bool,
    pub carve: bool,
    pub shape: NavObstacleShape3D,
    pub center: [f32; 3],
    /// Full local dimensions before hierarchy scaling.
    /// For `Cylinder`, X/Z define the diameter and Y defines height.
    pub size: [f32; 3],
}

impl Default for NavMeshObstacle3D {
    fn default() -> Self {
        Self { enabled: true, carve: false, shape: NavObstacleShape3D::Box, center: [0.0; 3], size: [1.0; 3] }
    }
}

impl NavMeshObstacle3D {
    pub fn is_valid(self) -> bool {
        self.center.iter().all(|value| value.is_finite()) && self.size.iter().all(|value| value.is_finite() && *value > 0.0)
    }
}
