//! Shared cross-fade state and helpers for layer 0 (`AnimatorStateMachine`) and additional 3D layers.

use super::{AnimationClip, JointPose, skin_blend::SkinBlend, skin_playback::ClipClock};
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub(crate) struct FadeMotion {
    pub(crate) state: String,
    pub(crate) blend: Option<Box<SkinBlend>>,
    pub(crate) clock: ClipClock,
}

impl FadeMotion {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::clip) fn sample_with_hints(
        &self,
        clips: &HashMap<String, AnimationClip>,
        poses: &mut Vec<JointPose>,
        joint_count: usize,
        rest: impl Iterator<Item = JointPose> + Clone,
        sample: fn(&AnimationClip, f32, &mut [JointPose], &mut Vec<usize>),
        layer_scratch: &mut Vec<JointPose>,
        hints: &mut Vec<usize>,
    ) {
        poses.clear();
        poses.extend(rest.clone().take(joint_count));
        poses.resize(joint_count, JointPose::default());
        if let Some(blend) = &self.blend {
            blend.sample(clips, self.clock.seconds(), rest, poses, layer_scratch);
        } else if let Some(clip) = clips.get(&self.state) {
            sample(clip, self.clock.seconds() as f32, poses, hints);
        }
    }
}

#[derive(Clone, Debug)]
pub(in crate::clip) enum FadePose {
    Frozen(Vec<JointPose>),
    Deferred(Box<DeferredFadePose>),
}

#[derive(Clone, Debug)]
pub(in crate::clip) struct DeferredFadePose {
    pub(in crate::clip) from: FadeMotion,
    pub(in crate::clip) to: FadeMotion,
    pub(in crate::clip) frozen_from: Option<Vec<JointPose>>,
    pub(in crate::clip) weight: f32,
}

#[derive(Clone, Debug)]
pub(crate) struct ActiveCrossFade {
    pub(crate) from: FadeMotion,
    pub(in crate::clip) pose: Option<FadePose>,
    pub(in crate::clip) from_speed: f32,
    pub(crate) elapsed: f64,
    pub(crate) duration: f32,
}

#[inline]
pub(in crate::clip) fn fade_is_complete(fade: &ActiveCrossFade) -> bool {
    !fade.duration.is_finite() || fade.duration <= 0.0 || !fade.elapsed.is_finite() || fade.elapsed >= f64::from(fade.duration)
}

#[inline]
pub(crate) fn fade_weight(fade: &ActiveCrossFade) -> f32 {
    if !fade.duration.is_finite() || fade.duration <= 0.0 || !fade.elapsed.is_finite() {
        1.0
    } else {
        (fade.elapsed / f64::from(fade.duration)).clamp(0.0, 1.0) as f32
    }
}

pub(in crate::clip) fn clear_completed_fade_slot(fade: &mut Option<ActiveCrossFade>) {
    if fade.as_ref().is_some_and(fade_is_complete) {
        *fade = None;
    }
}

pub(in crate::clip) fn defer_interrupted_fade_pose(
    fade_slot: &mut Option<ActiveCrossFade>,
    current_state: &str,
    current_blend: &Option<Box<SkinBlend>>,
    current_clock: ClipClock,
) -> Option<FadePose> {
    clear_completed_fade_slot(fade_slot);
    let fade = fade_slot.take()?;
    let weight = fade_weight(&fade);
    if weight == 0.0 && fade.pose.is_some() { return fade.pose; }
    let frozen_from = match fade.pose {
        Some(FadePose::Frozen(poses)) => Some(poses),
        // Both clock advance paths resolve a deferred pose before another interruption.
        Some(deferred @ FadePose::Deferred(_)) => return Some(deferred),
        None => None,
    };
    let to = FadeMotion { state: current_state.to_owned(), blend: current_blend.clone(), clock: current_clock };
    Some(FadePose::Deferred(Box::new(DeferredFadePose { from: fade.from, to, frozen_from, weight })))
}

#[allow(clippy::too_many_arguments)]
pub(in crate::clip) fn resolve_deferred_fade_slot(
    fade_slot: &mut Option<ActiveCrossFade>,
    clips: &HashMap<String, AnimationClip>,
    joint_count: usize,
    rest: impl Iterator<Item = JointPose> + Clone,
    sample: fn(&AnimationClip, f32, &mut [JointPose], &mut Vec<usize>),
    from_scratch: &mut Vec<JointPose>,
    layer_scratch: &mut Vec<JointPose>,
    hints: &mut Vec<usize>,
) {
    let Some(fade) = fade_slot.as_mut() else { return; };
    let Some(FadePose::Deferred(pending)) = &fade.pose else { return; };
    let mut poses = Vec::new();
    pending.to.sample_with_hints(clips, &mut poses, joint_count, rest.clone(), sample, layer_scratch, hints);
    let from = if let Some(frozen) = &pending.frozen_from {
        frozen
    } else {
        pending.from.sample_with_hints(clips, from_scratch, joint_count, rest.clone(), sample, layer_scratch, hints);
        from_scratch
    };
    blend_frozen_poses(&mut poses, from, rest, pending.weight);
    fade.pose = Some(FadePose::Frozen(poses));
}

pub(in crate::clip) fn blend_frozen_poses(poses: &mut [JointPose], frozen: &[JointPose], rest: impl Iterator<Item = JointPose>, weight: f32) {
    let from = frozen.iter().copied().chain(rest.skip(frozen.len())).chain(std::iter::repeat(JointPose::default()));
    for (pose, from) in poses.iter_mut().zip(from) {
        *pose = from.lerp(*pose, weight);
    }
}
