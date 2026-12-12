//! Author transactions and deletion/undo bookkeeping for stable IK targets.
use super::{InverseOp, SceneOp, TxError, entity_from_bits, sprite_skin_2d_transaction};
use crate::{SceneName, SerializedSpriteIk2D, format::authored_scene_entity, record_keys::{assign_document_ids, occupied_document_ids, record_id}};
use bevy_ecs::prelude::*;
use me_ecs::{LocalTransform, ParentEntity, SceneRecordId, SiblingIndex, WorldTransform};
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

fn invalid_target(host: u64, reason: &'static str) -> TxError {
    TxError::InvalidSpriteIkTarget { host, reason }
}

fn validate_target(world: &World, host: Entity, parent: Option<Entity>, solver_id: u32, ids: impl Iterator<Item = u32>, local: LocalTransform) -> Result<(), TxError> {
    let bits = host.to_bits();
    if !authored_scene_entity(world, host) { return Err(TxError::UnknownEntity(bits)); }
    if solver_id == 0 || ids.filter(|&id| id == solver_id).count() != 1 {
        return Err(invalid_target(bits, "solver ID must identify one existing chain"));
    }
    if let Some(parent) = parent {
        if parent == host { return Err(TxError::InvalidParent(bits)); }
        if !authored_scene_entity(world, parent) { return Err(TxError::UnknownEntity(parent.to_bits())); }
    }
    if !local.translation.into_iter().chain(local.rotation).chain(local.scale).all(f32::is_finite) || local.rotation == [0.0; 4] {
        return Err(invalid_target(bits, "invalid local transform"));
    }
    Ok(())
}

pub(super) fn preview_target(world: &World, prior: &[SceneOp], despawned: &HashSet<Entity>, host_bits: u64, solver_id: u32, local: LocalTransform) -> Result<(), TxError> {
    let host = entity_from_bits(host_bits)?;
    if despawned.contains(&host) { return Err(TxError::UnknownEntity(host_bits)); }
    let parent = prior.iter().rev().find_map(|op| match op {
        SceneOp::SetParent { entity_bits, parent_bits } | SceneOp::ReparentEntity { entity_bits, new_parent_bits: parent_bits, .. } if *entity_bits == host_bits => Some(*parent_bits),
        _ => None,
    }).unwrap_or_else(|| world.get::<ParentEntity>(host).map(|parent| parent.0.to_bits())).map(entity_from_bits).transpose()?;
    if let Some(parent) = parent && despawned.contains(&parent) { return Err(TxError::UnknownEntity(parent.to_bits())); }
    let staged = prior.iter().rev().find_map(|op| match op {
        SceneOp::SetSpriteIk2D { entity_bits, value } if *entity_bits == host_bits => Some(value.as_ref()),
        _ => None,
    });
    if let Some(staged) = staged {
        return validate_target(world, host, parent, solver_id, staged.into_iter().flat_map(|ik| &ik.solvers).map(|chain| chain.id), local);
    }
    validate_target(world, host, parent, solver_id, live_solver_ids(world, host), local)
}

fn live_solver_ids(world: &World, host: Entity) -> impl Iterator<Item = u32> {
    world.get::<SpriteIk2D>(host).into_iter().flat_map(|ik| &ik.solvers).map(|chain| chain.id)
}

pub(super) fn create_target(world: &mut World, host_bits: u64, solver_id: u32, name: &str, local: LocalTransform, replay_id: Option<SceneRecordId>, spawned: &mut Vec<Entity>) -> Result<InverseOp, TxError> {
    let host = entity_from_bits(host_bits)?;
    let parent = world.get::<ParentEntity>(host).copied();
    validate_target(world, host, parent.map(|parent| parent.0), solver_id, live_solver_ids(world, host), local)?;
    let occupied = occupied_document_ids(world);
    if replay_id.is_some_and(|id| occupied.contains(&id.0)) {
        return Err(invalid_target(host_bits, "target document ID is already in use"));
    }
    let sibling = world.query_filtered::<(Option<&ParentEntity>, Option<&SiblingIndex>), With<LocalTransform>>().iter(world)
        .filter(|(link, _)| link.map(|link| link.0) == parent.map(|parent| parent.0))
        .map(|(_, index)| index.map_or(0, |index| index.0)).max().map_or(0, |index| index.saturating_add(1));
    let mut target = world.spawn((SceneName(name.into()), local, WorldTransform::IDENTITY, SiblingIndex(sibling)));
    let entity = target.id();
    let SceneRecordId(stable_id) = replay_id.unwrap_or_else(|| {
        let id = entity.to_bits();
        SceneRecordId(if occupied.contains(&id) { (1..).find(|id| !occupied.contains(id)).expect("free document ID") } else { id })
    });
    target.insert(SceneRecordId(stable_id));
    if let Some(parent) = parent { target.insert(parent); }
    let mut ik = world.get_mut::<SpriteIk2D>(host).expect("validated Sprite IK host");
    let chain = ik.chain_mut(solver_id).expect("validated Sprite IK solver");
    let previous = std::mem::replace(&mut chain.target, RuntimeIkTargetBinding::Entity { entity, stable_id });
    spawned.push(entity);
    Ok(InverseOp::RemoveCreatedSpriteIkTarget(CreatedTarget { host, solver_id, entity, previous }))
}

#[derive(Clone, Debug)]
pub(super) struct CreatedTarget {
    host: Entity,
    solver_id: u32,
    entity: Entity,
    previous: RuntimeIkTargetBinding,
}

impl CreatedTarget {
    pub(super) fn restore_slot(self, world: &mut World) -> Entity {
        if let Some(mut ik) = world.get_mut::<SpriteIk2D>(self.host)
            && let Some(chain) = ik.chain_mut(self.solver_id)
        { chain.target = self.previous; }
        self.entity
    }

    pub(super) fn rebind(&mut self, handles: &HashMap<u64, Entity>, stable_ids: &HashMap<u64, Entity>) {
        super::reverse::rebind_entity(handles, &mut self.host);
        super::reverse::rebind_entity(handles, &mut self.entity);
        if let RuntimeIkTargetBinding::Entity { entity, stable_id } = &mut self.previous
            && let Some(&restored) = handles.get(&entity.to_bits()).or_else(|| stable_ids.get(stable_id))
        { *entity = restored; }
    }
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
