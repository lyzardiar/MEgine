//! Real disk GLB & AAA NVIDIA ORCA (UE4 Sun Temple / Amazon Lumberyard Bistro) 1:1 PBR scene
//! importing directly into the live `me-editor` World with multi-core parallel decoding.

use crate::asset_cache::{
    get_gpu_sample_reuse, load_or_cook_mesh_fast, load_or_prepare_hdr_f16, load_or_prepare_tex_mips,
    set_gpu_sample_reuse, GpuSampleReuse,
};
use me_app::App;
use me_asset::{CookedMesh, ModelSource};
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform, WorldTransform};
use me_render::{
    Camera3D, DirectionalLight, MeshRenderer, PointLight, SceneRenderer, ShadowCastingMode,
};
use me_scene::SceneName;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub struct LoadedOrcaScene {
    pub title: String,
    pub count: usize,
    pub total_tris: usize,
    pub point_light_count: usize,
    pub cam_pos: Vec3,
    pub cam_rot: Quat,
    pub cam_fov: f32,
    pub ambient_intensity: f32,
    pub ibl_intensity: f32,
    pub exposure_ev: f32,
    pub bloom_intensity: f32,
    pub bloom_threshold: f32,
    pub ssao_radius: f32,
    pub fog_enabled: bool,
    pub fog_color: [f32; 4],
    pub fog_density: f32,
    pub load_ms: f64,
    pub first_mesh_name: Option<String>,
    pub assets_dir: PathBuf,
}

#[derive(Deserialize)]
struct V1SceneFile {
    #[serde(default)]
    name: String,
    world: V1World,
}

#[derive(Deserialize)]
struct V1World {
    entities: Vec<V1Entity>,
}

#[derive(Deserialize)]
struct V1Entity {
    name: String,
    #[serde(default = "default_true")]
    active: bool,
    components: V1Components,
}

#[derive(Deserialize, Default)]
struct V1Components {
    #[serde(rename = "Transform")]
    transform: Option<V1Transform>,
    #[serde(rename = "Camera3D")]
    camera: Option<V1Camera3D>,
    #[serde(rename = "DirectionalLight")]
    dir_light: Option<V1DirLight>,
    #[serde(rename = "PointLight")]
    point_light: Option<V1PointLight>,
    #[serde(rename = "EnvironmentLight")]
    env_light: Option<V1EnvLight>,
    #[serde(rename = "MeshRenderer")]
    mesh_renderer: Option<V1MeshRenderer>,
}

#[derive(Deserialize)]
struct V1Transform {
    #[serde(default)]
    position: [f32; 3],
    #[serde(default = "default_quat")]
    rotation: [f32; 4],
    #[serde(default = "default_scale")]
    scale: [f32; 3],
}

#[derive(Deserialize)]
struct V1Camera3D {
    #[serde(default = "default_fov")]
    fov_y_degrees: f32,
    #[serde(default = "default_near")]
    near: f32,
    #[serde(default = "default_far")]
    far: f32,
}

#[derive(Deserialize)]
struct V1DirLight {
    #[serde(default = "default_white4")]
    color: [f32; 4],
    #[serde(default = "default_three")]
    intensity: f32,
    #[serde(default = "default_true")]
    cast_shadows: bool,
}

#[derive(Deserialize)]
struct V1PointLight {
    #[serde(default = "default_white4")]
    color: [f32; 4],
    #[serde(default = "default_three")]
    intensity: f32,
    #[serde(default = "default_ten")]
    range: f32,
}

#[derive(Deserialize)]
struct V1EnvLight {
    #[serde(default = "default_diffuse")]
    diffuse_intensity: f32,
    #[serde(default = "default_specular")]
    specular_intensity: f32,
    #[serde(default)]
    texture: String,
    #[serde(default)]
    exposure: f32,
    #[serde(default)]
    ambient_intensity: Option<f32>,
    #[serde(default)]
    ibl_intensity: Option<f32>,
    #[serde(default)]
    bloom_intensity: Option<f32>,
    #[serde(default)]
    bloom_threshold: Option<f32>,
    #[serde(default)]
    ssao_radius: Option<f32>,
    #[serde(default)]
    fog_color: Option<[f32; 4]>,
    #[serde(default)]
    fog_density: Option<f32>,
    #[serde(default)]
    hdr_mode: String,
}

#[derive(Deserialize)]
struct V1MeshRenderer {
    #[serde(default)]
    mesh: String,
    #[serde(default)]
    material: String,
    #[serde(default = "default_true")]
    cast_shadows: bool,
    #[serde(default = "default_true")]
    receive_shadows: bool,
}

#[derive(Deserialize, Default)]
struct V1MaterialFile {
    #[serde(default)]
    shader: String,
    #[serde(default)]
    surface: String,
    #[serde(default = "default_cutoff")]
    alpha_cutoff: f32,
    #[serde(default = "default_white4")]
    base_color: [f32; 4],
    #[serde(default = "default_one")]
    metallic: f32,
    #[serde(default = "default_one")]
    roughness: f32,
    #[serde(default)]
    emissive: [f32; 3],
    #[serde(default = "default_one")]
    emissive_strength: f32,
    #[serde(default)]
    double_sided: bool,
    #[serde(default)]
    base_color_texture: String,
    #[serde(default)]
    normal_texture: String,
    #[serde(default = "default_one")]
    normal_scale: f32,
    #[serde(default)]
    metallic_roughness_texture: String,
    #[serde(default)]
    emissive_texture: String,
}

fn default_true() -> bool { true }
fn default_one() -> f32 { 1.0 }
fn default_three() -> f32 { 3.0 }
fn default_ten() -> f32 { 10.0 }
fn default_fov() -> f32 { 60.0 }
fn default_near() -> f32 { 0.15 }
fn default_far() -> f32 { 600.0 }
fn default_cutoff() -> f32 { 0.5 }
fn default_diffuse() -> f32 { 0.2 }
fn default_specular() -> f32 { 0.7 }
fn default_quat() -> [f32; 4] { [0.0, 0.0, 0.0, 1.0] }
fn default_scale() -> [f32; 3] { [1.0, 1.0, 1.0] }
fn default_white4() -> [f32; 4] { [1.0, 1.0, 1.0, 1.0] }

/// Spawn default studio scene entities (Camera with alpha=0 sky gradient + Lights + PBR Props).
pub fn populate_default_scene(app: &mut App) {
    let cam_rot = Quat::from_rotation_y(0.18) * Quat::from_rotation_x(-0.26);
    app.world.spawn((
        SceneName("MainCamera".into()),
        Camera3D { clear_color: [0.0, 0.0, 0.0, 0.0], ..Default::default() },
        me_audio::AudioListener::default(),
        LocalTransform::from_trs(Vec3::new(0.6, 2.2, 5.2), cam_rot, Vec3::ONE),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("Sun".into()),
        DirectionalLight::default(),
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("WarmKeyLight".into()),
        PointLight { color: [1.0, 0.78, 0.45], intensity: 14.0, range: 14.0 },
        LocalTransform::from_translation(Vec3::new(2.5, 2.8, 2.2)),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("Ground".into()),
        MeshRenderer {
            mesh_id: 2,
            base_color: [0.055, 0.062, 0.082, 1.0],
            metallic: 0.15,
            roughness: 0.62,
            ..Default::default()
        },
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("HeroSphere".into()),
        MeshRenderer {
            mesh_id: 1,
            base_color: [0.92, 0.32, 0.42, 1.0],
            metallic: 0.78,
            roughness: 0.20,
            ..Default::default()
        },
        LocalTransform::from_translation(Vec3::new(0.4, 0.75, 0.0)),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("AccentCube".into()),
        MeshRenderer {
            mesh_id: 0,
            base_color: [0.24, 0.58, 0.94, 1.0],
            metallic: 0.30,
            roughness: 0.32,
            ..Default::default()
        },
        LocalTransform::from_translation(Vec3::new(-1.5, 0.55, -0.4)),
        WorldTransform::IDENTITY,
    ));
    app.tick(0.0);
}

pub fn import_single_glb(
    state: &mut crate::state::EditorState,
    path: &Path,
    app: &mut App,
    renderer: &mut SceneRenderer,
    parent: Option<Entity>,
    position: Option<Vec3>,
) -> Result<(Entity, String, usize), String> {
    use me_scene::{SceneOp, TransactionBatch, skinning_3d};
    let translation = crate::scene_camera::local_placement(&app.world, parent, position).ok_or("Invalid model placement transform")?;
    state.sync_skinning_3d(app, Some(renderer));
    let source = ModelSource::from_file(&state.project_root, &state.absolute_scene_path(path))?;
    let model = skinning_3d::load_gltf_import(&mut app.world, &state.project_root, &source, 0)?;
    let name = path.file_stem().and_then(|name| name.to_str()).unwrap_or("ImportedMesh").to_owned();
    let tris = model.mesh.indices.len() / 3;
    let skin = skinning_3d::imported_skin_binding(&source, 0, &model).map(Box::new);
    let static_mesh = if skin.is_none() {
        let binding = crate::skinning_3d::static_source(&state.project_root, &source)?;
        let key = me_render::SkinMeshKey::new(source.guid, &source.relative, 0);
        renderer.upload_static_model(key, &name, source.relative.clone(), &model.mesh).ok_or("MegaBuffer full")?;
        Some(binding)
    } else { None };
    let mesh = MeshRenderer::from_gltf_material(skinning_3d::UNRESOLVED_MESH, &model.material);
    skinning_3d::stage_gltf_import(&mut app.world, &state.project_root, &source, 0, model);
    let ops = vec![if let Some(binding) = static_mesh {
        SceneOp::SpawnStaticGltfModel { name: name.clone(), mesh, binding, parent, triangle_count: tris, translation }
    } else {
        SceneOp::SpawnGltfModel { name: name.clone(), mesh, skin, parent, triangle_count: tris, translation }
    }];
    let e = state.commit_tx(app, TransactionBatch { label: format!("Import {name}"), ops })
        .and_then(|spawned| spawned.first().copied()).ok_or("model import transaction failed")?;
    if state.sync_skinning_3d(app, Some(renderer)) { app.tick_edit_only(); }
    Ok((e, name, tris))
}

pub fn load_suntemple_scene(
    project_root: &Path,
    app: &mut App,
    renderer: &mut SceneRenderer,
) -> Result<LoadedOrcaScene, String> {
    load_orca_mscene(project_root, "assets/orca-suntemple", "Main.mscene", app, renderer)
}

pub fn load_suntemple_exterior_scene(
    project_root: &Path,
    app: &mut App,
    renderer: &mut SceneRenderer,
) -> Result<LoadedOrcaScene, String> {
    load_orca_mscene(project_root, "assets/orca-suntemple", "Exterior.mscene", app, renderer)
}

pub fn load_bistro_day_scene(
    project_root: &Path,
    app: &mut App,
    renderer: &mut SceneRenderer,
) -> Result<LoadedOrcaScene, String> {
    load_orca_mscene(project_root, "assets/orca-bistro", "Main.mscene", app, renderer)
}

pub fn load_bistro_night_scene(
    project_root: &Path,
    app: &mut App,
    renderer: &mut SceneRenderer,
) -> Result<LoadedOrcaScene, String> {
    load_orca_mscene(project_root, "assets/orca-bistro", "Night.mscene", app, renderer)
}

/// Load any `.mscene` file on disk by auto-discovering its enclosing asset pack root (`.../scenes/<file>`).
pub fn load_mscene_file(
    project_root: &Path,
    scene_path: &Path,
    app: &mut App,
    renderer: &mut SceneRenderer,
) -> Result<LoadedOrcaScene, String> {
    let scene_file = scene_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| format!("Invalid scene filename: {}", scene_path.display()))?;
    let parent = scene_path.parent().ok_or_else(|| format!("No parent for {}", scene_path.display()))?;
    let pack_root = if parent
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("scenes"))
    {
        parent.parent().unwrap_or(parent)
    } else {
        parent
    };
    let pack_rel = pack_root
        .strip_prefix(project_root)
        .unwrap_or(pack_root)
        .to_string_lossy()
        .replace('\\', "/");
    load_orca_mscene(project_root, &pack_rel, scene_file, app, renderer)
}

fn resolve_asset_rel(assets_dir: &Path, raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim().replace('\\', "/");
    if trimmed.is_empty() {
        return None;
    }
    let rel = trimmed
        .strip_prefix("Assets/")
        .or_else(|| trimmed.strip_prefix("assets/"))
        .unwrap_or(&trimmed);
    let candidate = assets_dir.join(rel);
    candidate.is_file().then_some(candidate)
}

fn load_orca_mscene(
    project_root: &Path,
    sample_rel: &str,
    scene_file: &str,
    app: &mut App,
    renderer: &mut SceneRenderer,
) -> Result<LoadedOrcaScene, String> {
    let t_total = Instant::now();
    let sample_root = project_root.join(sample_rel);
    let assets_dir = if sample_root.join("scenes").is_dir() {
        sample_root.clone()
    } else if sample_root.join("assets").is_dir() {
        sample_root.join("assets")
    } else {
        sample_root.clone()
    };
    // Unity-style root Library/Cache holds all cooked meshes, pre-baked texture mips, and HDRI pyramids.
    let cache_root = project_root.join("Library/Cache");
    let scene_path = assets_dir.join("scenes").join(scene_file);
    if !scene_path.is_file() {
        return Err(format!("Scene manifest not found: {}", scene_path.display()));
    }
    let scene_text = std::fs::read_to_string(&scene_path)
        .map_err(|e| format!("Failed reading {}: {e}", scene_path.display()))?;
    let parsed: V1SceneFile = serde_json::from_str(&scene_text)
        .map_err(|e| format!("Invalid scene JSON {}: {e}", scene_path.display()))?;

    // 1. Parse all referenced `.mmat` files and deduplicate mesh & texture paths.
    let mut parsed_mats: HashMap<String, V1MaterialFile> = HashMap::new();
    let mut unique_meshes: Vec<(String, PathBuf)> = Vec::new();
    let mut seen_meshes: HashSet<String> = HashSet::new();
    let mut unique_albedos: Vec<(String, PathBuf)> = Vec::new();
    let mut seen_albedos: HashSet<String> = HashSet::new();
    let mut unique_normals: Vec<(String, PathBuf)> = Vec::new();
    let mut seen_normals: HashSet<String> = HashSet::new();
    let mut unique_orms: Vec<(String, PathBuf)> = Vec::new();
    let mut seen_orms: HashSet<String> = HashSet::new();
    let mut unique_emissives: Vec<(String, PathBuf)> = Vec::new();
    let mut seen_emissives: HashSet<String> = HashSet::new();

    for ent in &parsed.world.entities {
        if !ent.active {
            continue;
        }
        let Some(ref mr) = ent.components.mesh_renderer else { continue };
        if seen_meshes.insert(mr.mesh.clone())
            && let Some(p) = resolve_asset_rel(&assets_dir, &mr.mesh)
        {
            unique_meshes.push((mr.mesh.clone(), p));
        }
        if !mr.material.is_empty() && !parsed_mats.contains_key(&mr.material) {
            let mat = resolve_asset_rel(&assets_dir, &mr.material)
                .and_then(|p| std::fs::read_to_string(p).ok())
                .and_then(|s| serde_json::from_str::<V1MaterialFile>(&s).ok())
                .unwrap_or_default();
            if seen_albedos.insert(mat.base_color_texture.clone())
                && let Some(p) = resolve_asset_rel(&assets_dir, &mat.base_color_texture)
            {
                unique_albedos.push((mat.base_color_texture.clone(), p));
            }
            if seen_normals.insert(mat.normal_texture.clone())
                && let Some(p) = resolve_asset_rel(&assets_dir, &mat.normal_texture)
            {
                unique_normals.push((mat.normal_texture.clone(), p));
            }
            if seen_orms.insert(mat.metallic_roughness_texture.clone())
                && let Some(p) = resolve_asset_rel(&assets_dir, &mat.metallic_roughness_texture)
            {
                unique_orms.push((mat.metallic_roughness_texture.clone(), p));
            }
            if seen_emissives.insert(mat.emissive_texture.clone())
                && let Some(p) = resolve_asset_rel(&assets_dir, &mat.emissive_texture)
            {
                unique_emissives.push((mat.emissive_texture.clone(), p));
            }
            parsed_mats.insert(mr.material.clone(), mat);
        }
    }
    let t_manifest_ms = t_total.elapsed().as_secs_f64() * 1000.0;
    let texture_counts = [unique_albedos.len() as u32, unique_normals.len() as u32, unique_orms.len() as u32, unique_emissives.len() as u32];
    let max_texture_size = app.world.get_resource::<me_render::RenderPipelineAsset>().copied().unwrap_or_default().max_texture_size;
    let texture_sizes = renderer.texture_target_sizes(texture_counts, max_texture_size);

    // Fast path: switching Day <-> Night or Interior <-> Exterior within the same sample reuses
    // already-uploaded GPU MegaBuffer meshes and texture arrays without re-decoding or re-uploading.
    let first_custom_source = renderer
        .mesh_metadata(6)
        .and_then(|m| m.source_path.as_deref());
    let (mesh_ids, mesh_tris, albedo_layers, normal_layers, orm_layers, emissive_layers, t_mesh_ms, t_tex_ms, t_gpu_ms) =
        if renderer.material_texture_sizes() == texture_sizes
            && let Some(reused) = get_gpu_sample_reuse(sample_rel, renderer.all_meshes().len(), first_custom_source)
            && unique_meshes.iter().all(|(k, _)| reused.mesh_ids.contains_key(k))
            && unique_albedos.iter().all(|(k, _)| reused.albedo_layers.contains_key(k))
            && unique_normals.iter().all(|(k, _)| reused.normal_layers.contains_key(k))
            && unique_orms.iter().all(|(k, _)| reused.orm_layers.contains_key(k))
            && unique_emissives.iter().all(|(k, _)| reused.emissive_layers.contains_key(k))
        {
            (
                reused.mesh_ids,
                reused.mesh_tris,
                reused.albedo_layers,
                reused.normal_layers,
                reused.orm_layers,
                reused.emissive_layers,
                0.0,
                0.0,
                0.0,
            )
        } else {
            let workers = std::thread::available_parallelism()
                .map(|n| n.get().clamp(2, 12))
                .unwrap_or(4);

            // 2. Parallel load/cook GLB meshes with welded OpenGL-Y tangents (`fast_v4` cache).
            let t_mesh = Instant::now();
            let cooked_meshes: Vec<(String, PathBuf, CookedMesh)> =
                parallel_map(&unique_meshes, workers, |(k, p)| {
                    load_or_cook_mesh_fast(&cache_root, p).map(|mesh| (k.clone(), p.clone(), mesh))
                });
            let t_mesh_ms = t_mesh.elapsed().as_secs_f64() * 1000.0;

            // 3. Parallel decode + resize + normal-renormalize + mip-chain generation (cached on disk!).
            let t_tex = Instant::now();
            let (a_sz, n_sz, o_sz, e_sz) = texture_sizes;
            let prep_albedos = parallel_map(&unique_albedos, workers, |(k, p)| {
                load_or_prepare_tex_mips(&cache_root, p, a_sz, true, false).map(|b| (k.clone(), b))
            });
            let prep_normals = parallel_map(&unique_normals, workers, |(k, p)| {
                load_or_prepare_tex_mips(&cache_root, p, n_sz, false, true).map(|b| (k.clone(), b))
            });
            let prep_orms = parallel_map(&unique_orms, workers, |(k, p)| {
                load_or_prepare_tex_mips(&cache_root, p, o_sz, false, false).map(|b| (k.clone(), b))
            });
            let prep_emissives = parallel_map(&unique_emissives, workers, |(k, p)| {
                load_or_prepare_tex_mips(&cache_root, p, e_sz, true, false).map(|b| (k.clone(), b))
            });
            let t_tex_ms = t_tex.elapsed().as_secs_f64() * 1000.0;

            // 4. Upload prepared meshes & mip chains straight to GPU (zero CPU math on main thread!).
            let t_gpu = Instant::now();
            renderer.clear_custom_assets();
            renderer.configure_textures_for_scene(texture_counts, texture_sizes);
            let mut mesh_ids: HashMap<String, u32> = HashMap::with_capacity(cooked_meshes.len());
            let mut mesh_tris: HashMap<String, usize> = HashMap::with_capacity(cooked_meshes.len());
            for (k, p, mesh) in &cooked_meshes {
                let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("Mesh").to_owned();
                let rel = p.strip_prefix(project_root).unwrap_or(p).to_string_lossy().replace('\\', "/");
                if let Some(id) = renderer.upload_named_mesh(stem, Some(rel), mesh) {
                    mesh_ids.insert(k.clone(), id);
                    mesh_tris.insert(k.clone(), mesh.indices.len() / 3);
                }
            }
            let mut albedo_layers: HashMap<String, u32> = HashMap::with_capacity(prep_albedos.len());
            for (k, blob) in prep_albedos {
                albedo_layers.insert(k, renderer.upload_albedo_prepared(&blob));
            }
            let mut normal_layers: HashMap<String, u32> = HashMap::with_capacity(prep_normals.len());
            for (k, blob) in prep_normals {
                normal_layers.insert(k, renderer.upload_normal_prepared(&blob));
            }
            let mut orm_layers: HashMap<String, u32> = HashMap::with_capacity(prep_orms.len());
            for (k, blob) in prep_orms {
                orm_layers.insert(k, renderer.upload_orm_prepared(&blob));
            }
            let mut emissive_layers: HashMap<String, u32> = HashMap::with_capacity(prep_emissives.len());
            for (k, blob) in prep_emissives {
                emissive_layers.insert(k, renderer.upload_emissive_prepared(&blob));
            }
            let t_gpu_ms = t_gpu.elapsed().as_secs_f64() * 1000.0;

            set_gpu_sample_reuse(GpuSampleReuse {
                sample_rel: sample_rel.to_owned(),
                expected_mesh_count: renderer.all_meshes().len(),
                first_mesh_source: renderer.mesh_metadata(6).and_then(|m| m.source_path.clone()),
                mesh_ids: mesh_ids.clone(),
                mesh_tris: mesh_tris.clone(),
                albedo_layers: albedo_layers.clone(),
                normal_layers: normal_layers.clone(),
                orm_layers: orm_layers.clone(),
                emissive_layers: emissive_layers.clone(),
            });
            (mesh_ids, mesh_tris, albedo_layers, normal_layers, orm_layers, emissive_layers, t_mesh_ms, t_tex_ms, t_gpu_ms)
        };

    let existing: Vec<Entity> = app
        .world
        .query_filtered::<Entity, me_ecs::With<LocalTransform>>()
        .iter(&app.world)
        .collect();
    for e in existing {
        let _ = app.world.despawn(e);
    }

    // 5. Spawn camera, sun, pre-convolved HDRI environment, point lights, and PBR mesh entities.
    let t_spawn = Instant::now();
    let mut cam_pos = Vec3::new(0.0, 2.0, 10.0);
    let mut cam_rot = Quat::IDENTITY;
    let mut cam_fov = 55.0f32;
    let mut ambient_intensity = 0.25f32;
    let mut ibl_intensity = 0.85f32;
    let mut exposure_ev = 0.0f32;
    let mut bloom_intensity = 0.16f32;
    let mut bloom_threshold = 1.25f32;
    let mut ssao_radius = 0.42f32;
    let mut fog_enabled = false;
    let mut fog_color = [0.46, 0.56, 0.72, 1.0];
    let mut fog_density = 0.0f32;
    let mut uploaded_hdr = false;
    let mut total_tris = 0usize;
    let mut count = 0usize;
    let mut point_light_count = 0usize;
    let mut first_mesh_name: Option<String> = None;

    let is_orca = sample_rel.contains("suntemple") || sample_rel.contains("bistro");
    let is_night = is_orca && scene_file.eq_ignore_ascii_case("Night.mscene");
    let is_suntemple_interior =
        sample_rel.contains("suntemple") && scene_file.eq_ignore_ascii_case("Main.mscene");
    let is_bistro_day = sample_rel.contains("bistro") && !is_night;

    for ent in &parsed.world.entities {
        if !ent.active {
            continue;
        }
        let tr = ent
            .components
            .transform
            .as_ref()
            .map(|t| {
                LocalTransform::from_trs(
                    Vec3::from_array(t.position),
                    Quat::from_array(t.rotation).normalize(),
                    Vec3::from_array(t.scale),
                )
            })
            .unwrap_or(LocalTransform::IDENTITY);

        if let Some(ref cam) = ent.components.camera {
            cam_pos = Vec3::from_array(tr.translation);
            cam_rot = Quat::from_array(tr.rotation).normalize();
            cam_fov = cam.fov_y_degrees;
            app.world.spawn((
                SceneName(ent.name.clone()),
                Camera3D {
                    fov_y_degrees: cam.fov_y_degrees,
                    near: cam.near,
                    far: cam.far,
                    clear_color: [0.0, 0.0, 0.0, 0.0],
                    active: true,
                    ..Default::default()
                },
                tr,
                WorldTransform::IDENTITY,
            ));
        }

        if let Some(ref dl) = ent.components.dir_light {
            let intensity = if is_night {
                (dl.intensity * 4.2).clamp(0.75, 0.98)
            } else if is_bistro_day {
                dl.intensity * 0.88
            } else if is_orca {
                dl.intensity * 0.72
            } else {
                dl.intensity
            };
            app.world.spawn((
                SceneName(ent.name.clone()),
                DirectionalLight {
                    color: [dl.color[0], dl.color[1], dl.color[2]],
                    intensity,
                    cast_shadows: dl.cast_shadows,
                },
                tr,
                WorldTransform::IDENTITY,
            ));
        }

        if let Some(ref pl) = ent.components.point_light {
            point_light_count += 1;
            let pt_mul = if is_night {
                if pl.intensity >= 20.0 { 1.32 } else { 0.08 }
            } else if is_bistro_day {
                1.15
            } else if is_suntemple_interior {
                0.52
            } else if is_orca {
                0.85
            } else {
                1.0
            };
            app.world.spawn((
                SceneName(ent.name.clone()),
                PointLight {
                    color: [pl.color[0], pl.color[1], pl.color[2]],
                    intensity: pl.intensity * pt_mul,
                    range: pl.range,
                },
                tr,
                WorldTransform::IDENTITY,
            ));
        }

        if let Some(ref env) = ent.components.env_light {
            let is_forest_misty = env.hdr_mode == "forest_misty";
            if let Some(hdr_path) = resolve_asset_rel(&assets_dir, &env.texture) {
                let mode_tag = if is_night {
                    "hdr_v4_bistro_night"
                } else if is_forest_misty {
                    "hdr_v4_forest_misty"
                } else if is_suntemple_interior {
                    "hdr_v4_suntemple_rotunda"
                } else if is_bistro_day {
                    "hdr_v4_bistro_day"
                } else {
                    "hdr_v4_exterior"
                };
                if let Some(hdr_f16) = load_or_prepare_hdr_f16(&cache_root, &hdr_path, mode_tag, |w, h, rgba32f| {
                    if is_night {
                        for px in rgba32f.as_chunks_mut::<4>().0 {
                            px[0] *= 0.018;
                            px[1] *= 0.032;
                            px[2] *= 0.088;
                        }
                    } else if is_forest_misty {
                        for px in rgba32f.as_chunks_mut::<4>().0 {
                            px[0] *= 0.042;
                            px[1] *= 0.095;
                            px[2] *= 0.165;
                        }
                    } else if is_suntemple_interior {
                        // Clean, continuous UE4 rotunda reflection capture: bright sunlit dome
                        // zenith -> luminous warm travertine walls -> soft marble floor bounce,
                        // eliminating dark sky/horizon bands on Winged Victory's silver chest.
                        let wu = w as usize;
                        let hu = h as usize;
                        for y in 0..hu {
                            let v = (y as f32 + 0.5) / hu as f32; // 0=zenith, 0.5=equator, 1=nadir
                            let theta = v * std::f32::consts::PI;
                            let up = theta.cos(); // +1 zenith .. 0 horizon .. -1 nadir
                            let rotunda = if up >= 0.0 {
                                let t = up.powf(0.65);
                                [
                                    1.02 * (1.0 - t) + 1.42 * t,
                                    0.96 * (1.0 - t) + 1.36 * t,
                                    0.88 * (1.0 - t) + 1.28 * t,
                                ]
                            } else {
                                let t = (-up).powf(0.75);
                                [
                                    1.02 * (1.0 - t) + 0.62 * t,
                                    0.96 * (1.0 - t) + 0.55 * t,
                                    0.88 * (1.0 - t) + 0.47 * t,
                                ]
                            };
                            for x in 0..wu {
                                let i = (y * wu + x) * 4;
                                let r = rgba32f[i];
                                let g = rgba32f[i + 1];
                                let b = rgba32f[i + 2];
                                let luma = (0.2126 * r + 0.7152 * g + 0.0722 * b).clamp(0.0, 6.0);
                                // Soft neutral-warm HDRI detail blended smoothly into rotunda radiance
                                let hr = luma * 1.03;
                                let hg = luma * 1.00;
                                let hb = luma * 0.94;
                                rgba32f[i] = rotunda[0] * 0.76 + hr * 0.24;
                                rgba32f[i + 1] = rotunda[1] * 0.76 + hg * 0.24;
                                rgba32f[i + 2] = rotunda[2] * 0.76 + hb * 0.24;
                            }
                        }
                    }
                }) {
                    renderer.upload_environment_hdr_f16(&hdr_f16);
                    uploaded_hdr = true;
                }
            }
            ambient_intensity = if is_night {
                0.018
            } else if is_bistro_day {
                1.45
            } else if is_suntemple_interior {
                0.095
            } else {
                (env.diffuse_intensity * 0.65).clamp(0.08, 0.45)
            };
            ibl_intensity = if is_night {
                0.16
            } else if is_bistro_day {
                0.42
            } else if is_suntemple_interior {
                0.96
            } else {
                (env.specular_intensity * 1.10).clamp(0.35, 1.4)
            };
            exposure_ev = if is_bistro_day {
                0.06
            } else if is_night {
                0.08
            } else if is_suntemple_interior {
                -0.04
            } else {
                env.exposure
            };
            bloom_intensity = if is_night {
                0.28
            } else if is_bistro_day {
                0.18
            } else {
                0.16
            };
            bloom_threshold = if is_night {
                1.18
            } else {
                1.45
            };
            ssao_radius = if is_night {
                0.48
            } else if is_suntemple_interior {
                0.36
            } else {
                0.42
            };
            if let Some(v) = env.ambient_intensity { ambient_intensity = v; }
            if let Some(v) = env.ibl_intensity { ibl_intensity = v; }
            if let Some(v) = env.bloom_intensity { bloom_intensity = v; }
            if let Some(v) = env.bloom_threshold { bloom_threshold = v; }
            if let Some(v) = env.ssao_radius { ssao_radius = v; }
            if let Some(fc) = env.fog_color { fog_color = fc; }
            if let Some(fd) = env.fog_density {
                fog_density = fd.max(0.0);
                fog_enabled = fog_density > 0.0001;
            }
        }

        if let Some(ref mr) = ent.components.mesh_renderer
            && let Some(&mesh_id) = mesh_ids.get(&mr.mesh)
        {
            let mat = parsed_mats.get(&mr.material);
            let albedo_tex = mat
                .and_then(|m| albedo_layers.get(&m.base_color_texture).copied())
                .unwrap_or(0);
            let normal_tex = mat
                .and_then(|m| normal_layers.get(&m.normal_texture).copied())
                .unwrap_or(0);
            let orm_tex = mat
                .and_then(|m| orm_layers.get(&m.metallic_roughness_texture).copied())
                .unwrap_or(0);
            let emissive_tex = mat
                .and_then(|m| emissive_layers.get(&m.emissive_texture).copied())
                .unwrap_or(0);

            let (base_color, metallic, roughness, emissive, shading_model, alpha_cutoff, double_sided, transparent, normal_scale) =
                if let Some(m) = mat {
                    let s_model = match m.shader.as_str() {
                        "toon" => 1,
                        "unlit" => 2,
                        "standard" => 3,
                        _ => 0,
                    };
                    let em_mul = if is_night { m.emissive_strength * 1.25 } else { m.emissive_strength };
                    let em = [
                        m.emissive[0] * em_mul,
                        m.emissive[1] * em_mul,
                        m.emissive[2] * em_mul,
                    ];
                    let is_cutout = m.surface.eq_ignore_ascii_case("mask")
                        || m.surface.eq_ignore_ascii_case("cutout")
                        || m.surface.eq_ignore_ascii_case("alpha_test");
                    let is_transparent = m.surface.eq_ignore_ascii_case("transparent")
                        || m.surface.eq_ignore_ascii_case("blend")
                        || (!is_cutout && m.base_color[3] < 0.96);
                    let cutoff = if is_cutout { m.alpha_cutoff.clamp(0.05, 0.95) } else { 0.0 };
                    (
                        m.base_color,
                        m.metallic,
                        m.roughness,
                        em,
                        s_model,
                        cutoff,
                        m.double_sided || is_cutout || is_transparent,
                        is_transparent,
                        m.normal_scale,
                    )
                } else {
                    ([1.0, 1.0, 1.0, 1.0], 0.08, 0.62, [0.0; 3], 0, 0.0, false, false, 1.0)
                };

            let short_name = ent.name.rsplit('/').next().unwrap_or(&ent.name).to_owned();
            if first_mesh_name.is_none() {
                first_mesh_name = Some(short_name.clone());
            }
            total_tris += mesh_tris.get(&mr.mesh).copied().unwrap_or(0);
            count += 1;

            app.world.spawn((
                SceneName(short_name),
                MeshRenderer {
                    mesh_id,
                    base_color,
                    metallic,
                    roughness,
                    emissive,
                    shading_model,
                    albedo_tex,
                    normal_tex,
                    orm_tex,
                    emissive_tex,
                    alpha_cutoff,
                    double_sided,
                    transparent,
                    normal_scale,
                    cast_shadows: if !mr.cast_shadows || transparent {
                        ShadowCastingMode::Off
                    } else if double_sided {
                        ShadowCastingMode::TwoSided
                    } else {
                        ShadowCastingMode::On
                    },
                    receive_shadows: mr.receive_shadows,
                    ..Default::default()
                },
                tr,
                WorldTransform::IDENTITY,
            ));
        }
    }

    if !uploaded_hdr {
        renderer.reset_default_environment();
    }

    app.tick(0.0);
    let t_spawn_ms = t_spawn.elapsed().as_secs_f64() * 1000.0;
    let load_ms = t_total.elapsed().as_secs_f64() * 1000.0;
    tracing::info!(
        target: "me_editor::load",
        "Loaded {sample_rel}/{scene_file} in {load_ms:.0}ms (manifest={t_manifest_ms:.0}ms, meshes={t_mesh_ms:.0}ms, textures={t_tex_ms:.0}ms, gpu={t_gpu_ms:.0}ms, spawn+hdr={t_spawn_ms:.0}ms)"
    );

    Ok(LoadedOrcaScene {
        title: if parsed.name.is_empty() {
            scene_file.to_owned()
        } else {
            parsed.name
        },
        count,
        total_tris,
        point_light_count,
        cam_pos,
        cam_rot,
        cam_fov,
        ambient_intensity,
        ibl_intensity,
        exposure_ev,
        bloom_intensity,
        bloom_threshold,
        ssao_radius,
        fog_enabled,
        fog_color,
        fog_density,
        load_ms,
        first_mesh_name,
        assets_dir,
    })
}

fn parallel_map<T: Sync, R: Send, F: Fn(&T) -> Option<R> + Sync>(
    items: &[T],
    workers: usize,
    f: F,
) -> Vec<R> {
    if items.is_empty() {
        return Vec::new();
    }
    let chunk_len = items.len().div_ceil(workers.max(1));
    std::thread::scope(|s| {
        let handles: Vec<_> = items
            .chunks(chunk_len)
            .map(|chunk| {
                let f_ref = &f;
                s.spawn(move || chunk.iter().filter_map(f_ref).collect::<Vec<R>>())
            })
            .collect();
        let mut out = Vec::with_capacity(items.len());
        for h in handles {
            if let Ok(mut part) = h.join() {
                out.append(&mut part);
            }
        }
        out
    })
}
