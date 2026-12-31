//! Stable IDs keep joint targets reconnectable across scene and transaction restores.

use crate::record_keys::{SceneRecordId, assign_document_ids, record_id};
use bevy_ecs::prelude::*;
use me_ecs::LocalTransform;
use me_physics::{
    ConfigurableJoint3D, DistanceJoint2D, DistanceJoint3D, FixedJoint2D, FixedJoint3D,
    HingeJoint2D, HingeJoint3D, PhysicsWorld3D, PrismaticJoint2D, PrismaticJoint3D,
    RelativeBodyBinding2D, RelativeJoint2D, RuntimeBodyBinding, SpringJoint2D, SpringJoint3D,
};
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
    let mut relative = world.query_filtered::<&RelativeJoint2D, Without<crate::TransientSceneEntity>>();
    let mut fixed = world.query_filtered::<&FixedJoint2D, Without<crate::TransientSceneEntity>>();
    let mut hinge = world.query_filtered::<&HingeJoint2D, Without<crate::TransientSceneEntity>>();
    let mut distance = world.query_filtered::<&DistanceJoint2D, Without<crate::TransientSceneEntity>>();
    let mut spring = world.query_filtered::<&SpringJoint2D, Without<crate::TransientSceneEntity>>();
    let mut prismatic = world.query_filtered::<&PrismaticJoint2D, Without<crate::TransientSceneEntity>>();
    let mut fixed_3d = world.query_filtered::<&FixedJoint3D, Without<crate::TransientSceneEntity>>();
    let mut hinge_3d = world.query_filtered::<&HingeJoint3D, Without<crate::TransientSceneEntity>>();
    let mut distance_3d = world.query_filtered::<&DistanceJoint3D, Without<crate::TransientSceneEntity>>();
    let mut spring_3d = world.query_filtered::<&SpringJoint3D, Without<crate::TransientSceneEntity>>();
    let mut prismatic_3d = world.query_filtered::<&PrismaticJoint3D, Without<crate::TransientSceneEntity>>();
    let mut configurable_3d = world.query_filtered::<&ConfigurableJoint3D, Without<crate::TransientSceneEntity>>();
    let missing = |binding| match binding {
        RuntimeBodyBinding::Missing(id) => Some(id),
        RuntimeBodyBinding::Entity { entity, stable_id } if world.get::<LocalTransform>(entity).is_none() => Some(stable_id),
        _ => None,
    };
    occupied.extend(
        fixed.iter(world).map(|joint| joint.connected_body)
            .chain(hinge.iter(world).map(|joint| joint.connected_body))
            .chain(distance.iter(world).map(|joint| joint.connected_body))
            .chain(spring.iter(world).map(|joint| joint.connected_body))
            .chain(prismatic.iter(world).map(|joint| joint.connected_body))
            .chain(fixed_3d.iter(world).map(|joint| joint.connected_body))
            .chain(hinge_3d.iter(world).map(|joint| joint.connected_body))
            .chain(distance_3d.iter(world).map(|joint| joint.connected_body))
            .chain(spring_3d.iter(world).map(|joint| joint.connected_body))
            .chain(prismatic_3d.iter(world).map(|joint| joint.connected_body))
            .chain(configurable_3d.iter(world).map(|joint| joint.connected_body))
            .chain(relative.iter(world).map(|joint| relative_as_body(joint.connected_body)))
            .filter_map(missing),
    );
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
    let mut relative = world.query::<(Entity, &RelativeJoint2D)>();
    let mut fixed = world.query::<(Entity, &FixedJoint2D)>();
    let mut hinge = world.query::<(Entity, &HingeJoint2D)>();
    let mut distance = world.query::<(Entity, &DistanceJoint2D)>();
    let mut spring = world.query::<(Entity, &SpringJoint2D)>();
    let mut prismatic = world.query::<(Entity, &PrismaticJoint2D)>();
    let mut fixed_3d = world.query::<(Entity, &FixedJoint3D)>();
    let mut hinge_3d = world.query::<(Entity, &HingeJoint3D)>();
    let mut distance_3d = world.query::<(Entity, &DistanceJoint3D)>();
    let mut spring_3d = world.query::<(Entity, &SpringJoint3D)>();
    let mut prismatic_3d = world.query::<(Entity, &PrismaticJoint3D)>();
    let mut configurable_3d = world.query::<(Entity, &ConfigurableJoint3D)>();
    let needs_id = |(owner, binding)| matches!(binding, RuntimeBodyBinding::Entity { entity, .. }
        if world.get::<LocalTransform>(entity).is_some() && world.get::<SceneRecordId>(entity).is_none()
            && (targets.contains(&entity) || targets.contains(&owner)));
    if fixed.iter(world).map(|(owner, joint)| (owner, joint.connected_body))
        .chain(hinge.iter(world).map(|(owner, joint)| (owner, joint.connected_body)))
        .chain(distance.iter(world).map(|(owner, joint)| (owner, joint.connected_body)))
        .chain(spring.iter(world).map(|(owner, joint)| (owner, joint.connected_body)))
        .chain(prismatic.iter(world).map(|(owner, joint)| (owner, joint.connected_body)))
        .chain(relative.iter(world).map(|(owner, joint)| (owner, relative_as_body(joint.connected_body))))
        .chain(fixed_3d.iter(world).map(|(owner, joint)| (owner, joint.connected_body)))
        .chain(hinge_3d.iter(world).map(|(owner, joint)| (owner, joint.connected_body)))
        .chain(distance_3d.iter(world).map(|(owner, joint)| (owner, joint.connected_body)))
        .chain(spring_3d.iter(world).map(|(owner, joint)| (owner, joint.connected_body)))
        .chain(prismatic_3d.iter(world).map(|(owner, joint)| (owner, joint.connected_body)))
        .chain(configurable_3d.iter(world).map(|(owner, joint)| (owner, joint.connected_body)))
        .any(needs_id)
    {
        assign_document_ids(world);
    }
}

pub(crate) fn mark_targets_removed(world: &mut World, removed: &[Entity]) -> bool {
    if removed.is_empty() { return false; }
    let was_joint_owner = removed.iter().any(|&entity| {
        world.get::<FixedJoint3D>(entity).is_some()
            || world.get::<HingeJoint3D>(entity).is_some()
            || world.get::<DistanceJoint3D>(entity).is_some()
            || world.get::<SpringJoint3D>(entity).is_some()
            || world.get::<PrismaticJoint3D>(entity).is_some()
            || world.get::<ConfigurableJoint3D>(entity).is_some()
    });
    let ids: HashMap<_, _> = removed.iter().map(|&entity| (entity, record_id(world, entity))).collect();
    let changed = update_bindings(world, |binding| match binding {
        RuntimeBodyBinding::Entity { entity, .. } if let Some(&id) = ids.get(&entity) => RuntimeBodyBinding::Missing(id),
        _ => binding,
    });
    changed || was_joint_owner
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
    let changed = update_bindings(world, |mut binding| {
        rebind(&mut binding, handles, stable_ids);
        binding
    });
    if changed { sync_runtime_3d(world); }
}

pub(crate) fn sync_runtime_3d(world: &mut World) {
    if world.contains_resource::<PhysicsWorld3D>() {
        me_physics::sync_bodies_and_colliders_3d(world);
    }
}

pub(crate) fn relative_as_body(binding: RelativeBodyBinding2D) -> RuntimeBodyBinding {
    match binding {
        RelativeBodyBinding2D::World => RuntimeBodyBinding::Unassigned,
        RelativeBodyBinding2D::Entity { entity, stable_id } => RuntimeBodyBinding::Entity { entity, stable_id },
        RelativeBodyBinding2D::Missing(id) => RuntimeBodyBinding::Missing(id),
    }
}

pub(crate) fn relative_from_body(binding: RuntimeBodyBinding) -> RelativeBodyBinding2D {
    match binding {
        RuntimeBodyBinding::Unassigned => RelativeBodyBinding2D::World,
        RuntimeBodyBinding::Entity { entity, stable_id } => RelativeBodyBinding2D::Entity { entity, stable_id },
        RuntimeBodyBinding::Missing(id) => RelativeBodyBinding2D::Missing(id),
    }
}

fn update_bindings(world: &mut World, update: impl Fn(RuntimeBodyBinding) -> RuntimeBodyBinding) -> bool {
    for mut joint in world.query::<&mut RelativeJoint2D>().iter_mut(world) {
        let binding = relative_from_body(update(relative_as_body(joint.connected_body)));
        if binding != joint.connected_body { joint.connected_body = binding; }
    }
    for mut joint in world.query::<&mut FixedJoint2D>().iter_mut(world) {
        let binding = update(joint.connected_body);
        if binding != joint.connected_body { joint.connected_body = binding; }
    }
    for mut joint in world.query::<&mut HingeJoint2D>().iter_mut(world) {
        let binding = update(joint.connected_body);
        if binding != joint.connected_body { joint.connected_body = binding; }
    }
    for mut joint in world.query::<&mut DistanceJoint2D>().iter_mut(world) {
        let binding = update(joint.connected_body);
        if binding != joint.connected_body { joint.connected_body = binding; }
    }
    for mut joint in world.query::<&mut SpringJoint2D>().iter_mut(world) {
        let binding = update(joint.connected_body);
        if binding != joint.connected_body { joint.connected_body = binding; }
    }
    for mut joint in world.query::<&mut PrismaticJoint2D>().iter_mut(world) {
        let binding = update(joint.connected_body);
        if binding != joint.connected_body { joint.connected_body = binding; }
    }
    let mut changed = false;
    for mut joint in world.query::<&mut FixedJoint3D>().iter_mut(world) {
        let binding = update(joint.connected_body);
        if binding != joint.connected_body { joint.connected_body = binding; changed = true; }
    }
    for mut joint in world.query::<&mut HingeJoint3D>().iter_mut(world) {
        let binding = update(joint.connected_body);
        if binding != joint.connected_body { joint.connected_body = binding; changed = true; }
    }
    for mut joint in world.query::<&mut DistanceJoint3D>().iter_mut(world) {
        let binding = update(joint.connected_body);
        if binding != joint.connected_body { joint.connected_body = binding; changed = true; }
    }
    for mut joint in world.query::<&mut SpringJoint3D>().iter_mut(world) {
        let binding = update(joint.connected_body);
        if binding != joint.connected_body { joint.connected_body = binding; changed = true; }
    }
    for mut joint in world.query::<&mut PrismaticJoint3D>().iter_mut(world) {
        let binding = update(joint.connected_body);
        if binding != joint.connected_body { joint.connected_body = binding; changed = true; }
    }
    for mut joint in world.query::<&mut ConfigurableJoint3D>().iter_mut(world) {
        let binding = update(joint.connected_body);
        if binding != joint.connected_body { joint.connected_body = binding; changed = true; }
    }
    changed
}
