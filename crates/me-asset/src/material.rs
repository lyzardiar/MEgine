//! Strongly-typed `.mmat.ron` material asset definition.

use crate::AssetError;
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[repr(u32)]
pub enum ShadingModel {
    #[default]
    Pbr = 0,
    Toon = 1,
    Unlit = 2,
    PbrFoliage = 4,
}

impl ShadingModel {
    pub const fn id(self) -> u32 { self as u32 }

    pub const fn is_valid_id(id: u32) -> bool { id <= Self::PbrFoliage.id() }

    pub fn id_from_legacy_shader(shader: &str) -> Option<u32> {
        Some(match shader {
            "" | "pbr" => Self::Pbr.id(),
            "toon" => Self::Toon.id(),
            "unlit" => Self::Unlit.id(),
            "standard" => 3,
            "pbr_foliage" => Self::PbrFoliage.id(),
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum AlphaMode {
    #[default]
    Opaque,
    Mask,
    Blend,
}

fn default_clearcoat_roughness() -> f32 { 0.1 }
fn default_subsurface_color() -> [f32; 3] { [1.0, 0.35, 0.25] }
fn default_subsurface_wrap() -> f32 { 0.5 }
fn default_subsurface_thickness() -> f32 { 1.0 }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MaterialAsset {
    pub schema_version: u32,
    pub shading_model: ShadingModel,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub emissive_strength: f32,
    pub normal_scale: f32,
    pub occlusion_strength: f32,
    pub alpha_mode: AlphaMode,
    pub alpha_cutoff: f32,
    pub double_sided: bool,
    pub base_color_texture: Option<AssetGuid>,
    pub normal_texture: Option<AssetGuid>,
    pub metallic_roughness_texture: Option<AssetGuid>,
    pub emissive_texture: Option<AssetGuid>,
    pub surface_shader: Option<String>,
    #[serde(default)]
    pub clearcoat: f32,
    #[serde(default = "default_clearcoat_roughness")]
    pub clearcoat_roughness: f32,
    #[serde(default = "default_subsurface_color")]
    pub subsurface_color: [f32; 3],
    #[serde(default)]
    pub subsurface_strength: f32,
    #[serde(default = "default_subsurface_wrap")]
    pub subsurface_wrap: f32,
    #[serde(default = "default_subsurface_thickness")]
    pub subsurface_thickness: f32,
    #[serde(default)]
    pub anisotropy: f32,
    #[serde(default)]
    pub anisotropy_rotation: f32,
}

impl Default for MaterialAsset {
    fn default() -> Self {
        Self {
            schema_version: 2,
            shading_model: ShadingModel::Pbr,
            base_color: [1.0, 1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 0.5,
            emissive: [0.0, 0.0, 0.0],
            emissive_strength: 1.0,
            normal_scale: 1.0,
            occlusion_strength: 1.0,
            alpha_mode: AlphaMode::Opaque,
            alpha_cutoff: 0.5,
            double_sided: false,
            base_color_texture: None,
            normal_texture: None,
            metallic_roughness_texture: None,
            emissive_texture: None,
            surface_shader: None,
            clearcoat: 0.0,
            clearcoat_roughness: default_clearcoat_roughness(),
            subsurface_color: default_subsurface_color(),
            subsurface_strength: 0.0,
            subsurface_wrap: default_subsurface_wrap(),
            subsurface_thickness: default_subsurface_thickness(),
            anisotropy: 0.0,
            anisotropy_rotation: 0.0,
        }
    }
}

impl MaterialAsset {
    #[cfg(feature = "ron-format")]
    pub fn from_ron(text: &str) -> Result<Self, AssetError> {
        Ok(ron::from_str(text)?)
    }

    #[cfg(feature = "ron-format")]
    pub fn to_ron_pretty(&self) -> Result<String, AssetError> {
        Ok(ron::ser::to_string_pretty(
            self,
            ron::ser::PrettyConfig::default(),
        )?)
    }
}

#[cfg(all(test, feature = "ron-format"))]
mod tests {
    use super::*;

    #[test]
    fn legacy_mmat_ron_deserializes_with_advanced_pbr_defaults() {
        let legacy = r#"(
            schema_version: 2,
            shading_model: Pbr,
            base_color: (1.0, 1.0, 1.0, 1.0),
            metallic: 0.0,
            roughness: 0.5,
            emissive: (0.0, 0.0, 0.0),
            emissive_strength: 1.0,
            normal_scale: 1.0,
            occlusion_strength: 1.0,
            alpha_mode: Opaque,
            alpha_cutoff: 0.5,
            double_sided: false,
            base_color_texture: None,
            normal_texture: None,
            metallic_roughness_texture: None,
            emissive_texture: None,
            surface_shader: None,
        )"#;
        let parsed = MaterialAsset::from_ron(legacy).unwrap();
        assert_eq!(parsed, MaterialAsset::default());
        assert_eq!(parsed.clearcoat, 0.0);
        assert_eq!(parsed.clearcoat_roughness, 0.1);
        assert_eq!(parsed.subsurface_color, [1.0, 0.35, 0.25]);
        assert_eq!(parsed.subsurface_strength, 0.0);
        assert_eq!(parsed.subsurface_wrap, 0.5);
        assert_eq!(parsed.subsurface_thickness, 1.0);
        assert_eq!(parsed.anisotropy, 0.0);
        assert_eq!(parsed.anisotropy_rotation, 0.0);
    }

    #[test]
    fn advanced_pbr_fields_round_trip_ron() {
        let mat = MaterialAsset {
            clearcoat: 0.85,
            clearcoat_roughness: 0.22,
            subsurface_color: [0.9, 0.2, 0.15],
            subsurface_strength: 0.6,
            subsurface_wrap: 0.75,
            subsurface_thickness: 1.8,
            anisotropy: -0.6,
            anisotropy_rotation: 1.25,
            ..Default::default()
        };
        let ron = mat.to_ron_pretty().unwrap();
        let restored = MaterialAsset::from_ron(&ron).unwrap();
        assert_eq!(restored, mat);
    }
}
