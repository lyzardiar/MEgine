//! Pure sampling and diagnostics, usable with the author world shared read-only.

use super::{AnimationChannel2D, AnimationPlayer2D, AnimationValue2D, SpriteFaults2D};
use crate::{SceneActive, UiCanvas, sprite_parts_2d::SpritePartRuntime2D};
use bevy_ecs::prelude::*;
use me_anim::anim2d::{AnimationClip2D, GenericProperty, TrackProperty2D, TrackSample2D};
use me_base::AssetGuid;
use me_ecs::ParentEntity;
use me_render::{QuadChannel2D, QuadVisualOverrides2D, sprite_assets::SpriteReference};
use me_render::sprite_skin::{SpriteSkin2D, SpriteSkinPose2D, resolved_sprite_rig_2d};
use std::collections::{BTreeMap, HashMap, HashSet, hash_map::Entry};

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
    UnknownJointTrack,
    SharedSpriteTrackIgnored,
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

impl AnimationDiagnostic2D {
    /// Continuous-fault identity for runtime and authoring log consumers.
    pub fn dedup_key(&self) -> AnimationFaultKey2D {
        let mut key = self.key.clone();
        if key.kind == AnimationFaultKind2D::UnknownJointTrack && let Some(target) = self.target {
            // Several players and slots may address the same joint of the same target.
            key.player = target;
            key.target_id = Some(target.to_bits());
            key.slot = None;
        }
        if key.kind == AnimationFaultKind2D::SharedSpriteTrackIgnored && let Some(target) = self.target {
            key.player = target;
            key.asset = AssetGuid::default();
            key.target_id = Some(target.to_bits());
            key.slot = None;
            if matches!(key.property, Some(TrackProperty2D::BonePose2D(_))) { key.property = Some(TrackProperty2D::BonePose2D(0)); }
        }
        key
    }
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
    fault_keys: HashSet<AnimationFaultKey2D>,
    winners: HashMap<AnimationChannel2D, Entity>,
}

#[derive(Resource)]
struct PublishedBonePoseTargets2D(HashSet<Entity>);

impl AnimationPose2D {
    pub fn writes(&self) -> &[AnimationWrite2D] { &self.writes }

    pub(super) fn drives(&self, channel: &AnimationChannel2D) -> bool { self.winners.contains_key(channel) }

    pub fn diagnostics(&self) -> &[AnimationDiagnostic2D] { &self.diagnostics }

    pub(super) fn has_fault(&self, diagnostic: &AnimationDiagnostic2D) -> bool { self.fault_keys.contains(&diagnostic.dedup_key()) }

    /// Apply the pose only to an isolated preview world restored from an author snapshot.
    /// The map is the one returned by restore_scene_snapshot for that preview world.
    pub fn apply_to_preview(&self, preview: &mut World, entities: &HashMap<u64, Entity>) {
        for write in &self.writes {
            if let Some(&target) = entities.get(&write.channel.target.to_bits()) {
                AnimationChannel2D { target, ..write.channel }.write(preview, &write.value);
            }
        }
        self.publish_visuals(preview, |target| entities.get(&target.to_bits()).copied());
        self.publish_bone_poses(preview, |target| entities.get(&target.to_bits()).copied());
    }

    pub(super) fn publish_bone_poses(&self, world: &mut World, remap: impl Fn(Entity) -> Option<Entity>) {
        let mut poses: HashMap<Entity, BTreeMap<_, _>> = HashMap::new();
        for write in &self.writes {
            if let (TrackProperty2D::BonePose2D(joint_id), AnimationValue2D::BonePose2D(pose)) = (write.channel.property, &write.value)
                && let Some(target) = remap(write.channel.target) {
                poses.entry(target).or_default().insert(joint_id, *pose);
            }
        }
        if let Some(previous) = world.remove_resource::<PublishedBonePoseTargets2D>() {
            for target in previous.0 {
                if !poses.contains_key(&target) && let Ok(mut entity) = world.get_entity_mut(target) {
                    entity.remove::<SpriteSkinPose2D>();
                }
            }
        }
        let mut published = HashSet::new();
        for (target, overrides) in poses {
            if let Ok(mut entity) = world.get_entity_mut(target) {
                if entity.get::<SpriteSkinPose2D>().is_none_or(|pose| pose.overrides != overrides) {
                    entity.insert(SpriteSkinPose2D { overrides });
                }
                published.insert(target);
            }
        }
        if !published.is_empty() { world.insert_resource(PublishedBonePoseTargets2D(published)); }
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
        self.record_fault(AnimationDiagnostic2D {
            key: AnimationFaultKey2D { player, asset, slot: None, target_id: None, property: None, kind: AnimationFaultKind2D::MotionMissing },
            target: None, winner: None, sprite: None, detail,
        });
    }

    fn record_fault(&mut self, fault: AnimationDiagnostic2D) {
        if self.fault_keys.insert(fault.dedup_key()) { self.diagnostics.push(fault); }
    }

    pub(super) fn blend_faults(&mut self, pose: &Self) {
        for fault in pose.diagnostics() { self.record_fault(fault.clone()); }
    }

    pub(super) fn blend_layer_faults(&mut self, pose: &Self, controller: AssetGuid, show_missing_frames: bool) {
        for fault in pose.diagnostics() {
            let mut fault = fault.clone();
            if !show_missing_frames { fault.sprite = None; }
            fault.detail = format!("Animator {controller} override_layer_2d: {}", fault.detail);
            self.record_fault(fault);
        }
    }

    pub(super) fn missing_layer_baseline(&mut self, player: Entity, slot: u32, channel: AnimationChannel2D, asset: AssetGuid, target_id: u64) {
        self.record_fault(AnimationDiagnostic2D {
            key: AnimationFaultKey2D { player, asset, slot: Some(slot), target_id: Some(target_id), property: Some(channel.property), kind: AnimationFaultKind2D::ComponentMissing },
            target: Some(channel.target), winner: None, sprite: None, detail: "author baseline is unavailable".into(),
        });
    }

    pub(super) fn publish_write(&mut self, write: AnimationWrite2D, asset: AssetGuid, target_id: Option<u64>) {
        match self.winners.entry(write.channel) {
            Entry::Vacant(winner) => { winner.insert(write.player); self.writes.push(write); }
            Entry::Occupied(winner) => {
                let winner = *winner.get();
                let target = write.channel.target;
                self.record_fault(AnimationDiagnostic2D {
                    key: AnimationFaultKey2D { player: write.player, asset, slot: Some(write.slot),
                        target_id, property: Some(write.channel.property), kind: AnimationFaultKind2D::Overridden },
                    target: Some(target), winner: Some(winner), sprite: None, detail: String::new(),
                });
            }
        }
    }

    pub(super) fn sample(&mut self, world: &World, owner: Entity, player: &AnimationPlayer2D, asset: AssetGuid, samples: impl Iterator<Item = TrackSample2D>, sprite_faults: &SpriteFaults2D) {
        for sample in samples {
            let value = AnimationValue2D::from(sample.value);
            let (target, target_id) = track_target(world, owner, player, sample.slot);
            let key = |kind| AnimationFaultKey2D {
                player: owner, asset, slot: Some(sample.slot), target_id, property: Some(sample.property), kind,
            };
            let fault = |kind, winner, sprite, detail| AnimationDiagnostic2D { key: key(kind), target, winner, sprite, detail };
            let channel = match resolve_channel(world, target, target_id, sample.property) {
                Ok(Some(channel)) => channel,
                Ok(None) => continue,
                Err(kind) => {
                    let detail = match (kind, sample.property) {
                        (AnimationFaultKind2D::UnknownJointTrack, TrackProperty2D::BonePose2D(joint_id)) => format!("joint #{joint_id} is missing in the target sprite rig"),
                        (AnimationFaultKind2D::SharedSpriteTrackIgnored, TrackProperty2D::SpriteFrame) => "shared Sprite member uses the selected part's source slice".into(),
                        (AnimationFaultKind2D::SharedSpriteTrackIgnored, _) => "shared Sprite bone tracks must target the group root".into(),
                        _ => String::new(),
                    };
                    self.record_fault(fault(kind, None, None, detail));
                    continue;
                }
            };
            if let AnimationValue2D::Sprite(reference) = &value && let Some(error) = sprite_faults.get(reference) {
                self.record_fault(fault(AnimationFaultKind2D::MissingSpriteSlice, None, Some(reference.clone()), error.clone()));
                continue;
            }
            self.publish_write(AnimationWrite2D { channel, player: owner, slot: sample.slot, value }, asset, target_id);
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

pub(super) fn track_target(world: &World, owner: Entity, player: &AnimationPlayer2D, slot: u32) -> (Option<Entity>, Option<u64>) {
    if slot == 0 { (Some(owner), Some(owner.to_bits())) }
    else { player.bindings().get(&slot).map_or((None, None), |target| (target.target(world), Some(target.stable_id()))) }
}

pub(super) fn resolve_channel(world: &World, target: Option<Entity>, target_id: Option<u64>, property: TrackProperty2D) -> Result<Option<AnimationChannel2D>, AnimationFaultKind2D> {
    use AnimationFaultKind2D::*;
    use TrackProperty2D::*;
    let target = target.ok_or(if target_id.is_some() { TargetMissing } else { BindingMissing })?;
    let (active, canvas) = ancestry(world, target);
    if !active { return Err(TargetInactive); }
    let channel = AnimationChannel2D { target, property };
    let shared_member = world.get::<SpriteSkin2D>(target).is_some_and(|skin| skin.shared_member.is_some());
    if property == SpriteFrame && shared_member { return Err(SharedSpriteTrackIgnored); }
    if let BonePose2D(joint_id) = property {
        if world.get::<me_render::sprite_skin::SharedSpriteSkeleton2D>(target).is_some() {
            let Some(bind_poses) = SpritePartRuntime2D::group_bind_poses(world, target) else { return Ok(None) };
            return if bind_poses.contains_key(&joint_id) { Ok(Some(channel)) } else { Err(UnknownJointTrack) };
        }
        if shared_member { return Err(SharedSpriteTrackIgnored); }
        let skin = world.get::<SpriteSkin2D>(target).ok_or(ComponentMissing)?;
        if !skin.enabled { return Err(TargetInactive); }
        // Unresolved rigs are diagnosed by the shared render asset loader.
        let Some(rig) = resolved_sprite_rig_2d(world, target) else { return Ok(None) };
        if rig.joint_index(joint_id).is_none() { return Err(UnknownJointTrack); }
        return Ok(Some(channel));
    }
    if channel.read(world).is_none() { return Err(ComponentMissing); }
    let is_canvas_property = match property {
        SpriteFrame | SpriteRgb | SpriteOpacity | LocalTranslation => false,
        Generic(prop) => prop.is_canvas(),
        _ => true,
    };
    let is_child_only_rect = matches!(property, AnchoredPosition | Generic(GenericProperty::RectSizeDelta));
    if is_canvas_property && (canvas.is_none() || (is_child_only_rect && canvas == Some(target))) {
        return Err(UnsupportedTargetProperty);
    }
    Ok(Some(channel))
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

#[cfg(test)]
mod bone_tests {
    use super::*;
    use me_base::JointPose2D;

    fn write_bone(target: Entity, joint_id: u32, rotation_deg: f32) -> AnimationWrite2D {
        AnimationWrite2D {
            channel: AnimationChannel2D { target, property: TrackProperty2D::BonePose2D(joint_id) },
            player: target, slot: 0,
            value: AnimationValue2D::BonePose2D(JointPose2D { translation: [0.0; 2], rotation_deg, scale: [1.0; 2] }),
        }
    }

    #[test]
    fn bone_preview_remaps_targets_and_replaces_and_releases_overrides() {
        let mut author = World::new();
        let target = author.spawn_empty().id();
        let mut preview = World::new();
        let unrelated = preview.spawn(SpriteSkinPose2D { overrides: BTreeMap::new() }).id();
        let remapped = preview.spawn_empty().id();
        let ids = HashMap::from([(target.to_bits(), remapped)]);
        let mut pose = AnimationPose2D { writes: vec![write_bone(target, 1, 0.0), write_bone(target, 2, 45.0)], ..Default::default() };
        pose.apply_to_preview(&mut preview, &ids);
        assert!(author.get::<SpriteSkinPose2D>(target).is_none());
        assert_eq!(preview.get::<SpriteSkinPose2D>(remapped).unwrap().overrides[&2].rotation_deg, 45.0);

        pose.writes = vec![write_bone(target, 2, 90.0)];
        pose.apply_to_preview(&mut preview, &ids);
        let overrides = &preview.get::<SpriteSkinPose2D>(remapped).unwrap().overrides;
        assert!(!overrides.contains_key(&1));
        assert_eq!(overrides[&2].rotation_deg, 90.0);

        AnimationPose2D::default().apply_to_preview(&mut preview, &ids);
        assert!(preview.get::<SpriteSkinPose2D>(remapped).is_none());
        assert!(preview.get::<SpriteSkinPose2D>(unrelated).is_some());
    }

    #[test]
    fn unknown_joint_diagnostic_is_shared_by_slots_and_players_on_the_same_target() {
        let mut world = World::new();
        let (target, player, second) = (world.spawn_empty().id(), world.spawn_empty().id(), world.spawn_empty().id());
        let asset = AssetGuid::from_hash(b"broken bone track");
        let fault = |player, slot, target: Entity, joint_id| AnimationDiagnostic2D {
            key: AnimationFaultKey2D { player, asset, slot: Some(slot), target_id: Some(target.to_bits()), property: Some(TrackProperty2D::BonePose2D(joint_id)), kind: AnimationFaultKind2D::UnknownJointTrack },
            target: Some(target), winner: None, sprite: None, detail: String::new(),
        };
        let mut pose = AnimationPose2D::default();
        pose.record_fault(fault(player, 1, target, 999));
        pose.record_fault(fault(second, 2, target, 999));
        assert_eq!(pose.diagnostics().len(), 1);
        assert_eq!(pose.diagnostics()[0].key.player, player);
        pose.record_fault(fault(second, 2, target, 998));
        pose.record_fault(fault(second, 2, second, 999));
        assert_eq!(pose.diagnostics().len(), 3);
    }
}
