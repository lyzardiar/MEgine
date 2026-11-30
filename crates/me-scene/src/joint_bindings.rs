//! Stable IDs keep joint targets reconnectable across scene and transaction restores.

use crate::record_keys::{SceneRecordId, assign_document_ids, record_id};
use bevy_ecs::prelude::*;
use me_ecs::LocalTransform;
use me_physics::{FixedJoint2D, HingeJoint2D, RuntimeBodyBinding};
use std::collections::{HashMap, HashSet};

pub(crate) fn resolve_live_binding(world: &mut World, binding: RuntimeBodyBinding) -> RuntimeBodyBinding {
    let id = match binding {
        RuntimeBodyBinding::Unassigned | RuntimeBodyBinding::Missing(_) => return binding,
        RuntimeBodyBinding::Entity { entity, .. } if world.get::<LocalTransform>(entity).is_some() =>
            return RuntimeBodyBinding::Entity { entity, stable_id: record_id(world, entity) },
        RuntimeBodyBinding::Entity { stable_id, .. } => stable_id,
    };
    let mut entities = world.query_filtered::<(Entity, &SceneRecordId), With<LocalTransform>>();
    entities.iter(world).find(|(_, stable)| stable.0 == id).map_or(RuntimeBodyBinding::Missing(id),
        |(entity, _)| RuntimeBodyBinding::Entity { entity, stable_id: id })
}

pub(crate) fn reserve_missing_ids(world: &mut World, occupied: &mut HashSet<u64>) {
    let mut fixed = world.query::<&FixedJoint2D>();
    let mut hinge = world.query::<&HingeJoint2D>();
    let missing = |binding| match binding {
        RuntimeBodyBinding::Missing(id) => Some(id),
        RuntimeBodyBinding::Entity { entity, stable_id } if world.get::<LocalTransform>(entity).is_none() => Some(stable_id),
        _ => None,
    };
    occupied.extend(fixed.iter(world).map(|joint| joint.connected_body).chain(hinge.iter(world).map(|joint| joint.connected_body)).filter_map(missing));
}

pub(crate) fn reassign_target_ids(world: &mut World, ids: &HashMap<Entity, u64>) {
    if ids.is_empty() { return; }
    update_bindings(world, |binding| match binding {
        RuntimeBodyBinding::Entity { entity, .. } if let Some(&stable_id) = ids.get(&entity) => RuntimeBodyBinding::Entity { entity, stable_id },
        _ => binding,
    });
}

pub(crate) fn assign_joint_target_ids(world: &mut World, targets: &[Entity]) {
    if targets.is_empty() { return; }
    let mut fixed = world.query::<(Entity, &FixedJoint2D)>();
    let mut hinge = world.query::<(Entity, &HingeJoint2D)>();
    let needs_id = |(owner, binding)| matches!(binding, RuntimeBodyBinding::Entity { entity, .. }
        if world.get::<LocalTransform>(entity).is_some() && world.get::<SceneRecordId>(entity).is_none()
            && (targets.contains(&entity) || targets.contains(&owner)));
    if fixed.iter(world).map(|(owner, joint)| (owner, joint.connected_body))
        .chain(hinge.iter(world).map(|(owner, joint)| (owner, joint.connected_body))).any(needs_id)
    {
        assign_document_ids(world);
    }
}

pub(crate) fn mark_targets_removed(world: &mut World, removed: &[Entity]) {
    if removed.is_empty() { return; }
    let ids: HashMap<_, _> = removed.iter().map(|&entity| (entity, record_id(world, entity))).collect();
    update_bindings(world, |binding| match binding {
        RuntimeBodyBinding::Entity { entity, .. } if let Some(&id) = ids.get(&entity) => RuntimeBodyBinding::Missing(id),
        _ => binding,
    });
}

pub(crate) fn rebind(
    binding: &mut RuntimeBodyBinding,
    handles: &HashMap<u64, Entity>,
    stable_ids: &HashMap<u64, Entity>,
) {
    match *binding {
        RuntimeBodyBinding::Entity { entity, stable_id } if let Some(&entity) = handles.get(&entity.to_bits()) =>
            *binding = RuntimeBodyBinding::Entity { entity, stable_id },
        RuntimeBodyBinding::Missing(stable_id) if let Some(&entity) = stable_ids.get(&stable_id) =>
            *binding = RuntimeBodyBinding::Entity { entity, stable_id },
        _ => {}
    }
}

pub(crate) fn rebind_world(world: &mut World, handles: &HashMap<u64, Entity>, stable_ids: &HashMap<u64, Entity>) {
    if handles.is_empty() { return; }
    update_bindings(world, |mut binding| {
        rebind(&mut binding, handles, stable_ids);
        binding
    });
}

fn update_bindings(world: &mut World, update: impl Fn(RuntimeBodyBinding) -> RuntimeBodyBinding) {
    for mut joint in world.query::<&mut FixedJoint2D>().iter_mut(world) {
        let binding = update(joint.connected_body);
        if binding != joint.connected_body { joint.connected_body = binding; }
    }
    for mut joint in world.query::<&mut HingeJoint2D>().iter_mut(world) {
        let binding = update(joint.connected_body);
        if binding != joint.connected_body { joint.connected_body = binding; }
    }
}
