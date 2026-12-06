//! Author transactions and deletion/undo bookkeeping for stable IK targets.
use super::{InverseOp, TxError, sprite_skin_2d_transaction};
use crate::{SerializedSpriteIk2D, format::authored_scene_entity, record_keys::{assign_document_ids, record_id}};
use bevy_ecs::prelude::*;
use me_ecs::SceneRecordId;
use me_render::{RuntimeIkTargetBinding, SerializedIkTargetBinding, SpriteIk2D};
use std::collections::{HashMap, HashSet};

pub fn bind_sprite_ik_target(world: &mut World, target: Option<Entity>) -> Result<SerializedIkTargetBinding, TxError> {
    let Some(target) = target else { return Ok(SerializedIkTargetBinding::Unassigned); };
    if !authored_scene_entity(world, target) { return Err(TxError::UnknownEntity(target.to_bits())); }
    assign_document_ids(world);
    Ok(SerializedIkTargetBinding::Entity(record_id(world, target)))
}

pub(super) fn apply(world: &mut World, entity_bits: u64, value: Option<&SerializedSpriteIk2D>) -> Result<InverseOp, TxError> {
    let entity = sprite_skin_2d_transaction::target(world, entity_bits)?;
    let before = world.get::<SpriteIk2D>(entity).map(|ik| SerializedSpriteIk2D::capture(ik, |target| {
        authored_scene_entity(world, target).then(|| record_id(world, target))
    }));
    if before.as_ref() == value { return Ok(InverseOp::Noop); }
    restore(world, entity, value);
    Ok(InverseOp::RestoreSpriteIk2D(entity, before))
}

pub(super) fn restore(world: &mut World, entity: Entity, value: Option<&SerializedSpriteIk2D>) {
    if !authored_scene_entity(world, entity) { return; }
    if let Some(value) = value {
        let targets: HashMap<_, _> = world.query::<(Entity, &SceneRecordId)>().iter(world)
            .filter(|(target, _)| authored_scene_entity(world, *target)).map(|(entity, id)| (id.0, entity)).collect();
        let ik = value.resolve(|id| targets.get(&id).map(|&entity| (entity, id)), |id| id);
        world.entity_mut(entity).insert(ik);
    } else { world.entity_mut(entity).remove::<SpriteIk2D>(); }
}

pub(crate) fn reserve_missing_ids(world: &mut World, occupied: &mut HashSet<u64>) {
    occupied.extend(world.query::<&SpriteIk2D>().iter(world).flat_map(|ik| &ik.solvers).filter_map(|chain| match chain.target {
        RuntimeIkTargetBinding::Missing(id) => Some(id),
        RuntimeIkTargetBinding::Entity { entity, stable_id } if !authored_scene_entity(world, entity) => Some(stable_id),
        _ => None,
    }));
}

pub(super) fn prepare_removal(world: &mut World, target: Entity) {
    if world.query::<&SpriteIk2D>().iter(world).flat_map(|ik| &ik.solvers)
        .any(|chain| matches!(chain.target, RuntimeIkTargetBinding::Entity { entity, .. } if entity == target))
    {
        assign_document_ids(world);
    }
}

#[derive(Clone, Debug)]
pub(super) struct RemovedIkTarget {
    pub target_id: u64,
    owners: Vec<(u64, u32)>,
}

impl RemovedIkTarget {
    pub fn detach(world: &mut World, removed: Entity) -> Self {
        let target_id = record_id(world, removed);
        let mut owners = Vec::new();
        for (owner, mut ik) in world.query::<(&SceneRecordId, &mut SpriteIk2D)>().iter_mut(world) {
            for chain in &mut ik.solvers {
                if matches!(chain.target, RuntimeIkTargetBinding::Entity { entity, .. } if entity == removed) {
                    chain.target = RuntimeIkTargetBinding::Entity { entity: removed, stable_id: target_id };
                    chain.target.mark_removed(removed);
                    owners.push((owner.0, chain.id));
                }
            }
        }
        Self { target_id, owners }
    }
}

/// Replay detached references after all removed entities have their IDs and new handles.
pub(super) fn reconnect(world: &mut World, removed: &[RemovedIkTarget], restored: &HashMap<u64, Entity>) {
    if removed.iter().all(|entry| entry.owners.is_empty()) { return; }
    let mut bindings = HashMap::new();
    for entry in removed {
        if let Some(&entity) = restored.get(&entry.target_id) {
            for &(owner, chain) in &entry.owners { bindings.insert((owner, chain, entry.target_id), entity); }
        }
    }
    for (owner, mut ik) in world.query::<(&SceneRecordId, &mut SpriteIk2D)>().iter_mut(world) {
        for chain in &mut ik.solvers {
            if let RuntimeIkTargetBinding::Missing(stable_id) = chain.target
                && let Some(&entity) = bindings.get(&(owner.0, chain.id, stable_id))
            {
                chain.target = RuntimeIkTargetBinding::Entity { entity, stable_id };
            }
        }
    }
}

pub(super) fn rebind_world(world: &mut World, handles: &HashMap<u64, Entity>, stable_ids: &HashMap<u64, Entity>) {
    if handles.is_empty() { return; }
    let live_ids: HashMap<_, _> = world.query::<(Entity, &SceneRecordId)>().iter(world).map(|(entity, id)| (entity, id.0)).collect();
    for mut ik in world.query::<&mut SpriteIk2D>().iter_mut(world) {
        for chain in &mut ik.solvers {
            let RuntimeIkTargetBinding::Entity { entity, stable_id } = chain.target else { continue; };
            let entity = if live_ids.contains_key(&entity) { entity }
                else { handles.get(&entity.to_bits()).or_else(|| stable_ids.get(&stable_id)).copied().unwrap_or(entity) };
            chain.target = RuntimeIkTargetBinding::Entity { entity, stable_id: live_ids.get(&entity).copied().unwrap_or(stable_id) };
        }
    }
}
