//! Shared fixed-step skeletal playback and clock-free Editor sampling.

use crate::{AnimatorController, AnimatorStateMachine, Skeleton, SkinMatrices};
use me_app::Time;
use me_ecs::{bevy_ecs, Component, Query, Res};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SkinClipStatus {
    Sampled,
    BindPose,
    MissingClip,
}

/// Marks a 3D skinned instance and holds its author playback settings.
/// Scene and Editor should call `reset` after restoring or replacing the author configuration.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct SkinnedPlayback {
    /// An empty name represents None (Bind Pose). A controller's Motion takes precedence.
    pub clip_name: String,
    pub playing: bool,
    pub looping: bool,
    pub speed: f32,
    pub initial_time: f32,
}

impl Default for SkinnedPlayback {
    fn default() -> Self {
        Self { clip_name: String::new(), playing: true, looping: true, speed: 1.0, initial_time: 0.0 }
    }
}

impl SkinnedPlayback {
    /// Rewind to the author pose, discarding playback time and transition progress.
    /// Restore any snapshotted graph parameter values before calling this method.
    pub fn reset(&self, skeleton: &Skeleton, animator: &mut AnimatorStateMachine, skin: &mut SkinMatrices, controller: Option<&mut AnimatorController>) -> SkinClipStatus {
        let mut controller = controller;
        let motion = if let Some(ctrl) = controller.as_deref_mut() {
            ctrl.reset_skinned();
            ctrl.skinned_motion(&ctrl.current_state).unwrap_or_default()
        } else {
            &self.clip_name
        };
        animator.seek_skin(motion, self.initial_time);
        if let Some(ctrl) = controller {
            ctrl.set_skinned_progress(animator.current_time, animator.duration(), None);
        }
        evaluate_skin(skeleton, animator, skin)
    }

    fn advance(&self, animator: &mut AnimatorStateMachine, controller: Option<&mut AnimatorController>, dt: f32) {
        let Some(ctrl) = controller else {
            if animator.current_state != self.clip_name {
                animator.seek_skin(&self.clip_name, self.initial_time);
            }
            animator.advance_skin_clocks(dt, self.speed, 1.0, self.looping, true);
            return;
        };

        if ctrl.current_state.is_empty() {
            ctrl.reset_skinned();
        }
        let (motion, state_speed, state_looping) = state_playback(ctrl);
        if animator.current_state != motion {
            animator.seek_skin(motion, self.initial_time);
        }
        animator.advance_skin_clocks(dt, self.speed, state_speed, self.looping, state_looping);
        ctrl.set_skinned_progress(animator.current_time, animator.duration(), animator.blend_weight());
        if let Some((_, duration)) = ctrl.evaluate_transitions() {
            let (motion, target_speed, _) = state_playback(ctrl);
            animator.switch_skin(motion, duration, state_speed, state_looping, self.speed * target_speed < 0.0);
            ctrl.set_skinned_progress(animator.current_time, animator.duration(), animator.blend_weight());
        }
    }
}

fn state_playback(ctrl: &AnimatorController) -> (&str, f32, bool) {
    ctrl.skinned_state().map_or(("", 1.0, true), |state| {
        let speed = if state.speed.is_finite() { state.speed } else { 0.0 };
        (state.motion.as_str(), speed, state.looping)
    })
}

/// Sample a model preview or Edit-mode scrub without touching playback, the graph, or the engine clock.
/// The end of the clip is inclusive, even when runtime playback loops.
pub fn sample_skin_pose(skeleton: &Skeleton, animator: &AnimatorStateMachine, clip_name: Option<&str>, time: f32, skin: &mut SkinMatrices) -> SkinClipStatus {
    let clip_name = clip_name.unwrap_or_default();
    let status = clip_status(animator, clip_name);
    if status == SkinClipStatus::Sampled {
        let mut poses: Vec<_> = skeleton.joints.iter().map(|joint| joint.rest_pose).collect();
        animator.clips[clip_name].sample_at(time, &mut poses);
        skin.evaluate(skeleton, &poses);
    } else {
        skin.evaluate_bind_pose(skeleton);
    }
    status
}

impl AnimatorStateMachine {
    /// Query the current skinned clip for Editor/Player diagnostics without evaluating a pose.
    pub fn skin_clip_status(&self) -> SkinClipStatus {
        clip_status(self, &self.current_state)
    }
}

fn clip_status(animator: &AnimatorStateMachine, name: &str) -> SkinClipStatus {
    if name.is_empty() {
        SkinClipStatus::BindPose
    } else if animator.clips.contains_key(name) {
        SkinClipStatus::Sampled
    } else {
        SkinClipStatus::MissingClip
    }
}

fn evaluate_skin(skeleton: &Skeleton, animator: &mut AnimatorStateMachine, skin: &mut SkinMatrices) -> SkinClipStatus {
    animator.evaluate_poses(skeleton.joints.len(), skeleton.joints.iter().map(|joint| joint.rest_pose), true);
    let status = animator.skin_clip_status();
    if status == SkinClipStatus::Sampled {
        skin.evaluate(skeleton, &animator.sampled_poses);
    } else {
        skin.evaluate_bind_pose(skeleton);
    }
    status
}

pub(crate) fn update_skinned_animators_system(time: Res<Time>, mut q: Query<(&Skeleton, &mut AnimatorStateMachine, &mut SkinMatrices, &SkinnedPlayback, Option<&mut AnimatorController>)>) {
    if time.fixed_steps_this_frame == 0 {
        return;
    }
    for (skeleton, mut animator, mut skin, playback, mut controller) in &mut q {
        if !playback.playing || !playback.speed.is_finite() || playback.speed == 0.0 {
            continue;
        }
        for _ in 0..time.fixed_steps_this_frame {
            playback.advance(&mut animator, controller.as_deref_mut(), time.fixed_dt.max(1e-4));
        }
        evaluate_skin(skeleton, &mut animator, &mut skin);
    }
}

#[cfg(test)]
mod tests;
