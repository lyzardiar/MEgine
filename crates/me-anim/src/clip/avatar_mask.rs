use super::{AnimationClip, AnimatorStateMachine, skin_playback::{ClipClock, clip_duration, finite}};
use crate::{JointPose, Skeleton};
use me_ecs::{Component, bevy_ecs};
use std::sync::Arc;

/// Per-joint override weights in skeleton order. Unspecified joints have zero weight.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AvatarMask {
    pub weights: Vec<f32>,
}

impl AvatarMask {
    /// Includes the nominated joint indices and all their descendants.
    pub fn from_subtrees(skeleton: &Skeleton, roots: &[usize]) -> Self {
        let mut weights = vec![0.0; skeleton.joints.len()];
        for &root in roots {
            if let Some(weight) = weights.get_mut(root) { *weight = 1.0; }
        }
        for (index, joint) in skeleton.joints.iter().enumerate() {
            if let Some(parent) = joint.parent.filter(|&parent| parent < index) && weights[parent] == 1.0 {
                weights[index] = 1.0;
            }
        }
        Self { weights }
    }

    /// Complements this mask over the skeleton, including any unlisted joint.
    pub fn inverted(&self, skeleton: &Skeleton) -> Self {
        Self { weights: (0..skeleton.joints.len()).map(|joint| 1.0 - self.weight(joint)).collect() }
    }

    fn weight(&self, joint: usize) -> f32 { unit(self.weights.get(joint).copied().unwrap_or_default()) }
}

/// An independent clip clock and its local-pose override settings.
#[derive(Clone, Debug)]
pub struct AnimationLayer3D {
    pub clip: String,
    pub mask: AvatarMask,
    pub weight: f32,
    pub speed: f32,
    pub playing: bool,
    pub looping: Option<bool>,
    clock: ClipClock,
    bound_clip: Option<Arc<AnimationClip>>,
    track_hints: Vec<usize>,
}

impl AnimationLayer3D {
    pub fn new(clip: impl Into<String>, mask: AvatarMask) -> Self {
        Self { clip: clip.into(), mask, weight: 1.0, speed: 1.0, playing: true, looping: None, clock: ClipClock::default(), bound_clip: None, track_hints: Vec::new() }
    }

    /// Binds a layer to a resolved asset clip independently of the base animation names.
    pub fn bound(clip: Arc<AnimationClip>, mask: AvatarMask) -> Self {
        let mut layer = Self::new(clip.name.clone(), mask);
        layer.bound_clip = Some(clip);
        layer
    }

    pub fn bound_clip(&self) -> Option<&Arc<AnimationClip>> { self.bound_clip.as_ref() }

    pub fn preserve_playhead(&mut self, previous: &Self) { self.clock = previous.clock; }

    pub fn time(&self) -> f32 { self.clock.seconds() as f32 }

    pub fn seek(&mut self, time: f32) { self.clock = ClipClock::at(finite(time).max(0.0)); }
}

/// Applies ordered local-pose overrides after base playback and before skinning.
#[derive(Component, Clone, Debug, Default)]
pub struct AnimationLayers3D {
    pub layers: Vec<AnimationLayer3D>,
}

impl AnimatorStateMachine {
    pub(super) fn advance_layer_clocks(&self, layers: &mut AnimationLayers3D, dt: f64) {
        for layer in &mut layers.layers {
            let Some(clip) = layer.bound_clip.as_deref().or_else(|| self.clips.get(&layer.clip)) else { continue };
            advance_layer_clock(&mut layer.clock, clip, dt, layer.playing, layer.speed, layer.looping);
        }
    }

    pub(super) fn apply_layers(&mut self, layers: &mut AnimationLayers3D, dt: f64) {
        for layer in &mut layers.layers {
            let Some(clip) = layer.bound_clip.as_deref().or_else(|| self.clips.get(&layer.clip)) else { continue };
            advance_layer_clock(&mut layer.clock, clip, dt, layer.playing, layer.speed, layer.looping);
            let time = layer.time();
            let weight = unit(layer.weight);
            if weight == 0.0 { continue; }
            self.layer_scratch.clone_from(&self.sampled_poses);
            let needed = clip.tracks.len() * 3;
            if layer.track_hints.len() < needed {
                layer.track_hints.resize(needed, 0);
            }
            for (track_idx, track) in clip.tracks.iter().enumerate() {
                if layer.mask.weight(track.joint_index) > 0.0 && let Some(pose) = self.layer_scratch.get_mut(track.joint_index) {
                    let base = track_idx * 3;
                    let mut local = [layer.track_hints[base], layer.track_hints[base + 1], layer.track_hints[base + 2]];
                    *pose = track.sample_with_rest_hints(time, *pose, &mut local);
                    layer.track_hints[base] = local[0];
                    layer.track_hints[base + 1] = local[1];
                    layer.track_hints[base + 2] = local[2];
                }
            }
            for (index, (pose, &layer_pose)) in self.sampled_poses.iter_mut().zip(&self.layer_scratch).enumerate() {
                let influence = weight * layer.mask.weight(index);
                if influence == 1.0 { *pose = layer_pose; }
                else if influence > 0.0 { *pose = JointPose::lerp(*pose, layer_pose, influence); }
            }
        }
    }
}

fn advance_layer_clock(clock: &mut ClipClock, clip: &AnimationClip, dt: f64, playing: bool, speed: f32, looping: Option<bool>) {
    let duration = clip_duration(clip);
    if clock.seconds() > duration { *clock = ClipClock::at(duration); }
    if playing { clock.advance(dt * finite(speed), duration, looping.unwrap_or(clip.looping)); }
}

fn unit(weight: f32) -> f32 { finite(weight).clamp(0.0, 1.0) as f32 }
