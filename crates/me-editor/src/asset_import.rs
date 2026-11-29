//! Real disk GLB & AAA NVIDIA ORCA (UE4 Sun Temple / Amazon Lumberyard Bistro) 1:1 PBR scene
//! importing directly into the live `me-editor` World with multi-core parallel decoding.

use me_app::App;
use me_asset::{cook_gltf_mesh, CookCache, CookKey, CookedMesh};
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform, WorldTransform};
use me_render::{
    Camera3D, DirectionalLight, MeshRenderer, PointLight, SceneRenderer, ShadowCastingMode,
};
use me_scene::{SceneName, SceneTag};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub struct LoadedOrcaScene {
    pub title: String,
    pub count: usize,
    pub total_tris: usize,
    pub point_light_count: usize,
    pub is_night: bool,
    pub cam_pos: Vec3,
    pub cam_rot: Quat,
    pub cam_fov: f32,
    pub ambient_intensity: f32,
    pub ibl_intensity: f32,
    pub exposure_ev: f32,
    pub bloom_intensity: f32,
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
    project_root: &Path,
    path: &Path,
    app: &mut App,
    renderer: &mut SceneRenderer,
) -> Result<(Entity, String, usize), String> {
    let cache = CookCache::new(project_root.join(".mengine/cache"), 4 * 1024 * 1024 * 1024)
        .map_err(|e| e.to_string())?;
    let raw = std::fs::read(path).map_err(|e| e.to_string())?;
    let key = CookKey::compute(&raw, &[], b"gltf_mesh_v3");
    let mesh = cook_gltf_mesh(&cache, key, path).map_err(|e| e.to_string())?;
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("ImportedMesh")
        .to_string();
    let rel = path.strip_prefix(project_root).unwrap_or(path).to_string_lossy().replace('\\', "/");
    let mesh_id = renderer
        .upload_named_mesh(name.clone(), Some(rel), &mesh)
        .ok_or_else(|| "MegaBuffer full".to_string())?;
    let tris = mesh.indices.len() / 3;
    let e = app
        .world
        .spawn((
            SceneName(name.clone()),
            SceneTag("ImportedGLB".into()),
            MeshRenderer {
                mesh_id,
                base_color: [0.85, 0.82, 0.78, 1.0],
                metallic: 0.1,
                roughness: 0.55,
                ..Default::default()
            },
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
        ))
        .id();
    app.tick(0.0);
    Ok((e, name, tris))
}

pub fn load_suntemple_scene(
    project_root: &Path,
    app: &mut App,
    renderer: &mut SceneRenderer,
) -> Result<LoadedOrcaScene, String> {
    load_orca_mscene(project_root, "samples-v2/orca-suntemple", "Main.mscene", app, renderer)
}

pub fn load_suntemple_exterior_scene(
    project_root: &Path,
    app: &mut App,
    renderer: &mut SceneRenderer,
) -> Result<LoadedOrcaScene, String> {
    load_orca_mscene(project_root, "samples-v2/orca-suntemple", "Exterior.mscene", app, renderer)
}

pub fn load_bistro_day_scene(
    project_root: &Path,
    app: &mut App,
    renderer: &mut SceneRenderer,
) -> Result<LoadedOrcaScene, String> {
    load_orca_mscene(project_root, "samples-v2/orca-bistro", "Main.mscene", app, renderer)
}

pub fn load_bistro_night_scene(
    project_root: &Path,
    app: &mut App,
    renderer: &mut SceneRenderer,
) -> Result<LoadedOrcaScene, String> {
    load_orca_mscene(project_root, "samples-v2/orca-bistro", "Night.mscene", app, renderer)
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

fn decode_rgba_file(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let img = image::open(path).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some((w, h, rgba.into_raw()))
}

fn decode_hdr_rgba32f(path: &Path) -> Option<(u32, u32, Vec<f32>)> {
    let img = image::open(path).ok()?;
    let rgb = img.into_rgb32f();
    let (w, h) = rgb.dimensions();
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for px in rgb.pixels() {
        out.push(px[0]);
        out.push(px[1]);
        out.push(px[2]);
        out.push(1.0);
    }
    Some((w, h, out))
}

fn load_orca_mscene(
    project_root: &Path,
    sample_rel: &str,
    scene_file: &str,
    app: &mut App,
    renderer: &mut SceneRenderer,
) -> Result<LoadedOrcaScene, String> {
    let sample_root = project_root.join(sample_rel);
    let assets_dir = sample_root.join("assets");
    let scene_path = assets_dir.join("scenes").join(scene_file);
    if !scene_path.is_file() {
        return Err(format!("Scene manifest not found: {}", scene_path.display()));
    }
    let scene_text = std::fs::read_to_string(&scene_path)
        .map_err(|e| format!("Failed reading {}: {e}", scene_path.display()))?;
    let parsed: V1SceneFile = serde_json::from_str(&scene_text)
        .map_err(|e| format!("Invalid scene JSON {}: {e}", scene_path.display()))?;

    let cache = CookCache::new(sample_root.join(".mengine/cache"), 4 * 1024 * 1024 * 1024)
        .map_err(|e| e.to_string())?;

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

    let workers = std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 12))
        .unwrap_or(4);

    // 2. Parallel-cook GLB meshes across CPU cores with real UV-derivative tangents (v3).
    let cooked_meshes: Vec<(String, PathBuf, CookedMesh)> = parallel_map(&unique_meshes, workers, |(k, p)| {
        let raw = std::fs::read(p).ok()?;
        let ck = CookKey::compute(&raw, &[], b"gltf_mesh_v3");
        let mesh = cook_gltf_mesh(&cache, ck, p).ok()?;
        Some((k.clone(), p.clone(), mesh))
    });

    // 3. Parallel-decode all unique Albedo, Normal, ORM, and Emissive textures.
    let decoded_albedos = parallel_map(&unique_albedos, workers, |(k, p)| {
        decode_rgba_file(p).map(|img| (k.clone(), img))
    });
    let decoded_normals = parallel_map(&unique_normals, workers, |(k, p)| {
        decode_rgba_file(p).map(|img| (k.clone(), img))
    });
    let decoded_orms = parallel_map(&unique_orms, workers, |(k, p)| {
        decode_rgba_file(p).map(|img| (k.clone(), img))
    });
    let decoded_emissives = parallel_map(&unique_emissives, workers, |(k, p)| {
        decode_rgba_file(p).map(|img| (k.clone(), img))
    });

    // 4. Reset GPU custom caches & size texture arrays specifically for this scene (native 1024px!).
    renderer.clear_custom_assets();
    renderer.configure_textures_for_scene(
        decoded_albedos.len() as u32,
        decoded_normals.len() as u32,
        decoded_orms.len() as u32,
        decoded_emissives.len() as u32,
    );
    let existing: Vec<Entity> = app
        .world
        .query_filtered::<Entity, me_ecs::With<LocalTransform>>()
        .iter(&app.world)
        .collect();
    for e in existing {
        let _ = app.world.despawn(e);
    }

    // 5. Upload cooked meshes and deduplicated textures to GPU.
    let mut mesh_ids: HashMap<String, u32> = HashMap::new();
    let mut mesh_tris: HashMap<String, usize> = HashMap::new();
    for (k, p, mesh) in &cooked_meshes {
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("Mesh").to_owned();
        let rel = p.strip_prefix(project_root).unwrap_or(p).to_string_lossy().replace('\\', "/");
        if let Some(id) = renderer.upload_named_mesh(stem, Some(rel), mesh) {
            mesh_ids.insert(k.clone(), id);
            mesh_tris.insert(k.clone(), mesh.indices.len() / 3);
        }
    }

    let mut albedo_layers: HashMap<String, u32> = HashMap::new();
    for (k, (w, h, rgba)) in decoded_albedos {
        albedo_layers.insert(k, renderer.upload_albedo_rgba(w, h, &rgba));
    }
    let mut normal_layers: HashMap<String, u32> = HashMap::new();
    for (k, (w, h, rgba)) in decoded_normals {
        normal_layers.insert(k, renderer.upload_normal_rgba(w, h, &rgba));
    }
    let mut orm_layers: HashMap<String, u32> = HashMap::new();
    for (k, (w, h, rgba)) in decoded_orms {
        orm_layers.insert(k, renderer.upload_orm_rgba(w, h, &rgba));
    }
    let mut emissive_layers: HashMap<String, u32> = HashMap::new();
    for (k, (w, h, rgba)) in decoded_emissives {
        emissive_layers.insert(k, renderer.upload_emissive_rgba(w, h, &rgba));
    }

    // 6. Spawn camera, sun, HDRI environment, point lights, and PBR mesh entities.
    let mut cam_pos = Vec3::new(0.0, 2.0, 10.0);
    let mut cam_rot = Quat::IDENTITY;
    let mut cam_fov = 55.0f32;
    let mut ambient_intensity = 0.35f32;
    let mut ibl_intensity = 1.0f32;
    let mut exposure_ev = 0.0f32;
    let mut bloom_intensity = 0.22f32;
    let mut uploaded_hdr = false;
    let mut total_tris = 0usize;
    let mut count = 0usize;
    let mut point_light_count = 0usize;
    let mut first_mesh_name: Option<String> = None;

    let is_night = scene_file.eq_ignore_ascii_case("Night.mscene");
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
                },
                tr,
                WorldTransform::IDENTITY,
            ));
        }

        if let Some(ref dl) = ent.components.dir_light {
            let intensity = if is_night {
                dl.intensity * 0.65
            } else if is_bistro_day {
                dl.intensity * 0.92
            } else {
                dl.intensity * 0.72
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
                0.68
            } else if is_bistro_day {
                1.25
            } else {
                1.05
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
            if let Some(hdr_path) = resolve_asset_rel(&assets_dir, &env.texture)
                && let Some((w, h, mut rgba32f)) = decode_hdr_rgba32f(&hdr_path)
            {
                if is_night {
                    for px in rgba32f.chunks_exact_mut(4) {
                        px[0] *= 0.025;
                        px[1] *= 0.042;
                        px[2] *= 0.11;
                    }
                } else if is_suntemple_interior {
                    // Simulate UE4 indoor rotunda reflection capture: replace muddy outdoor
                    // ground hemisphere with warm travertine temple bounce and warm up blue zenith
                    // so polished silver/gold reflects clean temple light instead of blue/brown dirt.
                    let wu = w as usize;
                    let hu = h as usize;
                    for y in 0..hu {
                        let v = (y as f32 + 0.5) / hu as f32; // 0 = zenith, 0.5 = horizon, 1.0 = nadir
                        for x in 0..wu {
                            let i = (y * wu + x) * 4;
                            let r = rgba32f[i];
                            let g = rgba32f[i + 1];
                            let b = rgba32f[i + 2];
                            let luma = (0.2126 * r + 0.7152 * g + 0.0722 * b).clamp(0.0, 12.0);
                            if v > 0.46 {
                                let t = ((v - 0.46) / 0.16).clamp(0.0, 1.0);
                                let floor_bounce = [0.68, 0.58, 0.46];
                                rgba32f[i] = r * (1.0 - t) + floor_bounce[0] * t;
                                rgba32f[i + 1] = g * (1.0 - t) + floor_bounce[1] * t;
                                rgba32f[i + 2] = b * (1.0 - t) + floor_bounce[2] * t;
                            } else {
                                // Desaturate harsh outdoor cyan-blue into warm Mediterranean sunlight
                                let warm = [luma * 1.06, luma * 1.00, luma * 0.90];
                                rgba32f[i] = r * 0.45 + warm[0] * 0.55;
                                rgba32f[i + 1] = g * 0.45 + warm[1] * 0.55;
                                rgba32f[i + 2] = b * 0.45 + warm[2] * 0.55;
                            }
                        }
                    }
                } else if is_bistro_day {
                    // Warm up Parisian afternoon lower-hemisphere bounce so shadowed walls stay rich & warm
                    let wu = w as usize;
                    let hu = h as usize;
                    for y in (hu / 2)..hu {
                        let t = ((y as f32 / hu as f32 - 0.5) * 2.5).clamp(0.0, 1.0);
                        for x in 0..wu {
                            let i = (y * wu + x) * 4;
                            rgba32f[i] = rgba32f[i] * (1.0 - t * 0.5) + 0.52 * (t * 0.5);
                            rgba32f[i + 1] = rgba32f[i + 1] * (1.0 - t * 0.5) + 0.46 * (t * 0.5);
                            rgba32f[i + 2] = rgba32f[i + 2] * (1.0 - t * 0.5) + 0.38 * (t * 0.5);
                        }
                    }
                }
                renderer.upload_environment_hdr_rgba32f(w, h, &rgba32f);
                uploaded_hdr = true;
            }
            ambient_intensity = if is_night {
                0.09
            } else if is_bistro_day {
                0.56
            } else if is_suntemple_interior {
                0.24
            } else {
                (env.diffuse_intensity * 1.85).clamp(0.18, 1.2)
            };
            ibl_intensity = if is_night {
                0.22
            } else if is_bistro_day {
                1.15
            } else if is_suntemple_interior {
                1.18
            } else {
                (env.specular_intensity * 1.55).clamp(0.55, 2.2)
            };
            exposure_ev = if is_bistro_day {
                0.05
            } else if is_night {
                0.08
            } else {
                env.exposure
            };
            bloom_intensity = if is_night {
                0.52
            } else if is_bistro_day {
                0.45
            } else {
                0.22
            };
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
                    let em_mul = if is_night { m.emissive_strength * 1.35 } else { m.emissive_strength };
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

    Ok(LoadedOrcaScene {
        title: if parsed.name.is_empty() {
            scene_file.to_owned()
        } else {
            parsed.name
        },
        count,
        total_tris,
        point_light_count,
        is_night,
        cam_pos,
        cam_rot,
        cam_fov,
        ambient_intensity,
        ibl_intensity,
        exposure_ev,
        bloom_intensity,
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
