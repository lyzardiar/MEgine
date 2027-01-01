//! Built-in commercial material presets for `MaterialAsset`.

use super::{
    AlphaMode, MaterialAsset, MaterialBlendMode, MaterialCullMode, MaterialPropertyValue,
    ShadingModel,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub enum MaterialPreset {
    Opaque,
    Cutout,
    Transparent,
    Fade,
    Additive,
    Multiply,
    Glass,
    Foliage,
    CarPaint,
    Skin,
    Cloth,
    EmissiveNeon,
    StylizedToon,
    Unlit,
}

impl MaterialPreset {
    pub const ALL: &'static [Self] = &[
        Self::Opaque,
        Self::Cutout,
        Self::Transparent,
        Self::Fade,
        Self::Additive,
        Self::Multiply,
        Self::Glass,
        Self::Foliage,
        Self::CarPaint,
        Self::Skin,
        Self::Cloth,
        Self::EmissiveNeon,
        Self::StylizedToon,
        Self::Unlit,
    ];

    pub const fn label(&self) -> &'static str {
        match self {
            Self::Opaque => "Opaque",
            Self::Cutout => "Cutout",
            Self::Transparent => "Transparent",
            Self::Fade => "Fade",
            Self::Additive => "Additive",
            Self::Multiply => "Multiply",
            Self::Glass => "Glass",
            Self::Foliage => "Foliage",
            Self::CarPaint => "Car Paint",
            Self::Skin => "Skin",
            Self::Cloth => "Cloth",
            Self::EmissiveNeon => "Emissive Neon",
            Self::StylizedToon => "Stylized Toon",
            Self::Unlit => "Unlit",
        }
    }

    /// Apply this preset's shading, PBR, and render-state configuration to `mat`.
    /// Existing texture GUIDs, `surface_shader`, and variant parent links are preserved.
    pub fn apply(&self, mat: &mut MaterialAsset) {
        let base = MaterialAsset::default();
        mat.shading_model = base.shading_model;
        mat.base_color = base.base_color;
        mat.metallic = base.metallic;
        mat.roughness = base.roughness;
        mat.emissive = base.emissive;
        mat.emissive_strength = base.emissive_strength;
        mat.alpha_mode = base.alpha_mode;
        mat.alpha_cutoff = base.alpha_cutoff;
        mat.double_sided = base.double_sided;
        mat.clearcoat = base.clearcoat;
        mat.clearcoat_roughness = base.clearcoat_roughness;
        mat.subsurface_color = base.subsurface_color;
        mat.subsurface_strength = base.subsurface_strength;
        mat.subsurface_wrap = base.subsurface_wrap;
        mat.subsurface_thickness = base.subsurface_thickness;
        mat.anisotropy = base.anisotropy;
        mat.anisotropy_rotation = base.anisotropy_rotation;
        mat.blend_mode = base.blend_mode;
        mat.cull_mode = base.cull_mode;
        mat.depth_write = base.depth_write;
        mat.depth_compare = base.depth_compare;
        mat.render_queue = base.render_queue;

        match self {
            Self::Opaque => {}
            Self::Cutout => {
                mat.alpha_mode = AlphaMode::Mask;
                mat.alpha_cutoff = 0.5;
                mat.double_sided = true;
                mat.cull_mode = MaterialCullMode::None;
                mat.render_queue = 2450;
            }
            Self::Transparent => {
                mat.base_color[3] = 0.5;
                mat.alpha_mode = AlphaMode::Blend;
                mat.blend_mode = MaterialBlendMode::AlphaBlend;
                mat.depth_write = Some(false);
                mat.render_queue = 3000;
            }
            Self::Fade => {
                mat.base_color[3] = 0.35;
                mat.roughness = 0.4;
                mat.alpha_mode = AlphaMode::Blend;
                mat.blend_mode = MaterialBlendMode::AlphaBlend;
                mat.depth_write = Some(false);
                mat.render_queue = 3000;
                mat.set_keyword("_ALPHAFADE_ON", true);
            }
            Self::Additive => {
                mat.shading_model = ShadingModel::Unlit;
                mat.alpha_mode = AlphaMode::Blend;
                mat.blend_mode = MaterialBlendMode::Additive;
                mat.double_sided = true;
                mat.cull_mode = MaterialCullMode::None;
                mat.depth_write = Some(false);
                mat.render_queue = 3100;
            }
            Self::Multiply => {
                mat.shading_model = ShadingModel::Unlit;
                mat.alpha_mode = AlphaMode::Blend;
                mat.blend_mode = MaterialBlendMode::Multiply;
                mat.double_sided = true;
                mat.cull_mode = MaterialCullMode::None;
                mat.depth_write = Some(false);
                mat.render_queue = 3050;
            }
            Self::Glass => {
                mat.base_color = [0.92, 0.97, 1.0, 0.22];
                mat.roughness = 0.04;
                mat.clearcoat = 1.0;
                mat.clearcoat_roughness = 0.02;
                mat.alpha_mode = AlphaMode::Blend;
                mat.blend_mode = MaterialBlendMode::Premultiplied;
                mat.depth_write = Some(false);
                mat.render_queue = 3000;
                mat.properties
                    .insert("_IOR".to_owned(), MaterialPropertyValue::Float(1.52));
            }
            Self::Foliage => {
                mat.shading_model = ShadingModel::PbrFoliage;
                mat.alpha_mode = AlphaMode::Mask;
                mat.alpha_cutoff = 0.4;
                mat.double_sided = true;
                mat.cull_mode = MaterialCullMode::None;
                mat.roughness = 0.65;
                mat.subsurface_color = [0.35, 0.72, 0.2];
                mat.subsurface_strength = 0.45;
                mat.subsurface_wrap = 0.6;
                mat.subsurface_thickness = 0.6;
                mat.render_queue = 2450;
            }
            Self::CarPaint => {
                mat.base_color = [0.75, 0.08, 0.1, 1.0];
                mat.metallic = 0.85;
                mat.roughness = 0.28;
                mat.clearcoat = 1.0;
                mat.clearcoat_roughness = 0.05;
            }
            Self::Skin => {
                mat.base_color = [0.92, 0.76, 0.68, 1.0];
                mat.roughness = 0.55;
                mat.subsurface_color = [0.95, 0.28, 0.2];
                mat.subsurface_strength = 0.55;
                mat.subsurface_wrap = 0.7;
                mat.subsurface_thickness = 1.0;
            }
            Self::Cloth => {
                mat.base_color = [0.78, 0.74, 0.7, 1.0];
                mat.roughness = 0.88;
                mat.anisotropy = 0.35;
                mat.anisotropy_rotation = 0.0;
                mat.properties
                    .insert("_Sheen".to_owned(), MaterialPropertyValue::Float(0.6));
            }
            Self::EmissiveNeon => {
                mat.base_color = [0.1, 0.9, 1.0, 1.0];
                mat.emissive = [0.1, 0.9, 1.0];
                mat.emissive_strength = 6.0;
                mat.roughness = 0.2;
                mat.set_keyword("_EMISSION", true);
            }
            Self::StylizedToon => {
                mat.shading_model = ShadingModel::Toon;
                mat.roughness = 0.7;
                mat.properties
                    .insert("_ToonSteps".to_owned(), MaterialPropertyValue::Int(3));
                mat.properties
                    .insert("_RimPower".to_owned(), MaterialPropertyValue::Float(3.0));
            }
            Self::Unlit => {
                mat.shading_model = ShadingModel::Unlit;
                mat.roughness = 1.0;
            }
        }
    }
}

impl MaterialAsset {
    pub fn from_preset(preset: MaterialPreset) -> Self {
        let mut mat = Self::default();
        preset.apply(&mut mat);
        mat
    }
}
