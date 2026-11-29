//! Keyframe `AnimationClip` sampling, cross-fading `AnimatorStateMachine`, and `TimelinePlayer`.

use crate::skeleton::JointPose;
use me_base::{Quat, Vec3};
use me_ecs::{bevy_ecs, Component};
use std::collections::HashMap;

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

/// Multi-track deterministic timeline player driving transform & scalar keyframes.
#[derive(Component, Clone, Debug, Default)]
pub struct TimelinePlayer {
    pub duration: f32,
    pub time: f32,
    pub playing: bool,
    pub looping: bool,
    pub translation_keys: Vec<(f32, Vec3)>,
    pub rotation_keys: Vec<(f32, Quat)>,
}

impl TimelinePlayer {
    pub fn evaluate_translation(&self) -> Option<Vec3> {
        sample_vec3_keys(&self.translation_keys, self.time)
    }

    pub fn evaluate_rotation(&self) -> Option<Quat> {
        sample_quat_keys(&self.rotation_keys, self.time)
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

fn sample_vec3_keys(keys: &[(f32, Vec3)], time: f32) -> Option<Vec3> {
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
    let a = ((time - t0) / (t1 - t0).max(1e-6)).clamp(0.0, 1.0);
    Some(v0.lerp(v1, a))
}

fn sample_quat_keys(keys: &[(f32, Quat)], time: f32) -> Option<Quat> {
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
    let a = ((time - t0) / (t1 - t0).max(1e-6)).clamp(0.0, 1.0);
    Some(q0.slerp(q1, a))
}
