//! Keyframe `AnimationClip` sampling, cross-fading `AnimatorStateMachine`, and multi-curve `TimelinePlayer`.

use crate::skeleton::{JointPose, normalized_rotation, slerp_normalized};
use me_base::{Quat, Vec3};
use me_ecs::{bevy_ecs, Component, LocalTransform};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Unity Animation Curve tangent interpolation mode (`Smooth` Hermite, `Linear`, or `Stepped` constant hold).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum CurveInterpMode {
    #[default]
    Smooth,
    Linear,
    Stepped,
}

impl CurveInterpMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Smooth => "Smooth",
            Self::Linear => "Linear",
            Self::Stepped => "Constant",
        }
    }

    #[inline]
    pub fn remap_alpha(self, a: f32) -> f32 {
        let t = a.clamp(0.0, 1.0);
        match self {
            Self::Smooth => t * t * (3.0 - 2.0 * t),
            Self::Linear => t,
            Self::Stepped => 0.0,
        }
    }
}

/// One authored TRS channel with its own ordered key times and interpolation.
#[derive(Clone, Debug)]
pub struct JointChannel<T> {
    pub interpolation: CurveInterpMode,
    pub keys: Vec<(f32, T)>,
}

impl<T> JointChannel<T> {
    /// Convert validated cooked channel times and values without resampling the timeline.
    pub fn from_samples<V: Copy>(interpolation: CurveInterpMode, times: &[f32], values: &[V], convert: impl Fn(V) -> T) -> Self {
        debug_assert_eq!(times.len(), values.len());
        Self { interpolation, keys: times.iter().copied().zip(values.iter().copied().map(convert)).collect() }
    }

    fn sample(&self, time: f32, interpolate: impl Fn(T, T, f32) -> T) -> Option<T>
    where
        T: Copy,
    {
        let after = self.keys.partition_point(|(key_time, _)| *key_time <= time);
        let (t0, value) = *self.keys.get(after.saturating_sub(1))?;
        let Some(&(t1, next)) = self.keys.get(after) else { return Some(value) };
        if after == 0 || self.interpolation == CurveInterpMode::Stepped {
            return Some(value);
        }
        let alpha = self.interpolation.remap_alpha((time - t0) / (t1 - t0));
        Some(interpolate(value, next, alpha))
    }
}

#[derive(Clone, Debug)]
pub struct JointTrack {
    pub joint_index: usize,
    pub translation: Option<JointChannel<Vec3>>,
    pub rotation: Option<JointChannel<Quat>>,
    pub scale: Option<JointChannel<Vec3>>,
}

impl JointTrack {
    /// Convert a full-pose key sequence into three linear channels.
    pub fn from_poses(joint_index: usize, times: &[f32], poses: &[JointPose]) -> Self {
        let linear = CurveInterpMode::Linear;
        Self {
            joint_index,
            translation: Some(JointChannel::from_samples(linear, times, poses, |p| p.translation)),
            rotation: Some(JointChannel::from_samples(linear, times, poses, |p| p.rotation)),
            scale: Some(JointChannel::from_samples(linear, times, poses, |p| p.scale)),
        }
    }

    pub fn sample(&self, time: f32) -> JointPose {
        let mut pose = JointPose::default();
        self.sample_into(time, &mut pose);
        pose
    }

    fn sample_into(&self, time: f32, pose: &mut JointPose) {
        if let Some(value) = self.translation.as_ref().and_then(|c| c.sample(time, Vec3::lerp)) {
            pose.translation = value;
        }
        if let Some(value) = self.rotation.as_ref().and_then(|c| c.sample(time, slerp_normalized)) {
            pose.rotation = normalized_rotation(value);
        }
        if let Some(value) = self.scale.as_ref().and_then(|c| c.sample(time, Vec3::lerp)) {
            pose.scale = value;
        }
    }
}

#[derive(Clone, Debug)]
pub struct AnimationClip {
    pub name: String,
    pub duration: f32,
    pub looping: bool,
    pub tracks: Vec<JointTrack>,
}

impl AnimationClip {
    pub fn sample_into(&self, time: f32, out_poses: &mut [JointPose]) {
        let t = if self.duration <= 1e-6 {
            0.0
        } else if self.looping {
            time.rem_euclid(self.duration)
        } else {
            time.clamp(0.0, self.duration)
        };
        self.sample_at(t, out_poses);
    }

    /// Sample within the inclusive clip bounds, including the final key of a looping clip.
    /// Callers supply the rest pose for channels the clip does not animate.
    pub fn sample_at(&self, time: f32, out_poses: &mut [JointPose]) {
        let time = if time.is_finite() { time.clamp(0.0, self.duration.max(0.0)) } else { 0.0 };
        for track in &self.tracks {
            if let Some(slot) = out_poses.get_mut(track.joint_index) {
                track.sample_into(time, slot);
            }
        }
    }
}

#[derive(Clone, Debug)]
struct ActiveCrossFade {
    from_state: String,
    from_time: f64,
    from_speed: f32,
    from_looping: bool,
    elapsed: f64,
    duration: f32,
}

/// Named animation state machine with smooth cross-fade blending.
#[derive(Component, Clone, Debug, Default)]
pub struct AnimatorStateMachine {
    pub clips: HashMap<String, AnimationClip>,
    pub current_state: String,
    pub current_time: f32,
    pub speed: f32,
    fade: Option<ActiveCrossFade>,
    pub sampled_poses: Vec<JointPose>,
    blend_scratch: Vec<JointPose>,
    skin_time: f64,
}

impl AnimatorStateMachine {
    pub fn new(initial_state: impl Into<String>) -> Self {
        Self {
            clips: HashMap::new(),
            current_state: initial_state.into(),
            current_time: 0.0,
            speed: 1.0,
            fade: None,
            sampled_poses: Vec::new(),
            blend_scratch: Vec::new(),
            skin_time: 0.0,
        }
    }

    pub fn add_clip(&mut self, clip: AnimationClip) {
        self.clips.insert(clip.name.clone(), clip);
    }

    pub fn transition_to(&mut self, target_state: impl Into<String>, fade_duration: f32) {
        let target = target_state.into();
        if target == self.current_state || !self.clips.contains_key(&target) {
            return;
        }
        if fade_duration > 1e-4 && self.clips.contains_key(&self.current_state) {
            self.fade = Some(ActiveCrossFade {
                from_state: self.current_state.clone(),
                from_time: f64::from(self.current_time),
                from_speed: 1.0,
                from_looping: true,
                elapsed: 0.0,
                duration: fade_duration,
            });
        } else {
            self.fade = None;
        }
        self.current_state = target;
        self.current_time = 0.0;
    }

    pub fn is_blending(&self) -> bool {
        self.fade.is_some()
    }

    pub fn advance(&mut self, dt: f32, joint_count: usize, rest_poses: &[JointPose]) {
        let step = dt * self.speed;
        self.current_time += step;

        if let Some(fade) = &mut self.fade {
            fade.from_time += f64::from(step);
            fade.elapsed += f64::from(dt);
        }
        self.evaluate_poses(joint_count, rest_poses.iter().copied(), false);
        self.finish_fade();
    }

    pub(crate) fn seek_skin(&mut self, clip_name: &str, time: f32) {
        if self.current_state != clip_name {
            self.current_state = clip_name.to_owned();
        }
        self.current_time = if time.is_finite() { time.clamp(0.0, self.duration()) } else { 0.0 };
        self.skin_time = f64::from(self.current_time);
        self.fade = None;
    }

    pub(crate) fn duration(&self) -> f32 {
        self.clips.get(&self.current_state).map_or(0.0, |clip| clip.duration.max(0.0))
    }

    pub(crate) fn switch_skin(&mut self, motion: &str, duration: f32, source_speed: f32, source_looping: bool, reverse: bool) {
        let fade = (duration.is_finite() && duration > 1e-4 && self.clips.contains_key(&self.current_state) && self.clips.contains_key(motion)).then(|| ActiveCrossFade {
            from_state: self.current_state.clone(),
            from_time: self.skin_time,
            from_speed: source_speed,
            from_looping: source_looping,
            elapsed: 0.0,
            duration,
        });
        let start = if reverse { self.clips.get(motion).map_or(0.0, |clip| clip.duration) } else { 0.0 };
        self.seek_skin(motion, start);
        self.fade = fade;
    }

    pub(crate) fn advance_skin_clocks(&mut self, dt: f32, speed: f32, state_speed: f32, looping: bool, state_looping: bool) {
        let dt = f64::from(dt);
        let elapsed = dt * f64::from(speed);
        if state_speed != 0.0 {
            self.skin_time = playback_time(self.skin_time + elapsed * f64::from(state_speed), self.duration(), looping && state_looping);
        }
        self.current_time = self.skin_time as f32;

        if let Some(fade) = &mut self.fade {
            let duration = self.clips.get(&fade.from_state).map_or(0.0, |clip| clip.duration);
            if fade.from_speed != 0.0 {
                fade.from_time = playback_time(fade.from_time + elapsed * f64::from(fade.from_speed), duration, looping && fade.from_looping);
            }
            fade.elapsed += dt;
        }
        self.finish_fade();
    }

    pub(crate) fn blend_weight(&self) -> Option<f32> {
        self.fade.as_ref().map(|fade| ((fade.elapsed / f64::from(fade.duration)) as f32).clamp(0.0, 1.0))
    }

    fn finish_fade(&mut self) {
        if self.blend_weight() == Some(1.0) {
            self.fade = None;
        }
    }

    pub(crate) fn evaluate_poses(&mut self, joint_count: usize, rest: impl Iterator<Item = JointPose> + Clone, inclusive: bool) {
        let weight = self.blend_weight();
        let sample = |state: &str, time, out: &mut Vec<JointPose>| {
            out.clear();
            out.extend(rest.clone().take(joint_count));
            out.resize(joint_count, JointPose::default());
            if let Some(clip) = self.clips.get(state) {
                if inclusive {
                    clip.sample_at(time, out);
                } else {
                    clip.sample_into(time, out);
                }
            }
        };
        sample(&self.current_state, self.current_time, &mut self.sampled_poses);
        if let (Some(fade), Some(weight)) = (&self.fade, weight) {
            sample(&fade.from_state, fade.from_time as f32, &mut self.blend_scratch);
            for (target, source) in self.sampled_poses.iter_mut().zip(&self.blend_scratch) {
                *target = source.lerp(*target, weight);
            }
        }
    }
}

fn playback_time(time: f64, duration: f32, looping: bool) -> f64 {
    let duration = f64::from(duration.max(0.0));
    if duration == 0.0 {
        0.0
    } else if looping {
        time.rem_euclid(duration)
    } else {
        time.clamp(0.0, duration)
    }
}

fn default_clip_dur() -> f32 {
    4.0
}

fn default_true() -> bool {
    true
}

/// Multi-track deterministic timeline player driving Position, Rotation, and Scale keyframes.
#[derive(Component, Clone, Debug, Default, Serialize, Deserialize)]
pub struct TimelinePlayer {
    #[serde(default = "default_clip_dur")]
    pub duration: f32,
    #[serde(default)]
    pub time: f32,
    #[serde(default)]
    pub playing: bool,
    #[serde(default = "default_true")]
    pub looping: bool,
    #[serde(default)]
    pub translation_keys: Vec<(f32, Vec3)>,
    #[serde(default)]
    pub rotation_keys: Vec<(f32, Quat)>,
    #[serde(default)]
    pub scale_keys: Vec<(f32, Vec3)>,
    #[serde(default)]
    pub curve_mode: CurveInterpMode,
}

impl TimelinePlayer {
    pub fn evaluate_translation(&self) -> Option<Vec3> {
        self.evaluate_translation_at(self.time)
    }

    pub fn evaluate_rotation(&self) -> Option<Quat> {
        self.evaluate_rotation_at(self.time)
    }

    pub fn evaluate_scale(&self) -> Option<Vec3> {
        self.evaluate_scale_at(self.time)
    }

    pub fn evaluate_translation_at(&self, time: f32) -> Option<Vec3> {
        sample_vec3_keys(&self.translation_keys, time, self.curve_mode)
    }

    pub fn evaluate_rotation_at(&self, time: f32) -> Option<Quat> {
        sample_quat_keys(&self.rotation_keys, time, self.curve_mode)
    }

    pub fn evaluate_scale_at(&self, time: f32) -> Option<Vec3> {
        sample_vec3_keys(&self.scale_keys, time, self.curve_mode)
    }

    pub fn apply_to_transform(&self, tr: &mut LocalTransform) {
        if let Some(p) = self.evaluate_translation() {
            tr.translation = p.to_array();
        }
        if let Some(r) = self.evaluate_rotation() {
            tr.rotation = r.to_array();
        }
        if let Some(s) = self.evaluate_scale() {
            tr.scale = s.to_array();
        }
    }

    pub fn record_transform(&mut self, tr: &LocalTransform) {
        let t = self.time.clamp(0.0, self.duration.max(0.5));
        upsert_key(&mut self.translation_keys, t, Vec3::from_array(tr.translation));
        upsert_key(&mut self.rotation_keys, t, Quat::from_array(tr.rotation));
        upsert_key(&mut self.scale_keys, t, Vec3::from_array(tr.scale));
    }

    pub fn move_key(&mut self, track: u8, idx: usize, new_time: f32) -> Option<usize> {
        let clamped = new_time.clamp(0.0, self.duration.max(0.5));
        match track {
            0 => relocate_key(&mut self.translation_keys, idx, clamped),
            1 => relocate_key(&mut self.rotation_keys, idx, clamped),
            2 => relocate_key(&mut self.scale_keys, idx, clamped),
            _ => None,
        }
    }

    pub fn delete_key(&mut self, track: u8, idx: usize) -> bool {
        match track {
            0 if idx < self.translation_keys.len() => { self.translation_keys.remove(idx); true }
            1 if idx < self.rotation_keys.len() => { self.rotation_keys.remove(idx); true }
            2 if idx < self.scale_keys.len() => { self.scale_keys.remove(idx); true }
            _ => false,
        }
    }

    pub fn advance(&mut self, dt: f32) {
        if !self.playing || self.duration <= 1e-6 {
            return;
        }
        self.time += dt;
        if self.looping {
            self.time = self.time.rem_euclid(self.duration);
        } else if self.time >= self.duration {
            self.time = self.duration;
            self.playing = false;
        }
    }
}

pub fn upsert_key<T: Copy>(keys: &mut Vec<(f32, T)>, time: f32, val: T) {
    if let Some((_, existing)) = keys.iter_mut().find(|(kt, _)| (*kt - time).abs() < 0.03) {
        *existing = val;
        return;
    }
    keys.push((time, val));
    keys.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
}

fn relocate_key<T: Copy>(keys: &mut [(f32, T)], idx: usize, new_time: f32) -> Option<usize> {
    let (_, val) = *keys.get(idx)?;
    keys[idx].0 = new_time;
    keys.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    keys.iter()
        .position(|(t, _)| (*t - new_time).abs() < 1e-5)
        .or(Some(idx))
        .inspect(|&pos| {
            keys[pos].1 = val;
        })
}

fn sample_vec3_keys(keys: &[(f32, Vec3)], time: f32, mode: CurveInterpMode) -> Option<Vec3> {
    if keys.is_empty() {
        return None;
    }
    if keys.len() == 1 || time <= keys[0].0 {
        return Some(keys[0].1);
    }
    let last = keys.len() - 1;
    if time >= keys[last].0 {
        return Some(keys[last].1);
    }
    let idx = keys.partition_point(|(t, _)| *t <= time).saturating_sub(1);
    let (t0, v0) = keys[idx];
    let (t1, v1) = keys[idx + 1];
    let a = mode.remap_alpha((time - t0) / (t1 - t0).max(1e-6));
    Some(v0.lerp(v1, a))
}

fn sample_quat_keys(keys: &[(f32, Quat)], time: f32, mode: CurveInterpMode) -> Option<Quat> {
    if keys.is_empty() {
        return None;
    }
    if keys.len() == 1 || time <= keys[0].0 {
        return Some(keys[0].1);
    }
    let last = keys.len() - 1;
    if time >= keys[last].0 {
        return Some(keys[last].1);
    }
    let idx = keys.partition_point(|(t, _)| *t <= time).saturating_sub(1);
    let (t0, q0) = keys[idx];
    let (t1, q1) = keys[idx + 1];
    let a = mode.remap_alpha((time - t0) / (t1 - t0).max(1e-6));
    Some(q0.slerp(q1, a))
}
