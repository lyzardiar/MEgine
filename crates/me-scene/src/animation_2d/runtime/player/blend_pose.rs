//! The outgoing state's pose contributes to visuals only.

use super::{AnimationAssets2D, AnimationChannel2D, AnimationPlayer2D, AnimationPose2D, AnimationValue2D, AssetGuid, BlendSample, Entity, HashMap, Motion, Sample, StateMotion, World};
use crate::animation_2d::{AnimationWrite2D, pose::{resolve_channel, track_target}};
use me_anim::anim2d::{TrackProperty2D, shortest_angle_delta_deg};
use me_base::JointPose2D;
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct BlendPose {
    frozen: Vec<AnimationWrite2D>,
}

impl BlendPose {
    pub(super) fn frozen_source(&self) -> &[AnimationWrite2D] { &self.frozen }

    pub fn publish(&mut self, pose: &mut AnimationPose2D, world: &World, owner: Entity, player: &AnimationPlayer2D,
        sample: Sample<'_>, assets: &AnimationAssets2D, baselines: &HashMap<AnimationChannel2D, AnimationValue2D>) {
        let sample_motion = |pose: &mut AnimationPose2D, motion: &StateMotion<'_>| {
            let sample_clip = |pose: &mut AnimationPose2D, (clip, guid, tick): Motion<'_>, include_frames| {
                let samples = clip.sample_at_tick(tick).filter(|sample|
                    include_frames || !matches!(sample.property, TrackProperty2D::SpriteFrame | TrackProperty2D::ImageFrame));
                pose.sample(world, owner, player, guid, samples, assets.sprite_faults());
            };
            let Some(tree) = &motion.tree else { sample_clip(pose, motion.primary, true); return; };
            let weights = tree.weights;
            let mut from = AnimationPose2D::default();
            let mut to = AnimationPose2D::default();
            sample_clip(&mut from, tree.children[weights.low], weights.dominant == weights.low);
            if weights.high != weights.low { sample_clip(&mut to, tree.children[weights.high], weights.dominant == weights.high); }
            pose.blend_faults(&from);
            pose.blend_faults(&to);
            let union = tree.children.iter().flat_map(|(clip, _, _)| &clip.tracks).filter_map(|track| {
                let (target, target_id) = track_target(world, owner, player, track.slot);
                let channel = resolve_channel(world, target, target_id, track.kind.property()).ok().flatten()?;
                Some((channel, track.slot))
            });
            let right_dominant = weights.low != weights.high && weights.dominant == weights.high;
            for write in blend_writes(world, owner, from.writes(), to.writes(), baselines, union, [weights.low_weight, weights.high_weight], right_dominant) {
                let target_id = crate::record_keys::record_id(world, write.channel.target);
                pose.publish_write(write, motion.primary.1, Some(target_id));
            }
        };
        let Some(blend) = sample.blend else {
            self.frozen.clear();
            if let Some(target) = &sample.target { sample_motion(pose, target); }
            return;
        };
        let compose = |pose: &mut AnimationPose2D, blend: &BlendSample<'_>, frozen: &[AnimationWrite2D]| {
            let mut from = AnimationPose2D::default();
            let mut to = AnimationPose2D::default();
            if let Some(source) = &blend.source { sample_motion(&mut from, source); }
            if let Some(target) = &blend.target { sample_motion(&mut to, target); }
            pose.blend_faults(&from);
            pose.blend_faults(&to);
            let from = if blend.frozen { frozen } else { from.writes() };
            let weight = f64::from(blend.weight);
            blend_writes(world, owner, from, to.writes(), baselines, std::iter::empty(), [1.0 - weight, weight], blend.weight >= blend.threshold)
        };
        if let Some(interrupted) = sample.interrupted {
            self.frozen = compose(pose, &interrupted, &self.frozen);
        }
        let asset = blend.target.as_ref().or(blend.source.as_ref()).map_or(AssetGuid::ZERO, |motion| motion.primary.1);
        for write in compose(pose, &blend, &self.frozen) {
            let target_id = crate::record_keys::record_id(world, write.channel.target);
            pose.publish_write(write, asset, Some(target_id));
        }
    }
}

fn blend_writes(world: &World, player: Entity, from: &[AnimationWrite2D], to: &[AnimationWrite2D],
    baselines: &HashMap<AnimationChannel2D, AnimationValue2D>, extra: impl Iterator<Item = (AnimationChannel2D, u32)>, weights: [f64; 2], right_dominant: bool)
    -> Vec<AnimationWrite2D> {
    let from_by_channel: HashMap<_, _> = from.iter().map(|write| (write.channel, &write.value)).collect();
    let to_by_channel: HashMap<_, _> = to.iter().map(|write| (write.channel, &write.value)).collect();
    let mut seen = HashSet::new();
    to.iter().chain(from).map(|write| (write.channel, write.slot)).chain(extra).filter(|(channel, _)| seen.insert(*channel)).filter_map(|(channel, slot)| {
        let baseline = || baselines.get(&channel).cloned().or_else(|| channel.read(world)).or_else(|| {
            matches!(channel.property, TrackProperty2D::BonePose2D(_)).then(|| AnimationValue2D::BonePose2D(JointPose2D::default()))
        });
        let left = from_by_channel.get(&channel).copied();
        let right = to_by_channel.get(&channel).copied();
        let baseline = if left.is_none() || right.is_none() { baseline() } else { None };
        let value = interpolate(left.or(baseline.as_ref())?, right.or(baseline.as_ref())?, weights, right_dominant);
        Some(AnimationWrite2D { channel, player, slot, value })
    }).collect()
}

fn interpolate(a: &AnimationValue2D, b: &AnimationValue2D, weights: [f64; 2], right_dominant: bool) -> AnimationValue2D {
    use AnimationValue2D::*;
    let lerp = |a, b| (f64::from(a) * weights[0] + f64::from(b) * weights[1]) as f32;
    match (a, b) {
        (Rgb(a), Rgb(b)) => Rgb(std::array::from_fn(|i| lerp(a[i], b[i]))),
        (Position(a), Position(b)) => Position(std::array::from_fn(|i| lerp(a[i], b[i]))),
        (Opacity(a), Opacity(b)) => Opacity(lerp(*a, *b)),
        (FillAmount(a), FillAmount(b)) => FillAmount(lerp(*a, *b)),
        (BonePose2D(a), BonePose2D(b)) => BonePose2D(JointPose2D {
            translation: std::array::from_fn(|i| lerp(a.translation[i], b.translation[i])),
            scale: std::array::from_fn(|i| lerp(a.scale[i], b.scale[i])),
            rotation_deg: a.rotation_deg + shortest_angle_delta_deg(a.rotation_deg, b.rotation_deg) * weights[1] as f32,
        }),
        _ => if right_dominant { b.clone() } else { a.clone() },
    }
}
