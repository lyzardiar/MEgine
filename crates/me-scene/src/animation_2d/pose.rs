//! Pure sampling and diagnostics, usable with the author world shared read-only.

use super::{AnimationChannel2D, AnimationPlayer2D, AnimationValue2D, SpriteFaults2D};
use crate::{SceneActive, UiCanvas};
use bevy_ecs::prelude::*;
use me_anim::anim2d::{AnimationClip2D, TrackProperty2D, TrackSample2D};
use me_base::AssetGuid;
use me_ecs::ParentEntity;
use me_render::{QuadChannel2D, QuadVisualOverrides2D, sprite_assets::SpriteReference};
use std::collections::{HashMap, HashSet, hash_map::Entry};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum AnimationFaultKind2D {
    BindingMissing,
    TargetMissing,
    ComponentMissing,
    UnsupportedTargetProperty,
    TargetInactive,
    MissingSpriteSlice,
    MotionMissing,
    Overridden,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct AnimationFaultKey2D {
    pub player: Entity,
    pub asset: AssetGuid,
    pub slot: Option<u32>,
    pub target_id: Option<u64>,
    pub property: Option<TrackProperty2D>,
    pub kind: AnimationFaultKind2D,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnimationDiagnostic2D {
    pub key: AnimationFaultKey2D,
    pub target: Option<Entity>,
    pub winner: Option<Entity>,
    pub sprite: Option<SpriteReference>,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnimationWrite2D {
    pub channel: AnimationChannel2D,
    pub player: Entity,
    pub slot: u32,
    pub value: AnimationValue2D,
}

#[derive(Clone, Debug, Default)]
pub struct AnimationPose2D {
    writes: Vec<AnimationWrite2D>,
    diagnostics: Vec<AnimationDiagnostic2D>,
    winners: HashMap<AnimationChannel2D, Entity>,
}

impl AnimationPose2D {
    pub fn writes(&self) -> &[AnimationWrite2D] { &self.writes }

    pub(super) fn drives(&self, channel: &AnimationChannel2D) -> bool { self.winners.contains_key(channel) }

    pub fn diagnostics(&self) -> &[AnimationDiagnostic2D] { &self.diagnostics }

    /// Apply the pose only to an isolated preview world restored from an author snapshot.
    /// The map is the one returned by restore_scene_snapshot for that preview world.
    pub fn apply_to_preview(&self, preview: &mut World, entities: &HashMap<u64, Entity>) {
        for write in &self.writes {
            if let Some(&target) = entities.get(&write.channel.target.to_bits()) {
                AnimationChannel2D { target, ..write.channel }.write(preview, &write.value);
            }
        }
        self.publish_visuals(preview, |target| entities.get(&target.to_bits()).copied());
    }

    pub(super) fn publish_visuals(&self, world: &mut World, remap: impl Fn(Entity) -> Option<Entity>) {
        use TrackProperty2D::*;
        let mut visuals = QuadVisualOverrides2D::default();
        for write in &self.writes {
            let kind = match write.channel.property {
                SpriteRgb => QuadChannel2D::Sprite,
                ImageRgb => QuadChannel2D::Image,
                TextRgb => QuadChannel2D::Text,
                _ => continue,
            };
            if let Some(target) = remap(write.channel.target) { visuals.mark_linear_rgb(target, kind); }
        }
        for fault in &self.diagnostics {
            let (Some(target), Some(property), Some(sprite)) = (fault.target, fault.key.property, fault.sprite.as_ref()) else { continue };
            if self.drives(&AnimationChannel2D { target, property }) { continue; }
            let kind = match property {
                SpriteFrame => QuadChannel2D::Sprite,
                ImageFrame => QuadChannel2D::Image,
                _ => continue,
            };
            if let Some(target) = remap(target) { visuals.mark_missing_frame(target, kind, sprite.clone()); }
        }
        if visuals.is_empty() { world.remove_resource::<QuadVisualOverrides2D>(); }
        else { world.insert_resource(visuals); }
    }

    pub(super) fn motion_missing(&mut self, player: Entity, asset: AssetGuid, detail: String) {
        self.diagnostics.push(AnimationDiagnostic2D {
            key: AnimationFaultKey2D { player, asset, slot: None, target_id: None, property: None, kind: AnimationFaultKind2D::MotionMissing },
            target: None, winner: None, sprite: None, detail,
        });
    }

    pub(super) fn sample(&mut self, world: &World, owner: Entity, player: &AnimationPlayer2D, asset: AssetGuid, samples: impl Iterator<Item = TrackSample2D>, sprite_faults: &SpriteFaults2D) {
        for sample in samples {
            let value = AnimationValue2D::from(sample.value);
            let (target, target_id) = if sample.slot == 0 {
                (Some(owner), Some(owner.to_bits()))
            } else {
                player.bindings().get(&sample.slot).map_or((None, None), |target| (target.target(world), Some(target.stable_id())))
            };
            let key = |kind| AnimationFaultKey2D {
                player: owner, asset, slot: Some(sample.slot), target_id, property: Some(sample.property), kind,
            };
            let mut fault = |kind, winner, sprite, detail| {
                self.diagnostics.push(AnimationDiagnostic2D { key: key(kind), target, winner, sprite, detail });
            };
            let channel = match resolve_channel(world, target, target_id, sample.property) {
                Ok(channel) => channel,
                Err(kind) => { fault(kind, None, None, String::new()); continue; }
            };
            if let AnimationValue2D::Sprite(reference) = &value && let Some(error) = sprite_faults.get(reference) {
                fault(AnimationFaultKind2D::MissingSpriteSlice, None, Some(reference.clone()), error.clone());
                continue;
            }
            match self.winners.entry(channel) {
                Entry::Vacant(winner) => {
                    winner.insert(owner);
                    self.writes.push(AnimationWrite2D { channel, player: owner, slot: sample.slot, value });
                }
                Entry::Occupied(winner) => {
                    let winner = *winner.get();
                    fault(AnimationFaultKind2D::Overridden, Some(winner), None, String::new());
                }
            }
        }
    }
}

/// Sample an in-memory Clip at an exact authored tick, including its last key.
/// Callers render the returned pose in their own preview world or consume its writes as overlays.
pub fn sample_animation_preview_2d(world: &World, player: Entity, clip_guid: AssetGuid, clip: &AnimationClip2D, tick: f64, sprites: &SpriteFaults2D) -> AnimationPose2D {
    let mut pose = AnimationPose2D::default();
    if let Some(component) = world.get::<AnimationPlayer2D>(player) {
        pose.sample(world, player, component, clip_guid, clip.sample_at_tick(tick), sprites);
    }
    pose
}

fn resolve_channel(world: &World, target: Option<Entity>, target_id: Option<u64>, property: TrackProperty2D) -> Result<AnimationChannel2D, AnimationFaultKind2D> {
    use AnimationFaultKind2D::*;
    use TrackProperty2D::*;
    let target = target.ok_or(if target_id.is_some() { TargetMissing } else { BindingMissing })?;
    let (active, canvas) = ancestry(world, target);
    if !active { return Err(TargetInactive); }
    let channel = AnimationChannel2D { target, property };
    if channel.read(world).is_none() { return Err(ComponentMissing); }
    let is_canvas_property = !matches!(property, SpriteFrame | SpriteRgb | SpriteOpacity);
    if is_canvas_property && (canvas.is_none() || (property == AnchoredPosition && canvas == Some(target))) {
        return Err(UnsupportedTargetProperty);
    }
    Ok(channel)
}

pub(super) fn ancestry(world: &World, target: Entity) -> (bool, Option<Entity>) {
    let mut current = Some(target);
    let mut canvas = None;
    let mut visited = HashSet::new();
    while let Some(entity) = current.filter(|&entity| visited.insert(entity)) {
        if world.get::<SceneActive>(entity).is_some_and(|active| !active.0) { return (false, canvas); }
        if canvas.is_none() && world.get::<UiCanvas>(entity).is_some() { canvas = Some(entity); }
        current = world.get::<ParentEntity>(entity).map(|parent| parent.0);
    }
    (true, canvas)
}
