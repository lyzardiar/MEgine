//! Morph target / blend shape weight tracks, evaluation, and ECS component state.

use crate::clip::{ActiveCrossFade, AnimationClip, JointChannel, skin_blend::SkinBlend};
use me_ecs::{bevy_ecs, Component};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Animated scalar weight curve targeting a single morph target / blend shape index.
#[derive(Clone, Debug)]
pub struct MorphWeightTrack {
    pub target_index: usize,
    pub channel: JointChannel<f32>,
}

/// Per-entity morph target / blend shape weights (normalized `0.0..=1.0`).
#[derive(Component, Clone, Debug, PartialEq, Default, Serialize, Deserialize, Archive, RkyvDeserialize, RkyvSerialize)]
pub struct MorphTargets3D {
    pub names: Vec<String>,
    pub weights: Vec<f32>,
    pub default_weights: Vec<f32>,
}

impl MorphTargets3D {
    pub fn new(names: Vec<String>) -> Self {
        let count = names.len();
        Self { names, weights: vec![0.0; count], default_weights: vec![0.0; count] }
    }

    pub fn weight_by_name(&self, name: &str) -> Option<f32> {
        let idx = self.names.iter().position(|n| n == name)?;
        self.weights.get(idx).copied()
    }

    pub fn set_weight_by_name(&mut self, name: &str, weight: f32) -> bool {
        let Some(idx) = self.names.iter().position(|n| n == name) else { return false; };
        if self.weights.len() <= idx {
            self.weights.resize(idx + 1, 0.0);
        }
        self.weights[idx] = clamp_morph_weight(weight);
        true
    }

    pub fn sanitized(&self) -> Self {
        let mut weights: Vec<f32> = self.weights.iter().copied().map(clamp_morph_weight).collect();
        let default_weights: Vec<f32> = self.default_weights.iter().copied().map(clamp_morph_weight).collect();
        if weights.len() < self.names.len() {
            weights.resize(self.names.len(), 0.0);
        }
        Self { names: self.names.clone(), weights, default_weights }
    }
}

#[inline]
pub(crate) fn clamp_morph_weight(w: f32) -> f32 {
    if w.is_finite() { w.clamp(0.0, 1.0) } else { 0.0 }
}

impl AnimationClip {
    /// Evaluates morph target weight tracks at `time` (with looping/clamping) into `out`.
    pub fn evaluate_morph_weights(&self, time: f32, out: &mut [f32]) {
        let mut hints = Vec::new();
        self.evaluate_morph_weights_with_hints(time, out, &mut hints);
    }

    pub(crate) fn evaluate_morph_weights_with_hints(&self, time: f32, out: &mut [f32], hints: &mut Vec<usize>) {
        if self.morph_tracks.is_empty() || out.is_empty() {
            return;
        }
        if hints.len() < self.morph_tracks.len() {
            hints.resize(self.morph_tracks.len(), 0);
        }
        let t = self.normalized_time(time);
        for (i, track) in self.morph_tracks.iter().enumerate() {
            if let Some(slot) = out.get_mut(track.target_index)
                && let Some(w) = track.channel.sample_with_hint(t, &mut hints[i], |a, b, alpha| a + (b - a) * alpha)
            {
                *slot = clamp_morph_weight(w);
            }
        }
    }

    pub(crate) fn morph_target_count(&self) -> usize {
        self.morph_tracks.iter().map(|t| t.target_index + 1).max().unwrap_or(0)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sample_morph_weights_with_scratch(
    clips: &HashMap<String, AnimationClip>,
    current_state: &str,
    current_time: f32,
    fade: Option<&ActiveCrossFade>,
    blend: Option<&SkinBlend>,
    out: &mut Vec<f32>,
    scratch: &mut Vec<f32>,
    hints: &mut Vec<usize>,
    fade_hints: &mut Vec<usize>,
) {
    let mut count = blend
        .map(|b| b.samples.iter().filter(|(_, w)| *w > 0.0).filter_map(|(n, _)| clips.get(n)).map(AnimationClip::morph_target_count).max().unwrap_or(0))
        .unwrap_or_else(|| clips.get(current_state).map_or(0, AnimationClip::morph_target_count));
    if let Some(f) = fade {
        let from_count = f.from.blend.as_deref()
            .map(|b| b.samples.iter().filter(|(_, w)| *w > 0.0).filter_map(|(n, _)| clips.get(n)).map(AnimationClip::morph_target_count).max().unwrap_or(0))
            .unwrap_or_else(|| clips.get(&f.from.state).map_or(0, AnimationClip::morph_target_count));
        count = count.max(from_count);
    }
    if count == 0 {
        out.clear();
        return;
    }
    out.clear();
    out.resize(count, 0.0);
    sample_motion_morphs(clips, current_state, current_time, blend, out, scratch, hints);
    if let Some(f) = fade {
        let weight = crate::clip::fade_weight(f);
        if weight < 1.0 {
            let mut from_weights = std::mem::take(scratch);
            from_weights.clear();
            from_weights.resize(count, 0.0);
            let mut blend_tmp = Vec::new();
            sample_motion_morphs(clips, &f.from.state, f.from.clock.seconds() as f32, f.from.blend.as_deref(), &mut from_weights, &mut blend_tmp, fade_hints);
            for (dst, &src) in out.iter_mut().zip(&from_weights) {
                *dst = clamp_morph_weight(src + (*dst - src) * weight);
            }
            *scratch = from_weights;
        }
    }
}

fn sample_motion_morphs(
    clips: &HashMap<String, AnimationClip>,
    state: &str,
    time: f32,
    blend: Option<&SkinBlend>,
    out: &mut [f32],
    scratch: &mut Vec<f32>,
    hints: &mut Vec<usize>,
) {
    if let Some(blend) = blend {
        let mut total = 0.0;
        let phase = (f64::from(time) / blend.duration.max(1e-6)).clamp(0.0, 1.0);
        scratch.clear();
        scratch.resize(out.len(), 0.0);
        for (name, weight) in &blend.samples {
            if *weight <= 0.0 { continue; }
            let Some(clip) = clips.get(name) else { continue; };
            let t = (phase * f64::from(clip.duration.max(0.0))) as f32;
            if total == 0.0 {
                total = *weight;
                clip.evaluate_morph_weights_with_hints(t, out, hints);
            } else {
                total += *weight;
                scratch.fill(0.0);
                clip.evaluate_morph_weights_with_hints(t, scratch, hints);
                let alpha = *weight / total;
                for (dst, src) in out.iter_mut().zip(scratch.iter()) {
                    *dst = clamp_morph_weight(*dst + (*src - *dst) * alpha);
                }
            }
        }
    } else if let Some(clip) = clips.get(state) {
        clip.evaluate_morph_weights_with_hints(time, out, hints);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::{AnimatorStateMachine, CurveInterpMode};

    fn morph_clip(name: &str, w0: f32, w1: f32) -> AnimationClip {
        AnimationClip {
            name: name.into(),
            duration: 1.0,
            looping: false,
            tracks: Vec::new(),
            morph_tracks: vec![MorphWeightTrack {
                target_index: 0,
                channel: JointChannel { mode: CurveInterpMode::Linear, keys: vec![(0.0, w0), (1.0, w1)] },
            }],
        }
    }

    #[test]
    fn morph_component_sanitizes_and_sets_by_name() {
        let mut morph = MorphTargets3D::new(vec!["Smile".into(), "Blink".into()]);
        assert!(morph.set_weight_by_name("Smile", 1.5));
        assert!(!morph.set_weight_by_name("Missing", 0.5));
        assert_eq!(morph.weight_by_name("Smile"), Some(1.0));
        let dirty = MorphTargets3D { names: vec!["A".into(), "B".into()], weights: vec![f32::NAN], default_weights: vec![-0.4, 2.0] };
        let clean = dirty.sanitized();
        assert_eq!(clean.weights, vec![0.0, 0.0]);
        assert_eq!(clean.default_weights, vec![0.0, 1.0]);
    }

    #[test]
    fn morph_tracks_evaluate_and_crossfade_in_animator() {
        let clip = morph_clip("Smile", 0.0, 1.0);
        let mut out = [0.0_f32; 2];
        clip.evaluate_morph_weights(0.25, &mut out);
        assert!((out[0] - 0.25).abs() < 1e-5);
        assert_eq!(out[1], 0.0);

        let mut sm = AnimatorStateMachine::new("A");
        sm.add_clip(morph_clip("A", 1.0, 1.0));
        sm.add_clip(morph_clip("B", 0.0, 0.0));
        sm.transition_to("B", 1.0);
        sm.advance(0.5, 0, &[]);
        assert_eq!(sm.sampled_morph_weights.len(), 1);
        assert!((sm.sampled_morph_weights[0] - 0.5).abs() < 1e-5);
    }

    #[test]
    fn anim_plugin_syncs_morph_weights_to_component() {
        let mut app = me_app::App::new();
        app.add_plugin(crate::AnimPlugin);
        let mut sm = AnimatorStateMachine::new("Smile");
        sm.add_clip(morph_clip("Smile", 0.0, 1.0));
        let e = app.world.spawn((
            crate::Skeleton::default(),
            sm,
            crate::SkinMatrices::default(),
            MorphTargets3D::new(vec!["Smile".into(), "Blink".into()]),
        )).id();
        app.tick(0.1);
        let m = app.world.get::<MorphTargets3D>(e).unwrap();
        assert!((m.weights[0] - 0.1).abs() < 1e-4);
        assert_eq!(m.weights[1], 0.0);
    }
}
