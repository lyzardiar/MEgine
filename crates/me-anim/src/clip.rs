//! Keyframe `AnimationClip` sampling, cross-fading `AnimatorStateMachine`, and multi-curve `TimelinePlayer`.

use crate::skeleton::JointPose;
use me_base::{Quat, Vec3};
use me_ecs::{bevy_ecs, Component, LocalTransform};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

mod avatar_mask;
mod fade;
mod root_motion;
pub(crate) mod skin_blend;
mod skin_events;
mod skin_layers;
mod skin_playback;
mod timeline_curves;
mod timeline_key_offset;
pub use avatar_mask::{AnimationLayer3D, AnimationLayers3D, AvatarMask};
pub(crate) use fade::{ActiveCrossFade, FadeMotion, fade_weight};
use fade::{FadePose, blend_frozen_poses, clear_completed_fade_slot, defer_interrupted_fade_pose, resolve_deferred_fade_slot};
pub use root_motion::{RootMotion3D, RootMotionDelta};
pub use skin_events::{SkinAnimationEvents3D, SkinEvent3D, SkinPlaybackSet3D};
pub use skin_layers::additive_blend;
pub use skin_playback::{AuthoredRigPlayback3D, SkinBindPose3D, SkinPlayback3D};
pub(crate) use skin_playback::{publish_root_motion, update_skin_playback_system};
pub(crate) use timeline_curves::hermite_scalar;
pub use timeline_curves::{TimelineKeyCurve, TimelineKeyCurveEntry, TimelineKeyCurves};

/// Unity Animation Curve tangent interpolation mode (`Smooth` Hermite, `Linear`, or `Stepped` constant hold).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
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
pub struct JointChannel<T> {
    pub mode: CurveInterpMode,
    /// Keys sorted by ascending time in seconds.
    pub keys: Vec<(f32, T)>,
}

impl<T: Copy> JointChannel<T> {
    #[inline]
    fn sample_with_interpolated(&self, time: f32, interpolate: impl FnOnce(T, T, f32) -> T) -> Option<(T, bool)> {
        let mut hint = 0;
        self.sample_with_interpolated_hint(time, &mut hint, interpolate)
    }

    #[inline]
    fn sample_with_interpolated_hint(&self, time: f32, hint: &mut usize, interpolate: impl FnOnce(T, T, f32) -> T) -> Option<(T, bool)> {
        let first = self.keys.first()?;
        let last = self.keys.last()?;
        if !time.is_finite() || time <= first.0 {
            *hint = 0;
            return Some((first.1, false));
        }
        if time >= last.0 {
            *hint = self.keys.len() - 1;
            return Some((last.1, false));
        }
        let len = self.keys.len();
        let h = *hint;
        let index = if len == 2 {
            0
        } else if h < len && h.saturating_add(1) < len && self.keys[h].0 <= time && time < self.keys[h + 1].0 {
            h
        } else if h.saturating_add(2) < len && self.keys[h + 1].0 <= time && time < self.keys[h + 2].0 {
            h + 1
        } else if h > 0 && h < len && self.keys[h - 1].0 <= time && time < self.keys[h].0 {
            h - 1
        } else {
            key_at_or_before(&self.keys, |(t, _)| *t <= time)
        };
        *hint = index;
        let (t0, v0) = self.keys[index];
        if self.mode == CurveInterpMode::Stepped || time == t0 { return Some((v0, false)); }
        let (t1, v1) = self.keys[index + 1];
        let span = t1 - t0;
        if !span.is_finite() || span <= 1e-6 { return Some((v0, false)); }
        Some((interpolate(v0, v1, self.mode.remap_alpha((time - t0) / span)), true))
    }

    /// Sample with an O(1) sequential key cursor hint for forward/backward playback.
    pub fn sample_with_hint(&self, time: f32, hint: &mut usize, interpolate: impl FnOnce(T, T, f32) -> T) -> Option<T> {
        self.sample_with_interpolated_hint(time, hint, interpolate).map(|(value, _)| value)
    }

    pub fn sample(&self, time: f32, interpolate: impl FnOnce(T, T, f32) -> T) -> Option<T> {
        self.sample_with_interpolated(time, interpolate).map(|(value, _)| value)
    }
}

#[derive(Clone, Debug)]
enum JointTrackKeys {
    Poses(JointChannel<JointPose>),
    Trs { translation: Option<JointChannel<Vec3>>, rotation: Option<JointChannel<Quat>>, scale: Option<JointChannel<Vec3>> },
}

#[derive(Clone, Debug)]
pub struct JointTrack {
    pub joint_index: usize,
    keys: JointTrackKeys,
}

impl JointTrack {
    pub fn from_poses(joint_index: usize, times: Vec<f32>, poses: Vec<JointPose>) -> Self {
        Self::from_pose_channel(joint_index, JointChannel { mode: CurveInterpMode::Linear, keys: times.into_iter().zip(poses).collect() })
    }

    pub fn from_pose_channel(joint_index: usize, channel: JointChannel<JointPose>) -> Self {
        Self { joint_index, keys: JointTrackKeys::Poses(channel) }
    }

    pub fn from_trs_channels(joint_index: usize, translation: Option<JointChannel<Vec3>>, rotation: Option<JointChannel<Quat>>, scale: Option<JointChannel<Vec3>>) -> Self {
        Self { joint_index, keys: JointTrackKeys::Trs { translation, rotation, scale } }
    }

    pub(crate) fn collect_key_times(&self, out: &mut Vec<f32>) {
        let push = |c: &JointChannel<Vec3>, o: &mut Vec<f32>| o.extend(c.keys.iter().map(|(t, _)| *t));
        match &self.keys {
            JointTrackKeys::Poses(c) => out.extend(c.keys.iter().map(|(t, _)| *t)),
            JointTrackKeys::Trs { translation, rotation, scale } => {
                if let Some(c) = translation { push(c, out); }
                if let Some(c) = rotation { out.extend(c.keys.iter().map(|(t, _)| *t)); }
                if let Some(c) = scale { push(c, out); }
            }
        }
    }

    pub fn sample(&self, time: f32) -> JointPose {
        self.sample_with_rest(time, JointPose::default())
    }

    pub fn sample_with_rest(&self, time: f32, rest: JointPose) -> JointPose {
        let mut hints = [0usize; 3];
        self.sample_with_rest_hints(time, rest, &mut hints)
    }

    pub(crate) fn sample_with_rest_hints(&self, time: f32, rest: JointPose, hints: &mut [usize; 3]) -> JointPose {
        use crate::skeleton::{normalize_joint_rotation, slerp_joint_rotation};
        match &self.keys {
            JointTrackKeys::Poses(channel) => match channel.sample_with_interpolated_hint(time, &mut hints[0], JointPose::lerp) {
                Some((pose, true)) => pose,
                Some((mut pose, false)) => {
                    pose.rotation = normalize_joint_rotation(pose.rotation);
                    pose
                }
                None => JointPose { rotation: normalize_joint_rotation(rest.rotation), ..rest },
            },
            JointTrackKeys::Trs { translation, rotation, scale } => {
                let (rot, normalized) = match rotation.as_ref().and_then(|c| c.sample_with_interpolated_hint(time, &mut hints[1], slerp_joint_rotation)) {
                    Some(pair) => pair,
                    None => (rest.rotation, false),
                };
                JointPose {
                    translation: translation.as_ref().and_then(|c| c.sample_with_hint(time, &mut hints[0], Vec3::lerp)).unwrap_or(rest.translation),
                    rotation: if normalized { rot } else { normalize_joint_rotation(rot) },
                    scale: scale.as_ref().and_then(|c| c.sample_with_hint(time, &mut hints[2], Vec3::lerp)).unwrap_or(rest.scale),
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct AnimationClip {
    pub name: String,
    pub duration: f32,
    pub looping: bool,
    pub tracks: Vec<JointTrack>,
    pub morph_tracks: Vec<crate::morph::MorphWeightTrack>,
}

impl AnimationClip {
    pub(crate) fn normalized_time(&self, time: f32) -> f32 {
        if !self.duration.is_finite() || self.duration <= 1e-6 || !time.is_finite() { 0.0 } else if self.looping { time.rem_euclid(self.duration) } else { time.clamp(0.0, self.duration) }
    }

    /// Samples over the supplied local poses. Missing tracks and TRS channels keep their input values.
    pub fn sample_into(&self, time: f32, out_poses: &mut [JointPose]) {
        self.sample_tracks(self.normalized_time(time), out_poses);
    }

    pub(crate) fn sample_into_with_hints(&self, time: f32, out_poses: &mut [JointPose], hints: &mut Vec<usize>) {
        self.sample_tracks_with_hints(self.normalized_time(time), out_poses, hints);
    }

    pub(super) fn sample_tracks(&self, time: f32, out_poses: &mut [JointPose]) {
        for track in &self.tracks {
            if let Some(slot) = out_poses.get_mut(track.joint_index) {
                *slot = track.sample_with_rest(time, *slot);
            }
        }
    }

    pub(super) fn sample_tracks_with_hints(&self, time: f32, out_poses: &mut [JointPose], hints: &mut Vec<usize>) {
        let needed = self.tracks.len() * 3;
        if hints.len() < needed {
            hints.resize(needed, 0);
        }
        for (i, track) in self.tracks.iter().enumerate() {
            if let Some(slot) = out_poses.get_mut(track.joint_index) {
                let base = i * 3;
                let mut local = [hints[base], hints[base + 1], hints[base + 2]];
                *slot = track.sample_with_rest_hints(time, *slot, &mut local);
                hints[base] = local[0];
                hints[base + 1] = local[1];
                hints[base + 2] = local[2];
            }
        }
    }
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
    pub sampled_morph_weights: Vec<f32>,
    blend_scratch: Vec<JointPose>,
    layer_scratch: Vec<JointPose>,
    layer_pose_scratch: Vec<JointPose>,
    layer_runtimes: Vec<skin_layers::AnimatorLayerRuntime3D>,
    track_hints: Vec<usize>,
    fade_track_hints: Vec<usize>,
    morph_hints: Vec<usize>,
    fade_morph_hints: Vec<usize>,
    morph_scratch: Vec<f32>,
    trigger_scratch: Vec<usize>,
    last_sampled_state: String,
    last_sampled_time: f32,
    has_sampled: bool,
    has_morph_tracks: bool,
    skin: skin_playback::SkinPlayback,
}

impl AnimatorStateMachine {
    pub fn new(initial_state: impl Into<String>) -> Self {
        Self {
            current_state: initial_state.into(),
            speed: 1.0,
            ..Self::default()
        }
    }

    pub fn add_clip(&mut self, clip: AnimationClip) {
        self.has_morph_tracks |= !clip.morph_tracks.is_empty();
        self.clips.insert(clip.name.clone(), clip);
        self.has_sampled = false;
    }

    pub fn transition_to(&mut self, target_state: impl Into<String>, fade_duration: f32) {
        let target = target_state.into();
        if target == self.current_state || !self.clips.contains_key(&target) {
            return;
        }
        if fade_duration.is_finite() && fade_duration > 1e-4 && self.clips.contains_key(&self.current_state) {
            let pose = defer_interrupted_fade_pose(
                &mut self.fade,
                &self.current_state,
                &self.skin.blend,
                skin_playback::ClipClock::at(f64::from(self.current_time)),
            );
            let from = FadeMotion { state: self.current_state.clone(), blend: self.skin.blend.take(), clock: skin_playback::ClipClock::at(f64::from(self.current_time)) };
            self.fade = Some(ActiveCrossFade {
                from, pose,
                from_speed: 1.0,
                elapsed: 0.0,
                duration: fade_duration,
            });
            std::mem::swap(&mut self.track_hints, &mut self.fade_track_hints);
            std::mem::swap(&mut self.morph_hints, &mut self.fade_morph_hints);
        } else {
            self.fade = None;
        }
        self.current_state = target;
        self.skin.blend = None;
        self.current_time = 0.0;
        self.has_sampled = false;
    }

    pub fn is_blending(&self) -> bool {
        self.fade.is_some()
    }

    pub(crate) fn needs_resample(&self, joint_count: usize) -> bool {
        !self.has_sampled
            || self.fade.is_some()
            || self.sampled_poses.len() != joint_count
            || self.last_sampled_time != self.current_time
            || self.last_sampled_state != self.current_state
    }

    pub fn advance(&mut self, dt: f32, joint_count: usize, rest_poses: &[JointPose]) {
        if !dt.is_finite() || dt < 0.0 {
            return;
        }
        let speed = if self.speed.is_finite() { self.speed } else { 0.0 };
        let step = dt * speed;
        self.current_time += step;
        if let Some(fade) = &mut self.fade {
            fade.from.clock = skin_playback::ClipClock::at(f64::from(fade.from.clock.seconds() as f32 + step));
            fade.elapsed += f64::from(dt);
        }
        self.sample_poses(joint_count, rest_poses.iter().copied(), AnimationClip::sample_into_with_hints);
    }

    fn sample_poses(
        &mut self,
        joint_count: usize,
        rest: impl Iterator<Item = JointPose> + Clone,
        sample: fn(&AnimationClip, f32, &mut [JointPose], &mut Vec<usize>),
    ) {
        self.sampled_poses.clear();
        self.sampled_poses.extend(rest.clone().take(joint_count));
        self.sampled_poses.resize(joint_count, JointPose::default());
        let current_has_morph = if let Some(blend) = &self.skin.blend {
            blend.sample(&self.clips, f64::from(self.current_time), rest.clone(), &mut self.sampled_poses, &mut self.layer_scratch);
            false
        } else if let Some(clip) = self.clips.get(&self.current_state) {
            sample(clip, self.current_time, &mut self.sampled_poses, &mut self.track_hints);
            !clip.morph_tracks.is_empty()
        } else {
            false
        };

        self.clear_completed_fade();
        let needs_morph = current_has_morph
            || self.skin.blend.is_some()
            || self.fade.is_some()
            || self.has_morph_tracks
            || !self.sampled_morph_weights.is_empty();
        if needs_morph {
            crate::morph::sample_morph_weights_with_scratch(
                &self.clips,
                &self.current_state,
                self.current_time,
                self.fade.as_ref(),
                self.skin.blend.as_deref(),
                &mut self.sampled_morph_weights,
                &mut self.morph_scratch,
                &mut self.morph_hints,
                &mut self.fade_morph_hints,
            );
            if self.sampled_morph_weights.is_empty() && !self.clips.values().any(|c| !c.morph_tracks.is_empty()) {
                self.has_morph_tracks = false;
            }
        }
        self.last_sampled_state.clone_from(&self.current_state);
        self.last_sampled_time = self.current_time;
        self.has_sampled = true;
        self.resolve_deferred_fade(joint_count, rest.clone(), sample);
        let Some(fade) = &self.fade else { return; };
        let weight = fade_weight(fade);
        if let Some(FadePose::Frozen(poses)) = &fade.pose {
            blend_frozen_poses(&mut self.sampled_poses, poses, rest, weight);
            return;
        }
        fade.from.sample_with_hints(&self.clips, &mut self.blend_scratch, joint_count, rest, sample, &mut self.layer_scratch, &mut self.fade_track_hints);
        for (pose, from) in self.sampled_poses.iter_mut().zip(&self.blend_scratch) {
            *pose = from.lerp(*pose, weight);
        }
    }

    fn resolve_deferred_fade(
        &mut self,
        joint_count: usize,
        rest: impl Iterator<Item = JointPose> + Clone,
        sample: fn(&AnimationClip, f32, &mut [JointPose], &mut Vec<usize>),
    ) {
        resolve_deferred_fade_slot(
            &mut self.fade,
            &self.clips,
            joint_count,
            rest,
            sample,
            &mut self.blend_scratch,
            &mut self.layer_scratch,
            &mut self.fade_track_hints,
        );
    }

    fn clear_completed_fade(&mut self) {
        clear_completed_fade_slot(&mut self.fade);
    }
}

fn default_clip_dur() -> f32 {
    4.0
}

fn default_true() -> bool {
    true
}

/// Multi-track deterministic timeline player driving Position, Rotation, and Scale keyframes.
#[derive(Component, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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
    #[serde(default, skip_serializing_if = "TimelineKeyCurves::is_empty")]
    pub key_curves: TimelineKeyCurves,
}

impl TimelinePlayer {
    /// Validate authored input before changing the scene. Cropped keys survive duration edits.
    pub fn validate_asset(&self) -> Result<(), String> {
        if !self.duration.is_finite() || self.duration <= 0.0 || !(0.0..=self.duration).contains(&self.time) {
            return Err("Invalid Timeline duration or playhead".into());
        }
        fn track<T>(keys: &[(f32, T)], label: &str, valid: impl Fn(&T) -> bool) -> Result<(), String> {
            for (i, (time, value)) in keys.iter().enumerate() {
                if !time.is_finite() || *time < 0.0 || i > 0 && *time - keys[i - 1].0 < KEY_EPS || !valid(value) {
                    return Err(format!("Invalid {label} key #{i}"));
                }
            }
            Ok(())
        }
        track(&self.translation_keys, "Position", |v| v.is_finite())?;
        track(&self.rotation_keys, "Rotation", |q| q.is_normalized())?;
        track(&self.scale_keys, "Scale", |v| v.is_finite())?;
        self.key_curves.validate(&self.translation_keys, &self.scale_keys)
    }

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
        timeline_curves::sample(&self.translation_keys, &self.key_curves.position, time, self.curve_mode)
    }

    pub fn evaluate_rotation_at(&self, time: f32) -> Option<Quat> {
        sample_quat_keys(&self.rotation_keys, time, self.curve_mode)
    }

    pub fn evaluate_scale_at(&self, time: f32) -> Option<Vec3> {
        timeline_curves::sample(&self.scale_keys, &self.key_curves.scale, time, self.curve_mode)
    }

    pub fn apply_to_transform(&self, tr: &mut LocalTransform) {
        self.apply_at(self.time, tr);
    }

    pub fn apply_at(&self, time: f32, tr: &mut LocalTransform) {
        if let Some(p) = self.evaluate_translation_at(time) {
            tr.translation = p.to_array();
        }
        if let Some(r) = self.evaluate_rotation_at(time) {
            tr.rotation = r.to_array();
        }
        if let Some(s) = self.evaluate_scale_at(time) {
            tr.scale = s.to_array();
        }
    }

    pub fn record_transform(&mut self, tr: &LocalTransform) {
        if !self.time.is_finite() { return; }
        let t = self.time.clamp(0.0, self.duration.max(0.5));
        // Adjacent 60 Hz frames must remain distinct when recording in the editor.
        insert_key(&mut self.translation_keys, t, Vec3::from_array(tr.translation), KEY_EPS);
        insert_key(&mut self.rotation_keys, t, Quat::from_array(tr.rotation), KEY_EPS);
        insert_key(&mut self.scale_keys, t, Vec3::from_array(tr.scale), KEY_EPS);
    }

    pub fn move_key(&mut self, track: u8, idx: usize, new_time: f32) -> Option<usize> {
        if !new_time.is_finite() { return None; }
        let clamped = new_time.clamp(0.0, self.duration.max(0.5));
        match track {
            0 => timeline_curves::move_key(&mut self.translation_keys, &mut self.key_curves.position, idx, clamped),
            1 => relocate_key(&mut self.rotation_keys, idx, clamped),
            2 => timeline_curves::move_key(&mut self.scale_keys, &mut self.key_curves.scale, idx, clamped),
            _ => None,
        }
    }

    pub fn delete_key(&mut self, track: u8, idx: usize) -> bool {
        match track {
            0 if idx < self.translation_keys.len() => { timeline_curves::remove(&mut self.key_curves.position, self.translation_keys.remove(idx).0); true }
            1 if idx < self.rotation_keys.len() => { self.rotation_keys.remove(idx); true }
            2 if idx < self.scale_keys.len() => { timeline_curves::remove(&mut self.key_curves.scale, self.scale_keys.remove(idx).0); true }
            _ => false,
        }
    }

    pub fn clear_keys(&mut self) {
        self.translation_keys.clear();
        self.rotation_keys.clear();
        self.scale_keys.clear();
        self.key_curves = TimelineKeyCurves::default();
    }

    pub fn advance(&mut self, dt: f32) {
        if self.playing { (self.time, self.playing) = self.advance_from(self.time, dt); }
    }

    pub fn advance_from(&self, time: f32, dt: f32) -> (f32, bool) {
        if self.duration <= 1e-6 || !self.duration.is_finite() { return (0.0, false); }
        let next = time + dt;
        if !next.is_finite() { return (0.0, false); }
        if self.looping { (next.rem_euclid(self.duration), true) }
        else { (next.clamp(0.0, self.duration), next < self.duration) }
    }
}

const KEY_EPS: f32 = 1e-5;

pub fn upsert_key<T: Copy>(keys: &mut Vec<(f32, T)>, time: f32, val: T) {
    insert_key(keys, time, val, 0.03);
}

fn insert_key<T>(keys: &mut Vec<(f32, T)>, time: f32, val: T, tolerance: f32) {
    if let Some((_, existing)) = keys.iter_mut().find(|(kt, _)| (*kt - time).abs() < tolerance) {
        *existing = val;
        return;
    }
    keys.push((time, val));
    keys.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
}

fn relocate_key<T>(keys: &mut [(f32, T)], idx: usize, new_time: f32) -> Option<usize> {
    let old = keys.get(idx)?.0;
    if (old - new_time).abs() < KEY_EPS { return Some(idx); }
    if keys.iter().any(|(t, _)| (*t - new_time).abs() < KEY_EPS) { return None; }
    keys[idx].0 = new_time;
    keys.sort_by(|a, b| a.0.total_cmp(&b.0));
    keys.iter().position(|(t, _)| *t == new_time)
}

pub(crate) fn key_at_or_before<T>(keys: &[T], is_at_or_before: impl FnMut(&T) -> bool) -> usize {
    keys.partition_point(is_at_or_before).saturating_sub(1)
}

#[inline]
pub(crate) fn sorted_find_by<T>(items: &[T], cmp: impl FnMut(&T) -> std::cmp::Ordering) -> Result<usize, usize> {
    items.binary_search_by(cmp)
}

#[inline]
pub(crate) fn sorted_upsert_by<T>(items: &mut Vec<T>, entry: T, cmp: impl FnMut(&T) -> std::cmp::Ordering) {
    match items.binary_search_by(cmp) {
        Ok(index) => items[index] = entry,
        Err(index) => items.insert(index, entry),
    }
}

#[inline]
pub(crate) fn sorted_remove_by<T>(items: &mut Vec<T>, cmp: impl FnMut(&T) -> std::cmp::Ordering) -> Option<T> {
    items.binary_search_by(cmp).ok().map(|index| items.remove(index))
}

fn sample_quat_keys(keys: &[(f32, Quat)], time: f32, mode: CurveInterpMode) -> Option<Quat> {
    use crate::skeleton::{normalize_joint_rotation, slerp_joint_rotation};
    if keys.is_empty() {
        return None;
    }
    if keys.len() == 1 || !time.is_finite() || time <= keys[0].0 {
        return Some(normalize_joint_rotation(keys[0].1));
    }
    let last = keys.len() - 1;
    if time >= keys[last].0 {
        return Some(normalize_joint_rotation(keys[last].1));
    }
    let idx = key_at_or_before(keys, |(t, _)| *t <= time);
    let (t0, q0) = keys[idx];
    if mode == CurveInterpMode::Stepped || time == t0 {
        return Some(normalize_joint_rotation(q0));
    }
    let (t1, q1) = keys[idx + 1];
    let span = t1 - t0;
    if !span.is_finite() || span <= 1e-6 {
        return Some(normalize_joint_rotation(q0));
    }
    let a = mode.remap_alpha((time - t0) / span);
    Some(slerp_joint_rotation(q0, q1, a))
}

#[cfg(test)]
mod timeline_tests {
    use super::*;

    #[test]
    fn transport_and_explicit_sampling_share_playback_without_mutation() {
        let mut tl = TimelinePlayer { duration: 2.0, time: 1.5, playing: true, looping: true, translation_keys: vec![(0.0, Vec3::ZERO), (2.0, Vec3::splat(2.0))], ..Default::default() };
        let before = tl.clone();
        let mut tr = LocalTransform::IDENTITY;
        tl.apply_at(1.0, &mut tr);
        assert_eq!(tr.translation, [1.0; 3]);
        assert_eq!(tr.scale, [1.0; 3]);
        assert_eq!(tl.advance_from(1.5, 1.0), (0.5, true));
        assert_eq!(tl, before);
        tl.advance(1.0);
        assert_eq!(tl.time, 0.5);
        tl.looping = false;
        tl.advance(2.0);
        assert_eq!((tl.time, tl.playing), (2.0, false));
    }

    #[test]
    fn retime_crosses_neighbors_without_overwriting_occupied_or_invalid_times() {
        let mut tl = TimelinePlayer { duration: 3.0, translation_keys: vec![(0.0, Vec3::X), (1.0, Vec3::Y), (3.0, Vec3::Z)], ..Default::default() };
        let original = tl.clone();
        for t in [0.0, -5.0, 3.0 - 0.000001, 5.0, f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
            assert_eq!(tl.move_key(0, 1, t), None);
            assert_eq!(tl, original);
        }
        assert_eq!(tl.move_key(0, 0, 2.0), Some(1));
        assert_eq!(tl.translation_keys, [(1.0, Vec3::Y), (2.0, Vec3::X), (3.0, Vec3::Z)]);
        assert_eq!(tl.move_key(0, 1, -1.0), Some(0));
        assert_eq!(tl, original);
    }

    #[test]
    fn recording_distinguishes_adjacent_frames_on_every_track() {
        let mut tl = TimelinePlayer { duration: 2.0, ..Default::default() };
        tl.record_transform(&LocalTransform::IDENTITY);
        tl.time = 1.0 / 60.0;
        tl.record_transform(&LocalTransform::IDENTITY);
        tl.record_transform(&LocalTransform { translation: [1.0; 3], ..LocalTransform::IDENTITY });
        assert_eq!(tl.translation_keys, [(0.0, Vec3::ZERO), (tl.time, Vec3::ONE)]);
        assert_eq!((tl.rotation_keys.len(), tl.scale_keys.len()), (2, 2));
        for track in 0..=2 {
            assert_eq!(tl.move_key(track, 1, 0.0), None);
            assert_eq!(tl.move_key(track, 1, 1.0), Some(1));
        }
    }
}
