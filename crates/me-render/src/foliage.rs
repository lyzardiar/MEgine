//! Synchronized foliage wind sway and instanced scatter components.

use me_base::{Mat4, Quat, Vec3};
use me_ecs::Component;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

/// Hard upper bound on emitted instances per `InstancedFoliage3D` component.
pub const MAX_FOLIAGE_INSTANCES: usize = 4096;

/// Per-entity vertex wind sway parameters applied identically in forward and shadow shaders.
#[derive(
    Component, Clone, Copy, Debug, PartialEq,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[serde(default)]
pub struct FoliageSway3D {
    pub enabled: bool,
    pub bend_amplitude: f32,
    pub flutter_amplitude: f32,
    pub height_pivot_y: f32,
    pub phase_offset: f32,
}

impl Default for FoliageSway3D {
    fn default() -> Self {
        Self {
            enabled: true,
            bend_amplitude: 0.15,
            flutter_amplitude: 0.04,
            height_pivot_y: 0.0,
            phase_offset: 0.0,
        }
    }
}

impl FoliageSway3D {
    /// Packs into `[bend_amp, flutter_amp, height_pivot_y, phase_offset]`,
    /// or `[0.0; 4]` when disabled.
    pub fn to_gpu_vec4(&self) -> [f32; 4] {
        if !self.enabled {
            return [0.0; 4];
        }
        [
            self.bend_amplitude.max(0.0),
            self.flutter_amplitude.max(0.0),
            self.height_pivot_y,
            self.phase_offset,
        ]
    }
}

/// One local-space instance record inside `InstancedFoliage3D`.
#[derive(
    Clone, Copy, Debug, PartialEq,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[serde(default)]
pub struct FoliageInstance3D {
    pub position: [f32; 3],
    pub rotation_y: f32,
    pub scale: [f32; 3],
    pub phase_offset: f32,
}

impl Default for FoliageInstance3D {
    fn default() -> Self {
        Self {
            position: [0.0; 3],
            rotation_y: 0.0,
            scale: [1.0; 3],
            phase_offset: 0.0,
        }
    }
}

impl FoliageInstance3D {
    pub fn to_local_mat4(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(
            Vec3::from(self.scale),
            Quat::from_rotation_y(self.rotation_y),
            Vec3::from(self.position),
        )
    }
}

/// Expands a single `MeshRenderer` entity into up to `MAX_FOLIAGE_INSTANCES`
/// automatically GPU-instanced draws during scene extraction.
#[derive(
    Component, Clone, Debug, PartialEq,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[serde(default)]
pub struct InstancedFoliage3D {
    pub enabled: bool,
    pub instances: Vec<FoliageInstance3D>,
}

impl Default for InstancedFoliage3D {
    fn default() -> Self {
        Self {
            enabled: true,
            instances: Vec::new(),
        }
    }
}

impl InstancedFoliage3D {
    pub fn effective_instances(&self) -> &[FoliageInstance3D] {
        if !self.enabled {
            return &[];
        }
        let end = self.instances.len().min(MAX_FOLIAGE_INSTANCES);
        &self.instances[..end]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ExtractedScene, MeshRenderer, RenderPlugin};
    use me_app::{App, CorePlugin};
    use me_ecs::{LocalTransform, WorldTransform};

    #[test]
    fn foliage_sway_packs_zero_when_disabled() {
        let sway = FoliageSway3D::default();
        assert_eq!(sway.to_gpu_vec4(), [0.15, 0.04, 0.0, 0.0]);
        let off = FoliageSway3D { enabled: false, ..sway };
        assert_eq!(off.to_gpu_vec4(), [0.0; 4]);
    }

    #[test]
    fn instanced_foliage_extraction_respects_cap_and_phase() {
        let mut app = App::new();
        app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
        let instances = (0..(MAX_FOLIAGE_INSTANCES + 50))
            .map(|i| FoliageInstance3D {
                position: [i as f32 * 0.1, 0.0, 0.0],
                phase_offset: i as f32 * 0.25,
                ..Default::default()
            })
            .collect();
        app.world.spawn((
            MeshRenderer { mesh_id: 1, ..Default::default() },
            FoliageSway3D { phase_offset: 1.0, ..Default::default() },
            InstancedFoliage3D { enabled: true, instances },
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
        ));
        app.tick(1.0 / 60.0);
        let scene = app.world.resource::<ExtractedScene>();
        assert_eq!(scene.draws.len(), MAX_FOLIAGE_INSTANCES);
        assert_eq!(scene.draws[0].wind_sway, [0.15, 0.04, 0.0, 1.0]);
        assert_eq!(scene.draws[1].wind_sway, [0.15, 0.04, 0.0, 1.25]);
        assert!((scene.draws[2].model.w_axis.x - 0.2).abs() < 1e-5);
    }

    #[test]
    fn single_entity_foliage_sway_attaches_to_draw() {
        let mut app = App::new();
        app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
        app.world.spawn((
            MeshRenderer { mesh_id: 2, ..Default::default() },
            FoliageSway3D { bend_amplitude: 0.22, flutter_amplitude: 0.07, height_pivot_y: 0.5, phase_offset: 2.0, enabled: true },
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
        ));
        app.tick(1.0 / 60.0);
        let scene = app.world.resource::<ExtractedScene>();
        assert_eq!(scene.draws.len(), 1);
        assert_eq!(scene.draws[0].wind_sway, [0.22, 0.07, 0.5, 2.0]);
    }
}
