use super::reference;
use me_asset::MaterialAsset;
use me_base::AssetGuid;
use me_scene::MeshTextureRef;
use serde::Deserialize;

// Keep this projection aligned with the native Inspector's MaterialRonAsset.
#[derive(Deserialize)]
#[serde(rename = "MaterialRonAsset")]
pub(super) struct Snapshot {
    #[serde(default)]
    schema_version: u32,
    #[serde(default)]
    details: Option<SnapshotDetails>,
    #[serde(rename = "base_color")]
    _base_color: [f32; 4],
    #[serde(rename = "metallic")]
    _metallic: f32,
    #[serde(rename = "roughness")]
    _roughness: f32,
}

#[derive(Deserialize)]
#[serde(rename = "Details")]
struct SnapshotDetails {
    albedo: Option<MeshTextureRef>,
    normal: Option<MeshTextureRef>,
    #[serde(rename = "normal_scale")]
    _normal_scale: f32,
    #[serde(rename = "alpha_cutoff")]
    _alpha_cutoff: f32,
    #[serde(rename = "double_sided")]
    _double_sided: bool,
    #[serde(rename = "transparent")]
    _transparent: bool,
}

pub(super) fn snapshot(material: Snapshot, emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32)) -> Result<(), String> {
    match (material.schema_version, material.details) {
        (0, None) => Ok(()),
        (1, Some(details)) => {
            for (label, texture) in [("Base Map", details.albedo), ("Normal Map", details.normal)] {
                if let Some(texture) = texture {
                    reference(emit, label, texture.guid, &texture.path, 0);
                }
            }
            Ok(())
        }
        _ => Err("Unsupported or incomplete .mat.ron schema".into()),
    }
}

pub(super) fn typed(material: MaterialAsset, emit: &mut impl FnMut(&str, Option<AssetGuid>, &str, u32)) -> Result<(), String> {
    if material.schema_version != MaterialAsset::default().schema_version {
        return Err(format!("Unsupported Material schema {}", material.schema_version));
    }
    for (label, guid) in [
        ("Base Color Texture", material.base_color_texture),
        ("Normal Texture", material.normal_texture),
        ("Metallic Roughness Texture", material.metallic_roughness_texture),
        ("Emissive Texture", material.emissive_texture),
    ] {
        reference(emit, label, guid, "", 0);
    }
    if let Some(shader) = &material.surface_shader {
        reference(emit, "Surface Shader", None, shader, 0);
    }
    Ok(())
}
