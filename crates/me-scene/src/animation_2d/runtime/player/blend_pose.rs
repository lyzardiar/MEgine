//! The outgoing state's pose contributes to visuals only.

use super::{AnimationAssets2D, AnimationChannel2D, AnimationPlayer2D, AnimationPose2D, AnimationValue2D, AssetGuid, BlendSample, Entity, HashMap, Motion, Sample, World};
use crate::animation_2d::AnimationWrite2D;
use me_anim::anim2d::{TrackProperty2D, shortest_angle_delta_deg};
use me_base::JointPose2D;
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct BlendPose {
    frozen: Vec<AnimationWrite2D>,
}

impl BlendPose {
    pub fn publish(&mut self, pose: &mut AnimationPose2D, world: &World, owner: Entity, player: &AnimationPlayer2D,
        sample: Sample<'_>, assets: &AnimationAssets2D, baselines: &HashMap<AnimationChannel2D, AnimationValue2D>) {
        let sample_motion = |pose: &mut AnimationPose2D, motion: Option<Motion<'_>>| {
            if let Some((clip, guid, tick)) = motion { pose.sample(world, owner, player, guid, clip.sample_at_tick(tick), assets.sprite_faults()); }
        };
        let Some(blend) = sample.blend else {
            self.frozen.clear();
            sample_motion(pose, sample.target);
            return;
        };
        if let Some(interrupted) = sample.interrupted {
            self.frozen = self.compose(pose, world, interrupted, baselines, &sample_motion);
        }
        let asset = blend.target.or(blend.source).map_or_else(|| AssetGuid::from_hash(b""), |(_, guid, _)| guid);
        for write in self.compose(pose, world, blend, baselines, &sample_motion) {
            let target_id = crate::record_keys::record_id(world, write.channel.target);
            pose.publish_write(write, asset, Some(target_id));
        }
    }

    fn compose<'a>(&self, pose: &mut AnimationPose2D, world: &World, blend: BlendSample<'a>,
        baselines: &HashMap<AnimationChannel2D, AnimationValue2D>, sample_motion: impl Fn(&mut AnimationPose2D, Option<Motion<'a>>))
        -> Vec<AnimationWrite2D> {
        let mut from = AnimationPose2D::default();
        let mut to = AnimationPose2D::default();
        if !blend.frozen { sample_motion(&mut from, blend.source); }
        sample_motion(&mut to, blend.target);
        pose.blend_faults(&from);
        pose.blend_faults(&to);

        let from = if blend.frozen { self.frozen.as_slice() } else { from.writes() };
        let to = to.writes();
        let from_by_channel: HashMap<_, _> = from.iter().map(|write| (write.channel, &write.value)).collect();
        let to_by_channel: HashMap<_, _> = to.iter().map(|write| (write.channel, &write.value)).collect();
        let mut seen = HashSet::new();
        to.iter().chain(from).filter(|write| seen.insert(write.channel)).filter_map(|write| {
            let channel = write.channel;
            let baseline = baselines.get(&channel).cloned().or_else(|| channel.read(world)).or_else(|| {
                matches!(channel.property, TrackProperty2D::BonePose2D(_)).then(|| AnimationValue2D::BonePose2D(JointPose2D::default()))
            });
            let left = from_by_channel.get(&channel).copied().or(baseline.as_ref())?;
            let right = to_by_channel.get(&channel).copied().or(baseline.as_ref())?;
            let value = interpolate(left, right, blend.weight, blend.threshold);
            Some(AnimationWrite2D { value, ..write.clone() })
        }).collect()
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 { (f64::from(a) + (f64::from(b) - f64::from(a)) * f64::from(t)) as f32 }

fn interpolate(a: &AnimationValue2D, b: &AnimationValue2D, weight: f32, threshold: f32) -> AnimationValue2D {
    use AnimationValue2D::*;
    match (a, b) {
        (Rgb(a), Rgb(b)) => Rgb(std::array::from_fn(|i| lerp(a[i], b[i], weight))),
        (Position(a), Position(b)) => Position(std::array::from_fn(|i| lerp(a[i], b[i], weight))),
        (Opacity(a), Opacity(b)) => Opacity(lerp(*a, *b, weight)),
        (FillAmount(a), FillAmount(b)) => FillAmount(lerp(*a, *b, weight)),
        (BonePose2D(a), BonePose2D(b)) => BonePose2D(JointPose2D {
            translation: std::array::from_fn(|i| lerp(a.translation[i], b.translation[i], weight)),
            scale: std::array::from_fn(|i| lerp(a.scale[i], b.scale[i], weight)),
            rotation_deg: a.rotation_deg + shortest_angle_delta_deg(a.rotation_deg, b.rotation_deg) * weight,
        }),
        _ => if weight >= threshold { b.clone() } else { a.clone() },
    }
}
