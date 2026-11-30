//! Keyframe `AnimationClip` sampling, cross-fading `AnimatorStateMachine`, and multi-curve `TimelinePlayer`.

use crate::skeleton::JointPose;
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

#[derive(Clone, Debug)]
pub struct JointTrack {
    pub joint_index: usize,
    pub times: Vec<f32>,
    pub poses: Vec<JointPose>,
}

impl JointTrack {
    pub fn sample(&self, time: f32) -> JointPose {
        if self.times.is_empty() || self.poses.is_empty() {
            return JointPose::default();
        }
        if self.times.len() == 1 || time <= self.times[0] {
            return self.poses[0];
        }
        let last = self.times.len() - 1;
        if time >= self.times[last] {
            return self.poses[last];
        }
        let idx = self.times.partition_point(|&t| t <= time).saturating_sub(1);
        let t0 = self.times[idx];
        let t1 = self.times[idx + 1];
        let alpha = if (t1 - t0).abs() > 1e-6 {
            ((time - t0) / (t1 - t0)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.poses[idx].lerp(self.poses[idx + 1], alpha)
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
        for track in &self.tracks {
            if let Some(slot) = out_poses.get_mut(track.joint_index) {
                *slot = track.sample(t);
            }
        }
    }
}

#[derive(Clone, Debug)]
struct ActiveCrossFade {
    from_state: String,
    from_time: f32,
    elapsed: f32,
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
                from_time: self.current_time,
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

        self.sampled_poses.resize(joint_count, JointPose::default());
        for (dst, src) in self.sampled_poses.iter_mut().zip(rest_poses.iter()) {
            *dst = *src;
        }
        if let Some(clip) = self.clips.get(&self.current_state) {
            clip.sample_into(self.current_time, &mut self.sampled_poses);
        }

        let mut finish_fade = false;
        if let Some(fade) = &mut self.fade {
            fade.from_time += step;
            fade.elapsed += dt;
            let weight = (fade.elapsed / fade.duration).clamp(0.0, 1.0);
            self.blend_scratch.resize(joint_count, JointPose::default());
            for (dst, src) in self.blend_scratch.iter_mut().zip(rest_poses.iter()) {
                *dst = *src;
            }
            if let Some(from_clip) = self.clips.get(&fade.from_state) {
                from_clip.sample_into(fade.from_time, &mut self.blend_scratch);
            }
            for i in 0..joint_count {
                self.sampled_poses[i] = self.blend_scratch[i].lerp(self.sampled_poses[i], weight);
            }
            if weight >= 1.0 {
                finish_fade = true;
            }
        }
        if finish_fade {
            self.fade = None;
        }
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

pub(crate) fn key_at_or_before<T>(keys: &[T], is_at_or_before: impl FnMut(&T) -> bool) -> usize {
    keys.partition_point(is_at_or_before).saturating_sub(1)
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
    let idx = key_at_or_before(keys, |(t, _)| *t <= time);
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
    let idx = key_at_or_before(keys, |(t, _)| *t <= time);
    let (t0, q0) = keys[idx];
    let (t1, q1) = keys[idx + 1];
    let a = mode.remap_alpha((time - t0) / (t1 - t0).max(1e-6));
    Some(q0.slerp(q1, a))
}
