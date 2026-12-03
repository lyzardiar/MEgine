//! Composite Collider 2D authoring operations and exact undo data.

use super::{InverseOp, TxError, entity_from_bits, rebind_entity};
use crate::format::composite_2d::{DetachedMembers, reassign_member, rebind_member};
use crate::record_keys::{assign_document_ids, record_id, scene_record_id};
use bevy_ecs::prelude::*;
use me_ecs::LocalTransform;
use me_physics::{Collider2D, CompositeCollider2D, CompositeMember2D, RigidBody2D, RuntimeBodyBinding, TilemapCollider2D};
use std::collections::{HashMap, HashSet};

fn target(world: &World, bits: u64) -> Result<Entity, TxError> {
    let entity = entity_from_bits(bits)?;
    if world.get::<LocalTransform>(entity).is_none() { return Err(TxError::UnknownEntity(bits)); }
    Ok(entity)
}

fn invalid(entity: Entity, reason: &'static str) -> TxError { TxError::InvalidCompositeCollider2D { entity: entity.to_bits(), reason } }

pub(super) fn validate_group(world: &World, bits: u64, value: Option<CompositeCollider2D>) -> Result<Entity, TxError> {
    let entity = target(world, bits)?;
    if let Some(value) = value {
        if world.get::<RigidBody2D>(entity).is_some() || world.get::<Collider2D>(entity).is_some() || world.get::<TilemapCollider2D>(entity).is_some() {
            return Err(invalid(entity, "a group cannot also have a RigidBody2D, Collider2D or TilemapCollider2D"));
        }
        if !value.friction.is_finite() || !value.restitution.is_finite() { return Err(invalid(entity, "material values must be finite")); }
    }
    Ok(entity)
}

pub(super) fn validate_members(world: &World, group_bits: Option<u64>, members: &[u64], is_group: impl Fn(Entity) -> bool) -> Result<(Option<Entity>, Vec<Entity>), TxError> {
    if members.is_empty() { return Ok((None, Vec::new())); }
    let group = group_bits.map(|bits| {
        let entity = target(world, bits)?;
        if !is_group(entity) { return Err(invalid(entity, "target has no CompositeCollider2D")); }
        Ok(entity)
    }).transpose()?;
    let mut seen = HashSet::new();
    let mut owners = Vec::new();
    for &bits in members {
        let entity = target(world, bits)?;
        if !seen.insert(entity) { continue; }
        if let Some(group) = group {
            if entity == group { return Err(invalid(entity, "a group cannot be its own member")); }
            if world.get::<Collider2D>(entity).is_none() { return Err(invalid(entity, "a member needs a standalone Collider2D")); }
        }
        owners.push(entity);
    }
    Ok((group, owners))
}

#[derive(Clone, Debug)]
pub(super) enum CompositeBefore {
    Group { entity: Entity, value: Option<CompositeCollider2D>, detached: DetachedMembers },
    Members(Vec<(Entity, Option<CompositeMember2D>)>),
}

fn put<T: Component>(world: &mut World, entity: Entity, value: Option<T>) {
    if let Ok(mut owner) = world.get_entity_mut(entity) {
        if let Some(value) = value { owner.insert(value); } else { owner.remove::<T>(); }
    }
}

impl CompositeBefore {
    pub(super) fn restore(self, world: &mut World) {
        match self {
            Self::Group { entity, value, detached } => {
                put(world, entity, value);
                detached.restore(world, entity);
            }
            Self::Members(before) => {
                for (entity, member) in before { put(world, entity, member); }
            }
        }
    }

    pub(super) fn rebind(&mut self, handles: &HashMap<u64, Entity>) {
        match self {
            Self::Group { entity, detached, .. } => {
                rebind_entity(handles, entity);
                detached.rebind(handles);
            }
            Self::Members(before) => for (entity, member) in before {
                rebind_entity(handles, entity);
                if let Some(member) = member { rebind_member(member, handles); }
            },
        }
    }
}

pub(super) fn set_group(world: &mut World, bits: u64, value: Option<CompositeCollider2D>) -> Result<InverseOp, TxError> {
    let entity = validate_group(world, bits, value)?;
    let before = world.get::<CompositeCollider2D>(entity).copied();
    if before == value { return Ok(InverseOp::Noop); }
    let detached = if value.is_none() { DetachedMembers::detach(world, entity) } else { DetachedMembers::default() };
    put(world, entity, value);
    Ok(InverseOp::RestoreComposite2D(CompositeBefore::Group { entity, value: before, detached }))
}

pub(super) fn set_members(world: &mut World, bits: Option<u64>, members: &[u64]) -> Result<InverseOp, TxError> {
    let (group, owners) = validate_members(world, bits, members, |entity| world.get::<CompositeCollider2D>(entity).is_some())?;
    let value = group.map(|entity| CompositeMember2D { group: RuntimeBodyBinding::Entity { entity, stable_id: record_id(world, entity) } });
    let mut before = Vec::new();
    for entity in owners {
        let previous = world.get::<CompositeMember2D>(entity).copied();
        if previous == value || value.is_none() && previous == Some(CompositeMember2D::default()) { continue; }
        before.push((entity, previous));
        put(world, entity, value);
    }
    if before.is_empty() { return Ok(InverseOp::Noop); }
    Ok(InverseOp::RestoreComposite2D(CompositeBefore::Members(before)))
}

pub(super) fn prepare_ids(world: &mut World, inverses: &mut [InverseOp]) {
    let needs_ids = inverses.iter().any(|inverse| match inverse {
        InverseOp::RestoreComposite2D(CompositeBefore::Members(before)) => before.iter().any(|&(owner, _)| matches!(world.get::<CompositeMember2D>(owner),
            Some(CompositeMember2D { group: RuntimeBodyBinding::Entity { entity, .. } }) if scene_record_id(world, *entity).is_none())),
        _ => false,
    });
    if !needs_ids { return; }
    let ids = assign_document_ids(world);
    if ids.is_empty() { return; }
    for inverse in inverses {
        if let InverseOp::RestoreComposite2D(CompositeBefore::Members(before)) = inverse {
            for (_, member) in before {
                if let Some(member) = member { reassign_member(member, &ids); }
            }
        }
    }
}
