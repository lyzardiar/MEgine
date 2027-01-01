//! Wave 11 standalone player integration: Terrain3D heightfield collider sync
//! and baked multi-bounce GI lightmap sidecar loading.

use me_base::CookedVertex;
use me_ecs::World;
use me_render::{MeshRenderer, SceneRenderer, SkinnedMesh3D};
use me_scene::lightmap_bake::{apply_baked_lightmap_atlas, builtin_mesh_vertices, load_lightmap_sidecar};
use me_scene::skinning_3d::{StaticMesh3D, UNRESOLVED_MESH, gltf_cook_cache};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Synchronize `Terrain3D` heightfield colliders into Rapier3D.
pub(crate) fn sync_terrain_colliders(world: &mut World) -> usize {
    me_scene::terrain_runtime::sync_terrain_colliders(world)
}

/// ECS system wrapper scheduled before physics so terrain colliders stay fresh.
pub(crate) fn terrain_collider_sync_system(world: &mut World) {
    let _ = me_scene::terrain_runtime::sync_terrain_colliders(world);
}

/// Resolve the currently loaded scene file path on disk (runtime switch target or initial scene).
pub(crate) fn active_scene_path(world: &World, project: &Path) -> Option<PathBuf> {
    let runtime = world
        .get_resource::<me_script::SceneSwitchQueue>()
        .filter(|queue| !queue.current.path.is_empty())
        .map(|queue| project.join(&queue.current.path));
    let scene = runtime.or_else(|| {
        world
            .get_resource::<crate::presentation::InitialReflectionProbeScene>()
            .map(|scene| scene.0.clone())
    });
    scene.filter(|path| {
        path.file_name().is_some_and(|name| {
            let name = name.to_string_lossy();
            name.ends_with(".mscene.ron") || name.ends_with(".mscene.bin")
        })
    })
}

/// Sync terrain colliders and apply any adjacent baked GI lightmap sidecar after scene meshes upload.
pub(crate) fn on_scene_loaded(world: &mut World, renderer: &mut SceneRenderer, project: &Path) {
    renderer.clear_lightmap_atlas();
    let stale_rt: Vec<(me_ecs::Entity, u32)> = {
        let mut q = world.query::<(
            me_ecs::Entity,
            &me_scene::lightmap_bake::BakedLightmapRuntimeMesh3D,
        )>();
        q.iter(world).map(|(e, rt)| (e, rt.original_mesh_id)).collect()
    };
    for (entity, orig_id) in stale_rt {
        if let Ok(mut em) = world.get_entity_mut(entity) {
            if let Some(mut mr) = em.get_mut::<MeshRenderer>() {
                mr.mesh_id = orig_id;
            }
            em.remove::<me_scene::lightmap_bake::BakedLightmapRuntimeMesh3D>();
        }
    }
    sync_terrain_colliders(world);
    let Some(scene_path) = active_scene_path(world, project) else {
        return;
    };
    let atlas = match load_lightmap_sidecar(&scene_path) {
        Ok(Some(atlas)) => atlas,
        Ok(None) => return,
        Err(err) => {
            tracing::warn!(path = %scene_path.display(), %err, "Failed to load baked GI lightmap sidecar");
            return;
        }
    };
    let custom_meshes = collect_loaded_custom_meshes(world, project);
    let applied = apply_baked_lightmap_atlas(world, renderer, &atlas, &|mesh_id| {
        custom_meshes
            .get(&mesh_id)
            .cloned()
            .or_else(|| builtin_mesh_vertices(mesh_id))
    });
    tracing::info!(
        path = %scene_path.display(),
        applied,
        slices = atlas.slices_rgba16f.len(),
        "Applied baked GI lightmap sidecar"
    );
}

fn collect_loaded_custom_meshes(
    world: &mut World,
    project: &Path,
) -> HashMap<u32, (Vec<CookedVertex>, Vec<u32>)> {
    let mut custom_meshes: HashMap<u32, (Vec<CookedVertex>, Vec<u32>)> = HashMap::new();
    let builtin_count = me_render::builtin_meshes().len() as u32;
    let targets: Vec<_> = world
        .query::<(&MeshRenderer, Option<&StaticMesh3D>, Option<&SkinnedMesh3D>)>()
        .iter(world)
        .filter_map(|(mr, static_mesh, skinned)| {
            if mr.mesh_id == UNRESOLVED_MESH || mr.mesh_id < builtin_count {
                return None;
            }
            if let Some(sm) = static_mesh {
                Some((mr.mesh_id, sm.model_guid, sm.model_path.clone(), 0u32))
            } else {
                skinned.map(|sk| (mr.mesh_id, sk.model_guid, sk.model_path.clone(), sk.skin_index))
            }
        })
        .collect();
    if targets.is_empty() {
        return custom_meshes;
    }

    let model_index = match me_asset::ModelAssetIndex::scan(project) {
        Ok(index) => index,
        Err(err) => {
            tracing::warn!(%err, "Failed to scan model assets for lightmap sidecar loading");
            return custom_meshes;
        }
    };
    let cache = match gltf_cook_cache(&project.join("Library/Cache")) {
        Ok(cache) => cache,
        Err(err) => {
            tracing::warn!(%err, "Failed to open glTF cook cache for lightmap sidecar loading");
            return custom_meshes;
        }
    };

    let mut cooked_cache: HashMap<(PathBuf, u32), (Vec<CookedVertex>, Vec<u32>)> = HashMap::new();
    for (mesh_id, guid, model_path, skin_index) in targets {
        if custom_meshes.contains_key(&mesh_id) {
            continue;
        }
        let source = match model_index.resolve(guid, &model_path) {
            Ok(source) => source,
            Err(err) => {
                tracing::warn!(model = %model_path, %err, "Skipping unresolved model while applying lightmap sidecar");
                continue;
            }
        };
        let key = (source.path.clone(), skin_index);
        if let Some(cached) = cooked_cache.get(&key) {
            custom_meshes.insert(mesh_id, cached.clone());
            continue;
        }
        match me_asset::gltf_skin::cached_cook_gltf_model(&cache, &source.path, skin_index) {
            Ok(cooked) => {
                let geom = (cooked.mesh.vertices, cooked.mesh.indices);
                cooked_cache.insert(key, geom.clone());
                custom_meshes.insert(mesh_id, geom);
            }
            Err(err) => {
                tracing::warn!(model = %model_path, %err, "Failed to load model geometry while applying lightmap sidecar");
            }
        }
    }
    custom_meshes
}
