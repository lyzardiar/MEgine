//! Transaction helpers for Wave 13 components: `NetworkObject3D`, `NetworkTransform3D`.

use super::{InverseOp, TxError, entity_from_bits};
use crate::{NetworkObject3D, NetworkTransform3D};
use me_ecs::{Entity, World};
use std::collections::{HashMap, HashSet};

fn check_authored(world: &World, bits: u64) -> Result<Entity, TxError> {
    let entity = entity_from_bits(bits)?;
    if !crate::format::authored_scene_entity(world, entity) {
        return Err(TxError::UnknownEntity(bits));
    }
    Ok(entity)
}

fn is_valid_net_object(obj: &NetworkObject3D) -> bool {
    obj.sync_interval_secs.is_finite() && obj.sync_interval_secs > 0.0
}

fn is_valid_net_transform(nt: &NetworkTransform3D) -> bool {
    nt.interpolation_delay_secs.is_finite()
        && nt.interpolation_delay_secs >= 0.0
        && nt.reconciliation_threshold.is_finite()
        && nt.reconciliation_threshold >= 0.0
        && nt.position_threshold.is_finite()
        && nt.position_threshold >= 0.0
        && nt.rotation_threshold_deg.is_finite()
        && (0.0..=180.0).contains(&nt.rotation_threshold_deg)
}

pub(super) fn dry_network_object(
    world: &World,
    despawned: &HashSet<Entity>,
    staged: &mut HashMap<Entity, Option<NetworkObject3D>>,
    bits: u64,
    next: Option<&NetworkObject3D>,
) -> Result<bool, TxError> {
    let entity = check_authored(world, bits)?;
    if despawned.contains(&entity) {
        return Err(TxError::UnknownEntity(bits));
    }
    if next.is_some_and(|v| !is_valid_net_object(v)) {
        return Err(TxError::InvalidNetworkObject3D);
    }
    let prev = staged
        .entry(entity)
        .or_insert_with(|| world.get::<NetworkObject3D>(entity).cloned());
    let changed = prev.as_ref() != next;
    *prev = next.cloned();
    Ok(changed)
}

pub(super) fn apply_network_object(
    world: &mut World,
    bits: u64,
    next: Option<&NetworkObject3D>,
) -> Result<InverseOp, TxError> {
    let entity = check_authored(world, bits)?;
    if next.is_some_and(|v| !is_valid_net_object(v)) {
        return Err(TxError::InvalidNetworkObject3D);
    }
    let prev = world.get::<NetworkObject3D>(entity).cloned();
    if prev.as_ref() == next {
        return Ok(InverseOp::Noop);
    }
    restore_network_object(world, entity, next.cloned());
    Ok(InverseOp::RestoreNetworkObject3D(entity, prev.map(Box::new)))
}

pub(super) fn restore_network_object(
    world: &mut World,
    entity: Entity,
    value: Option<NetworkObject3D>,
) {
    if let Ok(mut owner) = world.get_entity_mut(entity) {
        if let Some(v) = value {
            owner.insert(v);
        } else {
            owner.remove::<NetworkObject3D>();
        }
    }
}

pub(super) fn dry_network_transform(
    world: &World,
    despawned: &HashSet<Entity>,
    staged: &mut HashMap<Entity, Option<NetworkTransform3D>>,
    bits: u64,
    next: Option<&NetworkTransform3D>,
) -> Result<bool, TxError> {
    let entity = check_authored(world, bits)?;
    if despawned.contains(&entity) {
        return Err(TxError::UnknownEntity(bits));
    }
    if next.is_some_and(|v| !is_valid_net_transform(v)) {
        return Err(TxError::InvalidNetworkTransform3D);
    }
    let prev = staged
        .entry(entity)
        .or_insert_with(|| world.get::<NetworkTransform3D>(entity).cloned());
    let changed = prev.as_ref() != next;
    *prev = next.cloned();
    Ok(changed)
}

pub(super) fn apply_network_transform(
    world: &mut World,
    bits: u64,
    next: Option<&NetworkTransform3D>,
) -> Result<InverseOp, TxError> {
    let entity = check_authored(world, bits)?;
    if next.is_some_and(|v| !is_valid_net_transform(v)) {
        return Err(TxError::InvalidNetworkTransform3D);
    }
    let prev = world.get::<NetworkTransform3D>(entity).cloned();
    if prev.as_ref() == next {
        return Ok(InverseOp::Noop);
    }
    restore_network_transform(world, entity, next.cloned());
    Ok(InverseOp::RestoreNetworkTransform3D(entity, prev.map(Box::new)))
}

pub(super) fn restore_network_transform(
    world: &mut World,
    entity: Entity,
    value: Option<NetworkTransform3D>,
) {
    if let Ok(mut owner) = world.get_entity_mut(entity) {
        if let Some(v) = value {
            owner.insert(v);
        } else {
            owner.remove::<NetworkTransform3D>();
        }
    }
}
