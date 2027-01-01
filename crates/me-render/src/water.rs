//! 3D water surface ECS component, extraction payload, and mesh generator.

use me_base::Mat4;
use me_ecs::{Component, Entity, LocalTransform, WorldTransform};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

/// Authorable water plane component rendered after opaque/decal passes with
/// depth-aware refraction, Beer-Lambert absorption, contact foam, and sky Fresnel.
#[derive(
    Component, Clone, Copy, Debug, PartialEq,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct WaterSurface3D {
    pub enabled: bool,
    pub shallow_color: [f32; 3],
    pub deep_color: [f32; 3],
    pub depth_fade_distance: f32,
    pub wave_speed: f32,
    pub wave_scale: f32,
    pub wave_amplitude: f32,
    pub normal_strength: f32,
    pub refraction_strength: f32,
    pub fresnel_power: f32,
    pub specular_roughness: f32,
    pub foam_depth: f32,
    pub foam_color: [f32; 3],
    pub plane_size: [f32; 2],
    pub subdivisions: u32,
}

impl Default for WaterSurface3D {
    fn default() -> Self {
        Self {
            enabled: true,
            shallow_color: [0.08, 0.42, 0.48],
            deep_color: [0.02, 0.11, 0.20],
            depth_fade_distance: 6.0,
            wave_speed: 1.0,
            wave_scale: 1.0,
            wave_amplitude: 0.08,
            normal_strength: 0.65,
            refraction_strength: 0.035,
            fresnel_power: 4.0,
            specular_roughness: 0.08,
            foam_depth: 0.45,
            foam_color: [0.92, 0.96, 0.98],
            plane_size: [20.0, 20.0],
            subdivisions: 32,
        }
    }
}

/// Extracted per-frame water surface draw record.
#[derive(Clone, Copy, Debug)]
pub struct ExtractedWaterSurface {
    pub entity: Entity,
    pub model: Mat4,
    pub settings: WaterSurface3D,
}

/// Builds an XZ plane mesh centered at local origin (Y = 0).
/// Each vertex packs `[pos.x, pos.z, u, v]`. Subdivisions are clamped to `2..=128`.
pub fn build_water_plane_mesh(plane_size: [f32; 2], subdivisions: u32) -> (Vec<[f32; 4]>, Vec<u32>) {
    let n = subdivisions.clamp(2, 128);
    let half_x = plane_size[0].abs().max(0.01) * 0.5;
    let half_z = plane_size[1].abs().max(0.01) * 0.5;
    let side = n + 1;

    let mut verts = Vec::with_capacity((side * side) as usize);
    for iz in 0..side {
        let v = iz as f32 / n as f32;
        let z = -half_z + (half_z * 2.0) * v;
        for ix in 0..side {
            let u = ix as f32 / n as f32;
            let x = -half_x + (half_x * 2.0) * u;
            verts.push([x, z, u, v]);
        }
    }

    let mut indices = Vec::with_capacity((n * n * 6) as usize);
    for iz in 0..n {
        for ix in 0..n {
            let i00 = iz * side + ix;
            let i10 = i00 + 1;
            let i01 = i00 + side;
            let i11 = i01 + 1;
            // CCW winding viewed from +Y.
            indices.push(i00);
            indices.push(i01);
            indices.push(i10);
            indices.push(i10);
            indices.push(i01);
            indices.push(i11);
        }
    }
    (verts, indices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn water_plane_mesh_bounds_and_index_counts() {
        let (verts, indices) = build_water_plane_mesh([12.0, 8.0], 4);
        assert_eq!(verts.len(), 25);
        assert_eq!(indices.len(), 4 * 4 * 6);
        let min_x = verts.iter().map(|v| v[0]).fold(f32::INFINITY, f32::min);
        let max_x = verts.iter().map(|v| v[0]).fold(f32::NEG_INFINITY, f32::max);
        let min_z = verts.iter().map(|v| v[1]).fold(f32::INFINITY, f32::min);
        let max_z = verts.iter().map(|v| v[1]).fold(f32::NEG_INFINITY, f32::max);
        assert!((min_x + 6.0).abs() < 1e-5 && (max_x - 6.0).abs() < 1e-5);
        assert!((min_z + 4.0).abs() < 1e-5 && (max_z - 4.0).abs() < 1e-5);
        assert!(indices.iter().all(|&i| (i as usize) < verts.len()));

        let (lo_v, lo_i) = build_water_plane_mesh([1.0, 1.0], 0);
        assert_eq!(lo_v.len(), 9);
        assert_eq!(lo_i.len(), 2 * 2 * 6);
        let (hi_v, hi_i) = build_water_plane_mesh([1.0, 1.0], 999);
        assert_eq!(hi_v.len(), 129 * 129);
        assert_eq!(hi_i.len(), 128 * 128 * 6);
    }

    #[test]
    fn water_surface_defaults_match_spec() {
        let w = WaterSurface3D::default();
        assert!(w.enabled);
        assert_eq!(w.plane_size, [20.0, 20.0]);
        assert_eq!(w.subdivisions, 32);
        assert_eq!(w.depth_fade_distance, 6.0);
    }
}
