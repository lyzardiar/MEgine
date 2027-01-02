//! Scene snapshot validation, restore, and prefab instantiation.

use super::{
    AnimationRuntime2D, EntityRecord, LocalTransform, MeshRenderer, PhysicsWorld2D, PhysicsWorld3D,
    PrefabAsset, PrefabOverride, SceneAsset, SceneFormatError, SceneName, Vec3, assign_document_ids,
    drag_drop, particle_record_errors, record_id, relative_joint_2d, reset_particle_simulation_2d,
    reset_particle_simulation_3d, reset_physics_2d, reset_physics_3d, set_physics_settings_2d,
    set_physics_settings_3d, spawn, spawn_prepared_records, spawn_records, tilemap,
};
use bevy_ecs::prelude::*;
use std::collections::HashMap;

/// Clear scene entities in `World` and restore from a `SceneAsset` snapshot.
pub fn restore_scene_snapshot(world: &mut World, scene: &SceneAsset) -> HashMap<u64, Entity> {
    try_restore_scene_snapshot(world, scene).unwrap_or_else(|err| {
        tracing::warn!(%err, "scene snapshot restore rejected");
        HashMap::new()
    })
}

pub(crate) fn validate_line_renderers(records: &[EntityRecord]) -> Result<(), SceneFormatError> {
    for record in records {
        if let Some(line) = &record.line_renderer_2d {
            line.validate().map_err(|reason| SceneFormatError::InvalidLineRenderer2D { entity: record.stable_id, name: record.name.clone(), reason })?;
        }
    }
    Ok(())
}

/// Check records before replacing the scene. Keep bad authored emitter values available for repair.
/// The particle simulation validates the same values and leaves those emitters inactive.
pub fn validate_scene_for_restore(scene: &SceneAsset) -> Result<(), SceneFormatError> {
    prepare_scene_records(scene).map(|_| ())
}

pub fn try_restore_scene_snapshot(world: &mut World, scene: &SceneAsset) -> Result<HashMap<u64, Entity>, SceneFormatError> {
    Ok(prepare_scene_restore(scene)?.restore(world))
}

/// A validated scene snapshot and its prepared tilemaps.
pub struct PreparedSceneRestore<'a> {
    scene: &'a SceneAsset,
    tilemaps: Vec<Option<me_ecs::tilemap::Tilemap>>,
}

impl PreparedSceneRestore<'_> {
    pub fn restore(self, world: &mut World) -> HashMap<u64, Entity> {
        restore_prepared_scene(world, self.scene, self.tilemaps)
    }
}

pub fn prepare_scene_restore(scene: &SceneAsset) -> Result<PreparedSceneRestore<'_>, SceneFormatError> {
    Ok(PreparedSceneRestore { scene, tilemaps: prepare_scene_records(scene)? })
}

pub(crate) fn restore_prepared_scene(world: &mut World, scene: &SceneAsset, tilemaps: Vec<Option<me_ecs::tilemap::Tilemap>>) -> HashMap<u64, Entity> {
    for err in scene.entities.iter().flat_map(particle_record_errors) {
        tracing::warn!(%err, "invalid particle emitter retained for repair");
    }
    me_audio::stop_all_scene_voices(world);
    if let Some(snapshot) = scene.audio_startup_snapshot {
        world.insert_resource(crate::SceneStartupSnapshot(snapshot));
    } else {
        world.remove_resource::<crate::SceneStartupSnapshot>();
    }
    AnimationRuntime2D::stop(world);
    reset_particle_simulation_2d(world);
    reset_particle_simulation_3d(world);
    crate::ai_runtime::clear_ai_runtime(world);
    crate::cloth_runtime::clear_cloth_softbody_runtime(world);
    crate::ragdoll_3d::clear_ragdoll_3d_runtime(world);
    crate::timeline_director::clear_timeline_path_cache(world);
    crate::net_runtime::clear_net_runtime(world);
    let existing: Vec<Entity> = world
        .query_filtered::<Entity, With<LocalTransform>>()
        .iter(world)
        .collect();
    for e in existing {
        world.despawn(e);
    }
    if world.contains_resource::<PhysicsWorld2D>() {
        reset_physics_2d(world, scene.physics_2d);
    } else {
        set_physics_settings_2d(world, scene.physics_2d);
        if let Some(mut time) = world.get_resource_mut::<me_app::Time>() {
            time.reset();
        }
    }
    if world.contains_resource::<PhysicsWorld3D>() {
        reset_physics_3d(world, scene.physics_3d);
    } else {
        set_physics_settings_3d(world, scene.physics_3d);
    }
    spawn_prepared_records(world, &scene.entities, scene.schema_version, None, None, None, None, tilemaps)
}

pub(crate) fn prepare_scene_records(scene: &SceneAsset) -> Result<Vec<Option<me_ecs::tilemap::Tilemap>>, SceneFormatError> {
    spawn::validate_record_ids(&scene.entities)?;
    validate_line_renderers(&scene.entities)?;
    super::legacy_animation::validate_timeline_curves(&scene.entities)?;
    tilemap::prepare_records(&scene.entities)
}

pub fn instantiate_prefab(
    world: &mut World,
    prefab: &PrefabAsset,
    root_offset: Vec3,
    overrides: &[PrefabOverride],
) -> Vec<Entity> {
    instantiate_prefab_with_map(world, prefab, root_offset, overrides).into_values().collect()
}

/// Instantiate a Prefab and retain the source stable ID for each spawned entity.
pub fn instantiate_prefab_with_map(world: &mut World, prefab: &PrefabAsset, root_offset: Vec3, overrides: &[PrefabOverride]) -> HashMap<u64, Entity> {
    let groups = match crate::particle_references::validate_prefab_closure(&prefab.entities).and_then(|_| crate::sprite_parts_2d::references::prefab_roots(&prefab.entities)) {
        Ok(groups) => groups,
        Err(err) => {
            tracing::warn!(%err, "prefab instantiation rejected");
            return HashMap::new();
        }
    };
    let mut canonical;
    let (records, document_ids) = if !groups.is_empty() || prefab.entities.iter().any(|record| record.relative_joint_2d.is_some()) {
        canonical = prefab.entities.clone();
        relative_joint_2d::normalize_records(&mut canonical);
        let ids = crate::prefab_instance::allocate_instance_ids(world, &canonical);
        for record in &mut canonical {
            if let Some(member) = record.sprite_skin_2d.as_mut().and_then(|skin| skin.shared_member.as_mut()) { member.group_root_id = ids[&groups[&member.group_root_id]]; }
        }
        (canonical.as_slice(), Some(ids))
    } else {
        (prefab.entities.as_slice(), None)
    };
    let map = match spawn_records(world, records, prefab.schema_version, Some(root_offset), None, None, document_ids.as_ref()) {
        Ok(map) => map,
        Err(err) => {
            tracing::warn!(%err, "prefab instantiation rejected");
            return HashMap::new();
        }
    };
    let particle_bindings = prefab.entities.iter().any(crate::particle_references::has_slots);
    if particle_bindings || prefab.entities.iter().any(|record| record.camera_follow_2d.is_some() || record.camera_stack_2d.is_some() || record.virtual_camera_rig_2d.is_some() || record.ui_scrollbar.is_some() || record.ui_progress_bar.is_some() || drag_drop::has_components(record) || record.lod_group.is_some() || record.composite_member_2d.is_some() || record.navmesh_link_3d.is_some()) { assign_document_ids(world); }
    if particle_bindings {
        let ids = map.iter().map(|(&source, &entity)| (source, record_id(world, entity))).collect();
        crate::particle_references::remap_live(world, map.values().copied(), &ids);
    }
    for ov in overrides {
        for &e in map.values() {
            let matches = world
                .get::<SceneName>(e)
                .is_some_and(|n| n.0 == ov.target_name);
            if matches {
                if let Some(t) = ov.translation
                    && let Some(mut lt) = world.get_mut::<LocalTransform>(e)
                {
                    lt.translation = t;
                }
                if let Some(c) = ov.base_color
                    && let Some(mut mr) = world.get_mut::<MeshRenderer>(e)
                {
                    mr.base_color = c;
                }
            }
        }
    }
    map
}
