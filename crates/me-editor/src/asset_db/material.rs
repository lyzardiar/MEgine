//! Portable project materials. GPU layer indices are local to a renderer session.
use super::*;
use crate::inspector_actions::fields;
use me_scene::{MaterialMaps, TextureReference, project_textures::texture_extension};
use serde::{Deserialize, Serialize};

pub(crate) mod inspector;

pub(crate) trait MaterialMapUi {
    fn button(self) -> &'static str;
    fn prefix(self) -> &'static str;
    fn empty_label(self) -> &'static str;
}

impl MaterialMapUi for MaterialMap {
    fn button(self) -> &'static str { ["AlbedoTexPickBtn", "NormalTexPickBtn", "OrmTexPickBtn", "EmissionTexPickBtn"][self as usize] }
    fn prefix(self) -> &'static str { ["PickAlbTex", "PickNormTex", "PickOrmTex", "PickEmissionTex"][self as usize] }
    fn empty_label(self) -> &'static str { if self == Self::Normal { "None (Flat)" } else { "None (White)" } }
}

impl DiskAssetEntry {
    pub(crate) fn is_material(&self) -> bool {
        !self.is_dir && matches!(self.ext.as_str(), "mmat" | "ron") && inspector::recognizes(&self.path)
    }
    pub(crate) fn is_material_texture(&self) -> bool { !self.is_dir && texture_extension(&self.ext) }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum TextureSlot {
    #[default]
    Preserve,
    Empty,
    Project { path: String, guid: Option<AssetGuid> },
}

impl TextureSlot {
    fn capture(state: &EditorState, mesh: &MeshRenderer, maps: Option<&MaterialMaps>, map: MaterialMap) -> Self {
        if let Some(reference) = maps.and_then(|maps| maps.get(map)) {
            let reference = state.project_textures.resolved(reference);
            return Self::Project { path: reference.path.clone(), guid: reference.guid };
        }
        if map.layer(mesh) == 0 { Self::Empty } else { Self::Preserve }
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
    fn capture(state: &EditorState, m: &MeshRenderer, maps: Option<&MaterialMaps>) -> Self {
        Self {
            base_color: m.base_color, metallic: m.metallic, roughness: m.roughness, emissive: m.emissive,
            shading_model: m.shading_model, uv_tiling: m.uv_tiling, uv_offset: m.uv_offset, normal_scale: m.normal_scale,
            alpha_cutoff: m.alpha_cutoff, double_sided: m.double_sided, transparent: m.transparent,
            base_map: TextureSlot::capture(state, m, maps, MaterialMap::Base), normal_map: TextureSlot::capture(state, m, maps, MaterialMap::Normal),
            orm_map: TextureSlot::capture(state, m, maps, MaterialMap::Orm), emission_map: TextureSlot::capture(state, m, maps, MaterialMap::Emission),
        }
    }

    fn legacy(state: &EditorState, path: &Path, text: &str, base: [f32; 4]) -> Result<Self, String> {
        let source: crate::asset_import::V1MaterialFile = serde_json::from_str(text).map_err(|err| err.to_string())?;
        let mut mat = Self::capture(state, &source.parameters(base, false), None);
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

    fn read(state: &EditorState, path: &Path, text: &str, base: [f32; 4]) -> Result<Self, String> {
        let mat = if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("mmat")) {
            Self::legacy(state, path, text, base)?
        } else { ron::from_str(text).map_err(|err| err.to_string())? };
        mat.validate()?;
        Ok(mat)
    }

    fn parameters(&self, current: MeshRenderer) -> MeshRenderer {
        MeshRenderer {
            base_color: self.base_color, metallic: self.metallic, roughness: self.roughness, emissive: self.emissive,
            shading_model: self.shading_model, uv_tiling: self.uv_tiling, uv_offset: self.uv_offset, normal_scale: self.normal_scale,
            alpha_cutoff: self.alpha_cutoff, double_sided: self.double_sided, transparent: self.transparent,
            ..current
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
        let mat = MaterialRonAsset::capture(self, mesh, app.world.get(e));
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

    pub(super) fn apply_material(&mut self, path: &Path, app: &mut App, renderer: Option<&mut SceneRenderer>) -> Result<(), String> {
        self.apply_material_to(self.inspected_entity().ok_or("Select a Mesh GameObject first")?, path, app, renderer)
    }

    pub(crate) fn apply_material_to(&mut self, e: Entity, path: &Path, app: &mut App, renderer: Option<&mut SceneRenderer>) -> Result<(), String> {
        let current = app.world.get::<MeshRenderer>(e).ok_or("Select a Mesh GameObject first")?;
        let text = std::fs::read_to_string(path).map_err(|err| err.to_string())?;
        let mat = MaterialRonAsset::read(self, path, &text, current.base_color)?;
        self.apply_parameters(e, &mat, app, renderer)
    }

    fn apply_parameters(&mut self, e: Entity, mat: &MaterialRonAsset, app: &mut App, mut renderer: Option<&mut SceneRenderer>) -> Result<(), String> {
        if self.locked_entities.contains(&e.to_bits()) { return Err("Object is locked".into()); }
        let current = *app.world.get::<MeshRenderer>(e).ok_or("Select a Mesh GameObject first")?;
        let mut next = mat.parameters(current);
        let mut maps = app.world.get::<MaterialMaps>(e).cloned().unwrap_or_default();
        for (map, slot) in MaterialMap::ALL.into_iter().zip(mat.maps()) {
            let (layer, reference) = match slot {
                TextureSlot::Preserve => continue,
                TextureSlot::Empty => (0, None),
                TextureSlot::Project { path, guid } => {
                    let reference = TextureReference { path: path.clone(), guid: *guid };
                    let (layer, source) = self.project_textures.load(&self.project_root, reference, map, renderer.as_deref_mut())?;
                    (layer, Some(source))
                }
            };
            map.set(&mut next, layer);
            maps.set(map, reference);
        }
        fields::material(self, app, e, |m, refs| { *m = next; *refs = maps; });
        Ok(())
    }

    pub(crate) fn sync_project_textures(&mut self, app: &mut App, renderer: &mut SceneRenderer) -> bool {
        inspector::sync_preview(self, renderer);
        let (changed, warnings) = self.project_textures.sync(&mut app.world, &self.project_root, renderer);
        for warning in warnings { self.log("WARN", warning); }
        changed
    }

    pub fn assign_project_texture(&mut self, asset_idx: usize, map: MaterialMap, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        let Some(entry) = self.asset_index.get(asset_idx).cloned() else { return; };
        if !entry.is_material_texture() { return; }
        let reference = TextureReference { path: self.rel_path(&entry.path), guid: None };
        if inspector::active(self) {
            match self.project_textures.load(&self.project_root, reference, map, renderer) {
                Ok((_, source)) => inspector::set_map(self, map, Some(source)),
                Err(err) => self.log("ERR", format!("Assign texture failed: {err}")),
            }
            return;
        }
        let Some(e) = self.inspected_entity() else { return; };
        if self.locked_entities.contains(&e.to_bits()) || app.world.get::<MeshRenderer>(e).is_none() { return; }
        match self.project_textures.load(&self.project_root, reference, map, renderer) {
            Ok((id, source)) => fields::material(self, app, e, |m, maps| { map.set(m, id); maps.set(map, Some(source)); }),
            Err(err) => self.log("ERR", format!("Assign texture failed: {err}")),
        }
    }
}
