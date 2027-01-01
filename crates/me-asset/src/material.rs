//! Strongly-typed `.mmat.ron` material asset definition (v3 extensions with v2 RON compatibility).

#[cfg(feature = "ron-format")]
use crate::AssetError;
use me_base::AssetGuid;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod preset;
pub use preset::MaterialPreset;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[repr(u32)]
pub enum ShadingModel {
    #[default]
    Pbr = 0,
    Toon = 1,
    Unlit = 2,
    Standard = 3,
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
            "standard" => Self::Standard.id(),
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

/// Zero-allocation O(1) shader property identifier (64-bit FNV-1a).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub struct PropertyId(pub u64);

impl PropertyId {
    const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

    pub const fn from_name(name: &str) -> Self {
        let bytes = name.as_bytes();
        let mut hash = Self::FNV_OFFSET_BASIS;
        let mut i = 0;
        while i < bytes.len() {
            hash ^= bytes[i] as u64;
            hash = hash.wrapping_mul(Self::FNV_PRIME);
            i += 1;
        }
        Self(hash)
    }

    pub const fn raw(self) -> u64 { self.0 }
}

/// Typed custom shader property value stored on a material asset.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum MaterialPropertyValue {
    Float(f32),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Vec4([f32; 4]),
    Color([f32; 4]),
    HdrColor { color: [f32; 3], intensity: f32 },
    Bool(bool),
    Int(i32),
}

impl MaterialPropertyValue {
    pub fn to_vec4(&self) -> [f32; 4] {
        match *self {
            Self::Float(v) => [v, 0.0, 0.0, 0.0],
            Self::Vec2([x, y]) => [x, y, 0.0, 0.0],
            Self::Vec3([x, y, z]) => [x, y, z, 0.0],
            Self::Vec4(v) | Self::Color(v) => v,
            Self::HdrColor { color: [r, g, b], intensity } => {
                [r * intensity, g * intensity, b * intensity, 1.0]
            }
            Self::Bool(b) => [if b { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
            Self::Int(i) => [i as f32, 0.0, 0.0, 0.0],
        }
    }

    pub fn as_f32(&self) -> Option<f32> {
        match *self {
            Self::Float(v) => Some(v),
            Self::Bool(b) => Some(if b { 1.0 } else { 0.0 }),
            Self::Int(i) => Some(i as f32),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match *self {
            Self::Bool(b) => Some(b),
            _ => None,
        }
    }

    pub fn as_i32(&self) -> Option<i32> {
        match *self {
            Self::Int(i) => Some(i),
            _ => None,
        }
    }

    pub fn as_color(&self) -> Option<[f32; 4]> {
        match *self {
            Self::Color(c) | Self::Vec4(c) => Some(c),
            Self::HdrColor { color: [r, g, b], intensity } => {
                Some([r * intensity, g * intensity, b * intensity, 1.0])
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum MaterialBlendMode {
    #[default]
    Opaque,
    AlphaBlend,
    Premultiplied,
    Additive,
    Multiply,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum MaterialCullMode {
    #[default]
    Back,
    Front,
    None,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum MaterialDepthCompare {
    Less,
    #[default]
    LessEqual,
    Equal,
    Greater,
    GreaterEqual,
    NotEqual,
    Always,
    Never,
}

fn default_clearcoat_roughness() -> f32 { 0.1 }
fn default_subsurface_color() -> [f32; 3] { [1.0, 0.35, 0.25] }
fn default_subsurface_wrap() -> f32 { 0.5 }
fn default_subsurface_thickness() -> f32 { 1.0 }
fn default_uv_tiling() -> [f32; 2] { [1.0, 1.0] }
fn default_one() -> f32 { 1.0 }
fn default_render_queue() -> i32 { 2000 }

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
    // Material variant inheritance
    #[serde(default)]
    pub parent: Option<AssetGuid>,
    #[serde(default)]
    pub parent_path: Option<String>,
    #[serde(default)]
    pub overridden_fields: BTreeSet<String>,
    // UV transform & extended texture slots
    #[serde(default = "default_uv_tiling")]
    pub uv_tiling: [f32; 2],
    #[serde(default)]
    pub uv_offset: [f32; 2],
    #[serde(default)]
    pub occlusion_texture: Option<AssetGuid>,
    #[serde(default)]
    pub height_texture: Option<AssetGuid>,
    #[serde(default)]
    pub detail_albedo_texture: Option<AssetGuid>,
    #[serde(default)]
    pub detail_normal_texture: Option<AssetGuid>,
    #[serde(default = "default_uv_tiling")]
    pub detail_tiling: [f32; 2],
    #[serde(default = "default_one")]
    pub detail_normal_scale: f32,
    // Render state
    #[serde(default)]
    pub blend_mode: MaterialBlendMode,
    #[serde(default)]
    pub cull_mode: MaterialCullMode,
    #[serde(default)]
    pub depth_write: Option<bool>,
    #[serde(default)]
    pub depth_compare: MaterialDepthCompare,
    #[serde(default = "default_render_queue")]
    pub render_queue: i32,
    // Keywords & custom shader properties
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub properties: BTreeMap<String, MaterialPropertyValue>,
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
            parent: None,
            parent_path: None,
            overridden_fields: BTreeSet::new(),
            uv_tiling: default_uv_tiling(),
            uv_offset: [0.0, 0.0],
            occlusion_texture: None,
            height_texture: None,
            detail_albedo_texture: None,
            detail_normal_texture: None,
            detail_tiling: default_uv_tiling(),
            detail_normal_scale: default_one(),
            blend_mode: MaterialBlendMode::Opaque,
            cull_mode: MaterialCullMode::Back,
            depth_write: None,
            depth_compare: MaterialDepthCompare::LessEqual,
            render_queue: default_render_queue(),
            keywords: Vec::new(),
            properties: BTreeMap::new(),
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

    pub fn is_variant(&self) -> bool {
        self.parent.is_some() || self.parent_path.is_some()
    }

    pub fn is_overridden(&self, field: &str) -> bool {
        self.overridden_fields.contains(field)
    }

    pub fn mark_overridden(&mut self, field: impl Into<String>) {
        self.overridden_fields.insert(field.into());
    }

    /// Resolve this variant against `parent`: only `overridden_fields` replace parent fields,
    /// while `self.properties` and `self.keywords` are layered on top of the parent's.
    pub fn resolve_with_parent(&self, parent: &MaterialAsset) -> MaterialAsset {
        let mut resolved = parent.clone();
        resolved.parent = self.parent;
        resolved.parent_path = self.parent_path.clone();
        resolved.overridden_fields = self.overridden_fields.clone();
        for field in &self.overridden_fields {
            copy_field(&mut resolved, self, field);
        }
        for (key, value) in &self.properties {
            resolved.properties.insert(key.clone(), *value);
        }
        for kw in &self.keywords {
            if !resolved.keywords.iter().any(|existing| existing == kw) {
                resolved.keywords.push(kw.clone());
            }
        }
        resolved
    }

    /// Copy `field` back from `parent` and clear its override flag.
    pub fn revert_field(&mut self, field: &str, parent: &MaterialAsset) -> bool {
        if !copy_field(self, parent, field) {
            return false;
        }
        self.overridden_fields.remove(field);
        true
    }

    pub fn effective_depth_write(&self) -> bool {
        self.depth_write
            .unwrap_or(self.blend_mode == MaterialBlendMode::Opaque && self.alpha_mode != AlphaMode::Blend)
    }

    pub fn has_keyword(&self, keyword: &str) -> bool {
        self.keywords.iter().any(|k| k == keyword)
    }

    pub fn set_keyword(&mut self, keyword: &str, enabled: bool) {
        if enabled {
            if !self.has_keyword(keyword) {
                self.keywords.push(keyword.to_owned());
            }
        } else {
            self.keywords.retain(|k| k != keyword);
        }
    }

    pub fn get_property_by_id(&self, id: PropertyId) -> Option<(&str, &MaterialPropertyValue)> {
        self.properties
            .iter()
            .find(|(name, _)| PropertyId::from_name(name) == id)
            .map(|(name, val)| (name.as_str(), val))
    }
}

fn copy_field(dst: &mut MaterialAsset, src: &MaterialAsset, field: &str) -> bool {
    match field {
        "schema_version" => dst.schema_version = src.schema_version,
        "shading_model" => dst.shading_model = src.shading_model,
        "base_color" => dst.base_color = src.base_color,
        "metallic" => dst.metallic = src.metallic,
        "roughness" => dst.roughness = src.roughness,
        "emissive" => dst.emissive = src.emissive,
        "emissive_strength" => dst.emissive_strength = src.emissive_strength,
        "normal_scale" => dst.normal_scale = src.normal_scale,
        "occlusion_strength" => dst.occlusion_strength = src.occlusion_strength,
        "alpha_mode" => dst.alpha_mode = src.alpha_mode,
        "alpha_cutoff" => dst.alpha_cutoff = src.alpha_cutoff,
        "double_sided" => dst.double_sided = src.double_sided,
        "base_color_texture" => dst.base_color_texture = src.base_color_texture,
        "normal_texture" => dst.normal_texture = src.normal_texture,
        "metallic_roughness_texture" => {
            dst.metallic_roughness_texture = src.metallic_roughness_texture
        }
        "emissive_texture" => dst.emissive_texture = src.emissive_texture,
        "surface_shader" => dst.surface_shader = src.surface_shader.clone(),
        "clearcoat" => dst.clearcoat = src.clearcoat,
        "clearcoat_roughness" => dst.clearcoat_roughness = src.clearcoat_roughness,
        "subsurface_color" => dst.subsurface_color = src.subsurface_color,
        "subsurface_strength" => dst.subsurface_strength = src.subsurface_strength,
        "subsurface_wrap" => dst.subsurface_wrap = src.subsurface_wrap,
        "subsurface_thickness" => dst.subsurface_thickness = src.subsurface_thickness,
        "anisotropy" => dst.anisotropy = src.anisotropy,
        "anisotropy_rotation" => dst.anisotropy_rotation = src.anisotropy_rotation,
        "uv_tiling" => dst.uv_tiling = src.uv_tiling,
        "uv_offset" => dst.uv_offset = src.uv_offset,
        "occlusion_texture" => dst.occlusion_texture = src.occlusion_texture,
        "height_texture" => dst.height_texture = src.height_texture,
        "detail_albedo_texture" => dst.detail_albedo_texture = src.detail_albedo_texture,
        "detail_normal_texture" => dst.detail_normal_texture = src.detail_normal_texture,
        "detail_tiling" => dst.detail_tiling = src.detail_tiling,
        "detail_normal_scale" => dst.detail_normal_scale = src.detail_normal_scale,
        "blend_mode" => dst.blend_mode = src.blend_mode,
        "cull_mode" => dst.cull_mode = src.cull_mode,
        "depth_write" => dst.depth_write = src.depth_write,
        "depth_compare" => dst.depth_compare = src.depth_compare,
        "render_queue" => dst.render_queue = src.render_queue,
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests;
