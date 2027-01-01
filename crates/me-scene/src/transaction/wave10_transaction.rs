//! Transaction helpers for Wave 10 animation/timeline components:
//! `MorphTargets3D`, `HumanoidAvatar3D`, and `TimelineDirector`.

use super::{InverseOp, TxError, entity_from_bits};
use crate::record_keys::record_id;
use crate::{HumanoidAvatar3D, SerializedTimelineDirector, TimelineDirector};
use me_anim::MorphTargets3D;
use me_ecs::{Entity, World};
use std::collections::HashMap;

pub(super) fn is_valid_morph_targets(morph: &MorphTargets3D) -> bool {
    let unit = |w: f32| w.is_finite() && (0.0..=1.0).contains(&w);
    morph.weights.len() <= morph.names.len()
        && morph.default_weights.len() <= morph.names.len()
        && morph.names.iter().all(|n| !n.trim().is_empty())
        && morph.weights.iter().copied().all(unit)
        && morph.default_weights.iter().copied().all(unit)
}

pub(super) fn changed_morph_targets(
    previous: Option<&MorphTargets3D>,
    next: Option<&MorphTargets3D>,
) -> Result<bool, TxError> {
    if next.is_some_and(|v| !is_valid_morph_targets(v)) {
        return Err(TxError::InvalidMorphTargets3D);
    }
    Ok(previous != next)
}

pub(super) fn apply_morph_targets(
    world: &mut World,
    bits: u64,
    morph: Option<&MorphTargets3D>,
) -> Result<InverseOp, TxError> {
    let entity = entity_from_bits(bits)?;
    if !crate::format::authored_scene_entity(world, entity) {
        return Err(TxError::UnknownEntity(bits));
    }
    let previous = world.get::<MorphTargets3D>(entity);
    if !changed_morph_targets(previous, morph)? {
        return Ok(InverseOp::Noop);
    }
    let previous = previous.cloned().map(Box::new);
    restore_morph_targets(world, entity, morph.cloned());
    Ok(InverseOp::RestoreMorphTargets3D(entity, previous))
}

pub(super) fn restore_morph_targets(
    world: &mut World,
    entity: Entity,
    morph: Option<MorphTargets3D>,
) {
    if let Ok(mut owner) = world.get_entity_mut(entity) {
        if let Some(morph) = morph {
            owner.insert(morph);
        } else {
            owner.remove::<MorphTargets3D>();
        }
    }
}

pub(super) fn changed_humanoid_avatar(
    previous: Option<&HumanoidAvatar3D>,
    next: Option<&HumanoidAvatar3D>,
) -> Result<bool, TxError> {
    if next.is_some_and(|v| !v.is_valid()) {
        return Err(TxError::InvalidHumanoidAvatar3D);
    }
    Ok(previous != next)
}

pub(super) fn apply_humanoid_avatar(
    world: &mut World,
    bits: u64,
    avatar: Option<&HumanoidAvatar3D>,
) -> Result<InverseOp, TxError> {
    let entity = entity_from_bits(bits)?;
    if !crate::format::authored_scene_entity(world, entity) {
        return Err(TxError::UnknownEntity(bits));
    }
    let previous = world.get::<HumanoidAvatar3D>(entity);
    if !changed_humanoid_avatar(previous, avatar)? {
        return Ok(InverseOp::Noop);
    }
    let previous = previous.cloned().map(Box::new);
    restore_humanoid_avatar(world, entity, avatar.cloned());
    Ok(InverseOp::RestoreHumanoidAvatar3D(entity, previous))
}

pub(super) fn restore_humanoid_avatar(
    world: &mut World,
    entity: Entity,
    avatar: Option<HumanoidAvatar3D>,
) {
    if let Ok(mut owner) = world.get_entity_mut(entity) {
        if let Some(avatar) = avatar {
            owner.insert(avatar);
        } else {
            owner.remove::<HumanoidAvatar3D>();
        }
    }
}

pub(super) fn changed_timeline_director(
    previous: Option<&SerializedTimelineDirector>,
    next: Option<&SerializedTimelineDirector>,
) -> Result<bool, TxError> {
    if next.is_some_and(|v| !v.is_valid()) {
        return Err(TxError::InvalidTimelineDirector);
    }
    Ok(previous != next)
}

pub(super) fn capture_serialized_director(world: &World, entity: Entity) -> Option<SerializedTimelineDirector> {
    world.get::<TimelineDirector>(entity).map(|d| d.serialize_with(|target| world.get_entity(target).ok().map(|_| record_id(world, target))))
}

pub(super) fn apply_timeline_director(
    world: &mut World,
    bits: u64,
    director: Option<&SerializedTimelineDirector>,
) -> Result<InverseOp, TxError> {
    let entity = entity_from_bits(bits)?;
    if !crate::format::authored_scene_entity(world, entity) {
        return Err(TxError::UnknownEntity(bits));
    }
    let previous = capture_serialized_director(world, entity);
    if !changed_timeline_director(previous.as_ref(), director)? {
        return Ok(InverseOp::Noop);
    }
    restore_timeline_director(world, entity, director.cloned());
    Ok(InverseOp::RestoreTimelineDirector(entity, previous.map(Box::new)))
}

pub(super) fn restore_timeline_director(
    world: &mut World,
    entity: Entity,
    director: Option<SerializedTimelineDirector>,
) {
    let preserved = world.get::<TimelineDirector>(entity).map(|prev| {
        (prev.asset_guid, prev.asset_path.clone(), prev.loaded_asset.clone(), prev.time)
    });
    let resolved = director.map(|cfg| {
        let mut by_stable = HashMap::new();
        for e in world.query::<Entity>().iter(world) {
            if crate::format::authored_scene_entity(world, e) {
                by_stable.insert(record_id(world, e), e);
            }
        }
        let mut next = cfg.resolve(|id| by_stable.get(&id).copied());
        if let Some((prev_guid, prev_path, prev_asset, prev_time)) = preserved
            && prev_guid == next.asset_guid
            && prev_path == next.asset_path
        {
            next.loaded_asset = prev_asset;
            next.time = prev_time;
        }
        next
    });
    if let Ok(mut owner) = world.get_entity_mut(entity) {
        if let Some(director) = resolved {
            owner.insert(director);
        } else {
            owner.remove::<TimelineDirector>();
        }
    }
}
