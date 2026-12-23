//! Portable project materials. GPU layer indices are local to a renderer session.
use super::*;
use crate::{inspector_actions::fields, inspector_panel::script_assets::{resolve_asset, safe_meta}};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaterialMap { Base, Normal, Orm, Emission }

impl MaterialMap {
    pub const ALL: [Self; 4] = [Self::Base, Self::Normal, Self::Orm, Self::Emission];

    pub fn button(self) -> &'static str { ["AlbedoTexPickBtn", "NormalTexPickBtn", "OrmTexPickBtn", "EmissionTexPickBtn"][self as usize] }
    pub fn prefix(self) -> &'static str { ["PickAlbTex", "PickNormTex", "PickOrmTex", "PickEmissionTex"][self as usize] }
    pub fn empty_label(self) -> &'static str { if self == Self::Normal { "None (Flat)" } else { "None (White)" } }

    pub fn layer(self, mesh: &MeshRenderer) -> u32 {
        match self { Self::Base => mesh.albedo_tex, Self::Normal => mesh.normal_tex, Self::Orm => mesh.orm_tex, Self::Emission => mesh.emissive_tex }
    }

    pub fn set(self, mesh: &mut MeshRenderer, layer: u32) {
        match self { Self::Base => mesh.albedo_tex = layer, Self::Normal => mesh.normal_tex = layer, Self::Orm => mesh.orm_tex = layer, Self::Emission => mesh.emissive_tex = layer }
    }
}

impl DiskAssetEntry {
    pub(crate) fn is_material(&self) -> bool {
        !self.is_dir && (self.ext == "mmat" || self.ext == "ron" && self.name.to_ascii_lowercase().ends_with(".mat.ron"))
    }
    pub(crate) fn is_material_texture(&self) -> bool { !self.is_dir && texture_extension(&self.ext) }
}

fn texture_extension(ext: &str) -> bool { matches!(ext, "png" | "jpg" | "jpeg" | "webp" | "tga") }

#[derive(Default, Serialize, Deserialize)]
enum TextureSlot {
    #[default]
    Preserve,
    Empty,
    Project { path: String, guid: Option<AssetGuid> },
}

impl TextureSlot {
    fn capture(state: &EditorState, mesh: &MeshRenderer, map: MaterialMap) -> Self {
        let id = map.layer(mesh);
        if id == 0 { return Self::Empty; }
        let Some(path) = state.texture_path(id, map) else { return Self::Preserve; };
        let guid = safe_meta(state, &state.project_root.join(path)).map(|meta| meta.guid);
        Self::Project { path: path.into(), guid }
    }

    fn legacy(state: &EditorState, material: &Path, raw: &str) -> Result<Self, String> {
        let path = raw.trim().replace('\\', "/");
        if path.is_empty() { return Ok(Self::Empty); }
        let relative = path.strip_prefix("Assets/").or_else(|| path.strip_prefix("assets/")).unwrap_or(&path);
        if !Path::new(relative).components().all(|part| matches!(part, std::path::Component::Normal(_))) {
            return Err(format!("Invalid texture path '{raw}'"));
        }
        let root = material.ancestors().find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Materials"))).and_then(Path::parent);
        let local = root.filter(|dir| dir.starts_with(&state.assets_root)).map(|dir| dir.join(relative));
        let file = local.filter(|p| p.is_file()).unwrap_or_else(|| state.assets_root.join(relative));
        Ok(Self::Project { path: state.rel_path(&file), guid: None })
    }

    fn layer(&self, state: &mut EditorState, existing: u32, map: MaterialMap, renderer: Option<&mut SceneRenderer>) -> Result<u32, String> {
        match self {
            Self::Preserve => Ok(existing),
            Self::Empty => Ok(0),
            Self::Project { path, guid } => {
                let source = resolve_asset(state, *guid, path).ok_or_else(|| format!("Missing or ambiguous texture '{path}'"))?;
                state.texture_layer(&source, map, renderer)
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
    #[serde(default)]
    orm_map: TextureSlot,
    #[serde(default)]
    emission_map: TextureSlot,
}

fn default_tiling() -> [f32; 2] { [1.0; 2] }
fn default_normal_scale() -> f32 { 1.0 }

impl MaterialRonAsset {
    fn capture(state: &EditorState, m: &MeshRenderer) -> Self {
        Self {
            base_color: m.base_color, metallic: m.metallic, roughness: m.roughness, emissive: m.emissive,
            shading_model: m.shading_model, uv_tiling: m.uv_tiling, uv_offset: m.uv_offset, normal_scale: m.normal_scale,
            alpha_cutoff: m.alpha_cutoff, double_sided: m.double_sided, transparent: m.transparent,
            base_map: TextureSlot::capture(state, m, MaterialMap::Base), normal_map: TextureSlot::capture(state, m, MaterialMap::Normal),
            orm_map: TextureSlot::capture(state, m, MaterialMap::Orm), emission_map: TextureSlot::capture(state, m, MaterialMap::Emission),
        }
    }

    fn legacy(state: &EditorState, path: &Path, text: &str, base: [f32; 4]) -> Result<Self, String> {
        let source: crate::asset_import::V1MaterialFile = serde_json::from_str(text).map_err(|err| err.to_string())?;
        let mut mat = Self::capture(state, &source.parameters(base, false));
        mat.metallic = mat.metallic.clamp(0.0, 1.0);
        mat.roughness = mat.roughness.clamp(0.04, 1.0);
        let [base, normal, orm, emission] = source.textures();
        mat.base_map = TextureSlot::legacy(state, path, base)?;
        mat.normal_map = TextureSlot::legacy(state, path, normal)?;
        mat.orm_map = TextureSlot::legacy(state, path, orm)?;
        mat.emission_map = TextureSlot::legacy(state, path, emission)?;
        Ok(mat)
    }

    fn maps(&self) -> [&TextureSlot; 4] { [&self.base_map, &self.normal_map, &self.orm_map, &self.emission_map] }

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
                if mat.maps().iter().any(|map| matches!(map, TextureSlot::Preserve)) {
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
        let mat = if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("mmat")) {
            MaterialRonAsset::legacy(self, path, &text, current.base_color)?
        } else { ron::from_str(&text).map_err(|err| err.to_string())? };
        mat.validate()?;
        let mut next = MeshRenderer {
            base_color: mat.base_color, metallic: mat.metallic, roughness: mat.roughness, emissive: mat.emissive,
            shading_model: mat.shading_model, uv_tiling: mat.uv_tiling, uv_offset: mat.uv_offset, normal_scale: mat.normal_scale,
            alpha_cutoff: mat.alpha_cutoff, double_sided: mat.double_sided, transparent: mat.transparent,
            ..current
        };
        for (map, slot) in MaterialMap::ALL.into_iter().zip(mat.maps()) {
            map.set(&mut next, slot.layer(self, map.layer(&current), map, renderer.as_deref_mut())?);
        }
        fields::mesh(self, app, e, |m| *m = next);
        Ok(())
    }

    pub(crate) fn texture_path(&self, layer: u32, map: MaterialMap) -> Option<&str> {
        self.custom_textures.iter().find(|(_, id, kind)| *id == layer && *kind == map).map(|(path, _, _)| path.as_str())
    }

    fn texture_layer(&mut self, path: &Path, map: MaterialMap, renderer: Option<&mut SceneRenderer>) -> Result<u32, String> {
        let key = self.rel_path(path);
        if !path.starts_with(&self.assets_root) || !texture_extension(&path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase()) {
            return Err(format!("Expected a project texture: {key}"));
        }
        if let Some((_, layer, _)) = self.custom_textures.iter().find(|(p, _, n)| *p == key && *n == map) { return Ok(*layer); }
        let renderer = renderer.ok_or("Texture upload requires a renderer")?;
        let rgba = image::open(path).map_err(|err| err.to_string())?.to_rgba8();
        let (w, h) = rgba.dimensions();
        let upload = match map {
            MaterialMap::Base => SceneRenderer::upload_albedo_rgba, MaterialMap::Normal => SceneRenderer::upload_normal_rgba,
            MaterialMap::Orm => SceneRenderer::upload_orm_rgba, MaterialMap::Emission => SceneRenderer::upload_emissive_rgba,
        };
        let layer = upload(renderer, w, h, rgba.as_raw());
        if layer == 0 { return Err(format!("Failed to allocate a texture layer for '{key}'")); }
        self.custom_textures.push((key, layer, map));
        Ok(layer)
    }

    pub fn assign_project_texture(&mut self, asset_idx: usize, map: MaterialMap, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        let Some(entry) = self.asset_index.get(asset_idx).cloned() else { return; };
        let Some(e) = self.inspected_entity() else { return; };
        if self.locked_entities.contains(&e.to_bits()) || app.world.get::<MeshRenderer>(e).is_none() { return; }
        match self.texture_layer(&entry.path, map, renderer) {
            Ok(id) => fields::mesh(self, app, e, |m| map.set(m, id)),
            Err(err) => self.log("ERR", format!("Assign texture failed: {err}")),
        }
    }
}
