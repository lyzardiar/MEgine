use super::{AnimationClip, skin_playback::ClockAdvance};
use crate::{JointPose, Skeleton, skeleton::{normalize_joint_rotation, slerp_joint_rotation}};
use me_base::{Quat, Vec3};
use me_ecs::{Component, LocalTransform, bevy_ecs};

/// Rigid displacement in the owner's local frame at the start of a playback step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RootMotionDelta {
    pub translation: Vec3,
    pub rotation: Quat,
}

impl Default for RootMotionDelta {
    fn default() -> Self { Self { translation: Vec3::ZERO, rotation: Quat::IDENTITY } }
}

impl RootMotionDelta {
    /// Applies the displacement while preserving the owner's scale.
    pub fn apply(self, transform: &mut LocalTransform) {
        let rotation = transform.rotation_quat();
        let translation = transform.translation_vec() + rotation * (self.translation * transform.scale_vec());
        let rotated = normalize_joint_rotation(rotation * self.rotation);
        if translation.is_finite() { transform.translation = translation.to_array(); }
        if self.rotation != Quat::IDENTITY { transform.rotation = rotated.to_array(); }
    }

    pub(super) fn then(self, next: Self) -> Self {
        Self { translation: self.translation + self.rotation * next.translation, rotation: normalize_joint_rotation(self.rotation * next.rotation) }
    }

    fn relative_to(self, next: Self) -> Self {
        let rotation = self.rotation.conjugate();
        let relative = if self.rotation == next.rotation || self.rotation == -next.rotation { Quat::IDENTITY } else { normalize_joint_rotation(rotation * next.rotation) };
        Self { translation: rotation * (next.translation - self.translation), rotation: if relative.w < 0.0 { -relative } else { relative } }
    }

    fn repeated(mut self, mut count: f64) -> Self {
        let mut result = Self::default();
        while count >= 1.0 {
            if count % 2.0 == 1.0 { result = result.then(self); }
            count = (count * 0.5).floor();
            if count >= 1.0 { self = self.then(self); }
        }
        result
    }

    pub(super) fn blend(self, other: Self, weight: f32) -> Self {
        Self { translation: self.translation.lerp(other.translation, weight), rotation: slerp_joint_rotation(self.rotation, other.rotation, weight) }
    }

    pub(super) fn sample(clip: &AnimationClip, joint: usize, rest: JointPose, interval: ClockAdvance, duration: f64) -> Self {
        if interval.wraps == 0.0 && interval.start == interval.end { return Self::default(); }
        let mut primary = None;
        let mut extra = Vec::new();
        for track in &clip.tracks {
            if track.joint_index == joint {
                if primary.is_none() {
                    primary = Some(track);
                } else {
                    extra.push(track);
                }
            }
        }
        let at = |time: f64| {
            let mut pose = rest;
            let t = time as f32;
            if let Some(track) = primary {
                pose = track.sample_with_rest(t, pose);
                for track in &extra {
                    pose = track.sample_with_rest(t, pose);
                }
            }
            Self { translation: pose.translation, rotation: normalize_joint_rotation(pose.rotation) }
        };
        let from = at(interval.start);
        let to = at(interval.end);
        let delta = if interval.wraps == 0.0 { from.relative_to(to) } else {
            let (start, end) = if interval.wraps > 0.0 { (at(0.0), at(duration)) } else { (at(duration), at(0.0)) };
            from.relative_to(end).then(start.relative_to(end).repeated(interval.wraps.abs() - 1.0)).then(start.relative_to(to))
        };
        if delta.translation.is_finite() { delta } else { Self::default() }
    }
}

/// Extracts translation and rotation from a top-level joint and resets those channels before IK.
/// The base motion and its cross-fade source supply the displacement. Layers can animate scale.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct RootMotion3D {
    pub joint: usize,
    pub apply_to_transform: bool,
    pub delta: RootMotionDelta,
}

impl RootMotion3D {
    pub fn new(joint: usize) -> Self { Self { joint, apply_to_transform: true, delta: RootMotionDelta::default() } }

    pub(crate) fn source(&self, skeleton: &Skeleton) -> Option<(usize, JointPose)> {
        let joint = skeleton.joints.get(self.joint)?;
        joint.parent.is_none().then_some((self.joint, joint.rest_pose))
    }
}
