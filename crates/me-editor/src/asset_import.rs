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
    Camera3D, DirectionalLight, ExtractedScene, MeshRenderer, PointLight, SceneEnvironment, SceneRenderer, ShadowCastingMode,
};
use me_scene::SceneName;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub struct LoadedOrcaScene {
    pub(crate) source_path: PathBuf,
    pub title: String,
    pub count: usize,
    pub total_tris: usize,
    pub point_light_count: usize,
    pub cam_pos: Vec3,
    pub cam_rot: Quat,
    pub cam_fov: f32,
    pub environment: SceneEnvironment,
    pub fog_alpha: f32,
    pub(crate) environment_hdr: crate::scene_ops::EnvironmentHdr,
    pub hdr_warning: Option<String>,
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
    #[serde(rename = "Camera3D", default, deserialize_with = "me_scene::legacy_camera::deserialize")]
    camera: Option<Camera3D>,
    #[serde(rename = "DirectionalLight", default, deserialize_with = "me_scene::legacy_directional_light::deserialize_editor")]
    dir_light: Option<DirectionalLight>,
    #[serde(rename = "PointLight")]
    point_light: Option<V1PointLight>,
    #[serde(rename = "EnvironmentLight")]
    env_light: Option<me_project::LegacyEnvironment>,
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
struct V1PointLight {
    #[serde(default = "default_white4")]
    color: [f32; 4],
    #[serde(default = "default_three")]
    intensity: f32,
    #[serde(default = "default_ten")]
    range: f32,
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
pub(crate) struct V1MaterialFile {
    #[serde(default)]
    shader: String,
    #[serde(default)]
    surface: String,
    #[serde(default = "default_cutoff")]
    alpha_cutoff: f32,
    #[serde(default)]
    base_color: Option<[f32; 4]>,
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

impl V1MaterialFile {
    pub(crate) fn textures(&self) -> [&str; 4] { [&self.base_color_texture, &self.normal_texture, &self.metallic_roughness_texture, &self.emissive_texture] }

    pub(crate) fn parameters(&self, fallback: [f32; 4]) -> MeshRenderer {
        let base_color = self.base_color.unwrap_or(fallback);
        let shading_model = match self.shader.as_str() { "toon" => 1, "unlit" => 2, "standard" => 3, _ => 0 };
        let surface = self.surface.to_ascii_lowercase();
        let cutout = matches!(surface.as_str(), "mask" | "cutout" | "alpha_test");
        let transparent = matches!(surface.as_str(), "transparent" | "blend") || (!cutout && base_color[3] < 0.96);
        MeshRenderer {
            base_color, shading_model, metallic: self.metallic, roughness: self.roughness, emissive: self.emissive.map(|v| v * self.emissive_strength),
            alpha_cutoff: if cutout { self.alpha_cutoff.clamp(0.05, 0.95) } else { 0.0 },
            double_sided: self.double_sided || cutout || transparent, transparent, normal_scale: self.normal_scale, ..Default::default()
        }
    }
}

fn default_true() -> bool { true }
fn default_one() -> f32 { 1.0 }
fn default_three() -> f32 { 3.0 }
fn default_ten() -> f32 { 10.0 }
fn default_cutoff() -> f32 { 0.5 }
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
        LocalTransform::from_trs(Vec3::ZERO, Quat::from_rotation_arc(-Vec3::Z, DirectionalLight::default_direction()), Vec3::ONE),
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
    load_orca_preset(project_root, "assets/orca-suntemple", "Main.mscene", app, renderer)
}

pub fn load_suntemple_exterior_scene(
    project_root: &Path,
    app: &mut App,
    renderer: &mut SceneRenderer,
) -> Result<LoadedOrcaScene, String> {
    load_orca_preset(project_root, "assets/orca-suntemple", "Exterior.mscene", app, renderer)
}

pub fn load_bistro_day_scene(
    project_root: &Path,
    app: &mut App,
    renderer: &mut SceneRenderer,
) -> Result<LoadedOrcaScene, String> {
    load_orca_preset(project_root, "assets/orca-bistro", "Main.mscene", app, renderer)
}

pub fn load_bistro_night_scene(
    project_root: &Path,
    app: &mut App,
    renderer: &mut SceneRenderer,
) -> Result<LoadedOrcaScene, String> {
    load_orca_preset(project_root, "assets/orca-bistro", "Night.mscene", app, renderer)
}

pub(crate) struct PreparedOrcaScene {
    scene_path: PathBuf,
    scene_file: String,
    sample_rel: String,
    assets_dir: PathBuf,
    parsed: V1SceneFile,
    read_time: Duration,
}

/// Load the requested `.mscene` file, resolving its asset pack from the scene directory.
pub fn load_mscene_file(
    project_root: &Path,
    scene_path: &Path,
    app: &mut App,
    renderer: &mut SceneRenderer,
) -> Result<LoadedOrcaScene, String> {
    let prepared = prepare_mscene(project_root, scene_path, None)?;
    Ok(load_prepared_mscene(project_root, prepared, app, renderer))
}

pub(crate) fn prepare_mscene(project_root: &Path, scene_path: &Path, checked_bytes: Option<&[u8]>) -> Result<PreparedOrcaScene, String> {
    let scene_path = project_root.join(scene_path);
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
    let sample_rel = pack_root.strip_prefix(project_root).unwrap_or(pack_root).to_string_lossy().replace('\\', "/");
    prepare_orca_scene(sample_rel, orca_assets_dir(pack_root), scene_path, checked_bytes)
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

fn orca_assets_dir(pack_root: &Path) -> PathBuf {
    let nested = pack_root.join("assets");
    if !pack_root.join("scenes").is_dir() && nested.is_dir() { nested } else { pack_root.to_owned() }
}

fn load_orca_preset(project_root: &Path, sample_rel: &str, scene_file: &str, app: &mut App, renderer: &mut SceneRenderer) -> Result<LoadedOrcaScene, String> {
    let assets_dir = orca_assets_dir(&project_root.join(sample_rel));
    let scene_path = assets_dir.join("scenes").join(scene_file);
    let prepared = prepare_orca_scene(sample_rel.to_owned(), assets_dir, scene_path, None)?;
    Ok(load_prepared_mscene(project_root, prepared, app, renderer))
}

fn read_orca_manifest(scene_path: &Path) -> Result<V1SceneFile, String> {
    let bytes = std::fs::read(scene_path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound { format!("Scene manifest not found: {}", scene_path.display()) }
        else { format!("Failed reading {}: {e}", scene_path.display()) }
    })?;
    parse_orca_manifest(scene_path, &bytes)
}

fn parse_orca_manifest(scene_path: &Path, bytes: &[u8]) -> Result<V1SceneFile, String> {
    serde_json::from_slice(bytes).map_err(|e| format!("Invalid scene JSON {}: {e}", scene_path.display()))
}

fn prepare_orca_scene(sample_rel: String, assets_dir: PathBuf, scene_path: PathBuf, checked_bytes: Option<&[u8]>) -> Result<PreparedOrcaScene, String> {
    let start = Instant::now();
    let scene_file = scene_path.file_name().and_then(|s| s.to_str()).ok_or_else(|| format!("Invalid scene filename: {}", scene_path.display()))?.to_owned();
    let parsed = match checked_bytes {
        Some(bytes) => parse_orca_manifest(&scene_path, bytes)?,
        None => read_orca_manifest(&scene_path)?,
    };
    Ok(PreparedOrcaScene { scene_path, scene_file, sample_rel, assets_dir, parsed, read_time: start.elapsed() })
}

pub(crate) fn load_prepared_mscene(project_root: &Path, prepared: PreparedOrcaScene, app: &mut App, renderer: &mut SceneRenderer) -> LoadedOrcaScene {
    let PreparedOrcaScene { scene_path, scene_file, sample_rel, assets_dir, parsed, read_time } = prepared;
    let t_total = Instant::now();
    // Unity-style root Library/Cache holds all cooked meshes, pre-baked texture mips, and HDRI pyramids.
    let cache_root = project_root.join("Library/Cache");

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
    let t_manifest_ms = (read_time + t_total.elapsed()).as_secs_f64() * 1000.0;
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
            && let Some(reused) = get_gpu_sample_reuse(&sample_rel, renderer.all_meshes().len(), first_custom_source)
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
                sample_rel,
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
    let mut total_tris = 0usize;
    let mut count = 0usize;
    let mut point_light_count = 0usize;
    let mut first_mesh_name: Option<String> = None;

    // Match Player even if the environment follows its meshes or the pack has moved.
    let environment = parsed.world.entities.iter().filter(|e| e.active).find_map(|e| e.components.env_light.as_ref());
    let environment_hdr = environment.filter(|env| !env.texture.trim().is_empty()).map_or(crate::scene_ops::EnvironmentHdr::Studio, |env| {
        let environment = me_project::LegacyEnvironment { texture: env.texture.clone(), hdr_tint: Some(env.tint()), ..Default::default() };
        crate::scene_ops::EnvironmentHdr::Legacy { asset_root: assets_dir.clone(), environment }
    });
    let hdr = environment.map_or(Ok(None), |env| prepare_legacy_environment_hdr(&cache_root, &assets_dir, env));
    let hdr_warning = match hdr {
        Ok(Some(blob)) => {
            renderer.upload_environment_hdr_f16(&blob);
            None
        }
        fallback => {
            renderer.reset_default_environment();
            fallback.err().map(|error| {
                let warning = format!("Legacy environment HDR failed, using the studio environment ({error})");
                tracing::warn!(scene = %scene_path.display(), %warning);
                warning
            })
        }
    };
    let (environment, fog_alpha) = me_scene::legacy_environment::scene_environment(environment);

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

        if let Some(camera) = ent.components.camera {
            app.world.spawn((SceneName(ent.name.clone()), camera, tr, WorldTransform::IDENTITY));
        }

        if let Some(light) = ent.components.dir_light {
            app.world.spawn((SceneName(ent.name.clone()), light, tr, WorldTransform::IDENTITY));
        }

        if let Some(ref pl) = ent.components.point_light {
            point_light_count += 1;
            app.world.spawn((
                SceneName(ent.name.clone()),
                PointLight {
                    color: [pl.color[0], pl.color[1], pl.color[2]],
                    intensity: pl.intensity,
                    range: pl.range,
                },
                tr,
                WorldTransform::IDENTITY,
            ));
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

            let material = mat.map(|m| m.parameters(default_white4())).unwrap_or_else(|| MeshRenderer {
                base_color: [1.0; 4], metallic: 0.08, roughness: 0.62, ..Default::default()
            });

            let short_name = ent.name.rsplit('/').next().unwrap_or(&ent.name).to_owned();
            if first_mesh_name.is_none() {
                first_mesh_name = Some(short_name.clone());
            }
            total_tris += mesh_tris.get(&mr.mesh).copied().unwrap_or(0);
            count += 1;

            app.world.spawn((
                SceneName(short_name),
                MeshRenderer {
                    mesh_id, albedo_tex, normal_tex, orm_tex, emissive_tex,
                    cast_shadows: if !mr.cast_shadows || material.transparent {
                        ShadowCastingMode::Off
                    } else if material.double_sided {
                        ShadowCastingMode::TwoSided
                    } else {
                        ShadowCastingMode::On
                    },
                    receive_shadows: mr.receive_shadows,
                    ..material
                },
                tr,
                WorldTransform::IDENTITY,
            ));
        }
    }

    app.tick(0.0);
    let (cam_pos, cam_rot, cam_fov) = app.world.get_resource::<ExtractedScene>()
        .and_then(|scene| scene.active_camera)
        .and_then(|entity| {
            let camera = app.world.get::<Camera3D>(entity)?;
            let tr = app.world.get::<LocalTransform>(entity)?;
            Some((Vec3::from_array(tr.translation), Quat::from_array(tr.rotation).normalize(), camera.fov_y_degrees))
        })
        .unwrap_or((Vec3::new(0.0, 2.0, 10.0), Quat::IDENTITY, 55.0));
    let t_spawn_ms = t_spawn.elapsed().as_secs_f64() * 1000.0;
    let load_ms = (read_time + t_total.elapsed()).as_secs_f64() * 1000.0;
    tracing::info!(
        target: "me_editor::load",
        "Loaded {} in {load_ms:.0}ms (manifest={t_manifest_ms:.0}ms, meshes={t_mesh_ms:.0}ms, textures={t_tex_ms:.0}ms, gpu={t_gpu_ms:.0}ms, spawn+hdr={t_spawn_ms:.0}ms)", scene_path.display()
    );

    LoadedOrcaScene {
        source_path: scene_path,
        title: if parsed.name.is_empty() { scene_file } else { parsed.name },
        count,
        total_tris,
        point_light_count,
        cam_pos,
        cam_rot,
        cam_fov,
        environment,
        fog_alpha,
        environment_hdr,
        hdr_warning,
        load_ms,
        first_mesh_name,
        assets_dir,
    }
}

pub(crate) fn prepare_legacy_environment_hdr(cache_root: &Path, asset_root: &Path, env: &me_project::LegacyEnvironment) -> Result<Option<Vec<u8>>, String> {
    let Some(hdr_path) = env.resolve_hdr_path(asset_root).map_err(|err| format!("'{}': {err}", env.texture.trim()))? else { return Ok(None); };
    let mode_tag = format!("hdr_v5_{:x?}", env.tint().map(f32::to_bits));
    load_or_prepare_hdr_f16(cache_root, &hdr_path, &mode_tag, |_, _, rgba| env.apply_hdr_tint(rgba))
        .map(Some).ok_or_else(|| format!("could not read or prepare '{}'", hdr_path.display()))
}

#[cfg(test)]
#[test]
fn legacy_directional_light_overrides_reach_editor_extraction() {
    let source = r#"{"DirectionalLight":{"color":[0.25,0.5,0.75,1],"intensity":4,"cast_shadows":false,"shadow_strength":0.96,"shadow_distance":130,"shadow_bias":0,"shadow_normal_bias":0.018}}"#;
    let components: V1Components = serde_json::from_str(source).unwrap();
    let mut app = App::new();
    app.world.insert_resource(ExtractedScene::default());
    app.world.spawn((components.dir_light.unwrap(), LocalTransform::IDENTITY, WorldTransform::IDENTITY));
    let mut schedule = me_ecs::Schedule::default();
    schedule.add_systems(me_render::extract_scene_system);
    schedule.run(&mut app.world);

    let light = app.world.resource::<ExtractedScene>().dir_light.unwrap();
    assert_eq!((light.color.to_array(), light.intensity, light.cast_shadows), ([0.25, 0.5, 0.75], 4.0, false));
    assert_eq!((light.shadow_strength, light.shadow_distance, light.shadow_bias, light.shadow_normal_bias), (Some(0.96), Some(130.0), Some(0.0), Some(0.018)));
}

#[cfg(test)]
#[test]
fn explicit_orca_manifest_does_not_fall_back_to_the_scenes_directory() {
    let fixture = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let requested = fixture.path().join("Main.mscene");
    let nested = fixture.path().join("scenes/Main.mscene");
    std::fs::create_dir(nested.parent().unwrap()).unwrap();
    std::fs::write(&nested, r#"{"name":"Nested","world":{"entities":[]}}"#).unwrap();

    let Err(missing) = read_orca_manifest(&requested) else { panic!("missing root scene opened the nested scene") };
    assert_eq!(missing, format!("Scene manifest not found: {}", requested.display()));
    std::fs::write(&requested, b"invalid JSON").unwrap();
    let Err(corrupt) = read_orca_manifest(&requested) else { panic!("corrupt root scene opened the nested scene") };
    assert!(corrupt.starts_with(&format!("Invalid scene JSON {}:", requested.display())));
    std::fs::write(&requested, r#"{"name":"Root","world":{"entities":[]}}"#).unwrap();
    assert_eq!(read_orca_manifest(&requested).unwrap().name, "Root");
    assert_eq!(read_orca_manifest(&nested).unwrap().name, "Nested");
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
