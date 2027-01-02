//! Scene-local baked and realtime indirect lighting and specular radiance.

use std::path::{Path, PathBuf};
use me_ecs::{Component, Entity, LocalTransform, WorldTransform};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

/// Stable authoring slots. Only occupied slots get a band in the resident texture.
pub const MAX_REFLECTION_PROBES: usize = 4;
/// Upper bound on extracted `ReflectionProbe3D` components per frame before slot selection.
pub const MAX_EXTRACTED_REFLECTION_PROBES: usize = MAX_REFLECTION_PROBES * 4;

/// Controls whether a reflection probe uses baked sidecars or live GPU capture.
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ReflectionProbeMode {
    #[default]
    Baked,
    Realtime,
}

/// Controls when a realtime reflection probe marks itself dirty for re-capture.
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ReflectionProbeRefreshMode {
    #[default]
    OnAwake,
    EveryFrame,
    ViaScripting,
}

/// Controls how capture and prefilter work is distributed across frames.
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ReflectionProbeTimeSlicing {
    #[default]
    AllFacesAtOnce,
    IndividualFaces,
    NoTimeSlicing,
}

/// ECS reflection probe component supporting baked and time-sliced realtime capture.
#[derive(Component, Copy, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct ReflectionProbe3D {
    pub enabled: bool,
    pub mode: ReflectionProbeMode,
    pub refresh_mode: ReflectionProbeRefreshMode,
    pub time_slicing: ReflectionProbeTimeSlicing,
    pub resolution: u32,
    pub radius: f32,
    pub box_projection: bool,
    pub box_size: [f32; 3],
    pub blend_distance: f32,
    pub importance: i32,
    pub near_clip: f32,
    pub far_clip: f32,
    pub slot: u8,
}

impl Default for ReflectionProbe3D {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: ReflectionProbeMode::Baked,
            refresh_mode: ReflectionProbeRefreshMode::OnAwake,
            time_slicing: ReflectionProbeTimeSlicing::AllFacesAtOnce,
            resolution: 64,
            radius: 10.0,
            box_projection: false,
            box_size: [10.0, 10.0, 10.0],
            blend_distance: 1.0,
            importance: 1,
            near_clip: 0.1,
            far_clip: 250.0,
            slot: 0,
        }
    }
}

impl ReflectionProbe3D {
    /// Returns `true` if all probe parameters satisfy runtime constraints.
    pub fn is_valid(&self) -> bool {
        matches!(self.resolution, 32 | 64 | 128)
            && self.radius.is_finite()
            && self.radius > 0.0
            && self.box_size.iter().all(|v| v.is_finite() && *v > 0.0)
            && self.blend_distance.is_finite()
            && self.blend_distance >= 0.0
            && self.near_clip.is_finite()
            && self.near_clip > 0.0
            && self.far_clip.is_finite()
            && self.far_clip > self.near_clip
            && (self.slot as usize) < MAX_REFLECTION_PROBES
    }

    /// Clamps and sanitizes out-of-range fields to valid defaults.
    pub fn normalized(&self) -> Self {
        let resolution = match self.resolution {
            32 | 64 | 128 => self.resolution,
            r if r < 48 => 32,
            r if r < 96 => 64,
            _ => 128,
        };
        let radius = if self.radius.is_finite() && self.radius > 0.0 { self.radius } else { 10.0 };
        let box_size = self.box_size.map(|v| if v.is_finite() && v > 0.0 { v } else { 10.0 });
        let blend_distance = if self.blend_distance.is_finite() && self.blend_distance >= 0.0 { self.blend_distance } else { 0.0 };
        let near_clip = if self.near_clip.is_finite() && self.near_clip > 0.0 { self.near_clip } else { 0.1 };
        let far_clip = if self.far_clip.is_finite() && self.far_clip > near_clip { self.far_clip } else { (near_clip + 1.0).max(250.0) };
        let slot = self.slot.min((MAX_REFLECTION_PROBES - 1) as u8);
        Self {
            enabled: self.enabled,
            mode: self.mode,
            refresh_mode: self.refresh_mode,
            time_slicing: self.time_slicing,
            resolution,
            radius,
            box_projection: self.box_projection,
            box_size,
            blend_distance,
            importance: self.importance,
            near_clip,
            far_clip,
            slot,
        }
    }

    /// World-space box bounds packed for `FrameGlobals` (`w = box_projection`, `w = blend_distance`).
    pub fn box_bounds(&self, position: [f32; 3]) -> ([f32; 4], [f32; 4]) {
        let hx = self.box_size[0] * 0.5;
        let hy = self.box_size[1] * 0.5;
        let hz = self.box_size[2] * 0.5;
        (
            [position[0] - hx, position[1] - hy, position[2] - hz, f32::from(self.box_projection)],
            [position[0] + hx, position[1] + hy, position[2] + hz, self.blend_distance.max(0.0)],
        )
    }
}

/// Extracted reflection probe snapshot stored on `ExtractedScene`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtractedReflectionProbe {
    pub entity: Entity,
    pub position: [f32; 3],
    pub probe: ReflectionProbe3D,
}

#[derive(Clone, Copy, Debug, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReflectionProbe {
    pub position: [f32; 3],
    pub radius: f32,
}

impl ReflectionProbe {
    pub fn validate(self) -> Result<Self, String> {
        if self.position.iter().all(|value| value.is_finite()) && self.radius.is_finite() && self.radius > 0.0 {
            Ok(self)
        } else {
            Err("reflection probe requires a finite position and a finite positive radius".into())
        }
    }
}

/// Source and cooked scenes share the sidecars.
pub fn reflection_probe_paths(scene: &Path) -> [PathBuf; 2] {
    [scene.with_extension("lighting.ron"), scene.with_extension("lighting.hdr")]
}

pub(crate) struct ResidentReflectionProbe {
    pub(crate) bounds: [[f32; 4]; MAX_REFLECTION_PROBES],
    pub(crate) band_for_slot: [Option<u8>; MAX_REFLECTION_PROBES],
    pub(crate) count: u32,
    pub(crate) view: me_gpu::wgpu::TextureView,
}

pub mod realtime;
mod realtime_gpu;
pub use realtime::{
    ActiveProbeJob, ProbeUpdatePhase, RealtimeProbeScheduler, RealtimeProbeStats,
    probe_box_weight, project_reflection_box,
};
pub(crate) use realtime_gpu::RealtimeProbeRuntime;

#[cfg(all(feature = "env-ibl", feature = "ron-format", not(target_arch = "wasm32")))]
mod native;
#[cfg(all(feature = "env-ibl", feature = "ron-format", not(target_arch = "wasm32")))]
pub use native::{BakedReflectionProbes, encode_reflection_probe, save_reflection_probe, validate_reflection_probe};

impl crate::SceneRenderer {
    pub fn sync_scene_reflection_probe(&mut self, scene: Option<&Path>) -> Result<(), String> {
        if self.reflection_probe_scene.as_deref() == scene { return Ok(()); }
        self.set_scene_reflection_probe(scene)
    }

    /// Replace the active scene's probe. A scene without a descriptor uses the global environment.
    pub fn set_scene_reflection_probe(&mut self, scene: Option<&Path>) -> Result<(), String> {
        self.reflection_probe_scene = scene.map(Path::to_path_buf);
        self.realtime_probes.scheduler.reset();
        let had_probe = self.reflection_probe.take().is_some();
        #[cfg(all(feature = "env-ibl", feature = "ron-format", not(target_arch = "wasm32")))]
        let next = scene.map_or(Ok(None), |path| native::load(self, path));
        #[cfg(not(all(feature = "env-ibl", feature = "ron-format", not(target_arch = "wasm32"))))]
        let next: Result<_, String> = Ok(None);
        // Only a resident probe changes preview resources. A failed replacement still removes the old probe.
        if had_probe || matches!(&next, Ok(Some(_))) {
            self.environment_revision = self.environment_revision.wrapping_add(1);
            self.bind_group_cache.lock().unwrap().invalidate_environment();
        }
        self.reflection_probe = next?;
        Ok(())
    }
}
