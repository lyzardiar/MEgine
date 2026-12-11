//! Convert only the target identity. Keep the authored numeric fields intact.

use crate::record_keys::{record_id, scene_record_id};
use bevy_ecs::prelude::*;
use me_ecs::LocalTransform;
use me_render::{CameraFollow2D, RuntimeEntityBinding, SceneEntityBinding, SerializedCameraFollow2D};
use std::collections::{HashMap, HashSet};

pub(super) fn capture(follow: CameraFollow2D, target_id: impl Fn(Entity) -> Option<u64>) -> SerializedCameraFollow2D {
    follow.map_target(|target| match target {
        RuntimeEntityBinding::Unassigned => SceneEntityBinding::Unassigned,
        RuntimeEntityBinding::Entity { entity, stable_id } => target_id(entity).map_or(SceneEntityBinding::Missing(stable_id), SceneEntityBinding::Entity),
        RuntimeEntityBinding::Missing(id) => SceneEntityBinding::Missing(id),
    })
}

pub(super) fn resolve(follow: SerializedCameraFollow2D, target: impl Fn(u64) -> Option<(Entity, u64)>, missing_id: impl Fn(u64) -> u64) -> CameraFollow2D {
    follow.map_target(|binding| match binding {
        SceneEntityBinding::Unassigned => RuntimeEntityBinding::Unassigned,
        SceneEntityBinding::Entity(id) => target(id).map_or_else(
            || RuntimeEntityBinding::Missing(missing_id(id)),
            |(entity, stable_id)| RuntimeEntityBinding::Entity { entity, stable_id },
        ),
        SceneEntityBinding::Missing(id) => RuntimeEntityBinding::Missing(id),
    })
}

pub(crate) fn reserve_missing_ids(world: &mut World, occupied: &mut HashSet<u64>) {
    let mut query = world.query_filtered::<&CameraFollow2D, Without<crate::TransientSceneEntity>>();
    occupied.extend(query.iter(world).filter_map(|follow| match follow.target {
        RuntimeEntityBinding::Missing(id) => Some(id),
        RuntimeEntityBinding::Entity { entity, stable_id } if world.get::<LocalTransform>(entity).is_none() => Some(stable_id),
        _ => None,
    }));
}

/// Synchronize already-bound handles with their document IDs after allocating IDs for new records.
pub(crate) fn sync_document_ids(world: &mut World) {
    let mut query = world.query::<(Entity, &CameraFollow2D)>();
    let updates: Vec<_> = query.iter(world).filter_map(|(owner, follow)| {
        let RuntimeEntityBinding::Entity { entity, stable_id } = follow.target else { return None; };
        let id = scene_record_id(world, entity)?;
        (id != stable_id).then_some((owner, RuntimeEntityBinding::Entity { entity, stable_id: id }))
    }).collect();
    for (owner, target) in updates {
        world.get_mut::<CameraFollow2D>(owner).expect("queried camera follow").target = target;
    }
}

pub(crate) fn rebind(follow: &mut CameraFollow2D, entities: &HashMap<u64, Entity>) {
    if let Some(target) = rebound_target(follow.target, entities) { follow.target = target; }
}

fn rebound_target(target: RuntimeEntityBinding, entities: &HashMap<u64, Entity>) -> Option<RuntimeEntityBinding> {
    let RuntimeEntityBinding::Entity { entity, stable_id } = target else { return None; };
    let &restored = entities.get(&entity.to_bits())?;
    (restored != entity).then_some(RuntimeEntityBinding::Entity { entity: restored, stable_id })
}

pub(crate) fn rebind_world(world: &mut World, entities: &HashMap<u64, Entity>) {
    if entities.is_empty() { return; }
    for mut follow in world.query::<&mut CameraFollow2D>().iter_mut(world) {
        if let Some(target) = rebound_target(follow.target, entities) { follow.target = target; }
    }
    sync_document_ids(world);
}

#[derive(Clone, Debug)]
pub(crate) struct RemovedCameraFollows {
    own: Option<CameraFollow2D>,
    references: Vec<Entity>,
}

impl RemovedCameraFollows {
    pub(crate) fn detach(world: &mut World, entity: Entity) -> Self {
        let own = world.get::<CameraFollow2D>(entity).cloned();
        let references: Vec<_> = world.query_filtered::<(Entity, &CameraFollow2D), Without<crate::TransientSceneEntity>>().iter(world).filter_map(|(owner, follow)| {
            (owner != entity && matches!(follow.target, RuntimeEntityBinding::Entity { entity: target, .. } if target == entity)).then_some(owner)
        }).collect();
        let stable_id = record_id(world, entity);
        for &owner in &references {
            world.get_mut::<CameraFollow2D>(owner).expect("queried camera follow").target = RuntimeEntityBinding::Missing(stable_id);
        }
        Self { own, references }
    }

    pub(crate) fn restore(self, world: &mut World, restored: Entity) {
        if let Some(follow) = self.own { world.entity_mut(restored).insert(follow); }
        let stable_id = record_id(world, restored);
        for owner in self.references {
            if let Some(mut follow) = world.get_mut::<CameraFollow2D>(owner)
                && follow.target == RuntimeEntityBinding::Missing(stable_id)
            {
                follow.target = RuntimeEntityBinding::Entity { entity: restored, stable_id };
            }
        }
    }

    pub(crate) fn rebind(&mut self, entities: &HashMap<u64, Entity>) {
        if let Some(follow) = &mut self.own { rebind(follow, entities); }
        for owner in &mut self.references {
            if let Some(&restored) = entities.get(&owner.to_bits()) { *owner = restored; }
        }
    }
}

/// Assign the target's document ID before removing an entity participating in a follow binding.
pub(crate) fn prepare_removal(world: &mut World, removed: Entity) {
    let mut query = world.query_filtered::<(Entity, &CameraFollow2D), Without<crate::TransientSceneEntity>>();
    let needs_id = query.iter(world).any(|(owner, follow)| {
        matches!(follow.target, RuntimeEntityBinding::Entity { entity, .. }
            if (owner == removed || entity == removed)
                && world.get::<LocalTransform>(entity).is_some() && scene_record_id(world, entity).is_none())
    });
    if needs_id { crate::record_keys::assign_document_ids(world); }
}
