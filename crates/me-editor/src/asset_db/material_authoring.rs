//! Portable project materials. GPU layer indices are local to a renderer session.
use super::*;
use crate::inspector_actions::fields;
use me_ecs::Entity;
use me_scene::{MaterialMaps, SceneName, TextureReference, project_textures::texture_extension};
use serde::{Deserialize, Serialize};

#[path = "material/inspector.rs"]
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

pub(crate) trait DiskAssetEntryMaterialExt {
    fn is_material(&self) -> bool;
    fn is_material_texture(&self) -> bool;
}

impl DiskAssetEntryMaterialExt for DiskAssetEntry {
    fn is_material(&self) -> bool {
        !self.is_dir && matches!(self.ext.as_str(), "mmat" | "ron") && inspector::recognizes(&self.path)
    }
    fn is_material_texture(&self) -> bool { !self.is_dir && texture_extension(&self.ext) }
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
        if let Some(reference) = maps.and_then(|maps| maps.get_map(map)) {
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    surface_shader: Option<String>,
    #[serde(default)]
    base_map: TextureSlot,
    #[serde(default)]
    normal_map: TextureSlot,
    #[serde(default)]
    orm_map: TextureSlot,
    #[serde(default)]
    emission_map: TextureSlot,
    #[serde(skip)]
    legacy_source: Option<Box<crate::asset_import::V1MaterialFile>>,
}

fn default_tiling() -> [f32; 2] { [1.0; 2] }
fn default_normal_scale() -> f32 { 1.0 }
fn default_clearcoat_roughness() -> f32 { 0.1 }
fn default_subsurface_color() -> [f32; 3] { [1.0, 0.35, 0.25] }
fn default_subsurface_wrap() -> f32 { 0.5 }
fn default_subsurface_thickness() -> f32 { 1.0 }

impl MaterialRonAsset {
    fn capture(state: &EditorState, m: &MeshRenderer, maps: Option<&MaterialMaps>, advanced: Option<&me_render::AdvancedPbr3D>) -> Self {
        let adv = advanced.copied().map(me_render::AdvancedPbr3D::sanitized).unwrap_or_default();
        Self {
            base_color: m.base_color, metallic: m.metallic, roughness: m.roughness, emissive: m.emissive,
            shading_model: m.shading_model, uv_tiling: m.uv_tiling, uv_offset: m.uv_offset, normal_scale: m.normal_scale,
            alpha_cutoff: m.alpha_cutoff, double_sided: m.double_sided, transparent: m.transparent,
            clearcoat: adv.clearcoat, clearcoat_roughness: adv.clearcoat_roughness,
            subsurface_color: adv.subsurface_color, subsurface_strength: adv.subsurface_strength,
            subsurface_wrap: adv.subsurface_wrap, subsurface_thickness: adv.subsurface_thickness,
            anisotropy: adv.anisotropy, anisotropy_rotation: adv.anisotropy_rotation,
            surface_shader: None,
            base_map: TextureSlot::capture(state, m, maps, MaterialMap::Base), normal_map: TextureSlot::capture(state, m, maps, MaterialMap::Normal),
            orm_map: TextureSlot::capture(state, m, maps, MaterialMap::Orm), emission_map: TextureSlot::capture(state, m, maps, MaterialMap::Emission),
            legacy_source: None,
        }
    }

    fn authored_advanced(&self) -> Option<me_render::AdvancedPbr3D> {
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

    fn legacy(state: &EditorState, path: &Path, text: &str) -> Result<Self, String> {
        let source: crate::asset_import::V1MaterialFile = serde_json::from_str(text).map_err(|err| err.to_string())?;
        let mut mat = Self::capture(state, &source.parameters(MeshRenderer::default().base_color), None, None);
        mat.metallic = mat.metallic.clamp(0.0, 1.0);
        mat.roughness = mat.roughness.clamp(0.04, 1.0);
        mat.clearcoat = source.clearcoat.clamp(0.0, 1.0);
        mat.clearcoat_roughness = source.clearcoat_roughness.clamp(0.04, 1.0);
        mat.anisotropy = source.anisotropy.clamp(-1.0, 1.0);
        let [base, normal, orm, emission] = source.textures();
        mat.base_map = TextureSlot::legacy(state, path, base)?;
        mat.normal_map = TextureSlot::legacy(state, path, normal)?;
        mat.orm_map = TextureSlot::legacy(state, path, orm)?;
        mat.emission_map = TextureSlot::legacy(state, path, emission)?;
        mat.legacy_source = Some(Box::new(source));
        Ok(mat)
    }

    fn maps(&self) -> [&TextureSlot; 4] { [&self.base_map, &self.normal_map, &self.orm_map, &self.emission_map] }

    fn read(state: &EditorState, path: &Path, text: &str) -> Result<Self, String> {
        let mat = if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("mmat")) {
            Self::legacy(state, path, text)?
        } else { ron::from_str(text).map_err(|err| err.to_string())? };
        mat.validate()?;
        Ok(mat)
    }

    fn parameters(&self, current: MeshRenderer) -> MeshRenderer {
        // Older materials may inherit color, transparency and culling from each destination.
        if let Some(source) = &self.legacy_source {
            let inherited = source.parameters(current.base_color);
            return MeshRenderer { base_color: inherited.base_color, transparent: inherited.transparent, double_sided: inherited.double_sided, ..self.authored(current) };
        }
        self.authored(current)
    }

    fn authored(&self, current: MeshRenderer) -> MeshRenderer {
        MeshRenderer {
            base_color: self.base_color, metallic: self.metallic, roughness: self.roughness, emissive: self.emissive,
            shading_model: self.shading_model, uv_tiling: self.uv_tiling, uv_offset: self.uv_offset, normal_scale: self.normal_scale,
            alpha_cutoff: self.alpha_cutoff, double_sided: self.double_sided, transparent: self.transparent,
            ..current
        }
    }

    fn validate(&self) -> Result<(), String> {
        if !me_asset::ShadingModel::is_valid_id(self.shading_model) || !self.base_color.into_iter().chain(self.emissive).chain(self.uv_tiling).chain(self.uv_offset)
            .chain(self.subsurface_color)
            .chain([
                self.normal_scale, self.metallic, self.roughness, self.alpha_cutoff,
                self.clearcoat, self.clearcoat_roughness, self.subsurface_strength,
                self.subsurface_wrap, self.subsurface_thickness, self.anisotropy,
                self.anisotropy_rotation,
            ]).all(f32::is_finite) {
            return Err("Invalid shader or non-finite material value".into());
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) fn roundtrip_for_test(state: &EditorState, path: &Path, text: &str) -> Result<me_render::AdvancedPbr3D, String> {
    let mat = MaterialRonAsset::read(state, path, text)?;
    Ok(me_render::AdvancedPbr3D {
        clearcoat: mat.clearcoat,
        clearcoat_roughness: mat.clearcoat_roughness,
        clearcoat_normal_tex: 0,
        subsurface_color: mat.subsurface_color,
        subsurface_strength: mat.subsurface_strength,
        subsurface_wrap: mat.subsurface_wrap,
        subsurface_thickness: mat.subsurface_thickness,
        anisotropy: mat.anisotropy,
        anisotropy_rotation: mat.anisotropy_rotation,
    })
}

impl EditorState {
    fn save_material(&self, name: &str, mat: &MaterialRonAsset) -> Result<PathBuf, String> {
        mat.validate()?;
        self.save_authored("Materials", name, "Material", ".mat.ron", mat)
    }

    pub(crate) fn save_material_factors(&mut self, name: &str, mesh: &MeshRenderer) -> Result<PathBuf, String> {
        let mut mat = MaterialRonAsset::capture(self, mesh, None, None);
        mat.base_map = TextureSlot::Preserve;
        mat.normal_map = TextureSlot::Preserve;
        mat.orm_map = TextureSlot::Preserve;
        mat.emission_map = TextureSlot::Preserve;
        let path = self.save_material(name, &mat)?;
        self.refresh_assets();
        Ok(path)
    }

    #[allow(dead_code)]
    pub(crate) fn save_authored_material_from_entity(&mut self, app: &App) {
        let Some(e) = self.inspected_entity() else { return; };
        let Some(mesh) = app.world.get::<MeshRenderer>(e) else { return; };
        let name = app.world.get::<SceneName>(e).map_or("Material", |n| n.0.as_str());
        let mut mat = MaterialRonAsset::capture(self, mesh, app.world.get(e), app.world.get::<me_render::AdvancedPbr3D>(e));
        mat.surface_shader = app.world.get::<me_scene::MeshSurfaceShaderRef>(e).map(|s| s.path.clone()).filter(|p| !p.is_empty());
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

    pub(crate) fn apply_material(&mut self, path: &Path, app: &mut App, renderer: Option<&mut SceneRenderer>) -> Result<(), String> {
        self.apply_material_to(&self.inspected_entities().to_vec(), path, app, renderer)
    }

    pub(crate) fn apply_material_to(&mut self, targets: &[Entity], path: &Path, app: &mut App, renderer: Option<&mut SceneRenderer>) -> Result<(), String> {
        let text = std::fs::read_to_string(path).map_err(|err| err.to_string())?;
        let mat = MaterialRonAsset::read(self, path, &text)?;
        self.apply_parameters(targets, &mat, app, renderer)
    }

    fn apply_parameters(&mut self, targets: &[Entity], mat: &MaterialRonAsset, app: &mut App, mut renderer: Option<&mut SceneRenderer>) -> Result<(), String> {
        self.check_mesh_targets(app, targets)?;
        let mut resolved = Vec::new();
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
            resolved.push((map, layer, reference));
        }
        let adv = mat.authored_advanced();
        let shader = mat.surface_shader.as_deref()
            .filter(|p| !p.is_empty())
            .map(|p| crate::inspector_actions::material::resolve_surface_shader(self, p))
            .transpose()?;
        let has_shader_field = mat.surface_shader.is_some();
        fields::materials(self, app, targets, |mesh, maps| {
            *mesh = mat.parameters(*mesh);
            for &(map, layer, ref reference) in &resolved {
                map.set(mesh, layer);
                maps.set_map(map, reference.clone());
            }
        })?;
        for &target in targets {
            if adv.is_some() || app.world.get::<me_render::AdvancedPbr3D>(target).is_some() {
                crate::inspector_advanced_pbr::set_advanced_pbr(self, app, target, adv, "Apply Material Advanced PBR");
            }
            if has_shader_field {
                crate::canvas_ops::edit_components(
                    self, app, target, "Apply Material Surface Shader",
                    [me_scene::CanvasComponentEdit::MeshSurfaceShader(shader.clone())],
                );
            }
        }
        Ok(())
    }

    fn check_mesh_targets(&self, app: &App, targets: &[Entity]) -> Result<(), String> {
        if targets.is_empty() || targets.iter().any(|&e| app.world.get::<MeshRenderer>(e).is_none()) { return Err("Select objects with Mesh Renderers".into()); }
        if targets.iter().any(|e| self.locked_entities.contains(&e.to_bits())) { return Err("Object is locked".into()); }
        Ok(())
    }

    pub(crate) fn sync_project_textures(&mut self, app: &mut App, renderer: &mut SceneRenderer) -> bool {
        inspector::sync_preview(self, renderer);
        let (changed, warnings) = self.project_textures.sync(&mut app.world, &self.project_root, renderer);
        for warning in warnings { self.log("WARN", warning); }
        changed
    }

    /// Use a side-effect-free selector. Equal map and reference pairs may reuse its result in a scan.
    pub(crate) fn sync_project_textures_with(&mut self, app: &mut App, renderer: &mut SceneRenderer, select: impl Fn(MaterialMap, &TextureReference) -> bool) -> bool {
        inspector::sync_preview(self, renderer);
        let (changed, warnings) = self.project_textures.sync_selected_stable(&mut app.world, &self.project_root, renderer, select);
        for warning in warnings { self.log("WARN", warning); }
        changed
    }

    pub(crate) fn assign_project_material_map(&mut self, asset_idx: usize, map: MaterialMap, app: &mut App, renderer: Option<&mut SceneRenderer>) {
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
        let targets = self.inspected_entities().to_vec();
        let result = self.check_mesh_targets(app, &targets)
            .and_then(|_| self.project_textures.load(&self.project_root, reference, map, renderer))
            .and_then(|(id, source)| fields::materials(self, app, &targets, |m, maps| { map.set(m, id); maps.set_map(map, Some(source.clone())); }));
        if let Err(err) = result { self.log("ERR", format!("Assign texture failed: {err}")); }
    }
}
