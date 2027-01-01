//! Per-entity advanced PBR surface extensions (clearcoat, subsurface scattering, anisotropy).

use me_ecs::Component;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

const DEFAULT_SUBSURFACE_COLOR: [f32; 3] = [1.0, 0.35, 0.25];
const EPS: f32 = 0.001;

/// Optional companion component to `MeshRenderer` enabling clearcoat, subsurface scattering,
/// and anisotropic GGX specular lobes in the forward PBR shader.
#[derive(
    Component, Clone, Copy, Debug, PartialEq,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[serde(default)]
pub struct AdvancedPbr3D {
    /// Dielectric clearcoat strength in `0.0..=1.0`.
    pub clearcoat: f32,
    /// Clearcoat perceptual roughness in `0.04..=1.0`.
    pub clearcoat_roughness: f32,
    /// Clearcoat normal map layer index in `normal_array`.
    /// Matches `MeshRenderer::normal_tex`: `0` uses the smooth geometric normal,
    /// and `> 0` samples `normal_array` directly at that layer index.
    pub clearcoat_normal_tex: u32,
    /// Subsurface transmission tint in sRGB (`0.0..=1.0` per channel).
    pub subsurface_color: [f32; 3],
    /// Subsurface scattering strength in `0.0..=1.0`.
    pub subsurface_strength: f32,
    /// Wrapped-diffuse light wrap factor in `0.0..=1.0`.
    pub subsurface_wrap: f32,
    /// Optical thickness in `0.05..=10.0` (higher attenuates backlit transmission).
    pub subsurface_thickness: f32,
    /// Anisotropy strength in `-1.0..=1.0` (`> 0` stretches along tangent, `< 0` along bitangent).
    pub anisotropy: f32,
    /// In-plane rotation of the anisotropic tangent frame in radians.
    pub anisotropy_rotation: f32,
}

impl Default for AdvancedPbr3D {
    fn default() -> Self {
        Self {
            clearcoat: 0.0,
            clearcoat_roughness: 0.1,
            clearcoat_normal_tex: 0,
            subsurface_color: DEFAULT_SUBSURFACE_COLOR,
            subsurface_strength: 0.0,
            subsurface_wrap: 0.5,
            subsurface_thickness: 1.0,
            anisotropy: 0.0,
            anisotropy_rotation: 0.0,
        }
    }
}

fn finite_clamp(v: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if v.is_finite() { v.clamp(min, max) } else { fallback }
}

fn srgb_to_linear(c: f32) -> f32 {
    let x = finite_clamp(c, 0.0, 1.0, 0.0);
    if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
}

impl AdvancedPbr3D {
    /// Returns a copy with all numeric fields clamped to valid finite ranges.
    pub fn sanitized(self) -> Self {
        Self {
            clearcoat: finite_clamp(self.clearcoat, 0.0, 1.0, 0.0),
            clearcoat_roughness: finite_clamp(self.clearcoat_roughness, 0.04, 1.0, 0.1),
            clearcoat_normal_tex: self.clearcoat_normal_tex,
            subsurface_color: [
                finite_clamp(self.subsurface_color[0], 0.0, 1.0, DEFAULT_SUBSURFACE_COLOR[0]),
                finite_clamp(self.subsurface_color[1], 0.0, 1.0, DEFAULT_SUBSURFACE_COLOR[1]),
                finite_clamp(self.subsurface_color[2], 0.0, 1.0, DEFAULT_SUBSURFACE_COLOR[2]),
            ],
            subsurface_strength: finite_clamp(self.subsurface_strength, 0.0, 1.0, 0.0),
            subsurface_wrap: finite_clamp(self.subsurface_wrap, 0.0, 1.0, 0.5),
            subsurface_thickness: finite_clamp(self.subsurface_thickness, 0.05, 10.0, 1.0),
            anisotropy: finite_clamp(self.anisotropy, -1.0, 1.0, 0.0),
            anisotropy_rotation: if self.anisotropy_rotation.is_finite() { self.anisotropy_rotation } else { 0.0 },
        }
    }

    /// Returns `true` if any advanced BRDF lobe exceeds the shader activation threshold.
    pub fn is_active(&self) -> bool {
        let s = self.sanitized();
        s.clearcoat > EPS || s.subsurface_strength > EPS || s.anisotropy.abs() > EPS
    }

    /// Packs into `(clearcoat_aniso, subsurface_color_linear, subsurface_params)` for GPU upload:
    /// - `clearcoat_aniso`: `[clearcoat, clearcoat_roughness, anisotropy, anisotropy_rotation]`
    /// - `subsurface_color_linear`: `[lin_r, lin_g, lin_b, subsurface_strength]`
    /// - `subsurface_params`: `[subsurface_wrap, subsurface_thickness, clearcoat_normal_tex, 0.0]`
    pub fn to_gpu_vecs(&self) -> ([f32; 4], [f32; 4], [f32; 4]) {
        let s = self.sanitized();
        let clearcoat_aniso = [s.clearcoat, s.clearcoat_roughness, s.anisotropy, s.anisotropy_rotation];
        let subsurface_color = [
            srgb_to_linear(s.subsurface_color[0]),
            srgb_to_linear(s.subsurface_color[1]),
            srgb_to_linear(s.subsurface_color[2]),
            s.subsurface_strength,
        ];
        let subsurface_params = [s.subsurface_wrap, s.subsurface_thickness, s.clearcoat_normal_tex as f32, 0.0];
        (clearcoat_aniso, subsurface_color, subsurface_params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ExtractedScene, MeshRenderer, RenderPlugin};
    use me_app::{App, CorePlugin};
    use me_ecs::{LocalTransform, WorldTransform};

    #[test]
    fn advanced_pbr_defaults_inactive_and_sanitizes() {
        let d = AdvancedPbr3D::default();
        assert!(!d.is_active());
        let dirty = AdvancedPbr3D {
            clearcoat: f32::NAN,
            clearcoat_roughness: 0.001,
            clearcoat_normal_tex: 3,
            subsurface_color: [2.0, -0.5, f32::INFINITY],
            subsurface_strength: 1.5,
            subsurface_wrap: -1.0,
            subsurface_thickness: 0.001,
            anisotropy: -3.0,
            anisotropy_rotation: f32::NEG_INFINITY,
        };
        let s = dirty.sanitized();
        assert_eq!(s.clearcoat, 0.0);
        assert_eq!(s.clearcoat_roughness, 0.04);
        assert_eq!(s.clearcoat_normal_tex, 3);
        assert_eq!(s.subsurface_color, [1.0, 0.0, DEFAULT_SUBSURFACE_COLOR[2]]);
        assert_eq!(s.subsurface_strength, 1.0);
        assert_eq!(s.subsurface_wrap, 0.0);
        assert_eq!(s.subsurface_thickness, 0.05);
        assert_eq!(s.anisotropy, -1.0);
        assert_eq!(s.anisotropy_rotation, 0.0);
        assert!(s.is_active());
    }

    #[test]
    fn advanced_pbr_packs_linear_subsurface_and_extracts() {
        let adv = AdvancedPbr3D {
            clearcoat: 0.8,
            clearcoat_roughness: 0.08,
            clearcoat_normal_tex: 2,
            subsurface_color: [0.5, 0.0, 1.0],
            subsurface_strength: 0.6,
            subsurface_wrap: 0.4,
            subsurface_thickness: 1.5,
            anisotropy: 0.5,
            anisotropy_rotation: 0.75,
        };
        let (cc_aniso, sss_col, sss_params) = adv.to_gpu_vecs();
        assert_eq!(cc_aniso, [0.8, 0.08, 0.5, 0.75]);
        assert!((sss_col[0] - 0.21404114).abs() < 1e-5);
        assert_eq!(sss_col[1], 0.0);
        assert_eq!(sss_col[2], 1.0);
        assert_eq!(sss_col[3], 0.6);
        assert_eq!(sss_params, [0.4, 1.5, 2.0, 0.0]);

        let mut app = App::new();
        app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
        app.world.spawn((
            MeshRenderer { mesh_id: 1, ..Default::default() },
            adv,
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
        ));
        app.tick(1.0 / 60.0);
        let scene = app.world.resource::<ExtractedScene>();
        assert_eq!(scene.draws.len(), 1);
        assert_eq!(scene.draws[0].clearcoat_aniso, cc_aniso);
        assert_eq!(scene.draws[0].subsurface_color, sss_col);
        assert_eq!(scene.draws[0].subsurface_params, sss_params);
    }
}
