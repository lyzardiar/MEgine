//! Convert camera stack bindings through the scene's authored IDs.

use crate::record_keys::{record_id, scene_record_id};
use bevy_ecs::prelude::*;
use me_ecs::LocalTransform;
use me_render::{CameraStack2D, CameraStackOverlay2D, RuntimeEntityBinding, SceneEntityBinding};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct SerializedCameraStack2D {
    pub enabled: bool,
    pub base_layer_mask: u32,
    pub overlays: Vec<SerializedCameraStackOverlay2D>,
}

impl Default for SerializedCameraStack2D {
    fn default() -> Self { Self { enabled: true, base_layer_mask: u32::MAX, overlays: Vec::new() } }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct SerializedCameraStackOverlay2D {
    pub camera: SceneEntityBinding,
    pub layer_mask: u32,
}

impl Default for SerializedCameraStackOverlay2D {
    fn default() -> Self { Self { camera: SceneEntityBinding::Unassigned, layer_mask: u32::MAX } }
}

pub(crate) fn live_target(world: &World, entity: Entity, stable_id: u64) -> bool {
    world.get::<LocalTransform>(entity).is_some() && record_id(world, entity) == stable_id
}

pub(super) fn capture(world: &World, stack: &CameraStack2D, target_id: impl Fn(Entity) -> Option<u64>) -> SerializedCameraStack2D {
    let overlays = stack.overlays.iter().map(|overlay| {
        let camera = match overlay.camera {
            RuntimeEntityBinding::Unassigned => SceneEntityBinding::Unassigned,
            RuntimeEntityBinding::Missing(id) => SceneEntityBinding::Missing(id),
            RuntimeEntityBinding::Entity { entity, stable_id } => target_id(entity).filter(|_| live_target(world, entity, stable_id))
                .map_or(SceneEntityBinding::Missing(stable_id), SceneEntityBinding::Entity),
        };
        SerializedCameraStackOverlay2D { camera, layer_mask: overlay.layer_mask }
    }).collect();
    SerializedCameraStack2D { enabled: stack.enabled, base_layer_mask: stack.base_layer_mask, overlays }
}

pub(super) fn resolve(stack: &SerializedCameraStack2D, target: impl Fn(u64) -> Option<(Entity, u64)>, missing: impl Fn(u64) -> u64) -> CameraStack2D {
    let overlays = stack.overlays.iter().map(|overlay| {
        let camera = match overlay.camera {
            SceneEntityBinding::Unassigned => RuntimeEntityBinding::Unassigned,
            SceneEntityBinding::Missing(id) => RuntimeEntityBinding::Missing(id),
            SceneEntityBinding::Entity(id) => target(id).map_or_else(|| RuntimeEntityBinding::Missing(missing(id)),
                |(entity, stable_id)| RuntimeEntityBinding::Entity { entity, stable_id }),
        };
        CameraStackOverlay2D { camera, layer_mask: overlay.layer_mask }
    }).collect();
    CameraStack2D { enabled: stack.enabled, base_layer_mask: stack.base_layer_mask, overlays }
}

pub(crate) fn reserve_missing_ids(world: &mut World, occupied: &mut HashSet<u64>) {
    occupied.extend(world.query_filtered::<&CameraStack2D, Without<crate::TransientSceneEntity>>().iter(world).flat_map(|stack| &stack.overlays).filter_map(|row| match row.camera {
        RuntimeEntityBinding::Missing(id) => Some(id),
        RuntimeEntityBinding::Entity { entity, stable_id } if !live_target(world, entity, stable_id) => Some(stable_id),
        _ => None,
    }));
}

pub(crate) fn reassign(stack: &mut CameraStack2D, ids: &HashMap<Entity, (u64, u64)>) {
    for row in &mut stack.overlays {
        if let RuntimeEntityBinding::Entity { entity, stable_id } = &mut row.camera
            && let Some(&(before, id)) = ids.get(entity) && *stable_id == before
        {
            *stable_id = id;
        }
    }
}

pub(crate) fn reassign_world(world: &mut World, ids: &HashMap<Entity, (u64, u64)>) {
    if ids.is_empty() { return; }
    for mut stack in world.query::<&mut CameraStack2D>().iter_mut(world) {
        reassign(&mut stack, ids);
    }
}

pub(crate) fn rebind(stack: &mut CameraStack2D, entities: &HashMap<u64, Entity>) {
    for row in &mut stack.overlays {
        if let RuntimeEntityBinding::Entity { entity, .. } = &mut row.camera
            && let Some(&restored) = entities.get(&entity.to_bits())
        {
            *entity = restored;
        }
    }
}

pub(crate) fn rebind_world(world: &mut World, entities: &HashMap<u64, Entity>) {
    if entities.is_empty() { return; }
    for mut stack in world.query::<&mut CameraStack2D>().iter_mut(world) {
        rebind(&mut stack, entities);
    }
}

pub(crate) fn prepare_removal(world: &mut World, removed: Entity) {
    if scene_record_id(world, removed).is_none() && world.query_filtered::<&CameraStack2D, Without<crate::TransientSceneEntity>>().iter(world).any(|stack| {
        stack.overlays.iter().any(|row| row.camera == (RuntimeEntityBinding::Entity { entity: removed, stable_id: removed.to_bits() }))
    }) {
        crate::record_keys::assign_document_ids(world);
    }
}

#[derive(Clone, Debug)]
pub(crate) struct RemovedCameraStacks {
    own: Option<CameraStack2D>,
    references: Vec<(Entity, usize)>,
}

impl RemovedCameraStacks {
    pub(crate) fn detach(world: &mut World, entity: Entity) -> Self {
        let own = world.get::<CameraStack2D>(entity).cloned();
        let stable_id = record_id(world, entity);
        let mut references = Vec::new();
        for (owner, mut stack) in world.query_filtered::<(Entity, &mut CameraStack2D), Without<crate::TransientSceneEntity>>().iter_mut(world) {
            if owner == entity { continue; }
            for (index, row) in stack.bypass_change_detection().overlays.iter_mut().enumerate() {
                if row.camera == (RuntimeEntityBinding::Entity { entity, stable_id }) {
                    row.camera = RuntimeEntityBinding::Missing(stable_id);
                    references.push((owner, index));
                }
            }
            if references.last().is_some_and(|&(last, _)| last == owner) { stack.set_changed(); }
        }
        Self { own, references }
    }

    pub(crate) fn restore(self, world: &mut World, entity: Entity) {
        if let Some(stack) = self.own { world.entity_mut(entity).insert(stack); }
        let stable_id = record_id(world, entity);
        for (owner, index) in self.references {
            if let Some(mut stack) = world.get_mut::<CameraStack2D>(owner)
                && let Some(row) = stack.overlays.get_mut(index)
                && row.camera == RuntimeEntityBinding::Missing(stable_id)
            {
                row.camera = RuntimeEntityBinding::Entity { entity, stable_id };
            }
        }
    }

    pub(crate) fn rebind(&mut self, entities: &HashMap<u64, Entity>) {
        if let Some(stack) = &mut self.own { rebind(stack, entities); }
        for (owner, _) in &mut self.references {
            if let Some(&restored) = entities.get(&owner.to_bits()) { *owner = restored; }
        }
    }
}
