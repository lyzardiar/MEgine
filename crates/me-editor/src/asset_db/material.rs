//! Inspector material snapshots. Texture array layers only have meaning in the current renderer.
use crate::{inspector_panel::script_assets, state::EditorState};
use me_app::App;
use me_asset::AssetMeta;
use me_base::AssetGuid;
use me_render::{MeshRenderer, SceneRenderer};
use me_scene::{SceneName, SceneOp, TransactionBatch, transaction::validate_mesh_material};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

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
}

fn texture_ref(state: &EditorState, layer: u32, normal: bool) -> Result<Option<Texture>, String> {
    if layer == 0 { return Ok(None); }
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
    fn capture(state: &EditorState, mesh: &MeshRenderer) -> Result<Self, String> {
        validate_mesh_material(mesh).map_err(|e| e.to_string())?;
        if mesh.orm_tex != 0 || mesh.emissive_tex != 0 {
            return Err("ORM or emission map has no portable project reference. Material was not saved.".into());
        }
        Ok(Self {
            schema_version: 1,
            base_color: mesh.base_color, metallic: mesh.metallic, roughness: mesh.roughness,
            emissive: mesh.emissive, shading_model: mesh.shading_model, uv_tiling: mesh.uv_tiling, uv_offset: mesh.uv_offset,
            details: Some(Details {
                albedo: texture_ref(state, mesh.albedo_tex, false)?,
                normal: texture_ref(state, mesh.normal_tex, true)?,
                normal_scale: mesh.normal_scale, alpha_cutoff: mesh.alpha_cutoff,
                double_sided: mesh.double_sided, transparent: mesh.transparent,
            }),
        })
    }

    fn resolve(&self, state: &mut EditorState, mut renderer: Option<&mut SceneRenderer>, current: MeshRenderer)
        -> Result<MeshRenderer, String>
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
                let base = PreparedMap::load(state, details.albedo.as_ref(), false)?;
                let normal = PreparedMap::load(state, details.normal.as_ref(), true)?;
                mesh.albedo_tex = base.upload(state, renderer.as_deref_mut())?;
                mesh.normal_tex = normal.upload(state, renderer)?;
                mesh.orm_tex = 0;
                mesh.emissive_tex = 0;
            }
            _ => return Err("Unsupported or incomplete .mat.ron schema".into()),
        }
        Ok(mesh)
    }
}

enum PreparedMap {
    Layer(u32),
    Upload { path: String, normal: bool, pixels: image::RgbaImage },
}

impl PreparedMap {
    fn load(state: &EditorState, texture: Option<&Texture>, normal: bool) -> Result<Self, String> {
        let Some(texture) = texture else { return Ok(Self::Layer(0)); };
        if texture.guid.is_some_and(|guid| guid.is_zero()) { return Err("Invalid texture GUID".into()); }
        let source = script_assets::resolve_asset(state, texture.guid, &texture.path)
            .ok_or_else(|| format!("Cannot resolve texture '{}' in this project", texture.path))?;
        let path = state.rel_path(&source);
        if let Some((_, layer, _)) = state.custom_textures.iter().find(|(name, layer, n)| name == &path && *n == normal && *layer != 0) {
            return Ok(Self::Layer(*layer));
        }
        let pixels = image::open(&source).map_err(|e| format!("Cannot load '{path}': {e}"))?.to_rgba8();
        Ok(Self::Upload { path, normal, pixels })
    }

    fn upload(self, state: &mut EditorState, renderer: Option<&mut SceneRenderer>) -> Result<u32, String> {
        match self {
            Self::Layer(id) => Ok(id),
            Self::Upload { path, normal, pixels } => {
                let renderer = renderer.ok_or_else(|| format!("Renderer required to load '{path}'"))?;
                let (w, h) = pixels.dimensions();
                let layer = if normal { renderer.upload_normal_rgba(w, h, pixels.as_raw()) }
                    else { renderer.upload_albedo_rgba(w, h, pixels.as_raw()) };
                if layer == 0 { return Err(format!("Texture upload failed for '{path}'")); }
                state.custom_textures.push((path, layer, normal));
                Ok(layer)
            }
        }
    }
}

fn publish(state: &EditorState, name: &str, text: &str) -> std::io::Result<PathBuf> {
    use std::io::{Error, ErrorKind};

    let device = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    if name.is_empty() || name.starts_with('.') || name.trim() != name || name.ends_with('.')
        || name.chars().any(|c| c.is_control() || "/\\:<>\"|?*".contains(c))
        || matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || ["COM", "LPT"].iter().any(|prefix| device.strip_prefix(prefix).is_some_and(|n|
            matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")))
    {
        return Err(std::io::Error::other("Rename the object to a valid file name without paths or reserved characters"));
    }
    // Pin every parent before creating its child. Do not follow a mounted link or junction.
    let relative = state.assets_root.strip_prefix(&state.project_root).map_err(Error::other)?.join("Materials");
    let mut folder = state.project_root.clone();
    let mut pins = vec![me_project::pin_plain_directory(&folder)?];
    for part in me_project::relative_path(&relative).map_err(Error::other)?.iter() {
        folder.push(part);
        match std::fs::create_dir(&folder) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        pins.push(me_project::pin_plain_directory(&folder)?);
    }
    super::creation::template(state, &folder, name, "mat.ron", text)
}

impl EditorState {
    pub(super) fn export_material(&self, app: &App) -> Result<PathBuf, String> {
        if self.is_playing { return Err("Stop Play mode before exporting a material".into()); }
        let entity = self.inspected_entity().ok_or("Select a Mesh GameObject first")?;
        let mesh = app.world.get::<MeshRenderer>(entity).ok_or("Selected object has no MeshRenderer")?;
        let name = app.world.get::<SceneName>(entity).map_or("Material", |n| n.0.as_str());
        let asset = MaterialRonAsset::capture(self, mesh)?;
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
            Ok((entity, asset.resolve(self, renderer, current)?))
        })();
        match prepared {
            Ok((entity, mesh)) => {
                let op = SceneOp::SetMeshMaterial { entity_bits: entity.to_bits(), material: Box::new(mesh) };
                if self.commit_tx(app, TransactionBatch { label: "Apply Material".into(), ops: vec![op] }).is_some() {
                    self.log("INFO", format!("Applied material '{name}'"));
                }
            }
            Err(error) => self.log("ERR", format!("Cannot apply '{name}': {error}")),
        }
    }
}
