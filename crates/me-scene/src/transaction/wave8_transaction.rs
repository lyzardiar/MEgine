//! Transaction helpers for Wave 8 3D rendering components:
//! `WaterSurface3D`, `FoliageSway3D`, and `InstancedFoliage3D`.

use super::{InverseOp, TxError, entity_from_bits};
use me_ecs::{Entity, World};
use me_render::{FoliageSway3D, InstancedFoliage3D, WaterSurface3D};

pub(super) fn changed_water(
    previous: Option<&WaterSurface3D>,
    next: Option<&WaterSurface3D>,
) -> bool {
    previous != next
}

pub(super) fn apply_water(
    world: &mut World,
    bits: u64,
    water: Option<&WaterSurface3D>,
) -> Result<InverseOp, TxError> {
    let entity = entity_from_bits(bits)?;
    if !crate::format::authored_scene_entity(world, entity) {
        return Err(TxError::UnknownEntity(bits));
    }
    let previous = world.get::<WaterSurface3D>(entity);
    if !changed_water(previous, water) {
        return Ok(InverseOp::Noop);
    }
    let previous = previous.copied().map(Box::new);
    restore_water(world, entity, water.copied());
    Ok(InverseOp::RestoreWaterSurface3D(entity, previous))
}

pub(super) fn restore_water(world: &mut World, entity: Entity, water: Option<WaterSurface3D>) {
    if let Ok(mut owner) = world.get_entity_mut(entity) {
        if let Some(water) = water {
            owner.insert(water);
        } else {
            owner.remove::<WaterSurface3D>();
        }
    }
}

pub(super) fn changed_foliage_sway(
    previous: Option<&FoliageSway3D>,
    next: Option<&FoliageSway3D>,
) -> bool {
    previous != next
}

pub(super) fn apply_foliage_sway(
    world: &mut World,
    bits: u64,
    sway: Option<&FoliageSway3D>,
) -> Result<InverseOp, TxError> {
    let entity = entity_from_bits(bits)?;
    if !crate::format::authored_scene_entity(world, entity) {
        return Err(TxError::UnknownEntity(bits));
    }
    let previous = world.get::<FoliageSway3D>(entity);
    if !changed_foliage_sway(previous, sway) {
        return Ok(InverseOp::Noop);
    }
    let previous = previous.copied().map(Box::new);
    restore_foliage_sway(world, entity, sway.copied());
    Ok(InverseOp::RestoreFoliageSway3D(entity, previous))
}

pub(super) fn restore_foliage_sway(world: &mut World, entity: Entity, sway: Option<FoliageSway3D>) {
    if let Ok(mut owner) = world.get_entity_mut(entity) {
        if let Some(sway) = sway {
            owner.insert(sway);
        } else {
            owner.remove::<FoliageSway3D>();
        }
    }
}

pub(super) fn changed_instanced_foliage(
    previous: Option<&InstancedFoliage3D>,
    next: Option<&InstancedFoliage3D>,
) -> bool {
    previous != next
}

pub(super) fn apply_instanced_foliage(
    world: &mut World,
    bits: u64,
    foliage: Option<&InstancedFoliage3D>,
) -> Result<InverseOp, TxError> {
    let entity = entity_from_bits(bits)?;
    if !crate::format::authored_scene_entity(world, entity) {
        return Err(TxError::UnknownEntity(bits));
    }
    let previous = world.get::<InstancedFoliage3D>(entity);
    if !changed_instanced_foliage(previous, foliage) {
        return Ok(InverseOp::Noop);
    }
    let previous = previous.cloned().map(Box::new);
    restore_instanced_foliage(world, entity, foliage.cloned());
    Ok(InverseOp::RestoreInstancedFoliage3D(entity, previous))
}

pub(super) fn restore_instanced_foliage(
    world: &mut World,
    entity: Entity,
    foliage: Option<InstancedFoliage3D>,
) {
    if let Ok(mut owner) = world.get_entity_mut(entity) {
        if let Some(foliage) = foliage {
            owner.insert(foliage);
        } else {
            owner.remove::<InstancedFoliage3D>();
        }
    }
}
