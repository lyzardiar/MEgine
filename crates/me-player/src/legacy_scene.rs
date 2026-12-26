//! Load the legacy PBR scene pack into the ordinary Player world and renderer.

use me_app::App;
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity, SceneActive, WorldTransform};
use me_render::{Camera3D, CameraClearFlags, DirectionalLight, ExtractedScene, MeshRenderer, PointLight, RenderPipelineAsset, SceneEnvironment, SceneRenderer, ShadowCastingMode};
use me_scene::SceneName;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
struct SceneFile { world: SceneWorld }

#[derive(Deserialize)]
struct SceneWorld { entities: Vec<SceneEntity> }

#[derive(Deserialize)]
struct SceneEntity {
    entity: u64,
    name: String,
    parent: Option<u64>,
    #[serde(default = "enabled")]
    active: bool,
    components: Components,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Components {
    transform: Option<Transform>,
    #[serde(rename = "Camera3D")]
    camera: Option<Camera>,
    directional_light: Option<Sun>,
    point_light: Option<LocalLight>,
    environment_light: Option<Environment>,
    mesh_renderer: Option<Mesh>,
}

#[derive(Deserialize)]
struct Transform { position: [f32; 3], rotation: [f32; 4], scale: [f32; 3] }

#[derive(Deserialize)]
struct Camera {
    fov_y_degrees: f32,
    near: f32,
    far: f32,
    #[serde(default = "enabled")]
    primary: bool,
    #[serde(default)]
    clear_flags: String,
    #[serde(default = "clear_color")]
    clear_color: [f32; 4],
}

#[derive(Deserialize)]
struct Sun {
    color: [f32; 4],
    intensity: f32,
    #[serde(default = "enabled")]
    cast_shadows: bool,
}

#[derive(Deserialize)]
struct LocalLight { color: [f32; 4], intensity: f32, range: f32 }

#[derive(Deserialize, Default)]
#[serde(default)]
struct Environment {
    texture: String,
    diffuse_intensity: Option<f32>,
    specular_intensity: Option<f32>,
    exposure: f32,
    ambient_intensity: Option<f32>,
    ibl_intensity: Option<f32>,
    bloom_intensity: Option<f32>,
    bloom_threshold: Option<f32>,
    ssao_radius: Option<f32>,
    fog_color: Option<[f32; 4]>,
    fog_density: Option<f32>,
}

#[derive(Deserialize)]
struct Mesh {
    mesh: String,
    #[serde(default)]
    material: String,
    #[serde(default = "enabled")]
    cast_shadows: bool,
    #[serde(default = "enabled")]
    receive_shadows: bool,
}

#[derive(Deserialize)]
#[serde(default)]
struct Material {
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
    fn textures(&self) -> [&str; 4] { [&self.base_color_texture, &self.normal_texture, &self.metallic_roughness_texture, &self.emissive_texture] }

    fn mesh_renderer(&self, id: u32, layers: &[BTreeMap<&str, u32>; 4], mesh: &Mesh) -> MeshRenderer {
        let paths = self.textures();
        let [albedo_tex, normal_tex, orm_tex, emissive_tex] = std::array::from_fn(|i| layers[i].get(paths[i]).copied().unwrap_or(0));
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
            shading_model: match self.shader.as_str() { "toon" => 1, "unlit" => 2, "standard" => 3, _ => 0 },
            albedo_tex, normal_tex, orm_tex, emissive_tex, alpha_cutoff: if cutout { self.alpha_cutoff.clamp(0.05, 0.95) } else { 0.0 },
            double_sided, transparent, normal_scale: self.normal_scale, cast_shadows, receive_shadows: mesh.receive_shadows,
            ..Default::default()
        }
    }
}

fn enabled() -> bool { true }
fn clear_color() -> [f32; 4] { Camera3D::default().clear_color }
fn rgb([r, g, b, _]: [f32; 4]) -> [f32; 3] { [r, g, b] }

pub fn is_legacy(path: &Path) -> bool { path.extension().is_some_and(|extension| extension == "mscene") }

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let json = std::fs::read(path).map_err(|err| format!("read {}: {err}", path.display()))?;
    serde_json::from_slice(&json).map_err(|err| format!("parse {}: {err}", path.display()))
}

fn asset_path(root: &Path, raw: &str) -> Result<PathBuf, String> {
    let path = raw.trim().replace('\\', "/");
    let relative = path.strip_prefix("Assets/").or_else(|| path.strip_prefix("assets/")).unwrap_or(&path);
    me_project::contained_file(root, Path::new(relative), "LegacyAssetMissing").map_err(|err| err.to_string())
}

pub fn load(app: &mut App, renderer: &mut SceneRenderer, path: &Path) -> Result<(), String> {
    let path = path.canonicalize().map_err(|err| format!("resolve {}: {err}", path.display()))?;
    let parent = path.parent().ok_or_else(|| format!("no scene directory for {}", path.display()))?;
    let root = if parent.file_name().is_some_and(|name| name.eq_ignore_ascii_case("scenes")) { parent.parent().unwrap_or(parent) } else { parent };
    let scene: SceneFile = read_json(&path)?;
    let entities = &scene.world.entities;
    let mut materials = HashMap::new();
    let mut meshes = HashMap::new();
    let mut textures: [BTreeMap<&str, u32>; 4] = std::array::from_fn(|_| BTreeMap::new());
    for mesh in entities.iter().filter_map(|entity| entity.components.mesh_renderer.as_ref()) {
        if !mesh.material.is_empty() && !materials.contains_key(mesh.material.as_str()) {
            let material: Material = read_json(&asset_path(root, &mesh.material)?)?;
            materials.insert(mesh.material.as_str(), material);
        }
        if !meshes.contains_key(mesh.mesh.as_str()) {
            let path = asset_path(root, &mesh.mesh)?;
            let cooked = me_asset::cook_gltf_mesh_uncached(&path).map_err(|err| format!("load {}: {err}", path.display()))?;
            let name = path.file_stem().and_then(|stem| stem.to_str()).unwrap_or(&mesh.mesh);
            let id = renderer.upload_named_mesh(name, Some(mesh.mesh.clone()), &cooked).ok_or_else(|| format!("upload {}: GPU mesh allocation failed", path.display()))?;
            meshes.insert(mesh.mesh.as_str(), id);
        }
    }
    for material in materials.values() {
        for (layers, path) in textures.iter_mut().zip(material.textures()).filter(|(_, path)| !path.is_empty()) { layers.insert(path, 0); }
    }
    let counts = std::array::from_fn(|i| textures[i].len() as u32);
    let max_size = app.world.resource::<RenderPipelineAsset>().max_texture_size;
    renderer.configure_textures_for_scene(counts, renderer.texture_target_sizes(counts, max_size));
    let uploads = [SceneRenderer::upload_albedo_rgba, SceneRenderer::upload_normal_rgba, SceneRenderer::upload_orm_rgba, SceneRenderer::upload_emissive_rgba];
    for (layers, upload) in textures.iter_mut().zip(uploads) {
        for (path, layer) in layers {
            let path = asset_path(root, path)?;
            let rgba = image::open(&path).map_err(|err| format!("decode {}: {err}", path.display()))?.into_rgba8();
            *layer = upload(renderer, rgba.width(), rgba.height(), rgba.as_raw());
            if *layer == 0 { return Err(format!("upload {}: GPU material texture allocation failed", path.display())); }
        }
    }

    let mut spawned = HashMap::with_capacity(entities.len());
    let default_material = Material { metallic: 0.08, roughness: 0.62, ..Default::default() };
    for entity in entities {
        let c = &entity.components;
        let tr = c.transform.as_ref().map_or(LocalTransform::IDENTITY, |tr| {
            LocalTransform::from_trs(Vec3::from_array(tr.position), Quat::from_array(tr.rotation).normalize(), Vec3::from_array(tr.scale))
        });
        let mut child = app.world.spawn((SceneName(entity.name.clone()), SceneActive(entity.active), tr, WorldTransform::IDENTITY));
        if let Some(camera) = &c.camera {
            let clear_flags = if camera.clear_flags == "solid_color" { CameraClearFlags::SolidColor } else { CameraClearFlags::Skybox };
            child.insert(Camera3D { fov_y_degrees: camera.fov_y_degrees, near: camera.near, far: camera.far, clear_flags, clear_color: camera.clear_color, active: camera.primary, ..Default::default() });
        }
        if entity.active {
            if let Some(sun) = &c.directional_light { child.insert(DirectionalLight { color: rgb(sun.color), intensity: sun.intensity, cast_shadows: sun.cast_shadows }); }
            if let Some(light) = &c.point_light { child.insert(PointLight { color: rgb(light.color), intensity: light.intensity, range: light.range }); }
        }
        if let Some(mesh) = &c.mesh_renderer {
            let material = materials.get(mesh.material.as_str()).unwrap_or(&default_material);
            child.insert(material.mesh_renderer(meshes[mesh.mesh.as_str()], &textures, mesh));
        }
        if spawned.insert(entity.entity, child.id()).is_some() { return Err(format!("duplicate entity {} in {}", entity.entity, path.display())); }
    }
    for entity in entities {
        if let Some(parent) = entity.parent {
            let parent = spawned.get(&parent).ok_or_else(|| format!("missing parent {parent} for entity {}", entity.entity))?;
            app.world.entity_mut(spawned[&entity.entity]).insert(ParentEntity(*parent));
        }
    }
    if let Some(env) = entities.iter().filter(|entity| entity.active).find_map(|entity| entity.components.environment_light.as_ref()) {
        if !env.texture.is_empty() {
            let path = asset_path(root, &env.texture)?;
            let bytes = std::fs::read(&path).map_err(|err| format!("read {}: {err}", path.display()))?;
            let (w, h, rgba32f) = me_render::decode_radiance_hdr_rgba32f(&bytes)
                .map_err(|err| format!("decode {}: {err}", path.display()))?;
            renderer.upload_environment_hdr_rgba32f(w, h, &rgba32f);
        }
        let density = env.fog_density.unwrap_or(0.0).max(0.0);
        app.world.resource_mut::<ExtractedScene>().env = SceneEnvironment {
            ambient_intensity: env.ambient_intensity.unwrap_or_else(|| (env.diffuse_intensity.unwrap_or(0.2) * 0.65).clamp(0.08, 0.45)),
            ibl_intensity: env.ibl_intensity.unwrap_or_else(|| (env.specular_intensity.unwrap_or(0.7) * 1.1).clamp(0.35, 1.4)),
            exposure_ev: env.exposure, bloom_intensity: env.bloom_intensity.unwrap_or(0.16), bloom_threshold: env.bloom_threshold.unwrap_or(1.45),
            ssao_radius: env.ssao_radius.unwrap_or(0.42), fog_enabled: density > 0.0001, fog_density: density,
            fog_color: rgb(env.fog_color.unwrap_or([0.46, 0.56, 0.72, 1.0])), ..Default::default()
        };
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pbr_showcase_resolves_legacy_draw_assets() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/pbr-showcase").canonicalize().unwrap();
        let scene: SceneFile = read_json(&root.join("scenes/Main.mscene")).unwrap();
        let entities = &scene.world.entities;
        assert!(entities.iter().any(|entity| entity.components.camera.as_ref().is_some_and(|camera| camera.primary)));
        let environment = entities.iter().find_map(|entity| entity.components.environment_light.as_ref()).unwrap();
        assert!(asset_path(&root, &environment.texture).is_ok());
        let layers = std::array::from_fn(|_| BTreeMap::new());
        let mut surfaces = [0; 2];
        for mesh in entities.iter().filter_map(|entity| entity.components.mesh_renderer.as_ref()) {
            assert!(asset_path(&root, &mesh.mesh).is_ok());
            let material: Material = read_json(&asset_path(&root, &mesh.material).unwrap()).unwrap();
            for texture in material.textures().into_iter().filter(|path| !path.is_empty()) { assert!(asset_path(&root, texture).is_ok()); }
            surfaces[usize::from(material.mesh_renderer(0, &layers, mesh).transparent)] += 1;
        }
        assert!(surfaces.into_iter().all(|count| count > 0));
    }
}
