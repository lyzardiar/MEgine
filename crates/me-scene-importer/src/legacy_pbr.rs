//! Shared Orca JSON scene and material import for the Native and Web Players.

use crate::{MeshTextureRef, MeshTextureRefs, SceneName};
use me_scene::skinning_3d::{StaticMesh3D, UNRESOLVED_MESH};
use me_asset::ShadingModel;
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity, SceneActive, SceneRecordId, SiblingIndex, World, WorldTransform, bevy_ecs::world::EntityWorldMut};
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight, SceneEnvironment, ShadowCastingMode};
use serde::Deserialize;
use std::{collections::{BTreeMap, HashMap, HashSet}, path::Path};

#[derive(Deserialize)]
pub struct SceneFile {
    pub world: SceneWorld,
    #[serde(flatten)]
    metadata: BTreeMap<String, serde_json::Value>,
}

#[derive(Deserialize)]
pub struct SceneWorld { pub entities: Vec<SceneEntity> }

#[derive(Deserialize)]
pub struct SceneEntity {
    entity: u64,
    pub name: String,
    parent: Option<u64>,
    #[serde(rename = "siblingIndex")]
    sibling_index: Option<u32>,
    #[serde(default = "enabled")]
    pub active: bool,
    pub components: Components,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Components {
    pub transform: Option<Transform>,
    #[serde(rename = "Camera3D", default, deserialize_with = "crate::legacy_camera::deserialize")]
    pub camera: Option<Camera3D>,
    #[serde(default, deserialize_with = "crate::legacy_directional_light::deserialize_player")]
    pub directional_light: Option<DirectionalLight>,
    pub point_light: Option<LocalLight>,
    pub environment_light: Option<me_project::LegacyEnvironment>,
    pub mesh_renderer: Option<Mesh>,
    #[serde(flatten)]
    additional: BTreeMap<String, serde_json::Value>,
}

#[derive(Deserialize)]
pub struct Transform { pub position: [f32; 3], rotation: [f32; 4], scale: [f32; 3] }

#[derive(Deserialize)]
pub struct LocalLight { pub color: [f32; 4], pub intensity: f32, pub range: f32 }

#[derive(Deserialize)]
pub struct Mesh {
    pub mesh: String,
    #[serde(default)]
    pub material: String,
    #[serde(default = "enabled")]
    cast_shadows: bool,
    #[serde(default = "enabled")]
    receive_shadows: bool,
}

#[derive(Deserialize)]
#[serde(default)]
pub struct Material {
    shader: String,
    surface: String,
    alpha_cutoff: f32,
    base_color: [f32; 4],
    metallic: f32,
    roughness: f32,
    emissive: [f32; 3],
    emissive_strength: f32,
    double_sided: bool,
    normal_scale: f32,
    base_color_texture: String,
    normal_texture: String,
    metallic_roughness_texture: String,
    emissive_texture: String,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            shader: String::new(), surface: String::new(), alpha_cutoff: 0.5, base_color: [1.0; 4], metallic: 1.0, roughness: 1.0,
            emissive: [0.0; 3], emissive_strength: 1.0, double_sided: false, normal_scale: 1.0, base_color_texture: String::new(),
            normal_texture: String::new(), metallic_roughness_texture: String::new(), emissive_texture: String::new(),
        }
    }
}

impl Material {
    pub fn fallback() -> Self { Self { metallic: 0.08, roughness: 0.62, ..Default::default() } }

    pub fn textures(&self) -> [&str; 4] { [&self.base_color_texture, &self.normal_texture, &self.metallic_roughness_texture, &self.emissive_texture] }

    pub fn mesh_renderer(&self, id: u32, [albedo_tex, normal_tex, orm_tex, emissive_tex]: [u32; 4], mesh: &Mesh) -> MeshRenderer {
        let surface = self.surface.to_ascii_lowercase();
        let cutout = matches!(surface.as_str(), "mask" | "cutout" | "alpha_test");
        let transparent = matches!(surface.as_str(), "transparent" | "blend") || (!cutout && self.base_color[3] < 0.96);
        let double_sided = self.double_sided || cutout || transparent;
        let cast_shadows = match (mesh.cast_shadows && !transparent, double_sided) {
            (false, _) => ShadowCastingMode::Off,
            (true, true) => ShadowCastingMode::TwoSided,
            (true, false) => ShadowCastingMode::On,
        };
        MeshRenderer {
            mesh_id: id, base_color: self.base_color, metallic: self.metallic, roughness: self.roughness,
            emissive: self.emissive.map(|v| v * self.emissive_strength),
            shading_model: ShadingModel::id_from_legacy_shader(&self.shader).unwrap_or_default(),
            albedo_tex, normal_tex, orm_tex, emissive_tex, alpha_cutoff: if cutout { self.alpha_cutoff.clamp(0.05, 0.95) } else { 0.0 },
            double_sided, transparent, normal_scale: self.normal_scale, cast_shadows, receive_shadows: mesh.receive_shadows,
            ..Default::default()
        }
    }
}

fn enabled() -> bool { true }
fn rgb([r, g, b, _]: [f32; 4]) -> [f32; 3] { [r, g, b] }

pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let json = std::fs::read(path).map_err(|err| format!("read {}: {err}", path.display()))?;
    serde_json::from_slice(&json).map_err(|err| format!("parse {}: {err}", path.display()))
}

pub fn prepare_legacy_hdr(root: &Path, env: &me_project::LegacyEnvironment) -> Result<Option<Vec<u8>>, String> {
    let Some(path) = env.resolve_hdr_path(root).map_err(|err| err.to_string())? else { return Ok(None); };
    let bytes = std::fs::read(&path).map_err(|err| format!("read {}: {err}", path.display()))?;
    let (w, h, mut rgba32f) = me_render::decode_radiance_hdr_rgba32f(&bytes).map_err(|err| format!("decode {}: {err}", path.display()))?;
    env.apply_hdr_tint(&mut rgba32f);
    let sun_exclusion = env.validated_hdr_sun_exclusion().unwrap_or_else(|reason| {
        tracing::warn!(hdr = %path.display(), reason, "Ignoring invalid EnvironmentLight.hdr_sun_exclusion");
        None
    });
    let prepared = me_render::prepare_environment_hdr_f16_with_sun_exclusion(w, h, &rgba32f, sun_exclusion);
    prepared.map(Some).ok_or_else(|| format!("prepare {}: invalid HDR input", path.display()))
}

impl SceneFile {
    pub fn environment(&self) -> Option<&me_project::LegacyEnvironment> {
        self.world.entities.iter().filter(|entity| entity.active).find_map(|entity| entity.components.environment_light.as_ref())
    }

    pub fn spawn_native(&self, world: &mut World, source: &Path, mut mesh_renderer: impl FnMut(&Mesh) -> MeshRenderer) -> Result<(), String> {
        self.spawn(world, source, false, |entity, child| {
            if let Some(mesh) = &entity.components.mesh_renderer { child.insert(mesh_renderer(mesh)); }
            Ok(())
        })
    }

    fn spawn(&self, world: &mut World, source: &Path, authored: bool, mut attach: impl FnMut(&SceneEntity, &mut EntityWorldMut<'_>) -> Result<(), String>) -> Result<(), String> {
        let entities = &self.world.entities;
        let mut spawned = HashMap::with_capacity(entities.len());
        for entity in entities {
            let components = &entity.components;
            let transform = components.transform.as_ref().map_or(LocalTransform::IDENTITY, |transform| {
                LocalTransform::from_trs(Vec3::from_array(transform.position), Quat::from_array(transform.rotation).normalize(), Vec3::from_array(transform.scale))
            });
            let mut child = world.spawn((SceneName(entity.name.clone()), SceneActive(entity.active), transform, WorldTransform::IDENTITY));
            if authored {
                child.insert(SceneRecordId(entity.entity));
                if let Some(index) = entity.sibling_index { child.insert(SiblingIndex(index)); }
            }
            if let Some(camera) = components.camera { child.insert(camera); }
            if authored || entity.active {
                if let Some(sun) = components.directional_light { child.insert(sun); }
                if let Some(light) = &components.point_light { child.insert(PointLight { color: rgb(light.color), intensity: light.intensity, range: light.range }); }
            }
            attach(entity, &mut child)?;
            if spawned.insert(entity.entity, child.id()).is_some() { return Err(format!("duplicate entity {} in {}", entity.entity, source.display())); }
        }
        for entity in entities {
            if let Some(parent) = entity.parent {
                let parent = spawned.get(&parent).ok_or_else(|| format!("missing parent {parent} for entity {}", entity.entity))?;
                world.entity_mut(spawned[&entity.entity]).insert(ParentEntity(*parent));
            }
        }
        Ok(())
    }

    pub fn validate_web(&self) -> Result<(), String> {
        if self.metadata.get("version").and_then(serde_json::Value::as_u64) != Some(2) {
            return Err("expected Orca scene JSON version 2".into());
        }
        let mut parents = HashMap::with_capacity(self.world.entities.len());
        let mut has_active_environment = false;
        for entity in &self.world.entities {
            if parents.insert(entity.entity, entity.parent).is_some() { return Err(format!("duplicate entity {}", entity.entity)); }
            for component in entity.components.additional.keys() {
                if component != "AudioListener" { return Err(format!("entity {} ({}): unsupported Orca component {component}", entity.entity, entity.name)); }
            }
            if entity.active && entity.components.environment_light.is_some() {
                if has_active_environment { return Err("multiple active EnvironmentLight components".into()); }
                has_active_environment = true;
            }
        }
        let mut complete = HashSet::new();
        let mut chain = HashSet::new();
        for entity in &self.world.entities {
            let mut next = Some(entity.entity);
            while let Some(id) = next {
                if complete.contains(&id) { break; }
                if !chain.insert(id) { return Err(format!("parent cycle at entity {id}")); }
                next = *parents.get(&id).ok_or_else(|| format!("missing parent {id} for entity {}", entity.entity))?;
            }
            complete.extend(chain.drain());
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyAudioListener {
    #[serde(default = "enabled")]
    primary: bool,
}

fn project_reference(root: &Path, assets: &Path, raw: &str) -> Result<String, String> {
    let path = me_project::legacy_asset_file(assets, raw).map_err(|error| error.to_string())?;
    let relative = path.strip_prefix(root).map_err(|_| format!("asset {} is outside the project", path.display()))?;
    let relative = me_project::relative_path(relative).map_err(|error| error.to_string())?;
    let text = relative.to_str().ok_or_else(|| format!("asset {} requires a Unicode project-relative path", path.display()))?;
    Ok(text.replace('\\', "/"))
}

fn web_material(root: &Path, assets: &Path, raw: &str) -> Result<(Material, MeshTextureRefs), String> {
    let path = me_project::legacy_asset_file(assets, raw).map_err(|error| error.to_string())?;
    let material: Material = read_json(&path)?;
    if ShadingModel::id_from_legacy_shader(&material.shader).is_none() {
        return Err(format!("{}: unsupported material shader {:?}", path.display(), material.shader));
    }
    let surface = material.surface.to_ascii_lowercase();
    if !matches!(surface.as_str(), "" | "opaque" | "mask" | "cutout" | "alpha_test" | "transparent" | "blend") {
        return Err(format!("{}: unsupported material surface {:?}", path.display(), material.surface));
    }
    let [base, normal, orm, emission] = material.textures();
    let reference = |raw: &str| {
        (!raw.is_empty()).then(|| project_reference(root, assets, raw).map(|path| MeshTextureRef { guid: None, path })).transpose()
    };
    let textures = MeshTextureRefs { base: reference(base)?, normal: reference(normal)?, orm: reference(orm)?, emission: reference(emission)? };
    Ok((material, textures))
}

/// Import an Orca v2 snapshot with asset references relative to the original project.
pub fn import_web(root: &Path, scene_relative: &Path, source: &Path) -> Result<(crate::SceneAsset, SceneEnvironment, Option<Vec<u8>>), String> {
    let root = root.canonicalize().map_err(|error| format!("resolve project {}: {error}", root.display()))?;
    let scene_relative = me_project::relative_path(scene_relative).map_err(|error| error.to_string())?;
    let project_scene = root.join(&scene_relative);
    let assets = me_project::legacy_scene_assets(&project_scene, Some(&root)).map_err(|error| error.to_string())?;
    if !assets.starts_with(&root) { return Err(format!("legacy asset directory {} is outside the project", assets.display())); }
    let file: SceneFile = read_json(source)?;
    file.validate_web().map_err(|error| format!("{}: {error}", scene_relative.display()))?;

    let mut models = HashMap::new();
    let mut materials = HashMap::new();
    for mesh in file.world.entities.iter().filter_map(|entity| entity.components.mesh_renderer.as_ref()) {
        if let std::collections::hash_map::Entry::Vacant(entry) = models.entry(mesh.mesh.as_str()) {
            entry.insert(project_reference(&root, &assets, &mesh.mesh)?);
        }
        if !mesh.material.is_empty() && let std::collections::hash_map::Entry::Vacant(entry) = materials.entry(mesh.material.as_str()) {
            entry.insert(web_material(&root, &assets, &mesh.material)?);
        }
    }
    let default_material = Material::fallback();
    let mut world = World::new();
    file.spawn(&mut world, source, true, |entity, child| {
        if let Some(audio) = entity.components.additional.get("AudioListener") {
            let listener: LegacyAudioListener = serde_json::from_value(audio.clone()).map_err(|error| format!("entity {}: invalid AudioListener: {error}", entity.entity))?;
            child.insert(me_audio::AudioListener { enabled: listener.primary });
        }
        if let Some(mesh) = &entity.components.mesh_renderer {
            let material = materials.get(mesh.material.as_str());
            let render = material.map_or(&default_material, |(material, _)| material).mesh_renderer(UNRESOLVED_MESH, [0; 4], mesh);
            child.insert((render, StaticMesh3D { model_guid: None, model_path: models[mesh.mesh.as_str()].clone() }));
            if let Some((_, textures)) = material { child.insert(textures.clone()); }
        }
        Ok(())
    })?;
    let name = file.metadata.get("name").and_then(serde_json::Value::as_str).filter(|name| !name.is_empty())
        .or_else(|| scene_relative.file_stem().and_then(|name| name.to_str())).unwrap_or("Scene");
    let scene = me_scene::capture_scene_document(&mut world, name);
    let environment = file.environment();
    let (settings, _) = crate::legacy_environment::scene_environment(environment);
    let hdr = environment.map_or(Ok(None), |env| prepare_legacy_hdr(&assets, env))?;
    Ok((scene, settings, hdr))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_uses_original_asset_mount_and_preserves_render_records() {
        let staging = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = staging.path().join("project");
        let snapshot = staging.path().join("frozen.mscene");
        let relative = Path::new("assets/scenes/Main.mscene");
        let assets = project.join("assets");
        std::fs::create_dir_all(assets.join("scenes")).unwrap();
        for path in ["Model.glb", "Base.png", "Normal.png", "Orm.png", "Emission.png"] { std::fs::write(assets.join(path), b"").unwrap(); }
        std::fs::write(assets.join("Cutout.mmat"), r#"{
            "shader":"pbr_foliage","surface":"mask","alpha_cutoff":0.4,"base_color":[0.2,0.4,0.6,1.0],
            "base_color_texture":"Assets/Base.png","normal_texture":"Assets/Normal.png",
            "metallic_roughness_texture":"Assets/Orm.png","emissive_texture":"Assets/Emission.png"
        }"#).unwrap();
        std::fs::write(project.join(relative), b"the current project scene is not the frozen source").unwrap();
        std::fs::write(&snapshot, r#"{"version":2,"name":"frozen","world":{"entities":[
            {"entity":11,"name":"Camera","components":{"Camera3D":{"fov_y_degrees":52},"AudioListener":{"primary":true}}},
            {"entity":21,"name":"Canopy","parent":11,"siblingIndex":4,"active":false,"components":{
                "Transform":{"position":[1,2,3],"rotation":[0,0,0,1],"scale":[2,3,4]},
                "MeshRenderer":{"mesh":"Assets/Model.glb","material":"Assets/Cutout.mmat","receive_shadows":false}}},
            {"entity":32,"name":"Environment","components":{"EnvironmentLight":{"ambient_intensity":0.25}}}
        ]}}"#).unwrap();

        let (scene, env, hdr) = import_web(&project, relative, &snapshot).unwrap();
        assert_eq!(scene.name, "frozen");
        assert_eq!(env.ambient_intensity, 0.25);
        assert!(hdr.is_none());
        let camera = scene.entities.iter().find(|row| row.stable_id == 11).unwrap();
        assert_eq!(camera.camera.as_ref().unwrap().fov_y_degrees, 52.0);
        assert!(camera.audio_listener.is_some());
        let canopy = scene.entities.iter().find(|row| row.stable_id == 21).unwrap();
        assert_eq!((canopy.parent_id, canopy.sibling_index, canopy.active), (Some(11), 4, false));
        assert_eq!((canopy.translation, canopy.scale), ([1.0, 2.0, 3.0], [2.0, 3.0, 4.0]));
        let model = canopy.static_mesh_3d.as_ref().unwrap();
        assert_eq!((model.model_guid, model.model_path.as_str()), (None, "assets/Model.glb"));
        let material = canopy.mesh.as_ref().unwrap();
        assert_eq!(material.mesh_id, UNRESOLVED_MESH);
        assert_eq!(material.shading_model, ShadingModel::PbrFoliage.id());
        assert_eq!(material.alpha_cutoff, 0.4);
        assert!(material.double_sided && !material.receive_shadows);
        let refs = canopy.mesh_textures.as_ref().unwrap();
        for (reference, path) in [
            (&refs.base, "assets/Base.png"), (&refs.normal, "assets/Normal.png"),
            (&refs.orm, "assets/Orm.png"), (&refs.emission, "assets/Emission.png"),
        ] {
            let reference = reference.as_ref().unwrap();
            assert_eq!((reference.guid, reference.path.as_str()), (None, path));
        }
    }

    #[test]
    fn web_rejects_unsupported_content_and_missing_named_hdr() {
        let staging = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = staging.path();
        let relative = Path::new("scenes/Main.mscene");
        let source = root.join(relative);
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(root.join("Model.glb"), b"").unwrap();
        let import = |version: u32, components: &str| {
            std::fs::write(&source, format!(r#"{{"version":{version},"world":{{"entities":[{{"entity":1,"name":"root","components":{components}}}]}}}}"#)).unwrap();
            import_web(root, relative, &source)
        };
        let (scene, _, _) = import(2, r#"{"MeshRenderer":{"mesh":"Assets/Model.glb"}}"#).unwrap();
        assert_eq!(scene.entities[0].static_mesh_3d.as_ref().unwrap().model_path, "Model.glb");
        assert!(import(1, "{}").unwrap_err().contains("version 2"));
        assert!(import(2, r#"{"SkinnedMeshRenderer":{}}"#).unwrap_err().contains("unsupported Orca component SkinnedMeshRenderer"));
        assert!(import(2, r#"{"EnvironmentLight":{"texture":"Assets/missing.hdr"}}"#).unwrap_err().contains("missing.hdr"));
        assert!(import(2, r#"{"MeshRenderer":{"mesh":"Assets/../Outside.glb"}}"#).unwrap_err().contains("InvalidRelativePath"));
    }
}
