//! Inspector material snapshots. Texture array layers only have meaning in the current renderer.
use crate::{inspector_panel::script_assets, state::EditorState};
use me_app::App;
#[cfg(test)]
use me_asset::AssetMeta;
use me_base::AssetGuid;
use me_scene::{MeshTextureRef, MeshTextureRefs};
use me_render::{MeshRenderer, SceneRenderer};
#[cfg(test)]
use me_scene::SceneName;
use me_scene::{SceneOp, TransactionBatch, transaction::validate_mesh_material};
use serde::{Deserialize, Serialize};
use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;

#[cfg(test)]
mod tests;

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Texture {
    path: String,
    guid: Option<AssetGuid>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Details {
    albedo: Option<Texture>,
    normal: Option<Texture>,
    normal_scale: f32,
    alpha_cutoff: f32,
    double_sided: bool,
    transparent: bool,
}

fn default_tiling() -> [f32; 2] {
    [1.0, 1.0]
}
fn default_clearcoat_roughness() -> f32 { 0.1 }
fn default_subsurface_color() -> [f32; 3] { [1.0, 0.35, 0.25] }
fn default_subsurface_wrap() -> f32 { 0.5 }
fn default_subsurface_thickness() -> f32 { 1.0 }

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MaterialRonAsset {
    #[serde(default)]
    schema_version: u32,
    #[serde(default)]
    details: Option<Details>,
    base_color: [f32; 4],
    metallic: f32,
    roughness: f32,
    #[serde(default)]
    emissive: [f32; 3],
    #[serde(default)]
    shading_model: u32,
    #[serde(default = "default_tiling")]
    uv_tiling: [f32; 2],
    #[serde(default)]
    uv_offset: [f32; 2],
    #[serde(default)]
    clearcoat: f32,
    #[serde(default = "default_clearcoat_roughness")]
    clearcoat_roughness: f32,
    #[serde(default = "default_subsurface_color")]
    subsurface_color: [f32; 3],
    #[serde(default)]
    subsurface_strength: f32,
    #[serde(default = "default_subsurface_wrap")]
    subsurface_wrap: f32,
    #[serde(default = "default_subsurface_thickness")]
    subsurface_thickness: f32,
    #[serde(default)]
    anisotropy: f32,
    #[serde(default)]
    anisotropy_rotation: f32,
}

#[cfg(test)]
fn texture_ref(state: &EditorState, layer: u32, normal: bool, authored: Option<&MeshTextureRefs>) -> Result<Option<Texture>, String> {
    if let Some(reference) = authored.and_then(|refs| refs.get(normal)) {
        let source = resolve_source(state, reference)?;
        source.decode()?;
        return Ok(Some(Texture { path: source.path, guid: source.guid }));
    }
    if layer == 0 { return Ok(None); }
    if !normal && layer == me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO {
        return Err("The base map belongs to this glTF model. Assign a Project texture or choose None before saving a standalone material.".into());
    }
    let role = if normal { "Normal" } else { "Base" };
    let mut matches = state.custom_textures.iter().filter(|(_, id, n)| *id == layer && *n == normal);
    let Some((relative, _, _)) = matches.next() else {
        return Err(format!("{role} map layer {layer} has no project source. Assign a Project texture first."));
    };
    if matches.next().is_some() { return Err(format!("Ambiguous {role} map layer {layer}")); }
    let path = script_assets::safe_asset(state, relative).ok_or_else(|| format!("Invalid {role} map '{relative}'"))?;
    image::image_dimensions(&path).map_err(|e| format!("Cannot read {role} map '{relative}': {e}"))?;
    let guid = match std::fs::symlink_metadata(AssetMeta::sidecar_path(&path)) {
        Ok(_) => Some(script_assets::safe_meta(state, &path).map(|meta| meta.guid)
            .filter(|guid| !guid.is_zero()).ok_or_else(|| format!("Invalid texture identity '{relative}.meta'"))?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("Cannot check '{relative}.meta': {e}")),
    };
    Ok(Some(Texture { path: relative.clone(), guid }))
}

impl MaterialRonAsset {
    #[cfg(test)]
    fn capture(state: &EditorState, mesh: &MeshRenderer, authored: Option<&MeshTextureRefs>) -> Result<Self, String> {
        Self::capture_with_advanced(state, mesh, authored, None)
    }

    #[cfg(test)]
    fn capture_with_advanced(
        state: &EditorState,
        mesh: &MeshRenderer,
        authored: Option<&MeshTextureRefs>,
        advanced: Option<&me_render::AdvancedPbr3D>,
    ) -> Result<Self, String> {
        validate_mesh_material(mesh).map_err(|e| e.to_string())?;
        if mesh.orm_tex != 0 || mesh.emissive_tex != 0 {
            return Err("ORM or emission map has no portable project reference. Material was not saved.".into());
        }
        let adv = advanced.copied().map(me_render::AdvancedPbr3D::sanitized).unwrap_or_default();
        Ok(Self {
            schema_version: 1,
            base_color: mesh.base_color, metallic: mesh.metallic, roughness: mesh.roughness,
            emissive: mesh.emissive, shading_model: mesh.shading_model, uv_tiling: mesh.uv_tiling, uv_offset: mesh.uv_offset,
            clearcoat: adv.clearcoat, clearcoat_roughness: adv.clearcoat_roughness,
            subsurface_color: adv.subsurface_color, subsurface_strength: adv.subsurface_strength,
            subsurface_wrap: adv.subsurface_wrap, subsurface_thickness: adv.subsurface_thickness,
            anisotropy: adv.anisotropy, anisotropy_rotation: adv.anisotropy_rotation,
            details: Some(Details {
                albedo: texture_ref(state, mesh.albedo_tex, false, authored)?,
                normal: texture_ref(state, mesh.normal_tex, true, authored)?,
                normal_scale: mesh.normal_scale, alpha_cutoff: mesh.alpha_cutoff,
                double_sided: mesh.double_sided, transparent: mesh.transparent,
            }),
        })
    }

    fn advanced_pbr(&self) -> Option<me_render::AdvancedPbr3D> {
        let pbr = me_render::AdvancedPbr3D {
            clearcoat: self.clearcoat,
            clearcoat_roughness: self.clearcoat_roughness,
            clearcoat_normal_tex: 0,
            subsurface_color: self.subsurface_color,
            subsurface_strength: self.subsurface_strength,
            subsurface_wrap: self.subsurface_wrap,
            subsurface_thickness: self.subsurface_thickness,
            anisotropy: self.anisotropy,
            anisotropy_rotation: self.anisotropy_rotation,
        }.sanitized();
        (pbr != me_render::AdvancedPbr3D::default()).then_some(pbr)
    }

    fn resolve(&self, state: &mut EditorState, mut renderer: Option<&mut SceneRenderer>, current: MeshRenderer, mut textures: Option<MeshTextureRefs>)
        -> Result<(MeshRenderer, Option<MeshTextureRefs>), String>
    {
        let mut mesh = MeshRenderer {
            base_color: self.base_color, metallic: self.metallic, roughness: self.roughness,
            emissive: self.emissive, shading_model: self.shading_model, uv_tiling: self.uv_tiling, uv_offset: self.uv_offset,
            ..current
        };
        match (self.schema_version, &self.details) {
            // Old snapshots did not describe textures or render state. Preserve those fields.
            (0, None) => validate_mesh_material(&mesh).map_err(|e| e.to_string())?,
            (1, Some(details)) => {
                mesh.normal_scale = details.normal_scale;
                mesh.alpha_cutoff = details.alpha_cutoff;
                mesh.double_sided = details.double_sided;
                mesh.transparent = details.transparent;
                validate_mesh_material(&mesh).map_err(|e| e.to_string())?;
                // Decode both inputs before any GPU work. A failed upload never commits a partial mesh.
                let base = PreparedMap::load(state, details.albedo.as_ref(), false, renderer.as_deref())?;
                let normal = PreparedMap::load(state, details.normal.as_ref(), true, renderer.as_deref())?;
                let maps = MeshTextureRefs { base: base.source.clone(), normal: normal.source.clone(), ..Default::default() };
                textures = (!maps.is_empty()).then_some(maps);
                mesh.albedo_tex = base.upload(state, renderer.as_deref_mut())?;
                mesh.normal_tex = normal.upload(state, renderer)?;
                mesh.orm_tex = 0;
                mesh.emissive_tex = 0;
            }
            _ => return Err("Unsupported or incomplete .mat.ron schema".into()),
        }
        Ok((mesh, textures))
    }
}

#[cfg(test)]
pub(crate) fn roundtrip_for_test(text: &str) -> Result<me_render::AdvancedPbr3D, String> {
    let asset: MaterialRonAsset = ron::from_str(text).map_err(|e| e.to_string())?;
    let serialized = ron::to_string(&asset).map_err(|e| e.to_string())?;
    let decoded: MaterialRonAsset = ron::from_str(&serialized).map_err(|e| e.to_string())?;
    if decoded != asset {
        return Err("MaterialRonAsset round-trip mismatch".into());
    }
    Ok(me_render::AdvancedPbr3D {
        clearcoat: decoded.clearcoat,
        clearcoat_roughness: decoded.clearcoat_roughness,
        clearcoat_normal_tex: 0,
        subsurface_color: decoded.subsurface_color,
        subsurface_strength: decoded.subsurface_strength,
        subsurface_wrap: decoded.subsurface_wrap,
        subsurface_thickness: decoded.subsurface_thickness,
        anisotropy: decoded.anisotropy,
        anisotropy_rotation: decoded.anisotropy_rotation,
    })
}

fn resolve_source(state: &EditorState, reference: &MeshTextureRef) -> Result<me_asset::mesh_texture::Source, String> {
    let message = || format!("Cannot resolve texture '{}' in this project", reference.path);
    let path = state.project_map_path(reference).ok_or_else(message)?;
    me_asset::mesh_texture::read_selected(&state.project_root, reference.guid, &path)
        .map_err(|error| format!("{}: {error}", message()))
}

struct PreparedMap {
    source: Option<MeshTextureRef>,
    normal: bool,
    layer: u32,
    upload: Option<([u8; 32], image::RgbaImage)>,
}

impl PreparedMap {
    fn load(state: &EditorState, texture: Option<&Texture>, normal: bool, renderer: Option<&SceneRenderer>) -> Result<Self, String> {
        let Some(texture) = texture else { return Ok(Self { source: None, normal, layer: 0, upload: None }) };
        let reference = MeshTextureRef { guid: texture.guid, path: texture.path.clone() };
        let source = resolve_source(state, &reference)?;
        let layer = if let Some(renderer) = renderer {
            renderer.project_texture_layer(normal, source.digest)
        } else {
            state.custom_textures.iter().find(|(n, id, kind)| n == &source.path && *kind == normal && *id != 0).map(|(_, id, _)| *id)
        };
        let upload = if layer.is_some() { None } else { Some((source.digest, source.decode()?)) };
        Ok(Self { source: Some(MeshTextureRef { guid: source.guid, path: source.path }), normal, layer: layer.unwrap_or_default(), upload })
    }

    fn upload(self, state: &mut EditorState, renderer: Option<&mut SceneRenderer>) -> Result<u32, String> {
        let Some(source) = self.source else { return Ok(0) };
        let id = if let Some((digest, pixels)) = self.upload {
            let renderer = renderer.ok_or_else(|| format!("Renderer required to load '{}'", source.path))?;
            renderer.upload_project_texture(self.normal, digest, pixels.width(), pixels.height(), pixels.as_raw())?
        } else { self.layer };
        state.remember_map(source.path, id, self.normal);
        Ok(id)
    }
}

#[cfg(test)]
fn publish(state: &EditorState, name: &str, text: &str) -> std::io::Result<PathBuf> {
    let device = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    if name.is_empty() || name.starts_with('.') || name.trim() != name || name.ends_with('.')
        || name.chars().any(|c| c.is_control() || "/\\:<>\"|?*".contains(c))
        || matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || ["COM", "LPT"].iter().any(|prefix| device.strip_prefix(prefix).is_some_and(|n|
            matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")))
    {
        return Err(std::io::Error::other("Rename the object to a valid file name without paths or reserved characters"));
    }
    let mut folder = super::creation::export_folder(state, "Materials")?;
    if cfg!(windows) {
        let root = state.assets_root.canonicalize()?;
        let canon = folder.canonicalize()?;
        if let Some(actual) = canon.file_name().and_then(|n| n.to_str())
            .filter(|n| canon.parent() == Some(root.as_path()) && n.eq_ignore_ascii_case("Materials"))
        {
            folder = state.assets_root.join(actual);
        }
    }
    super::creation::template(state, &folder, name, "mat.ron", text)
}

impl EditorState {
    #[cfg(test)]
    pub(super) fn export_material(&self, app: &App) -> Result<PathBuf, String> {
        if self.is_playing { return Err("Stop Play mode before exporting a material".into()); }
        let entity = self.inspected_entity().ok_or("Select a Mesh GameObject first")?;
        let mesh = app.world.get::<MeshRenderer>(entity).ok_or("Selected object has no MeshRenderer")?;
        let name = app.world.get::<SceneName>(entity).map_or("Material", |n| n.0.as_str());
        let adv = app.world.get::<me_render::AdvancedPbr3D>(entity);
        let asset = MaterialRonAsset::capture_with_advanced(self, mesh, app.world.get::<MeshTextureRefs>(entity), adv)?;
        let text = ron::ser::to_string_pretty(&asset, ron::ser::PrettyConfig::default()).map_err(|e| e.to_string())?;
        if ron::from_str::<MaterialRonAsset>(&text).map_err(|e| e.to_string())? != asset {
            return Err("Material did not pass round-trip verification".into());
        }
        publish(self, name, &text).map_err(|e| e.to_string())
    }

    pub(super) fn apply_editor_material(&mut self, path: &Path, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        let name = self.asset_rel(path);
        let prepared = (|| -> Result<_, String> {
            if self.is_playing { return Err("Stop Play mode before applying a material".into()); }
            let entity = self.inspected_entity().ok_or("Select a Mesh GameObject first")?;
            let current = app.world.get::<MeshRenderer>(entity).copied().ok_or("Selected object has no MeshRenderer")?;
            let source = script_assets::safe_asset(self, &self.rel_path(path)).ok_or("Expected a project material")?;
            let text = std::fs::read_to_string(source).map_err(|e| e.to_string())?;
            let asset: MaterialRonAsset = ron::from_str(&text).map_err(|e| e.to_string())?;
            let adv = asset.advanced_pbr();
            Ok((entity, asset.resolve(self, renderer, current, app.world.get::<MeshTextureRefs>(entity).cloned())?, adv))
        })();
        match prepared {
            Ok((entity, (mesh, textures), adv)) => {
                let mut ops = vec![SceneOp::SetMeshMaterial { entity_bits: entity.to_bits(), material: Box::new(mesh), textures }];
                if adv.is_some() || app.world.get::<me_render::AdvancedPbr3D>(entity).is_some() {
                    ops.push(SceneOp::SetAdvancedPbr3D { entity_bits: entity.to_bits(), pbr: adv.map(Box::new) });
                }
                if self.commit_tx(app, TransactionBatch { label: "Apply Material".into(), ops }).is_some() {
                    self.log("INFO", format!("Applied material '{name}'"));
                }
            }
            Err(error) => self.log("ERR", format!("Cannot apply '{name}': {error}")),
        }
    }
}
