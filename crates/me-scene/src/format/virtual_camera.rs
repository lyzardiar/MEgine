use bevy_ecs::prelude::*;
use me_render::{RuntimeEntityBinding, SceneEntityBinding, VirtualCameraRig2D};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct SerializedVirtualCameraRig2D {
    pub enabled: bool,
    pub cameras: [SceneEntityBinding; 2],
    pub blend_ticks: u16,
}

impl Default for SerializedVirtualCameraRig2D {
    fn default() -> Self { Self { enabled: true, cameras: [SceneEntityBinding::Unassigned; 2], blend_ticks: 12 } }
}

pub(super) fn capture(world: &World, rig: &VirtualCameraRig2D, target_id: impl Fn(Entity) -> Option<u64>) -> SerializedVirtualCameraRig2D {
    let cameras = rig.cameras.map(|binding| match binding {
        RuntimeEntityBinding::Unassigned => SceneEntityBinding::Unassigned,
        RuntimeEntityBinding::Missing(id) => SceneEntityBinding::Missing(id),
        RuntimeEntityBinding::Entity { entity, stable_id } => target_id(entity)
            .filter(|_| super::camera_stack::live_target(world, entity, stable_id))
            .map_or(SceneEntityBinding::Missing(stable_id), SceneEntityBinding::Entity),
    });
    SerializedVirtualCameraRig2D { enabled: rig.enabled, cameras, blend_ticks: rig.blend_ticks }
}

pub(super) fn resolve(rig: SerializedVirtualCameraRig2D, target: impl Fn(u64) -> Option<(Entity, u64)>, missing: impl Fn(u64) -> u64) -> VirtualCameraRig2D {
    let cameras = rig.cameras.map(|binding| match binding {
        SceneEntityBinding::Unassigned => RuntimeEntityBinding::Unassigned,
        SceneEntityBinding::Missing(id) => RuntimeEntityBinding::Missing(id),
        SceneEntityBinding::Entity(id) => target(id).map_or_else(|| RuntimeEntityBinding::Missing(missing(id)),
            |(entity, stable_id)| RuntimeEntityBinding::Entity { entity, stable_id }),
    });
    VirtualCameraRig2D { enabled: rig.enabled, cameras, blend_ticks: rig.blend_ticks }
}

pub(crate) fn reserve_missing_ids(world: &mut World, occupied: &mut HashSet<u64>) {
    occupied.extend(world.query_filtered::<&VirtualCameraRig2D, Without<crate::TransientSceneEntity>>().iter(world).flat_map(|rig| rig.cameras).filter_map(|binding| match binding {
        RuntimeEntityBinding::Missing(id) => Some(id),
        RuntimeEntityBinding::Entity { entity, stable_id } if !super::camera_stack::live_target(world, entity, stable_id) => Some(stable_id),
        _ => None,
    }));
}

pub(crate) fn reassign_world(world: &mut World, ids: &HashMap<Entity, (u64, u64)>) {
    if ids.is_empty() { return; }
    for mut rig in world.query::<&mut VirtualCameraRig2D>().iter_mut(world) {
        for camera in &mut rig.cameras {
            if let RuntimeEntityBinding::Entity { entity, stable_id } = camera
                && let Some(&(before, after)) = ids.get(entity) && *stable_id == before
            { *stable_id = after; }
        }
    }
}

pub(crate) fn rebind(rig: &mut VirtualCameraRig2D, entities: &HashMap<u64, Entity>) {
    for camera in &mut rig.cameras {
        if let RuntimeEntityBinding::Entity { entity, .. } = camera && let Some(&restored) = entities.get(&entity.to_bits()) {
            *entity = restored;
        }
    }
}

pub(crate) fn rebind_world(world: &mut World, entities: &HashMap<u64, Entity>) {
    if entities.is_empty() { return; }
    for mut rig in world.query::<&mut VirtualCameraRig2D>().iter_mut(world) { rebind(&mut rig, entities); }
}
