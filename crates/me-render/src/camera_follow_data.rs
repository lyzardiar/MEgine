//! Author settings and reference types shared by scene archives and camera systems.

use bevy_ecs::prelude::*;
use me_base::FollowTransitionMode;
use me_ecs::{LocalTransform, WorldTransform};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum SceneEntityBinding {
    #[default]
    Unassigned,
    Entity(u64),
    Missing(u64),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RuntimeEntityBinding {
    #[default]
    Unassigned,
    Entity { entity: Entity, stable_id: u64 },
    Missing(u64),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum CameraFollowBoundsShape {
    #[default]
    Rectangle,
    ConvexPolygon,
}

#[derive(Component, Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct CameraFollow2DData<B: Send + Sync + 'static> {
    pub enabled: bool,
    pub target: B,
    pub offset: [f32; 2],
    pub dead_zone: [f32; 2],
    pub damping: [f32; 2],
    pub snap_on_start: bool,
    pub on_target_changed: FollowTransitionMode,
    pub teleport_distance: f32,
    pub bounds_enabled: bool,
    pub bounds_min: [f32; 2],
    pub bounds_max: [f32; 2],
    pub bounds_shape: CameraFollowBoundsShape,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bounds_vertices: Vec<[f32; 2]>,
}

impl<B: Default + Send + Sync + 'static> Default for CameraFollow2DData<B> {
    fn default() -> Self {
        Self {
            enabled: true, target: B::default(), offset: [0.0; 2], dead_zone: [0.0; 2],
            damping: [0.15; 2], snap_on_start: true, on_target_changed: FollowTransitionMode::Smooth,
            teleport_distance: 0.0, bounds_enabled: false, bounds_min: [-10.0; 2], bounds_max: [10.0; 2],
            bounds_shape: CameraFollowBoundsShape::Rectangle, bounds_vertices: Vec::new(),
        }
    }
}

impl<B: Send + Sync + 'static> CameraFollow2DData<B> {
    pub fn map_target<T: Send + Sync + 'static>(self, map: impl FnOnce(B) -> T) -> CameraFollow2DData<T> {
        CameraFollow2DData {
            enabled: self.enabled, target: map(self.target), offset: self.offset, dead_zone: self.dead_zone,
            damping: self.damping, snap_on_start: self.snap_on_start, on_target_changed: self.on_target_changed,
            teleport_distance: self.teleport_distance, bounds_enabled: self.bounds_enabled, bounds_min: self.bounds_min, bounds_max: self.bounds_max,
            bounds_shape: self.bounds_shape, bounds_vertices: self.bounds_vertices,
        }
    }
}

pub type CameraFollow2D = CameraFollow2DData<RuntimeEntityBinding>;
pub type SerializedCameraFollow2D = CameraFollow2DData<SceneEntityBinding>;
