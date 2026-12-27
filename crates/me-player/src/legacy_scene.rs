//! Load the legacy PBR scene pack into the ordinary Player world and renderer.

use me_app::App;
use me_asset::ShadingModel;
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity, SceneActive, WorldTransform};
use me_render::{Camera3D, DirectionalLight, ExtractedScene, MeshRenderer, PointLight, RenderPipelineAsset, SceneRenderer, ShadowCastingMode};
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
    #[serde(rename = "Camera3D", default, deserialize_with = "me_scene::legacy_camera::deserialize")]
    camera: Option<Camera3D>,
    #[serde(default, deserialize_with = "me_scene::legacy_directional_light::deserialize_player")]
    directional_light: Option<DirectionalLight>,
    point_light: Option<LocalLight>,
    environment_light: Option<me_project::LegacyEnvironment>,
    mesh_renderer: Option<Mesh>,
}

#[derive(Deserialize)]
struct Transform { position: [f32; 3], rotation: [f32; 4], scale: [f32; 3] }

#[derive(Deserialize)]
struct LocalLight { color: [f32; 4], intensity: f32, range: f32 }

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
            shading_model: ShadingModel::id_from_legacy_shader(&self.shader).unwrap_or_default(),
            albedo_tex, normal_tex, orm_tex, emissive_tex, alpha_cutoff: if cutout { self.alpha_cutoff.clamp(0.05, 0.95) } else { 0.0 },
            double_sided, transparent, normal_scale: self.normal_scale, cast_shadows, receive_shadows: mesh.receive_shadows,
            ..Default::default()
        }
    }
}

fn enabled() -> bool { true }
fn rgb([r, g, b, _]: [f32; 4]) -> [f32; 3] { [r, g, b] }

pub fn is_legacy(path: &Path) -> bool { path.extension().is_some_and(|extension| extension == "mscene") }

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let json = std::fs::read(path).map_err(|err| format!("read {}: {err}", path.display()))?;
    serde_json::from_slice(&json).map_err(|err| format!("parse {}: {err}", path.display()))
}

fn prepare_legacy_hdr(root: &Path, env: &me_project::LegacyEnvironment) -> Result<Option<Vec<u8>>, String> {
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

pub(crate) fn project_scene_path(scene: me_project::SceneLocation) -> PathBuf {
    if is_legacy(&scene.relative) { scene.relative } else { scene.absolute }
}

fn resolve_scene_paths(project: &Path, path: &Path) -> Result<(PathBuf, PathBuf), String> {
    let project_root = (!path.is_absolute()).then_some(project);
    let scene = if let Some(root) = project_root {
        me_project::contained_file(root, path, "LegacySceneMissing").map_err(|err| err.to_string())?
    } else {
        path.canonicalize().map_err(|err| format!("resolve {}: {err}", path.display()))?
    };
    let assets = me_project::legacy_scene_assets(&scene, project_root).map_err(|err| err.to_string())?;
    Ok((scene, assets))
}

pub fn load(app: &mut App, renderer: &mut SceneRenderer, project: &Path, path: &Path) -> Result<(), String> {
    let (path, assets) = resolve_scene_paths(project, path)?;
    let root = assets.as_path();
    let scene: SceneFile = read_json(&path)?;
    let entities = &scene.world.entities;
    let environment = entities.iter().filter(|entity| entity.active).find_map(|entity| entity.components.environment_light.as_ref());
    let mut materials = HashMap::new();
    let mut meshes = HashMap::new();
    let mut textures: [BTreeMap<&str, u32>; 4] = std::array::from_fn(|_| BTreeMap::new());
    for mesh in entities.iter().filter_map(|entity| entity.components.mesh_renderer.as_ref()) {
        if !mesh.material.is_empty() && !materials.contains_key(mesh.material.as_str()) {
            let material: Material = read_json(&me_project::legacy_asset_file(root, &mesh.material).map_err(|err| err.to_string())?)?;
            materials.insert(mesh.material.as_str(), material);
        }
        if !meshes.contains_key(mesh.mesh.as_str()) {
            let path = me_project::legacy_asset_file(root, &mesh.mesh).map_err(|err| err.to_string())?;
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
            let path = me_project::legacy_asset_file(root, path).map_err(|err| err.to_string())?;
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
        if let Some(camera) = c.camera { child.insert(camera); }
        if entity.active {
            if let Some(sun) = c.directional_light { child.insert(sun); }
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
    match environment.map_or(Ok(None), |env| prepare_legacy_hdr(root, env)) {
        Ok(Some(blob)) => renderer.upload_environment_hdr_f16(&blob),
        fallback => {
            renderer.reset_default_environment();
            if let Err(error) = fallback {
                let hdr = environment.map_or("", |env| env.texture.trim());
                tracing::warn!(scene = %path.display(), hdr, %error, "Legacy environment HDR failed, using the studio environment");
            }
        }
    }
    let (settings, _) = me_scene::legacy_environment::scene_environment(environment);
    app.world.resource_mut::<ExtractedScene>().env = settings;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_asset::{AssetMeta, ImporterKind};
    use me_project::{Project, Role};

    #[test]
    fn legacy_player_uses_project_alias_and_preserves_explicit_pack_layout() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let pack = stage.path().canonicalize().unwrap();
        let project = pack.join("scenes");
        let alias = Path::new("Main.mscene");
        std::fs::create_dir(&project).unwrap();
        std::fs::write(project.join(alias), br#"{"world":{"entities":[]}}"#).unwrap();
        let location = me_project::SceneLocation {
            relative: alias.to_owned(), absolute: project.join("manifest.json"), flat_fallback: false,
        };
        assert_eq!(project_scene_path(location), alias);
        let (scene, assets) = resolve_scene_paths(&project, alias).unwrap();
        assert_eq!(scene, project.join(alias));
        assert_eq!(assets, project);
        assert_eq!(resolve_scene_paths(&project, &scene).unwrap(), (scene, pack.clone()));

        let nested_pack = pack.join("Nested");
        let nested_assets = nested_pack.join("assets");
        std::fs::create_dir_all(&nested_assets).unwrap();
        let manifest = nested_pack.join(alias);
        std::fs::write(&manifest, br#"{"world":{"entities":[]}}"#).unwrap();
        let (scene, assets) = resolve_scene_paths(&project, &manifest).unwrap();
        assert_eq!((scene, &assets), (manifest, &nested_assets));
        assert!(resolve_scene_paths(&project, Path::new("../Nested/Main.mscene")).unwrap_err().contains("InvalidRelativePath"));
        let model = nested_assets.join("Mesh.glb");
        std::fs::write(&model, b"").unwrap();
        assert_eq!(me_project::legacy_asset_file(&assets, "Assets/Mesh.glb").unwrap(), model);
        assert_eq!(me_project::legacy_asset_file(&assets, "Assets/../../scenes/Main.mscene").unwrap_err().code, "InvalidRelativePath");
    }

    #[test]
    fn legacy_directional_light_overrides_reach_player_extraction() {
        let source = r#"{"DirectionalLight":{"color":[0.25,0.5,0.75,1],"intensity":4,"shadow_strength":0,"shadow_distance":115,"shadow_bias":0.01,"shadow_normal_bias":0.02}}"#;
        let components: Components = serde_json::from_str(source).unwrap();
        let mut app = App::new();
        app.world.insert_resource(ExtractedScene::default());
        app.world.spawn((components.directional_light.unwrap(), LocalTransform::IDENTITY, WorldTransform::IDENTITY));
        let mut schedule = me_ecs::Schedule::default();
        schedule.add_systems(me_render::extract_scene_system);
        schedule.run(&mut app.world);

        let light = app.world.resource::<ExtractedScene>().dir_light.unwrap();
        assert_eq!((light.color.to_array(), light.intensity, light.cast_shadows), ([0.25, 0.5, 0.75], 4.0, true));
        assert_eq!((light.shadow_strength, light.shadow_distance, light.shadow_bias, light.shadow_normal_bias), (Some(0.0), Some(115.0), Some(0.01), Some(0.02)));
    }

    #[test]
    fn legacy_player_prepares_only_valid_sun_exclusion() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        std::fs::write(stage.path().join("sky.hdr"), b"#?RGBE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 1\n\x80\x40\x20\x81").unwrap();
        let prepare = |source: &str| {
            let env: me_project::LegacyEnvironment = serde_json::from_str(source).unwrap();
            prepare_legacy_hdr(stage.path(), &env).unwrap().unwrap()
        };
        assert!(serde_json::from_str::<me_project::LegacyEnvironment>(r#"{"texture":"sky.hdr","hdr_sun_exclusion":{"center_uv":[0.5,0.5]}}"#).is_err());
        let baseline = prepare(r#"{"texture":"sky.hdr","hdr_sun_exclusion":null}"#);
        let invalid = prepare(r#"{"texture":"sky.hdr","hdr_sun_exclusion":{"center_uv":[0.5,0.5],"radius_deg":0}}"#);
        assert!(baseline == invalid, "invalid exclusion changed the authored HDR");
        let selected = prepare(r#"{"texture":"sky.hdr","hdr_sun_exclusion":{"center_uv":[0.5,0.5],"radius_deg":0.75}}"#);
        let center = (512 * 2048 + 1024) * 8;
        assert_eq!(&selected[center..center + 6], &baseline[center..center + 6]);
        assert_ne!(&selected[center + 6..center + 8], &baseline[center + 6..center + 8]);
        assert_eq!(&selected[..8], &baseline[..8]);
    }

    #[test]
    fn legacy_hdr_fallback_preserves_scene_lighting_and_resets_absent_environment() {
        let temp = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = temp.path().canonicalize().unwrap();
        let scene = Path::new("Fallback.mscene");
        std::fs::write(project.join("invalid.hdr"), b"invalid HDR").unwrap();
        let gpu = me_gpu::GpuDevice::new_headless(Default::default()).unwrap();
        let mut renderer = SceneRenderer::new(gpu, me_gpu::wgpu::TextureFormat::Rgba8UnormSrgb);
        let mut app = App::new();
        app.world.insert_resource(ExtractedScene::default());
        app.world.insert_resource(RenderPipelineAsset::default());
        let revision = |renderer: &SceneRenderer| renderer.static_preview_resources(0, [0.0; 4]).unwrap()[1];
        for (i, texture) in ["missing.hdr", "invalid.hdr", " "].into_iter().enumerate() {
            std::fs::write(project.join(scene), format!(r#"{{"world":{{"entities":[{{"entity":1,"name":"Environment","components":{{"EnvironmentLight":{{"texture":"{texture}","ambient_intensity":0.25,"emissive_scale":0.375}}}}}}]}}}}"#)).unwrap();
            load(&mut app, &mut renderer, &project, scene).unwrap();
            let env = app.world.resource::<ExtractedScene>().env;
            assert_eq!((env.ambient_intensity, env.emissive_scale), (0.25, 0.375));
            assert_eq!(revision(&renderer), i as u64 + 1);
        }
        std::fs::write(project.join(scene), r#"{"world":{"entities":[]}}"#).unwrap();
        load(&mut app, &mut renderer, &project, scene).unwrap();
        assert_eq!(app.world.resource::<ExtractedScene>().env, me_render::SceneEnvironment::default());
        assert_eq!(revision(&renderer), 4);
    }

    #[test]
    fn pbr_showcase_resolves_legacy_draw_assets() {
        let surfaces = check_startup_scene("pbr-showcase", "scenes/Calibration.mscene", "Assets/Models/damaged_helmet.glb", "Assets/Textures/royal_esplanade_2k.hdr", None);
        assert!(surfaces.into_iter().all(|count| count > 0));
    }

    #[test]
    fn sun_temple_resolves_legacy_draw_assets() {
        let surfaces = check_startup_scene("orca-suntemple", "scenes/Exterior.mscene", "Assets/Models/suntemple_m00.glb", "Assets/Textures/kloofendal_48d_partly_cloudy_puresky_2k.hdr", Some(9));
        assert!(surfaces[0] > 0);
    }

    fn check_startup_scene(pack: &str, alternate: &str, expected_mesh: &str, expected_hdr: &str, expected_points: Option<usize>) -> [usize; 2] {
        let project = Project::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets").join(pack)).unwrap();
        let script_warning = project.script_warning();
        assert!(script_warning.is_none(), "{pack}: {script_warning:?}");
        let list = project.scene_list().unwrap();
        assert!(list.warnings.is_empty() && list.issues.is_empty(), "{pack}: {list:?}");
        let startup = project.scene(None, Role::Editor, false).unwrap();
        assert_eq!(startup.relative, Path::new("scenes/Main.mscene"));
        let alternate = project.scene(Some(Path::new(alternate)), Role::Editor, false).unwrap();
        let read_meta = |scene: &Path| ron::from_str::<AssetMeta>(&std::fs::read_to_string(AssetMeta::sidecar_path(scene)).unwrap()).unwrap();
        let main_meta = read_meta(&startup.absolute);
        let alternate_meta = read_meta(&alternate.absolute);
        for meta in [&main_meta, &alternate_meta] {
            assert_eq!(meta.schema_version, 2);
            assert_eq!(meta.importer, ImporterKind::Scene);
            assert!(!meta.guid.is_zero());
        }
        assert_eq!(main_meta.guid, list.catalog.startup().unwrap().guid);
        assert_ne!(main_meta.guid, alternate_meta.guid);

        let (path, assets) = resolve_scene_paths(&project.root, &project_scene_path(startup.clone())).unwrap();
        assert_eq!(path, startup.absolute);
        let asset_path = |raw: &str| me_project::legacy_asset_file(&assets, raw);
        let scene: SceneFile = read_json(&path).unwrap();
        let active = || scene.world.entities.iter().filter(|entity| entity.active).map(|entity| &entity.components);
        assert!(active().any(|components| components.camera.as_ref().is_some_and(|camera| camera.active)));
        assert!(active().any(|components| components.directional_light.as_ref().is_some_and(|light| light.intensity > 0.0 && light.cast_shadows)));
        assert!(active().any(|components| components.point_light.as_ref().is_some_and(|light| light.intensity > 0.0 && light.range > 0.0)));
        let environment = active().find_map(|components| components.environment_light.as_ref()).unwrap();
        assert_eq!(environment.texture, expected_hdr);
        assert!(environment.resolve_hdr_path(&assets).unwrap().is_some());
        if let Some(count) = expected_points {
            let (path, alternate_assets) = resolve_scene_paths(&project.root, &project_scene_path(alternate.clone())).unwrap();
            assert_eq!((&path, &alternate_assets), (&alternate.absolute, &assets));
            let exterior = read_json(&path).unwrap();
            check_lights(&scene, &startup.relative, expected_hdr, count);
            check_lights(&exterior, &alternate.relative, expected_hdr, count);
        }
        let meshes = || active().filter_map(|components| components.mesh_renderer.as_ref());
        assert!(meshes().any(|mesh| mesh.mesh == expected_mesh));
        let layers = std::array::from_fn(|_| BTreeMap::new());
        let mut surfaces = [0; 2];
        for mesh in meshes() {
            assert!(asset_path(&mesh.mesh).is_ok());
            let material: Material = read_json(&asset_path(&mesh.material).unwrap()).unwrap();
            for texture in material.textures().into_iter().filter(|path| !path.is_empty()) { assert!(asset_path(texture).is_ok()); }
            surfaces[usize::from(material.mesh_renderer(0, &layers, mesh).transparent)] += 1;
        }
        surfaces
    }

    fn check_lights(scene: &SceneFile, path: &Path, expected_hdr: &str, expected_points: usize) {
        let active = || scene.world.entities.iter().filter(|entity| entity.active);
        let sun = active().find_map(|entity| entity.components.directional_light.as_ref()).unwrap();
        assert!(sun.cast_shadows && emits_light(sun.color, sun.intensity), "{}: invalid sun", path.display());
        let environment = active().find_map(|entity| entity.components.environment_light.as_ref()).unwrap();
        assert_eq!(environment.texture, expected_hdr, "{}", path.display());
        assert_eq!((sun.intensity, environment.ambient(), environment.ibl()), (5.5, 0.5, 0.85));
        assert_eq!((sun.shadow_strength, sun.shadow_distance, sun.shadow_bias, sun.shadow_normal_bias), (Some(0.96), Some(130.0), Some(0.0005), Some(0.018)));
        assert_eq!(environment.tint(), [1.0; 3]);
        let mut positions = Vec::new();
        for entity in active() {
            let Some(light) = &entity.components.point_light else { continue; };
            assert!(emits_light(light.color, light.intensity) && light.range.is_finite() && light.range > 0.0, "{}: invalid point light {}", path.display(), entity.name);
            let position = entity.components.transform.as_ref().unwrap().position;
            assert!(position.into_iter().all(f32::is_finite) && !positions.contains(&position), "{}: invalid or duplicate point light position for {}", path.display(), entity.name);
            positions.push(position);
        }
        assert_eq!(positions.len(), expected_points, "{}: active point lights", path.display());
    }

    fn emits_light<const N: usize>(color: [f32; N], intensity: f32) -> bool {
        let peak = color.into_iter().take(3).fold(0.0_f32, f32::max) * intensity;
        intensity.is_finite() && intensity > 0.0 && color.into_iter().all(|value| value.is_finite() && value >= 0.0) && peak.is_finite() && peak > 0.0
    }
}
