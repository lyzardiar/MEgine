//! Stable document IDs used by particle sub-emitter slots.

use crate::{EntityRecord, format::SceneFormatError, record_keys::scene_record_id};
use bevy_ecs::prelude::*;
use me_ecs::{LocalTransform, SceneRecordId};
use me_vfx::{ParticleSubEmitterSlot2D, ParticleSubEmitterTarget2D as Target, ParticleSystem2D};
use std::collections::{HashMap, HashSet};

pub(crate) const COLLISION: &str = "particle_system_2d.sub_emitters.on_collision";
pub(crate) const LIFETIME: &str = "particle_system_2d.sub_emitters.on_lifetime_end";

pub(crate) fn is_slot(key: &str) -> bool { matches!(key, COLLISION | LIFETIME) }

pub(crate) fn slots(particle: &ParticleSystem2D) -> [(&'static str, Option<ParticleSubEmitterSlot2D>); 2] {
    [(COLLISION, particle.sub_emitters.on_collision), (LIFETIME, particle.sub_emitters.on_lifetime_end)]
}

pub(crate) fn map_slots(particle: &mut ParticleSystem2D, mut map: impl FnMut(&str, u64, bool) -> Option<(u64, bool)>) {
    for (key, slot) in [(COLLISION, &mut particle.sub_emitters.on_collision), (LIFETIME, &mut particle.sub_emitters.on_lifetime_end)] {
        if let Some(old) = *slot {
            *slot = map(key, old.target.record_id(), matches!(old.target, Target::Missing(_)))
                .map(|(id, missing)| ParticleSubEmitterSlot2D { target: if missing { Target::Missing(id) } else { Target::Entity(id) }, ..old });
        }
    }
}

pub(crate) fn has_slots(record: &EntityRecord) -> bool {
    record.particle_system_2d.as_ref().is_some_and(|particle| !particle.sub_emitters.is_empty())
}

pub(crate) fn outside_target(records: &[EntityRecord], id_of: impl Fn(&EntityRecord) -> u64) -> Option<(u64, &'static str, u64)> {
    if !records.iter().any(has_slots) { return None; }
    let ids: HashSet<_> = records.iter().map(&id_of).collect();
    for record in records {
        if let Some(particle) = &record.particle_system_2d {
            for (key, slot) in slots(particle) {
                if let Some(slot) = slot && !ids.contains(&slot.target.record_id()) { return Some((id_of(record), key, slot.target.record_id())); }
            }
        }
    }
    None
}

pub(crate) fn validate_prefab_closure(records: &[EntityRecord]) -> Result<(), SceneFormatError> {
    if let Some((owner, key, target)) = outside_target(records, |record| record.stable_id) {
        return Err(SceneFormatError::InvalidPrefab(format!("entity {owner}: {key} targets record {target} outside the template")));
    }
    Ok(())
}

pub(crate) fn remap_live(world: &mut World, owners: impl IntoIterator<Item = Entity>, ids: &HashMap<u64, u64>) {
    if ids.is_empty() { return; }
    for owner in owners {
        let Some(old) = world.get::<ParticleSystem2D>(owner) else { continue; };
        let mut next = old.clone();
        map_slots(&mut next, |_, id, missing| Some((ids.get(&id).copied().unwrap_or(id), missing)));
        if next.sub_emitters != old.sub_emitters { world.entity_mut(owner).insert(next); }
    }
}

pub(crate) fn validate_edit<'a>(world: &World, owner: Entity, before: Option<&ParticleSystem2D>, after: &ParticleSystem2D,
    settings: impl Fn(Entity) -> Option<&'a ParticleSystem2D>) -> Result<(), crate::transaction::TxError>
{
    if after.sub_emitters.is_empty() { return Ok(()); }
    for ((key, next), (_, prior)) in slots(after).into_iter().zip(before.map_or([(COLLISION, None), (LIFETIME, None)], slots)) {
        let Some(next) = next else { continue; };
        if after.trigger_only && !before.is_some_and(|before| before.trigger_only && prior == Some(next)) {
            return Err(crate::transaction::TxError::InvalidSubEmitterReference { entity: owner.to_bits(), key, reason: "SubEmitterTargetIneligible" });
        }
        if prior.is_some_and(|prior| prior.target == next.target) { continue; }
        let id = next.target.record_id();
        let reason = if scene_record_id(world, owner) == Some(id) { "SubEmitterSelfReference" }
        else if let Some(target) = unique_record(world, id) {
            if settings(target).is_some_and(|p| p.trigger_only && p.sub_emitters.is_empty() && p.validate().is_ok()) { continue; }
            "SubEmitterTargetIneligible"
        } else { "SubEmitterTargetMissing" };
        return Err(crate::transaction::TxError::InvalidSubEmitterReference { entity: owner.to_bits(), key, reason });
    }
    Ok(())
}

fn unique_record(world: &World, id: u64) -> Option<Entity> {
    #[allow(deprecated)]
    let mut found = world.iter_entities().filter(|entity| entity.contains::<LocalTransform>() && entity.get::<SceneRecordId>().is_some_and(|record| record.0 == id));
    let entity = found.next()?.id();
    found.next().is_none().then_some(entity)
}
