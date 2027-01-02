//! Transaction helpers for Wave 10 animation/timeline components:
//! `MorphTargets3D`, `HumanoidAvatar3D`, and `TimelineDirector`.

use super::component_op::{check_authored, restore_component, simple_component_tx, validate_if_some};
use super::{InverseOp, TxError};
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

simple_component_tx!(some_boxed changed_morph_targets, dry_morph_targets, apply_morph_targets, restore_morph_targets, MorphTargets3D, RestoreMorphTargets3D, TxError::InvalidMorphTargets3D, is_valid_morph_targets, ());
simple_component_tx!(some_boxed changed_humanoid_avatar, dry_humanoid_avatar, apply_humanoid_avatar, restore_humanoid_avatar, HumanoidAvatar3D, RestoreHumanoidAvatar3D, TxError::InvalidHumanoidAvatar3D, HumanoidAvatar3D::is_valid, ());

pub(super) fn changed_timeline_director(
    previous: Option<&SerializedTimelineDirector>,
    next: Option<&SerializedTimelineDirector>,
) -> Result<bool, TxError> {
    validate_if_some(previous, next, SerializedTimelineDirector::is_valid, TxError::InvalidTimelineDirector)
}

pub(super) fn capture_serialized_director(world: &World, entity: Entity) -> Option<SerializedTimelineDirector> {
    world.get::<TimelineDirector>(entity).map(|d| d.serialize_with(|target| world.get_entity(target).ok().map(|_| record_id(world, target))))
}

pub(super) fn apply_timeline_director(world: &mut World, bits: u64, director: Option<&SerializedTimelineDirector>) -> Result<InverseOp, TxError> {
    let entity = check_authored(world, bits)?;
    let previous = capture_serialized_director(world, entity);
    if !changed_timeline_director(previous.as_ref(), director)? {
        return Ok(InverseOp::Noop);
    }
    restore_timeline_director(world, entity, director.cloned());
    Ok(InverseOp::RestoreTimelineDirector(entity, previous.map(Box::new)))
}

pub(super) fn restore_timeline_director(world: &mut World, entity: Entity, director: Option<SerializedTimelineDirector>) {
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
    restore_component(world, entity, resolved);
}
