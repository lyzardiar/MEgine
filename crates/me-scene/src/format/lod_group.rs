//! Persist authored LOD data and remap member identities through scene operations.

use crate::record_keys::{record_id, scene_record_id};
use bevy_ecs::prelude::*;
use me_ecs::LocalTransform;
use me_render::{LodFadeMode, LodGroup, LodLevel, LodMemberRef};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub(crate) const LEVELS: &str = "lod_group.levels";

#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize,
    RkyvDeserialize,
)]
pub enum SerializedLodFadeMode {
    #[default]
    None,
    CrossFade,
}

impl From<LodFadeMode> for SerializedLodFadeMode {
    fn from(mode: LodFadeMode) -> Self {
        match mode {
            LodFadeMode::None => Self::None,
            LodFadeMode::CrossFade => Self::CrossFade,
        }
    }
}

impl From<SerializedLodFadeMode> for LodFadeMode {
    fn from(mode: SerializedLodFadeMode) -> Self {
        match mode {
            SerializedLodFadeMode::None => Self::None,
            SerializedLodFadeMode::CrossFade => Self::CrossFade,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct SerializedLodGroup {
    pub local_center: [f32; 3],
    pub local_diameter: f32,
    pub levels: Vec<SerializedLodLevel>,
    #[serde(default)]
    pub fade_mode: SerializedLodFadeMode,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct SerializedLodLevel {
    pub min_screen_height: f32,
    pub members: Vec<SerializedLodMemberRef>,
    #[serde(default)]
    pub fade_transition_width: f32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum SerializedLodMemberRef {
    Entity(u64),
    Missing(u64),
}

impl SerializedLodGroup {
    pub(crate) fn map_members(&mut self, mut map: impl FnMut(&str, u64, bool) -> Option<(u64, bool)>) {
        for member in self.levels.iter_mut().flat_map(|level| &mut level.members) {
            let (id, missing) = match *member {
                SerializedLodMemberRef::Entity(id) => (id, false),
                SerializedLodMemberRef::Missing(id) => (id, true),
            };
            *member = match map(LEVELS, id, missing) {
                Some((id, false)) => SerializedLodMemberRef::Entity(id),
                Some((id, true)) => SerializedLodMemberRef::Missing(id),
                None => SerializedLodMemberRef::Missing(id),
            };
        }
    }
}

fn live_target(world: &World, entity: Entity, stable_id: u64) -> bool {
    world.get::<LocalTransform>(entity).is_some() && record_id(world, entity) == stable_id
}

pub(super) fn capture(world: &World, group: &LodGroup, target_id: impl Fn(Entity) -> Option<u64>) -> SerializedLodGroup {
    let levels = group.levels.iter().map(|level| {
        let members = level.members.iter().map(|member| match *member {
            LodMemberRef::Missing(id) => SerializedLodMemberRef::Missing(id),
            LodMemberRef::Resolved { entity, stable_id } => target_id(entity).filter(|_| live_target(world, entity, stable_id))
                .map_or(SerializedLodMemberRef::Missing(stable_id), SerializedLodMemberRef::Entity),
        }).collect();
        SerializedLodLevel {
            min_screen_height: level.min_screen_height,
            members,
            fade_transition_width: level.fade_transition_width,
        }
    }).collect();
    SerializedLodGroup {
        local_center: group.local_center,
        local_diameter: group.local_diameter,
        levels,
        fade_mode: group.fade_mode.into(),
    }
}

pub(super) fn resolve(group: &SerializedLodGroup, target: impl Fn(u64) -> Option<(Entity, u64)>, missing_id: impl Fn(u64) -> u64) -> LodGroup {
    let levels = group.levels.iter().map(|level| {
        let members = level.members.iter().map(|member| match *member {
            SerializedLodMemberRef::Missing(id) => LodMemberRef::Missing(id),
            SerializedLodMemberRef::Entity(id) => target(id).map_or_else(|| LodMemberRef::Missing(missing_id(id)),
                |(entity, stable_id)| LodMemberRef::Resolved { entity, stable_id }),
        }).collect();
        LodLevel {
            min_screen_height: level.min_screen_height,
            members,
            fade_transition_width: level.fade_transition_width,
        }
    }).collect();
    LodGroup {
        local_center: group.local_center,
        local_diameter: group.local_diameter,
        levels,
        fade_mode: group.fade_mode.into(),
    }
}

pub(crate) fn reserve_missing_ids(world: &mut World, occupied: &mut HashSet<u64>) {
    occupied.extend(world.query_filtered::<&LodGroup, Without<crate::TransientSceneEntity>>().iter(world).flat_map(|group| &group.levels).flat_map(|level| &level.members).filter_map(|member| match *member {
        LodMemberRef::Missing(id) => Some(id),
        LodMemberRef::Resolved { entity, stable_id } if !live_target(world, entity, stable_id) => Some(stable_id),
        _ => None,
    }));
}

pub(crate) fn reassign_world(world: &mut World, ids: &HashMap<Entity, (u64, u64)>) {
    if ids.is_empty() { return; }
    for mut group in world.query::<&mut LodGroup>().iter_mut(world) {
        let mut changed = false;
        for member in group.bypass_change_detection().levels.iter_mut().flat_map(|level| &mut level.members) {
            if let LodMemberRef::Resolved { entity, stable_id } = member
                && let Some(&(before, id)) = ids.get(entity) && *stable_id == before
            {
                *stable_id = id;
                changed = true;
            }
        }
        if changed { group.set_changed(); }
    }
}

pub(crate) fn rebind(group: &mut LodGroup, entities: &HashMap<u64, Entity>) -> bool {
    let mut changed = false;
    for member in group.levels.iter_mut().flat_map(|level| &mut level.members) {
        if let LodMemberRef::Resolved { entity, .. } = member && let Some(&restored) = entities.get(&entity.to_bits()) {
            *entity = restored;
            changed = true;
        }
    }
    changed
}

pub(crate) fn rebind_world(world: &mut World, entities: &HashMap<u64, Entity>) {
    if entities.is_empty() { return; }
    for mut group in world.query::<&mut LodGroup>().iter_mut(world) {
        if rebind(group.bypass_change_detection(), entities) { group.set_changed(); }
    }
}

pub(crate) fn prepare_removal(world: &mut World, removed: Entity) {
    if scene_record_id(world, removed).is_none() && world.query_filtered::<&LodGroup, Without<crate::TransientSceneEntity>>().iter(world).flat_map(|group| &group.levels)
        .any(|level| level.members.contains(&LodMemberRef::Resolved { entity: removed, stable_id: removed.to_bits() }))
    {
        crate::record_keys::assign_document_ids(world);
    }
}

#[derive(Clone, Debug)]
pub(crate) struct RemovedLodGroup {
    own: Option<LodGroup>,
    references: Vec<(Entity, usize, usize)>,
}

impl RemovedLodGroup {
    pub(crate) fn detach(world: &mut World, entity: Entity) -> Self {
        let own = world.get::<LodGroup>(entity).cloned();
        let stable_id = record_id(world, entity);
        let mut references = Vec::new();
        for (owner, mut group) in world.query_filtered::<(Entity, &mut LodGroup), Without<crate::TransientSceneEntity>>().iter_mut(world) {
            if owner == entity { continue; }
            for (level_index, level) in group.bypass_change_detection().levels.iter_mut().enumerate() {
                for (index, member) in level.members.iter_mut().enumerate() {
                    if *member == (LodMemberRef::Resolved { entity, stable_id }) {
                        *member = LodMemberRef::Missing(stable_id);
                        references.push((owner, level_index, index));
                    }
                }
            }
            if references.last().is_some_and(|&(last, _, _)| last == owner) { group.set_changed(); }
        }
        Self { own, references }
    }

    pub(crate) fn restore(self, world: &mut World, entity: Entity) {
        if let Some(group) = self.own { world.entity_mut(entity).insert(group); }
        let stable_id = record_id(world, entity);
        for (owner, level, index) in self.references {
            if let Some(mut group) = world.get_mut::<LodGroup>(owner)
                && let Some(member) = group.levels.get_mut(level).and_then(|level| level.members.get_mut(index))
                && *member == LodMemberRef::Missing(stable_id)
            {
                *member = LodMemberRef::Resolved { entity, stable_id };
            }
        }
    }

    pub(crate) fn rebind(&mut self, entities: &HashMap<u64, Entity>) {
        if let Some(group) = &mut self.own { rebind(group, entities); }
        for (owner, _, _) in &mut self.references {
            if let Some(&restored) = entities.get(&owner.to_bits()) { *owner = restored; }
        }
    }
}
