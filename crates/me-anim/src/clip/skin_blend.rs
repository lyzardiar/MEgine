//! The state clock is shared by all children. A cross-fade keeps its own source weights and clock.

use super::{AnimationClip, AnimatorStateMachine, JointPose, RootMotionDelta, skin_playback::{ClockAdvance, clip_duration}};
use crate::AnimatorController;
use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SkinBlend {
    pub(crate) duration: f64,
    pub(crate) looping: bool,
    pub(crate) samples: [(String, f32); 3],
}

impl AnimatorStateMachine {
    /// The strongest sampled glTF child, or the ordinary clip outside a tree.
    pub fn effective_clip_name(&self) -> &str {
        self.skin.blend.as_deref().map_or(&self.current_state, SkinBlend::dominant)
    }

    pub fn effective_duration(&self) -> f32 {
        self.skin.blend.as_deref().map_or_else(|| self.clips.get(&self.current_state).map_or(0.0, |clip| clip_duration(clip) as f32), |blend| blend.duration as f32)
    }

    /// Reuse the small candidate list across parameter changes. An unresolved tree falls back as a unit.
    pub(super) fn refresh_blend(&mut self, graph: &AnimatorController, index: Option<usize>) -> bool {
        let next = index.and_then(|i| graph.states.get(i)).and_then(|state| {
            let tree = state.blend_tree_3d.as_deref()?;
            if !state.duration.is_finite() || state.duration <= 0.0 { return None; }
            let samples = tree.samples(&graph.parameters)?;
            if tree.clips().any(|name| !self.clips.contains_key(name)) { return None; }
            Some((samples, f64::from(state.duration), state.looping))
        });
        let Some((samples, duration, looping)) = next else { return self.skin.blend.take().is_some(); };
        let blend = self.skin.blend.get_or_insert_with(Default::default);
        let mut changed = blend.duration != duration || blend.looping != looping;
        blend.duration = duration;
        blend.looping = looping;
        for ((name, weight), (clip, value)) in blend.samples.iter_mut().zip(samples) {
            if name != clip { clip.clone_into(name); changed = true; }
            changed |= *weight != value;
            *weight = value;
        }
        changed
    }
}

impl SkinBlend {
    pub(super) fn dominant(&self) -> &str {
        let mut best = &self.samples[0];
        for child in &self.samples[1..] {
            if child.1 > best.1 { best = child; }
        }
        &best.0
    }

    fn children<'a>(&'a self, clips: &'a HashMap<String, AnimationClip>) -> impl Iterator<Item = (&'a AnimationClip, f32)> {
        self.samples.iter().filter(|(_, weight)| *weight > 0.0).filter_map(|(name, weight)| Some((clips.get(name)?, *weight)))
    }

    pub(super) fn sample(&self, clips: &HashMap<String, AnimationClip>, time: f64, rest: impl Iterator<Item = JointPose> + Clone, output: &mut [JointPose], scratch: &mut Vec<JointPose>) {
        let phase = (time / self.duration).clamp(0.0, 1.0);
        let mut total = 0.0;
        for (clip, weight) in self.children(clips) {
            let t = (phase * clip_duration(clip)) as f32;
            if total == 0.0 {
                total = weight;
                clip.sample_tracks(t, output);
                continue;
            }
            total += weight;
            // Unkeyed channels start at bind pose for every child, never at the previous child's result.
            scratch.clear();
            scratch.extend(rest.clone().take(output.len()));
            scratch.resize(output.len(), JointPose::default());
            clip.sample_tracks(t, scratch);
            for (pose, child) in output.iter_mut().zip(scratch.iter()) { *pose = pose.lerp(*child, weight / total); }
        }
    }

    pub(super) fn root_delta(&self, clips: &HashMap<String, AnimationClip>, joint: usize, rest: JointPose, interval: ClockAdvance) -> RootMotionDelta {
        let mut total = 0.0;
        let mut result = RootMotionDelta::default();
        for (clip, weight) in self.children(clips) {
            let duration = clip_duration(clip);
            let map = |time: f64| (time / self.duration).clamp(0.0, 1.0) * duration;
            let child = ClockAdvance { start: map(interval.start), end: map(interval.end), ..interval };
            let delta = RootMotionDelta::sample(clip, joint, rest, child, duration);
            result = if total == 0.0 { delta } else { result.blend(delta, weight / (total + weight)) };
            total += weight;
        }
        result
    }
}
