//! Portable project materials. GPU layer indices are local to a renderer session.
use super::*;
use crate::{inspector_actions::fields, inspector_panel::script_assets::{resolve_asset, safe_meta}};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
enum TextureSlot {
    #[default]
    Preserve,
    Empty,
    Project { path: String, guid: Option<AssetGuid> },
}

impl TextureSlot {
    fn capture(state: &EditorState, id: u32, normal: bool) -> Self {
        if id == 0 { return Self::Empty; }
        let Some((path, _, _)) = state.custom_textures.iter().find(|(_, layer, n)| *layer == id && *n == normal) else { return Self::Preserve; };
        let guid = safe_meta(state, &state.project_root.join(path)).map(|meta| meta.guid);
        Self::Project { path: path.clone(), guid }
    }

    fn layer(&self, state: &mut EditorState, existing: u32, normal: bool, renderer: Option<&mut SceneRenderer>) -> Result<u32, String> {
        match self {
            Self::Preserve => Ok(existing),
            Self::Empty => Ok(0),
            Self::Project { path, guid } => {
                let source = resolve_asset(state, *guid, path).ok_or_else(|| format!("Missing or ambiguous texture '{path}'"))?;
                state.texture_layer(&source, normal, renderer)
            }
        }
    }
}

#[derive(Serialize, Deserialize)]
struct MaterialRonAsset {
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
    #[serde(default = "default_normal_scale")]
    normal_scale: f32,
    #[serde(default)]
    alpha_cutoff: f32,
    #[serde(default)]
    double_sided: bool,
    #[serde(default)]
    transparent: bool,
    #[serde(default)]
    base_map: TextureSlot,
    #[serde(default)]
    normal_map: TextureSlot,
}

fn default_tiling() -> [f32; 2] { [1.0; 2] }
fn default_normal_scale() -> f32 { 1.0 }

impl MaterialRonAsset {
    fn capture(state: &EditorState, m: &MeshRenderer) -> Self {
        Self {
            base_color: m.base_color, metallic: m.metallic, roughness: m.roughness, emissive: m.emissive,
            shading_model: m.shading_model, uv_tiling: m.uv_tiling, uv_offset: m.uv_offset, normal_scale: m.normal_scale,
            alpha_cutoff: m.alpha_cutoff, double_sided: m.double_sided, transparent: m.transparent,
            base_map: TextureSlot::capture(state, m.albedo_tex, false), normal_map: TextureSlot::capture(state, m.normal_tex, true),
        }
    }

    fn validate(&self) -> Result<(), String> {
        if self.shading_model > 3 || !self.base_color.into_iter().chain(self.emissive).chain(self.uv_tiling).chain(self.uv_offset)
            .chain([self.normal_scale, self.metallic, self.roughness, self.alpha_cutoff]).all(f32::is_finite) {
            return Err("Invalid shader or non-finite material value".into());
        }
        Ok(())
    }
}

fn material_name(name: &str) -> String {
    let clean: String = name.chars().take(80).map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).collect();
    let stem = clean.trim_matches([' ', '.']);
    let device = stem.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    if stem.is_empty() { return "Material".into(); }
    if matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL") || ["COM", "LPT"].iter().any(|p| device.strip_prefix(p).is_some_and(|n| matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9"))) {
        return format!("_{stem}");
    }
    stem.into()
}

impl EditorState {
    fn save_material(&self, name: &str, mat: &MaterialRonAsset) -> Result<PathBuf, String> {
        mat.validate()?;
        let bytes = ron::ser::to_string_pretty(mat, ron::ser::PrettyConfig::default()).map_err(|err| err.to_string())?;
        let dir = self.assets_root.join("Materials");
        std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
        let root = self.assets_root.canonicalize().map_err(|err| err.to_string())?;
        if dir.canonicalize().map_err(|err| err.to_string())? != root.join("Materials") { return Err("Invalid Materials directory".into()); }
        let stem = material_name(name);
        for index in 1.. {
            let file = if index == 1 { format!("{stem}.mat.ron") } else { format!("{stem} {index}.mat.ron") };
            let out = dir.join(file);
            if out.exists() || AssetMeta::sidecar_path(&out).exists() { continue; }
            AssetMeta::create_asset(&out, &self.rel_path(&out), ImporterKind::Material, bytes.as_bytes()).map_err(|err| err.to_string())?;
            return Ok(out);
        }
        unreachable!()
    }

    pub fn save_material_from_entity(&mut self, app: &App) {
        let Some(e) = self.inspected_entity() else { return; };
        let Some(mesh) = app.world.get::<MeshRenderer>(e) else { return; };
        let name = app.world.get::<SceneName>(e).map_or("Material", |n| n.0.as_str());
        let mat = MaterialRonAsset::capture(self, mesh);
        match self.save_material(name, &mat) {
            Ok(out) => {
                self.refresh_assets();
                self.selected_asset = Some(out.clone());
                self.log("INFO", format!("Saved material '{}'", self.asset_rel(&out)));
                if matches!(mat.base_map, TextureSlot::Preserve) || matches!(mat.normal_map, TextureSlot::Preserve) || mesh.orm_tex != 0 || mesh.emissive_tex != 0 {
                    self.log("WARN", "Embedded model textures stay on the destination mesh");
                }
            }
            Err(err) => self.log("ERR", format!("Save material failed: {err}")),
        }
    }

    pub(super) fn apply_material(&mut self, path: &Path, app: &mut App, mut renderer: Option<&mut SceneRenderer>) -> Result<(), String> {
        let e = self.inspected_entity().ok_or("Select a Mesh GameObject first")?;
        if self.locked_entities.contains(&e.to_bits()) { return Err("Object is locked".into()); }
        let current = *app.world.get::<MeshRenderer>(e).ok_or("Select a Mesh GameObject first")?;
        let text = std::fs::read_to_string(path).map_err(|err| err.to_string())?;
        let mat: MaterialRonAsset = ron::from_str(&text).map_err(|err| err.to_string())?;
        mat.validate()?;
        let albedo_tex = mat.base_map.layer(self, current.albedo_tex, false, renderer.as_deref_mut())?;
        let normal_tex = mat.normal_map.layer(self, current.normal_tex, true, renderer)?;
        fields::mesh(self, app, e, |m| *m = MeshRenderer {
            base_color: mat.base_color, metallic: mat.metallic, roughness: mat.roughness, emissive: mat.emissive,
            shading_model: mat.shading_model, uv_tiling: mat.uv_tiling, uv_offset: mat.uv_offset, normal_scale: mat.normal_scale,
            alpha_cutoff: mat.alpha_cutoff, double_sided: mat.double_sided, transparent: mat.transparent,
            albedo_tex, normal_tex, ..*m
        });
        Ok(())
    }

    fn texture_layer(&mut self, path: &Path, normal: bool, renderer: Option<&mut SceneRenderer>) -> Result<u32, String> {
        let key = self.rel_path(path);
        if !path.starts_with(&self.assets_root) || !matches!(path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp" | "tga") {
            return Err(format!("Expected a project texture: {key}"));
        }
        if let Some((_, layer, _)) = self.custom_textures.iter().find(|(p, _, n)| *p == key && *n == normal) { return Ok(*layer); }
        let renderer = renderer.ok_or("Texture upload requires a renderer")?;
        let rgba = image::open(path).map_err(|err| err.to_string())?.to_rgba8();
        let (w, h) = rgba.dimensions();
        let layer = if normal { renderer.upload_normal_rgba(w, h, rgba.as_raw()) } else { renderer.upload_albedo_rgba(w, h, rgba.as_raw()) };
        if layer == 0 { return Err(format!("Failed to allocate a texture layer for '{key}'")); }
        self.custom_textures.push((key, layer, normal));
        Ok(layer)
    }

    pub fn assign_project_texture(&mut self, asset_idx: usize, is_normal: bool, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        let Some(entry) = self.asset_index.get(asset_idx).cloned() else { return; };
        let Some(e) = self.inspected_entity() else { return; };
        if self.locked_entities.contains(&e.to_bits()) || app.world.get::<MeshRenderer>(e).is_none() { return; }
        match self.texture_layer(&entry.path, is_normal, renderer) {
            Ok(id) => fields::mesh(self, app, e, |m| if is_normal { m.normal_tex = id; } else { m.albedo_tex = id; }),
            Err(err) => self.log("ERR", format!("Assign texture failed: {err}")),
        }
    }
}
