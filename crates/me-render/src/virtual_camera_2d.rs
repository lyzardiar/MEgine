use crate::{Camera3D, CameraProjection, RuntimeEntityBinding, ScreenCameraTarget2D};
use me_ecs::{Component, Entity, Resource};
use serde::{Deserialize, Serialize};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use std::collections::HashMap;

#[derive(Clone, Copy, Component, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct VirtualCamera2D {
    pub enabled: bool,
    pub priority: i32,
    pub orthographic_size: f32,
}

impl Default for VirtualCamera2D {
    fn default() -> Self { Self { enabled: true, priority: 0, orthographic_size: 5.0 } }
}

impl VirtualCamera2D {
    pub fn valid_size(self) -> bool { (0.01..=10000.0).contains(&self.orthographic_size) }

    /// A disabled candidate can fall back to the real camera on legacy mixed entities.
    pub fn supplies_follow(self, has_real_camera: bool) -> bool { self.enabled || !has_real_camera }

    pub fn follow_camera(self) -> Camera3D {
        Camera3D { active: self.enabled && self.valid_size(), projection: CameraProjection::Orthographic,
            orthographic_size: self.orthographic_size, ..Default::default() }
    }
}

#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
pub struct VirtualCameraRig2D {
    pub enabled: bool,
    pub cameras: [RuntimeEntityBinding; 2],
    pub blend_ticks: u16,
}

impl Default for VirtualCameraRig2D {
    fn default() -> Self { Self { enabled: true, cameras: [RuntimeEntityBinding::Unassigned; 2], blend_ticks: 12 } }
}

/// Main-screen target classification shared by simulation and presentation.
#[derive(Resource, Default)]
pub struct ScreenCameraTargets2D(pub(crate) HashMap<Entity, ScreenCameraTarget2D>);

impl ScreenCameraTargets2D {
    pub fn target(&self, entity: Entity) -> ScreenCameraTarget2D { self.0.get(&entity).copied().unwrap_or_default() }
    pub fn entities(&self) -> impl Iterator<Item = Entity> + '_ { self.0.keys().copied() }

    pub fn set(&mut self, entity: Entity, target: ScreenCameraTarget2D) {
        if target == ScreenCameraTarget2D::Screen { self.0.remove(&entity); } else { self.0.insert(entity, target); }
    }
}

pub type VirtualCameraView2D = [f64; 3];

pub fn interpolate_virtual_camera_2d(from: VirtualCameraView2D, to: VirtualCameraView2D, elapsed: u16, duration: u16) -> VirtualCameraView2D {
    if elapsed >= duration { return to; }
    let alpha = f64::from(elapsed) / f64::from(duration);
    std::array::from_fn(|i| from[i] + alpha * (to[i] - from[i]))
}

#[derive(Clone, Copy, Debug, Resource)]
pub struct VirtualCameraOutput2D {
    pub base: Entity,
    pub winner: Option<(Entity, u64)>,
    pub elapsed_ticks: u16,
    pub duration_ticks: u16,
    pub view: VirtualCameraView2D,
    pub overrides_base: bool,
    pub hard_cut: bool,
}
