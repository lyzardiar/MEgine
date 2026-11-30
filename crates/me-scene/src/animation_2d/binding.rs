//! Scene-local authored slots and generation-safe runtime targets.

use bevy_ecs::prelude::*;
use me_anim::anim2d::{ClipRef, ControllerRef};
use me_ecs::{LocalTransform, WorldTransform};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum AnimationDriver2D {
    #[default]
    Unassigned,
    Timeline(ClipRef),
    Animator(ControllerRef),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum AnimationTarget2D {
    Entity(u64),
    Missing(u64),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct SerializedAnimationBinding2D {
    pub slot: u32,
    pub target: AnimationTarget2D,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct SerializedAnimationPlayer2D {
    pub driver: AnimationDriver2D,
    pub enabled: bool,
    pub play_on_awake: bool,
    pub speed: f32,
    pub bindings: Vec<SerializedAnimationBinding2D>,
}

impl Default for SerializedAnimationPlayer2D {
    fn default() -> Self {
        Self { driver: AnimationDriver2D::Unassigned, enabled: true, play_on_awake: true, speed: 1.0, bindings: Vec::new() }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuntimeAnimationTarget2D {
    Entity { entity: Entity, stable_id: u64 },
    Missing(u64),
}

impl RuntimeAnimationTarget2D {
    pub fn bind(entity: Entity) -> Self {
        Self::Entity { entity, stable_id: entity.to_bits() }
    }

    pub fn stable_id(self) -> u64 {
        match self {
            Self::Entity { stable_id, .. } | Self::Missing(stable_id) => stable_id,
        }
    }

    pub fn target(self, world: &World) -> Option<Entity> {
        let Self::Entity { entity, .. } = self else { return None };
        world.get::<LocalTransform>(entity).map(|_| entity)
    }
}

#[derive(Component, Clone, Debug, PartialEq)]
#[require(LocalTransform, WorldTransform)]
pub struct AnimationPlayer2D {
    pub driver: AnimationDriver2D,
    pub enabled: bool,
    pub play_on_awake: bool,
    pub speed: f32,
    bindings: BTreeMap<u32, RuntimeAnimationTarget2D>,
}

impl Default for AnimationPlayer2D {
    fn default() -> Self { SerializedAnimationPlayer2D::default().resolve(|_| None) }
}

impl AnimationPlayer2D {
    pub fn bindings(&self) -> &BTreeMap<u32, RuntimeAnimationTarget2D> { &self.bindings }

    pub fn set_binding(&mut self, slot: u32, target: Option<RuntimeAnimationTarget2D>) {
        if slot == 0 { return; }
        if let Some(target) = target { self.bindings.insert(slot, target); }
        else { self.bindings.remove(&slot); }
    }

    pub fn serialize(&self, world: &World) -> SerializedAnimationPlayer2D {
        self.serialize_with(|entity| world.get::<LocalTransform>(entity).map(|_| entity.to_bits()))
    }

    pub(crate) fn serialize_with(&self, id_of: impl Fn(Entity) -> Option<u64>) -> SerializedAnimationPlayer2D {
        let bindings = self.bindings.iter().map(|(&slot, &target)| {
            let id = match target {
                RuntimeAnimationTarget2D::Entity { entity, .. } => id_of(entity),
                RuntimeAnimationTarget2D::Missing(_) => None,
            };
            let target = id.map_or(AnimationTarget2D::Missing(target.stable_id()), AnimationTarget2D::Entity);
            SerializedAnimationBinding2D { slot, target }
        }).collect();
        SerializedAnimationPlayer2D { driver: self.driver.clone(), enabled: self.enabled, play_on_awake: self.play_on_awake, speed: valid_speed(self.speed), bindings }
    }

    pub(crate) fn rebind_scene_entities(&mut self, entities: &HashMap<u64, Entity>) {
        for target in self.bindings.values_mut() {
            if let RuntimeAnimationTarget2D::Entity { entity, .. } = target
                && let Some(&replacement) = entities.get(&entity.to_bits())
            {
                *entity = replacement;
            }
        }
    }

    /// Retain the authored IDs of incoming slots for the deletion's inverse.
    pub(crate) fn mark_removed(&mut self, removed: Entity) -> Vec<(u32, u64)> {
        self.bindings.iter_mut().filter_map(|(&slot, target)| {
            let RuntimeAnimationTarget2D::Entity { entity, stable_id } = *target else { return None };
            if entity != removed { return None; }
            *target = RuntimeAnimationTarget2D::Missing(stable_id);
            Some((slot, stable_id))
        }).collect()
    }
}

impl SerializedAnimationPlayer2D {
    pub fn resolve(&self, resolve: impl Fn(u64) -> Option<Entity>) -> AnimationPlayer2D {
        let mut bindings = BTreeMap::new();
        for binding in &self.bindings {
            if binding.slot == 0 { continue; }
            let target = match binding.target {
                AnimationTarget2D::Entity(stable_id) => resolve(stable_id).map_or(RuntimeAnimationTarget2D::Missing(stable_id), |entity| {
                    RuntimeAnimationTarget2D::Entity { entity, stable_id }
                }),
                AnimationTarget2D::Missing(id) => RuntimeAnimationTarget2D::Missing(id),
            };
            bindings.entry(binding.slot).or_insert(target);
        }
        AnimationPlayer2D { driver: self.driver.clone(), enabled: self.enabled, play_on_awake: self.play_on_awake, speed: valid_speed(self.speed), bindings }
    }
}

pub(crate) fn valid_speed(speed: f32) -> f32 {
    if speed.is_finite() { speed.clamp(0.0, 16.0) } else { 0.0 }
}
