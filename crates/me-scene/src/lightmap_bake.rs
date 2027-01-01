//! World-level lightmap baking, `MELM01` sidecar persistence, and GPU runtime mesh binding.

use crate::record_keys::record_id;
use crate::{SceneActive, SceneStatic};
use me_base::{CookedVertex, Vec3};
use me_ecs::{Component, Entity, ParentEntity, World, WorldTransform};
use me_render::{
    BakeLightInput, BakeLightKind, BakeMeshInput, BakeProgress, BakeSceneInput, BakeSkyInput,
    BakedLightmap3D, BakedLightmapAtlas, DirectionalLight, LightmapBakeMode, LightmapBakeSettings,
    MeshRenderer, PointLight, SceneEnvironment, SceneRenderer, SpotLight, Terrain3D,
    bake_scene_lightmaps, builtin_meshes, decode_melm01, encode_melm01,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Runtime-only mapping between an entity's authored mesh ID and its UV2 lightmapped mesh slot.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BakedLightmapRuntimeMesh3D {
    pub original_mesh_id: u32,
    pub lightmapped_mesh_id: u32,
}

/// Returns the `.lightmaps.melm` sidecar path associated with a scene file path.
pub fn lightmap_sidecar_path(scene_path: &Path) -> PathBuf {
    let file_name = scene_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("scene");
    let stem = file_name
        .strip_suffix(".mscene.ron")
        .or_else(|| file_name.strip_suffix(".mscene.bin"))
        .or_else(|| {
            scene_path
                .file_stem()
                .and_then(|s| s.to_str())
        })
        .unwrap_or("scene");
    let sidecar_name = format!("{stem}.lightmaps.melm");
    match scene_path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(sidecar_name),
        _ => PathBuf::from(sidecar_name),
    }
}

/// Returns exact CPU geometry for built-in primitive mesh slots `0..=5`.
pub fn builtin_mesh_vertices(mesh_id: u32) -> Option<(Vec<CookedVertex>, Vec<u32>)> {
    if mesh_id >= 6 {
        return None;
    }
    let meshes = builtin_meshes();
    let (_, cooked) = &meshes[mesh_id as usize];
    Some((cooked.vertices.clone(), cooked.indices.clone()))
}

fn resolve_mesh_geometry(
    mesh_id: u32,
    custom_mesh_provider: &dyn Fn(u32) -> Option<(Vec<CookedVertex>, Vec<u32>)>,
) -> Option<(Vec<CookedVertex>, Vec<u32>)> {
    builtin_mesh_vertices(mesh_id).or_else(|| custom_mesh_provider(mesh_id))
}

fn build_terrain_occluder(
    stable_id: u64,
    terrain: &Terrain3D,
    world_matrix: me_base::Mat4,
) -> BakeMeshInput {
    let grid = terrain.resolution.clamp(9, 65);
    let denom = (grid - 1).max(1) as f32;
    let count = (grid * grid) as usize;
    let mut positions = Vec::with_capacity(count);
    let mut normals = Vec::with_capacity(count);
    for iz in 0..grid {
        let v = iz as f32 / denom;
        let lz = (v - 0.5) * terrain.size_z;
        for ix in 0..grid {
            let u = ix as f32 / denom;
            let lx = (u - 0.5) * terrain.size_x;
            let h = terrain.sample_height_local(lx, lz);
            let n = terrain.sample_normal_local(lx, lz);
            positions.push([lx, h, lz]);
            normals.push(if n.length_squared() > 1e-6 {
                n.to_array()
            } else {
                [0.0, 1.0, 0.0]
            });
        }
    }
    let mut indices = Vec::with_capacity(((grid - 1) * (grid - 1) * 6) as usize);
    for iz in 0..(grid - 1) {
        for ix in 0..(grid - 1) {
            let i0 = iz * grid + ix;
            let i1 = i0 + 1;
            let i2 = i0 + grid;
            let i3 = i2 + 1;
            indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
        }
    }
    BakeMeshInput {
        stable_id,
        positions,
        normals,
        indices,
        world_matrix,
        albedo: terrain.layers[0].albedo_color,
        emissive: [0.0; 3],
        double_sided: false,
        receive_lightmap: false,
    }
}

fn is_entity_active(world: &World, mut entity: Entity) -> bool {
    for _ in 0..64 {
        if world.get::<SceneActive>(entity).is_some_and(|a| !a.0) {
            return false;
        }
        let Some(parent) = world.get::<ParentEntity>(entity) else {
            return true;
        };
        if !world.entities().contains(parent.0) {
            return true;
        }
        entity = parent.0;
    }
    false
}

/// Collects static meshes, active terrains (as occluders), lights, and sky settings for baking.
pub fn build_bake_scene_input(
    world: &mut World,
    env: &SceneEnvironment,
    custom_mesh_provider: &dyn Fn(u32) -> Option<(Vec<CookedVertex>, Vec<u32>)>,
) -> BakeSceneInput {
    let mut meshes = Vec::new();
    let mut lights = Vec::new();
    let mut main_sun_dir = DirectionalLight::default_direction();
    let mut has_main_sun = false;

    // Collect static MeshRenderer receivers.
    let static_entities: Vec<(Entity, u64, u32, me_base::Mat4, [f32; 3], [f32; 3], bool)> = {
        let mut q = world.query::<(
            Entity,
            &MeshRenderer,
            &WorldTransform,
            Option<&SceneActive>,
            Option<&SceneStatic>,
            Option<&BakedLightmapRuntimeMesh3D>,
        )>();
        let mut out = Vec::new();
        for (entity, mr, wt, active, is_static, rt) in q.iter(world) {
            if !mr.enabled
                || active.is_some_and(|a| !a.0)
                || !is_static.is_some_and(|s| s.0)
                || !is_entity_active(world, entity)
            {
                continue;
            }
            let orig_id = rt.map_or(mr.mesh_id, |r| r.original_mesh_id);
            let stable_id = record_id(world, entity);
            let albedo = [mr.base_color[0], mr.base_color[1], mr.base_color[2]];
            out.push((
                entity,
                stable_id,
                orig_id,
                wt.to_mat4(),
                albedo,
                mr.emissive,
                mr.double_sided,
            ));
        }
        out
    };

    for (_entity, stable_id, orig_id, world_matrix, albedo, emissive, double_sided) in
        static_entities
    {
        let Some((verts, indices)) = resolve_mesh_geometry(orig_id, custom_mesh_provider) else {
            continue;
        };
        if verts.is_empty() || indices.is_empty() {
            continue;
        }
        let positions = verts.iter().map(|v| v.position).collect();
        let normals = verts.iter().map(|v| v.normal).collect();
        meshes.push(BakeMeshInput {
            stable_id,
            positions,
            normals,
            indices,
            world_matrix,
            albedo,
            emissive,
            double_sided,
            receive_lightmap: true,
        });
    }

    // Collect active terrains as static shadow/bounce occluders (do not receive lightmaps).
    {
        let mut q_terrains = world.query::<(
            Entity,
            &Terrain3D,
            &WorldTransform,
            Option<&SceneActive>,
        )>();
        let collected: Vec<(u64, Terrain3D, me_base::Mat4)> = q_terrains
            .iter(world)
            .filter(|(e, t, _, active)| {
                t.enabled && active.is_none_or(|a| a.0) && is_entity_active(world, *e)
            })
            .map(|(e, t, wt, _)| (record_id(world, e), t.clone(), wt.to_mat4()))
            .collect();
        for (stable_id, terrain, world_matrix) in collected {
            meshes.push(build_terrain_occluder(stable_id, &terrain, world_matrix));
        }
    }

    // Collect active directional lights.
    {
        let mut q_dir = world.query::<(Entity, &DirectionalLight, &WorldTransform, Option<&SceneActive>)>();
        for (entity, light, wt, active) in q_dir.iter(world) {
            if active.is_some_and(|a| !a.0) || !is_entity_active(world, entity) {
                continue;
            }
            let axis = -wt.to_mat4().z_axis.truncate();
            let dir = if axis.is_finite() && axis.length_squared() > 1e-8 {
                axis.normalize()
            } else {
                DirectionalLight::default_direction()
            };
            if !has_main_sun {
                main_sun_dir = dir;
                has_main_sun = true;
            }
            lights.push(BakeLightInput {
                kind: BakeLightKind::Directional {
                    direction: dir.to_array(),
                },
                color: light.color,
                intensity: light.intensity,
                cast_shadows: light.cast_shadows,
            });
        }
    }

    // Collect active point lights.
    {
        let mut q_pt = world.query::<(Entity, &PointLight, &WorldTransform, Option<&SceneActive>)>();
        for (entity, light, wt, active) in q_pt.iter(world) {
            if active.is_some_and(|a| !a.0) || !is_entity_active(world, entity) {
                continue;
            }
            lights.push(BakeLightInput {
                kind: BakeLightKind::Point {
                    position: wt.translation().to_array(),
                    range: light.range,
                },
                color: light.color,
                intensity: light.intensity,
                cast_shadows: true,
            });
        }
    }

    // Collect active spot lights.
    {
        let mut q_spot = world.query::<(Entity, &SpotLight, &WorldTransform, Option<&SceneActive>)>();
        for (entity, light, wt, active) in q_spot.iter(world) {
            if !light.enabled || active.is_some_and(|a| !a.0) || !is_entity_active(world, entity) {
                continue;
            }
            let axis = -wt.to_mat4().z_axis.truncate();
            let dir = if axis.is_finite() && axis.length_squared() > 1e-8 {
                axis.normalize()
            } else {
                Vec3::NEG_Z
            };
            let outer_deg = light.outer_angle_deg.clamp(1.0, 179.0);
            let inner_deg = light.inner_angle_deg.clamp(0.0, outer_deg);
            lights.push(BakeLightInput {
                kind: BakeLightKind::Spot {
                    position: wt.translation().to_array(),
                    direction: dir.to_array(),
                    range: light.range,
                    inner_cos: (inner_deg * 0.5).to_radians().cos(),
                    outer_cos: (outer_deg * 0.5).to_radians().cos(),
                },
                color: light.color,
                intensity: light.intensity,
                cast_shadows: light.cast_shadows,
            });
        }
    }

    let sky = BakeSkyInput {
        ambient_color: [0.58, 0.72, 0.86],
        ambient_intensity: env.ambient_intensity.max(0.0),
        procedural: env.procedural_sky.enabled.then_some(env.procedural_sky),
        sun_direction: main_sun_dir.to_array(),
    };

    BakeSceneInput {
        meshes,
        lights,
        sky,
    }
}

/// Builds bake input from `world` and runs `me_render::bake_scene_lightmaps`.
pub fn bake_world_lightmaps(
    world: &mut World,
    env: &SceneEnvironment,
    settings: &LightmapBakeSettings,
    progress: Option<&BakeProgress>,
    custom_mesh_provider: &dyn Fn(u32) -> Option<(Vec<CookedVertex>, Vec<u32>)>,
) -> Result<BakedLightmapAtlas, String> {
    let input = build_bake_scene_input(world, env, custom_mesh_provider);
    bake_scene_lightmaps(&input, settings, progress)
}

/// Encodes `atlas` as `MELM01` and writes it atomically to the scene's sidecar path.
pub fn save_lightmap_sidecar(
    scene_path: &Path,
    atlas: &BakedLightmapAtlas,
) -> Result<PathBuf, String> {
    let path = lightmap_sidecar_path(scene_path);
    let bytes = encode_melm01(atlas)?;
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create lightmap directory: {err}"))?;
    }
    static TMP_SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_name = format!(
        ".{}.tmp-{}-{seq}",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("lightmaps.melm"),
        std::process::id()
    );
    let tmp_path = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(tmp_name),
        _ => PathBuf::from(tmp_name),
    };
    if let Err(err) = std::fs::write(&tmp_path, &bytes) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("failed to write temporary lightmap sidecar: {err}"));
    }
    if let Err(err) = std::fs::rename(&tmp_path, &path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("failed to finalize lightmap sidecar: {err}"));
    }
    Ok(path)
}

/// Loads and validates a scene's `MELM01` lightmap sidecar if it exists.
pub fn load_lightmap_sidecar(scene_path: &Path) -> Result<Option<BakedLightmapAtlas>, String> {
    let path = lightmap_sidecar_path(scene_path);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(format!("failed to read lightmap sidecar: {err}")),
    };
    decode_melm01(&bytes).map(Some)
}

/// Removes a scene's `MELM01` lightmap sidecar if present.
pub fn clear_lightmap_sidecar(scene_path: &Path) -> Result<(), String> {
    let path = lightmap_sidecar_path(scene_path);
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("failed to remove lightmap sidecar: {err}")),
    }
}

/// Uploads a baked atlas to `renderer` and binds remapped UV2 lightmapped meshes in `world`.
pub fn apply_baked_lightmap_atlas(
    world: &mut World,
    renderer: &mut SceneRenderer,
    atlas: &BakedLightmapAtlas,
    custom_mesh_provider: &dyn Fn(u32) -> Option<(Vec<CookedVertex>, Vec<u32>)>,
) -> usize {
    clear_baked_lightmaps_from_world(world, renderer);
    renderer.upload_lightmap_atlas(atlas.resolution, &atlas.slices_rgba16f);

    let mut by_stable: HashMap<u64, Entity> = HashMap::new();
    let entities: Vec<Entity> = world.query::<Entity>().iter(world).collect();
    for entity in entities {
        if crate::format::authored_scene_entity(world, entity) {
            by_stable.insert(record_id(world, entity), entity);
        }
    }

    let mode = match atlas.mode {
        LightmapBakeMode::IndirectOnly => 0,
        LightmapBakeMode::FullBaked => 1,
    };

    let mut applied = 0usize;
    for entry in &atlas.entities {
        let Some(&entity) = by_stable.get(&entry.stable_id) else {
            continue;
        };
        let Some(mr) = world.get::<MeshRenderer>(entity).copied() else {
            continue;
        };
        let orig_id = world
            .get::<BakedLightmapRuntimeMesh3D>(entity)
            .map_or(mr.mesh_id, |rt| rt.original_mesh_id);
        let Some((src_verts, _)) = resolve_mesh_geometry(orig_id, custom_mesh_provider) else {
            continue;
        };
        if entry.remap_source_vertices.len() != entry.uv2.len() {
            continue;
        }
        let mut remapped = Vec::with_capacity(entry.remap_source_vertices.len());
        let mut valid = true;
        for &src_idx in &entry.remap_source_vertices {
            let Some(&v) = src_verts.get(src_idx as usize) else {
                valid = false;
                break;
            };
            remapped.push(v);
        }
        if !valid {
            continue;
        }
        let Some(lm_mesh_id) = renderer.upload_lightmapped_mesh(&remapped, &entry.uv2, &entry.indices)
        else {
            continue;
        };
        if let Ok(mut em) = world.get_entity_mut(entity) {
            if let Some(mut live_mr) = em.get_mut::<MeshRenderer>() {
                live_mr.mesh_id = lm_mesh_id;
            }
            em.insert(BakedLightmapRuntimeMesh3D {
                original_mesh_id: orig_id,
                lightmapped_mesh_id: lm_mesh_id,
            });
            em.insert(BakedLightmap3D {
                enabled: true,
                slice: entry.slice,
                uv_scale: [entry.uv_scale_offset[0], entry.uv_scale_offset[1]],
                uv_offset: [entry.uv_scale_offset[2], entry.uv_scale_offset[3]],
                intensity: 1.0,
                mode,
            });
            applied += 1;
        }
    }
    applied
}

/// Clears the GPU lightmap atlas and restores original mesh IDs on all lightmapped entities.
pub fn clear_baked_lightmaps_from_world(world: &mut World, renderer: &mut SceneRenderer) {
    renderer.clear_lightmap_atlas();
    clear_baked_lightmap_components(world);
}

pub(crate) fn clear_baked_lightmap_components(world: &mut World) {
    let runtime_entries: Vec<(Entity, u32)> = {
        let mut q = world.query::<(Entity, &BakedLightmapRuntimeMesh3D)>();
        q.iter(world).map(|(e, rt)| (e, rt.original_mesh_id)).collect()
    };
    for (entity, orig_id) in runtime_entries {
        if let Ok(mut em) = world.get_entity_mut(entity) {
            if let Some(mut mr) = em.get_mut::<MeshRenderer>() {
                mr.mesh_id = orig_id;
            }
            em.remove::<BakedLightmapRuntimeMesh3D>();
        }
    }

    let lm_entities: Vec<Entity> = world
        .query_filtered::<Entity, me_ecs::With<BakedLightmap3D>>()
        .iter(world)
        .collect();
    for entity in lm_entities {
        if let Ok(mut em) = world.get_entity_mut(entity) {
            em.remove::<BakedLightmap3D>();
        }
    }
}
