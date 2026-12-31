//! Serialized mesh and 3D light component records.

use super::default_true;
use me_render::{DirectionalLight, MeshRenderer};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

fn default_one() -> f32 {
    1.0
}

fn default_tiling() -> [f32; 2] {
    [1.0, 1.0]
}

fn default_cast_on() -> u8 {
    1
}

#[derive(
    Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub struct SerializedMeshRenderer {
    pub mesh_id: u32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub shading_model: u32,
    #[serde(default)]
    pub albedo_tex: u32,
    #[serde(default)]
    pub normal_tex: u32,
    #[serde(default)]
    pub orm_tex: u32,
    #[serde(default)]
    pub emissive_tex: u32,
    #[serde(default)]
    pub alpha_cutoff: f32,
    #[serde(default)]
    pub double_sided: bool,
    #[serde(default)]
    pub transparent: bool,
    #[serde(default = "default_cast_on")]
    pub cast_shadows: u8,
    #[serde(default = "default_true")]
    pub receive_shadows: bool,
    #[serde(default = "default_true")]
    pub dynamic_occlusion: bool,
    #[serde(default = "default_one")]
    pub normal_scale: f32,
    #[serde(default = "default_tiling")]
    pub uv_tiling: [f32; 2],
    #[serde(default)]
    pub uv_offset: [f32; 2],
}

impl From<&MeshRenderer> for SerializedMeshRenderer {
    fn from(m: &MeshRenderer) -> Self {
        Self {
            mesh_id: m.mesh_id,
            enabled: m.enabled,
            base_color: m.base_color,
            metallic: m.metallic,
            roughness: m.roughness,
            emissive: m.emissive,
            shading_model: m.shading_model,
            albedo_tex: m.albedo_tex,
            normal_tex: m.normal_tex,
            orm_tex: m.orm_tex,
            emissive_tex: m.emissive_tex,
            alpha_cutoff: m.alpha_cutoff,
            double_sided: m.double_sided,
            transparent: m.transparent,
            cast_shadows: m.cast_shadows as u8,
            receive_shadows: m.receive_shadows,
            dynamic_occlusion: m.dynamic_occlusion,
            normal_scale: m.normal_scale,
            uv_tiling: m.uv_tiling,
            uv_offset: m.uv_offset,
        }
    }
}

pub type SerializedDirLight = DirectionalLight;

#[derive(
    Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub struct SerializedPointLight {
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
}
