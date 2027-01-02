//! The outgoing state's pose contributes to visuals only.

use super::{AnimationAssets2D, AnimationChannel2D, AnimationPlayer2D, AnimationPose2D, AnimationValue2D, AssetGuid, BlendSample, Entity, HashMap, Motion, Sample, StateMotion, TreeWeights, World};
use crate::animation_2d::{AnimationWrite2D, pose::{resolve_channel, track_target}};
use crate::sprite_parts_2d::SpritePartRuntime2D;
use me_anim::anim2d::{TrackProperty2D, shortest_angle_delta_deg};
use me_base::JointPose2D;
use me_render::sprite_skin::{SharedSpriteSkeleton2D, resolved_sprite_rig_2d};
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct BlendPose {
    frozen: Vec<AnimationWrite2D>,
}

impl BlendPose {
    #[cfg(all(not(target_arch = "wasm32"), any(test, feature = "devtools-probes")))]
    pub(super) fn frozen_source(&self) -> &[AnimationWrite2D] { &self.frozen }

    pub fn publish(&mut self, pose: &mut AnimationPose2D, world: &World, owner: Entity, player: &AnimationPlayer2D,
        sample: Sample<'_>, assets: &AnimationAssets2D, baselines: &HashMap<AnimationChannel2D, AnimationValue2D>) {
        self.publish_with_lower(pose, world, owner, player, sample, assets, baselines, None);
    }

    pub fn publish_with_lower(&mut self, pose: &mut AnimationPose2D, world: &World, owner: Entity, player: &AnimationPlayer2D,
        sample: Sample<'_>, assets: &AnimationAssets2D, baselines: &HashMap<AnimationChannel2D, AnimationValue2D>,
        lower: Option<(AssetGuid, &HashMap<AnimationChannel2D, &AnimationValue2D>)>) {
        let sample_motion = |pose: &mut AnimationPose2D, motion: &StateMotion<'_>| {
            let sample_clip = |pose: &mut AnimationPose2D, (clip, guid, tick): Motion<'_>, include_frames| {
                let samples = clip.sample_at_tick(tick).filter(|sample|
                    include_frames || !matches!(sample.property, TrackProperty2D::SpriteFrame | TrackProperty2D::ImageFrame));
                pose.sample(world, owner, player, guid, samples, assets.sprite_faults());
            };
            let Some(tree) = &motion.tree else { sample_clip(pose, motion.primary, true); return; };
            let union = tree.children.iter().flat_map(|(clip, _, _)| &clip.tracks).filter_map(|track| {
                let (target, target_id) = track_target(world, owner, player, track.slot);
                let channel = resolve_channel(world, target, target_id, track.kind.property()).ok().flatten()?;
                Some((channel, track.slot))
            });
            let writes = match &tree.weights {
                TreeWeights::Linear(weights) => {
                    let mut from = AnimationPose2D::default();
                    let mut to = AnimationPose2D::default();
                    sample_clip(&mut from, tree.children[weights.low], weights.dominant == weights.low);
                    if weights.high != weights.low { sample_clip(&mut to, tree.children[weights.high], weights.dominant == weights.high); }
                    pose.blend_faults(&from);
                    pose.blend_faults(&to);
                    let right_dominant = weights.low != weights.high && weights.dominant == weights.high;
                    blend_writes(world, owner, from.writes(), to.writes(), baselines, union, [weights.low_weight, weights.high_weight], right_dominant)
                }
                TreeWeights::Directional { weights, dominant } => {
                    let mut samples = Vec::new();
                    for (index, (child, &weight)) in tree.children.iter().zip(weights).enumerate().filter(|(_, (_, weight))| **weight > 0.0) {
                        let mut sampled = AnimationPose2D::default();
                        sample_clip(&mut sampled, *child, index == *dominant);
                        pose.blend_faults(&sampled);
                        samples.push((index, weight, sampled));
                    }
                    let dominant = samples.iter().position(|(index, _, _)| index == dominant).expect("dominant weight is positive");
                    directional_writes(world, owner, &samples, dominant, baselines, union)
                }
            };
            for write in writes {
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
            let right_dominant = blend.weight >= blend.threshold;
            if let Some((controller, lower)) = lower {
                blend_override_writes(pose, world, owner, from, to.writes(), baselines, lower, controller, blend.weight, blend.threshold)
            }
            else { blend_writes(world, owner, from, to.writes(), baselines, std::iter::empty(), [1.0 - weight, weight], right_dominant) }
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

fn blend_override_writes(pose: &mut AnimationPose2D, world: &World, player: Entity, from: &[AnimationWrite2D], to: &[AnimationWrite2D],
    baselines: &HashMap<AnimationChannel2D, AnimationValue2D>, lower: &HashMap<AnimationChannel2D, &AnimationValue2D>,
    controller: AssetGuid, weight: f32, threshold: f32) -> Vec<AnimationWrite2D> {
    let from_by_channel: HashMap<_, _> = from.iter().map(|write| (write.channel, &write.value)).collect();
    let to_by_channel: HashMap<_, _> = to.iter().map(|write| (write.channel, &write.value)).collect();
    let mut seen = HashSet::new();
    to.iter().chain(from).map(|write| (write.channel, write.slot)).filter(|(channel, _)| seen.insert(*channel)).filter_map(|(channel, slot)| {
        let left = from_by_channel.get(&channel).copied();
        let right = to_by_channel.get(&channel).copied();
        let value = if is_discrete(channel) {
            (if weight >= threshold { right } else { left })?.clone()
        } else {
            let needs_left = weight != 1.0;
            let needs_right = weight != 0.0;
            let authored = if (needs_left && left.is_none() || needs_right && right.is_none()) && !lower.contains_key(&channel) {
                baseline_value(world, baselines, channel)
            } else { None };
            let fallback = lower.get(&channel).copied().or(authored.as_ref());
            match (left.or(fallback), right.or(fallback)) {
                (Some(left), _) if !needs_right => left.clone(),
                (_, Some(right)) if !needs_left => right.clone(),
                (Some(left), Some(right)) => blend_value(channel, left, right, weight, threshold),
                _ => {
                    pose.missing_layer_baseline(player, slot, channel, controller, crate::record_keys::record_id(world, channel.target));
                    return None;
                }
            }
        };
        Some(AnimationWrite2D { channel, player, slot, value })
    }).collect()
}

pub(super) fn is_discrete(channel: AnimationChannel2D) -> bool {
    matches!(channel.property, TrackProperty2D::SpriteFrame | TrackProperty2D::ImageFrame)
}

pub(super) fn blend_value(channel: AnimationChannel2D, left: &AnimationValue2D, right: &AnimationValue2D, weight: f32, threshold: f32) -> AnimationValue2D {
    if is_discrete(channel) { return (if weight >= threshold { right } else { left }).clone(); }
    if weight == 0.0 { return left.clone(); }
    if weight == 1.0 { return right.clone(); }
    interpolate(channel.property, left, right, [1.0 - f64::from(weight), f64::from(weight)], weight >= threshold)
}

fn blend_writes(world: &World, player: Entity, from: &[AnimationWrite2D], to: &[AnimationWrite2D],
    baselines: &HashMap<AnimationChannel2D, AnimationValue2D>, extra: impl Iterator<Item = (AnimationChannel2D, u32)>, weights: [f64; 2], right_dominant: bool)
    -> Vec<AnimationWrite2D> {
    let from_by_channel: HashMap<_, _> = from.iter().map(|write| (write.channel, &write.value)).collect();
    let to_by_channel: HashMap<_, _> = to.iter().map(|write| (write.channel, &write.value)).collect();
    let mut seen = HashSet::new();
    to.iter().chain(from).map(|write| (write.channel, write.slot)).chain(extra).filter(|(channel, _)| seen.insert(*channel)).filter_map(|(channel, slot)| {
        let baseline = || baseline_value(world, baselines, channel);
        let left = from_by_channel.get(&channel).copied();
        let right = to_by_channel.get(&channel).copied();
        let baseline = if left.is_none() || right.is_none() { baseline() } else { None };
        let value = interpolate(channel.property, left.or(baseline.as_ref())?, right.or(baseline.as_ref())?, weights, right_dominant);
        Some(AnimationWrite2D { channel, player, slot, value })
    }).collect()
}

fn clamp_generic(property: TrackProperty2D, value: AnimationValue2D) -> AnimationValue2D {
    use AnimationValue2D::*;
    let TrackProperty2D::Generic(prop) = property else { return value };
    match value {
        Scalar(v) => Scalar(prop.clamp_scalar(v)),
        Vec2(v) => Vec2(v.map(|x| prop.clamp_scalar(x))),
        Vec3(v) => Vec3(v.map(|x| prop.clamp_scalar(x))),
        other => other,
    }
}

fn interpolate(property: TrackProperty2D, a: &AnimationValue2D, b: &AnimationValue2D, weights: [f64; 2], right_dominant: bool) -> AnimationValue2D {
    use AnimationValue2D::*;
    let lerp = |a, b| (f64::from(a) * weights[0] + f64::from(b) * weights[1]) as f32;
    let value = match (a, b) {
        (Rgb(a), Rgb(b)) => Rgb(std::array::from_fn(|i| lerp(a[i], b[i]))),
        (Position(a), Position(b)) => Position(std::array::from_fn(|i| lerp(a[i], b[i]))),
        (Translation(a), Translation(b)) => Translation(std::array::from_fn(|i| lerp(a[i], b[i]))),
        (Opacity(a), Opacity(b)) => Opacity(lerp(*a, *b)),
        (FillAmount(a), FillAmount(b)) => FillAmount(lerp(*a, *b)),
        (Scalar(a), Scalar(b)) => Scalar(lerp(*a, *b)),
        (Vec2(a), Vec2(b)) => Vec2(std::array::from_fn(|i| lerp(a[i], b[i]))),
        (Vec3(a), Vec3(b)) => Vec3(std::array::from_fn(|i| lerp(a[i], b[i]))),
        (BonePose2D(a), BonePose2D(b)) => BonePose2D(JointPose2D {
            translation: std::array::from_fn(|i| lerp(a.translation[i], b.translation[i])),
            scale: std::array::from_fn(|i| lerp(a.scale[i], b.scale[i])),
            rotation_deg: a.rotation_deg + shortest_angle_delta_deg(a.rotation_deg, b.rotation_deg) * weights[1] as f32,
        }),
        _ => if right_dominant { b.clone() } else { a.clone() },
    };
    clamp_generic(property, value)
}


pub(super) fn baseline_value(world: &World, baselines: &HashMap<AnimationChannel2D, AnimationValue2D>, channel: AnimationChannel2D) -> Option<AnimationValue2D> {
    if let TrackProperty2D::BonePose2D(joint_id) = channel.property {
        // Bone overrides hold the previous animation output; the resolved skeleton holds the author pose.
        let pose = if world.get::<SharedSpriteSkeleton2D>(channel.target).is_some() {
            *SpritePartRuntime2D::group_bind_poses(world, channel.target)?.get(&joint_id)?
        } else {
            let rig = resolved_sprite_rig_2d(world, channel.target)?;
            rig.asset().skeleton.joints[rig.joint_index(joint_id)?].bind_pose
        };
        return Some(AnimationValue2D::BonePose2D(pose));
    }
    baselines.get(&channel).cloned().or_else(|| channel.read(world))
}

fn directional_writes(world: &World, player: Entity, samples: &[(usize, f64, AnimationPose2D)], dominant: usize,
    baselines: &HashMap<AnimationChannel2D, AnimationValue2D>, union: impl Iterator<Item = (AnimationChannel2D, u32)>) -> Vec<AnimationWrite2D> {
    let maps: Vec<HashMap<_, _>> = samples.iter().map(|(_, _, pose)| pose.writes().iter().map(|write| (write.channel, &write.value)).collect()).collect();
    let mut seen = HashSet::new();
    samples[dominant].2.writes().iter().chain(samples.iter().flat_map(|(_, _, pose)| pose.writes()))
        .map(|write| (write.channel, write.slot)).chain(union).filter(|(channel, _)| seen.insert(*channel)).filter_map(|(channel, slot)| {
            let baseline = maps.iter().any(|sample| !sample.contains_key(&channel)).then(|| baseline_value(world, baselines, channel)).flatten();
            let values: Vec<_> = maps.iter().zip(samples).map(|(sample, (_, weight, _))| {
                Some((sample.get(&channel).copied().or(baseline.as_ref())?, *weight))
            }).collect::<Option<_>>()?;
            let value = directional_value(channel.property, &values, dominant);
            Some(AnimationWrite2D { channel, player, slot, value })
        }).collect()
}

fn directional_value(property: TrackProperty2D, values: &[(&AnimationValue2D, f64)], dominant: usize) -> AnimationValue2D {
    use AnimationValue2D::*;
    let sum = |component: fn(&AnimationValue2D, usize) -> f32, index| {
        values.iter().map(|(value, weight)| f64::from(component(value, index)) * weight).sum::<f64>() as f32
    };
    let value = match values[dominant].0 {
        Rgb(_) => Rgb(std::array::from_fn(|i| sum(|v, i| if let Rgb(v) = v { v[i] } else { unreachable!() }, i))),
        Position(_) => Position(std::array::from_fn(|i| sum(|v, i| if let Position(v) = v { v[i] } else { unreachable!() }, i))),
        Translation(_) => Translation(std::array::from_fn(|i| sum(|v, i| if let Translation(v) = v { v[i] } else { unreachable!() }, i))),
        Opacity(_) => Opacity(sum(|v, _| if let Opacity(v) = v { *v } else { unreachable!() }, 0)),
        FillAmount(_) => FillAmount(sum(|v, _| if let FillAmount(v) = v { *v } else { unreachable!() }, 0)),
        Scalar(_) => Scalar(sum(|v, _| if let Scalar(v) = v { *v } else { unreachable!() }, 0)),
        Vec2(_) => Vec2(std::array::from_fn(|i| sum(|v, i| if let Vec2(v) = v { v[i] } else { unreachable!() }, i))),
        Vec3(_) => Vec3(std::array::from_fn(|i| sum(|v, i| if let Vec3(v) = v { v[i] } else { unreachable!() }, i))),
        BonePose2D(reference) => {
            let angle = reference.rotation_deg;
            let delta = values.iter().map(|(value, weight)| {
                let BonePose2D(pose) = value else { unreachable!() };
                f64::from(shortest_angle_delta_deg(angle, pose.rotation_deg)) * weight
            }).sum::<f64>();
            BonePose2D(JointPose2D {
                translation: std::array::from_fn(|i| sum(|v, i| if let BonePose2D(v) = v { v.translation[i] } else { unreachable!() }, i)),
                scale: std::array::from_fn(|i| sum(|v, i| if let BonePose2D(v) = v { v.scale[i] } else { unreachable!() }, i)),
                rotation_deg: (f64::from(angle) + delta) as f32,
            })
        }
        discrete => discrete.clone(),
    };
    clamp_generic(property, value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_anim::anim2d::GenericProperty;

    #[test]
    fn override_layer_rotation_takes_short_path_and_preserves_endpoints() {
        let channel = AnimationChannel2D { target: Entity::PLACEHOLDER, property: TrackProperty2D::BonePose2D(7) };
        let left = AnimationValue2D::BonePose2D(JointPose2D { rotation_deg: 170.0, ..Default::default() });
        let right = AnimationValue2D::BonePose2D(JointPose2D { rotation_deg: -170.0, ..Default::default() });
        for (weight, rotation_deg) in [(0.0, 170.0), (0.25, 175.0), (0.5, 180.0), (1.0, -170.0)] {
            assert_eq!(blend_value(channel, &left, &right, weight, 0.5), AnimationValue2D::BonePose2D(JointPose2D { rotation_deg, ..Default::default() }));
        }
    }

    #[test]
    fn generic_blend_and_directional_values_clamp_to_property_domain() {
        let color_ch = AnimationChannel2D { target: Entity::PLACEHOLDER, property: TrackProperty2D::Generic(GenericProperty::MeshBaseColor) };
        assert_eq!(
            blend_value(color_ch, &AnimationValue2D::Vec3([-1.0, 0.5, 2.0]), &AnimationValue2D::Vec3([0.0, 0.5, 3.0]), 0.5, 0.5),
            AnimationValue2D::Vec3([0.0, 0.5, 1.0])
        );
        let fov_ch = AnimationChannel2D { target: Entity::PLACEHOLDER, property: TrackProperty2D::Generic(GenericProperty::CameraFov) };
        let a = AnimationValue2D::Scalar(150.0);
        let b = AnimationValue2D::Scalar(220.0);
        assert_eq!(directional_value(fov_ch.property, &[(&a, 0.5), (&b, 0.5)], 0), AnimationValue2D::Scalar(179.0));
    }
}
