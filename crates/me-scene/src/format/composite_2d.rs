//! Author bindings for static composite colliders. Scene snapshots resolve them after allocation.

use super::joints_2d::capture_binding;
use crate::record_keys::{record_id, scene_record_id};
use bevy_ecs::prelude::*;
use me_ecs::LocalTransform;
use me_physics::{CompositeCollider2D, CompositeMember2D, RuntimeBodyBinding, SerializedBodyBinding};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub(crate) const GROUP_FIELD: &str = "composite_member_2d.group";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct SerializedCompositeMember2D {
    pub group: SerializedBodyBinding,
}

pub(super) fn capture(world: &World, member: CompositeMember2D, target_id: impl Fn(Entity) -> Option<u64>) -> SerializedCompositeMember2D {
    let group = match member.group {
        RuntimeBodyBinding::Entity { entity, stable_id } if !live_target(world, entity, stable_id) => SerializedBodyBinding::Missing(stable_id),
        binding => capture_binding(binding, target_id),
    };
    SerializedCompositeMember2D { group }
}

pub(super) fn resolve(member: SerializedCompositeMember2D, target: impl Fn(u64) -> Option<(Entity, u64)>, external_id: impl Fn(u64) -> u64) -> CompositeMember2D {
    let group = match member.group {
        SerializedBodyBinding::Unassigned => RuntimeBodyBinding::Unassigned,
        SerializedBodyBinding::Missing(id) => RuntimeBodyBinding::Missing(id),
        SerializedBodyBinding::Entity(id) => target(id).map_or_else(|| RuntimeBodyBinding::Missing(external_id(id)),
            |(entity, stable_id)| RuntimeBodyBinding::Entity { entity, stable_id }),
    };
    CompositeMember2D { group }
}

fn live_target(world: &World, entity: Entity, stable_id: u64) -> bool {
    world.get::<LocalTransform>(entity).is_some() && world.get::<CompositeCollider2D>(entity).is_some() && record_id(world, entity) == stable_id
}

pub(crate) fn reserve_missing_ids(world: &mut World, occupied: &mut HashSet<u64>) {
    occupied.extend(world.query_filtered::<&CompositeMember2D, Without<crate::TransientSceneEntity>>().iter(world).filter_map(|member| match member.group {
        RuntimeBodyBinding::Missing(id) => Some(id),
        RuntimeBodyBinding::Entity { entity, stable_id } if !live_target(world, entity, stable_id) => Some(stable_id),
        _ => None,
    }));
}

pub(crate) fn reassign_world(world: &mut World, ids: &HashMap<Entity, (u64, u64)>) {
    if ids.is_empty() { return; }
    for mut member in world.query::<&mut CompositeMember2D>().iter_mut(world) {
        let mut updated = *member;
        reassign_member(&mut updated, ids);
        if *member != updated { *member = updated; }
    }
}

pub(crate) fn reassign_member(member: &mut CompositeMember2D, ids: &HashMap<Entity, (u64, u64)>) {
    if let RuntimeBodyBinding::Entity { entity, stable_id } = member.group
        && let Some(&(before, after)) = ids.get(&entity) && stable_id == before
    {
        member.group = RuntimeBodyBinding::Entity { entity, stable_id: after };
    }
}

pub(crate) fn rebind_member(member: &mut CompositeMember2D, handles: &HashMap<u64, Entity>) {
    if let RuntimeBodyBinding::Entity { entity, stable_id } = member.group && let Some(&restored) = handles.get(&entity.to_bits()) {
        member.group = RuntimeBodyBinding::Entity { entity: restored, stable_id };
    }
}

pub(crate) fn rebind_world(world: &mut World, handles: &HashMap<u64, Entity>) {
    if handles.is_empty() { return; }
    for mut member in world.query::<&mut CompositeMember2D>().iter_mut(world) {
        let mut rebound = *member;
        rebind_member(&mut rebound, handles);
        if *member != rebound { *member = rebound; }
    }
}

/// Exact slots detached by a group removal. Missing references carry no authority to reconnect.
#[derive(Clone, Debug, Default)]
pub(crate) struct DetachedMembers(Vec<(Entity, u64)>);

impl DetachedMembers {
    pub(crate) fn prepare_removal(world: &mut World, group: Entity) {
        if world.get::<CompositeCollider2D>(group).is_none() { return; }
        let id = record_id(world, group);
        if scene_record_id(world, group).is_none() && world.query_filtered::<&CompositeMember2D, Without<crate::TransientSceneEntity>>().iter(world)
            .any(|member| member.group == RuntimeBodyBinding::Entity { entity: group, stable_id: id })
        {
            crate::record_keys::assign_document_ids(world);
        }
    }

    pub(crate) fn detach(world: &mut World, group: Entity) -> Self {
        if world.get::<CompositeCollider2D>(group).is_none() { return Self::default(); }
        let id = record_id(world, group);
        let mut detached = Vec::new();
        for (owner, mut member) in world.query_filtered::<(Entity, &mut CompositeMember2D), Without<crate::TransientSceneEntity>>().iter_mut(world) {
            if owner != group && member.group == (RuntimeBodyBinding::Entity { entity: group, stable_id: id }) {
                member.group = RuntimeBodyBinding::Missing(id);
                detached.push((owner, id));
            }
        }
        Self(detached)
    }

    pub(crate) fn restore(self, world: &mut World, group: Entity) {
        let stable_id = record_id(world, group);
        for (owner, missing_id) in self.0 {
            if let Some(mut member) = world.get_mut::<CompositeMember2D>(owner) && member.group == RuntimeBodyBinding::Missing(missing_id) {
                member.group = RuntimeBodyBinding::Entity { entity: group, stable_id };
            }
        }
    }

    pub(crate) fn rebind(&mut self, handles: &HashMap<u64, Entity>) {
        for (owner, _) in &mut self.0 {
            if let Some(&restored) = handles.get(&owner.to_bits()) { *owner = restored; }
        }
    }
}
