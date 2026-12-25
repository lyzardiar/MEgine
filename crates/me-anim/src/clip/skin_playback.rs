use super::{ActiveCrossFade, AnimationClip, AnimatorStateMachine};
use crate::{AnimatorController, Skeleton, SkinMatrices};
use me_app::Time;
use me_ecs::{bevy_ecs, Component, Entity, Query, Res, SceneHierarchy, With, Without};

/// Marks an instance whose skeletal animation runs in `Stage::FixedUpdate`.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct SkinPlayback3D;

/// The authored Clip could not be found. Keep the sampled bind pose even with a controller attached.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct SkinBindPose3D;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ClipClock {
    time: f64,
    roundoff: f64,
    cycles: f64,
    at_reverse_end: bool,
}

impl ClipClock {
    pub(super) fn at(time: f64) -> Self { Self { time, ..Self::default() } }

    pub(super) fn seconds(&self) -> f64 { self.time }

    fn advance(&mut self, step: f64, duration: f64, looping: bool) -> bool {
        if step == 0.0 { return false; }
        let was_reverse_end = std::mem::take(&mut self.at_reverse_end);
        if looping && duration > 0.0 && was_reverse_end {
            self.cycles += 1.0;
        }
        let start = if looping && duration > 0.0 && step < 0.0 && self.time == 0.0 { duration } else { self.time };
        // Compensate repeated substep additions so exact key and loop boundaries stay exact.
        let adjusted = step - self.roundoff;
        let mut next = start + adjusted;
        self.roundoff = (next - start) - adjusted;
        // A rational host interval such as 1/60 still has representation error in f64.
        let tolerance = 2.0 * f64::EPSILON * duration;
        if step < -tolerance && next.abs() <= tolerance {
            next = 0.0;
            self.roundoff = 0.0;
        } else if step > tolerance && (next - duration).abs() <= tolerance {
            next = duration;
            self.roundoff = 0.0;
        }
        self.time = next;
        if looping && duration > 0.0 {
            if step < 0.0 && next <= 0.0 {
                self.cycles += next.div_euclid(duration).abs();
                self.time = next.rem_euclid(duration);
                self.at_reverse_end = self.time == 0.0;
                return true;
            }
            if step > 0.0 && next >= duration {
                self.cycles += next.div_euclid(duration);
                self.time = next.rem_euclid(duration);
                return true;
            }
        } else if next < 0.0 || next >= duration {
            *self = Self::at(next.clamp(0.0, duration));
        }
        false
    }
}

#[derive(Clone, Debug)]
pub(super) struct SkinPlayback {
    clock: ClipClock,
    playing: bool,
    looping: Option<bool>,
    standalone: Option<(String, f32)>,
    controller_state: Option<String>,
    controller_state_idx: Option<usize>,
    state_speed: f32,
}

impl Default for SkinPlayback {
    fn default() -> Self {
        Self { clock: ClipClock::default(), playing: true, looping: None, standalone: None, controller_state: None, controller_state_idx: None, state_speed: 1.0 }
    }
}

impl AnimatorStateMachine {
    /// Rebuilds playback from author settings. Call `sample_skin` to publish the initial palette.
    pub fn configure_playback(&mut self, clip_name: impl Into<String>, playing: bool, looping: bool, speed: f32, initial_time: f32) {
        self.current_state = clip_name.into();
        self.skin.controller_state = None;
        self.skin.controller_state_idx = None;
        self.skin.state_speed = 1.0;
        self.skin.standalone = Some((self.current_state.clone(), initial_time));
        self.set_playback_controls(playing, looping, speed);
        self.seek(initial_time);
    }

    /// Updates instance controls while preserving the current pose and cross-fade.
    pub fn set_playback_controls(&mut self, playing: bool, looping: bool, speed: f32) {
        self.skin.playing = playing;
        self.skin.looping = Some(looping);
        self.speed = speed;
    }

    /// Seeks to an authored position, including the exact last frame of a looping clip.
    pub fn seek(&mut self, time: f32) {
        self.fade = None;
        let duration = self.clips.get(&self.current_state).map_or(0.0, clip_duration);
        self.set_skin_time(finite(time).clamp(0.0, duration));
    }

    /// Selects the active graph state's Motion before the first sample. The instance's initial time
    /// is interpreted against the Motion clip, including when the standalone clip is absent.
    pub fn bind_controller(&mut self, controller: &mut AnimatorController, initial_time: f32) {
        if controller.incompatible_3d_extension().is_some() { return; }
        if controller.state_index_cached(self.skin.controller_state_idx).is_none() {
            controller.current_state.clone_from(&controller.default_state);
            self.skin.controller_state_idx = None;
        }
        let (motion, speed, fallback_duration, looping) = state_motion(controller, &mut self.skin.controller_state_idx);
        let (duration, _) = self.motion_timing(motion, fallback_duration, looping);
        self.current_state.clear();
        self.current_state.push_str(motion);
        self.skin.state_speed = speed;
        self.skin.controller_state = Some(controller.current_state.clone());
        self.seek(initial_time);
        controller.active_transition = None;
        self.publish_controller_time(controller, duration);
    }

    /// Evaluates and writes this instance's palette without advancing either clip clock.
    pub fn sample_skin(&mut self, skeleton: &Skeleton, skin: &mut SkinMatrices) {
        self.sample_poses(skeleton.joints.len(), skeleton.joints.iter().map(|joint| joint.rest_pose), AnimationClip::sample_tracks);
        skin.evaluate(skeleton, &self.sampled_poses);
    }

    fn set_skin_time(&mut self, time: f64) {
        self.skin.clock = ClipClock::at(time);
        self.current_time = time as f32;
    }

    fn motion_timing(&self, name: &str, fallback_duration: f64, fallback_looping: bool) -> (f64, bool) {
        let (duration, looping) = self.clips.get(name).map_or((fallback_duration, fallback_looping), |clip| (clip_duration(clip), clip.looping));
        (duration, self.skin.looping.unwrap_or(looping))
    }

    fn advance_skin_clocks(&mut self, dt: f64, duration: f64, looping: bool) -> bool {
        if self.current_time != self.skin.clock.seconds() as f32 {
            self.set_skin_time(finite(self.current_time).clamp(0.0, duration));
        }
        let step = dt * finite(self.speed);
        let crossed_loop = self.skin.clock.advance(step * finite(self.skin.state_speed), duration, looping);
        self.current_time = self.skin.clock.seconds() as f32;
        if let Some(fade) = &mut self.fade {
            let clip = self.clips.get(&fade.from_state);
            let duration = clip.map_or(0.0, clip_duration);
            let looping = self.skin.looping.unwrap_or(clip.is_some_and(|clip| clip.looping));
            fade.from_clock.advance(step * finite(fade.from_speed), duration, looping);
            fade.elapsed += dt;
        }
        crossed_loop
    }

    fn publish_controller_time(&self, controller: &mut AnimatorController, duration: f64) {
        controller.state_time = self.current_time;
        controller.normalized_time = if duration > 0.0 { (self.skin.clock.seconds() / duration).clamp(0.0, 1.0) as f32 } else { 0.0 };
    }

    fn transition_skin_motion(&mut self, controller: &mut AnimatorController, index: usize) {
        let transition = &controller.transitions[index];
        let duration = transition.duration;
        controller.current_state.clone_from(&transition.to_state);
        let (motion, speed, fallback_duration, looping) = state_motion(controller, &mut self.skin.controller_state_idx);
        let from_state = std::mem::replace(&mut self.current_state, motion.to_owned());
        self.fade = (duration.is_finite() && duration > 1e-4).then_some(ActiveCrossFade {
            from_state, from_clock: self.skin.clock, from_speed: self.skin.state_speed, elapsed: 0.0, duration,
        });
        self.skin.controller_state = Some(controller.current_state.clone());
        self.skin.state_speed = speed;
        let (clip_duration, _) = self.motion_timing(motion, fallback_duration, looping);
        self.set_skin_time(if finite(self.speed) * finite(speed) < 0.0 { clip_duration } else { 0.0 });
        controller.active_transition = self.fade.as_ref().map(|_| (index, 0.0));
        self.publish_controller_time(controller, clip_duration);
    }

    fn update_skin_playback(&mut self, dt: f64, controller: Option<&mut AnimatorController>) -> bool {
        let advancing = self.skin.playing && finite(self.speed) != 0.0 && dt.is_finite() && dt > 0.0;
        let Some(controller) = controller.filter(|controller| controller.incompatible_3d_extension().is_none()) else {
            let unbound = self.skin.controller_state.take().is_some();
            if unbound {
                self.skin.controller_state_idx = None;
                self.skin.state_speed = 1.0;
                let initial_time = self.skin.standalone.as_ref().map_or(0.0, |(clip, time)| {
                    self.current_state.clone_from(clip);
                    *time
                });
                self.seek(initial_time);
            }
            if advancing {
                let (duration, looping) = self.motion_timing(&self.current_state, 0.0, false);
                self.advance_skin_clocks(dt, duration, looping);
            }
            return advancing || unbound;
        };

        let (motion, speed, fallback_duration, fallback_looping) = state_motion(controller, &mut self.skin.controller_state_idx);
        let rebound = self.skin.controller_state.as_deref() != Some(&controller.current_state) || self.current_state != motion;
        let (speed, fallback_duration, fallback_looping) = if rebound {
            self.bind_controller(controller, self.current_time);
            if !advancing { return true; }
            let (_, speed, fallback_duration, fallback_looping) = state_motion(controller, &mut self.skin.controller_state_idx);
            (speed, fallback_duration, fallback_looping)
        } else {
            if !advancing { return false; }
            (speed, fallback_duration, fallback_looping)
        };
        self.skin.state_speed = speed;
        let (duration, looping) = self.motion_timing(&self.current_state, fallback_duration, fallback_looping);
        let crossed_loop = self.advance_skin_clocks(dt, duration, looping);
        self.publish_controller_time(controller, duration);
        let mut exit_time = f64::from(controller.normalized_time);
        if duration > 0.0 && finite(self.speed) * finite(speed) < 0.0 { exit_time = 1.0 - exit_time; }
        let elapsed = self.skin.clock.cycles + exit_time;
        if crossed_loop { exit_time = 1.0; }
        if let Some(index) = controller.take_matching_transition(exit_time, elapsed) {
            self.transition_skin_motion(controller, index);
        } else if let Some((index, _)) = controller.active_transition {
            controller.active_transition = self.fade.as_ref().and_then(|fade| {
                let progress = (fade.elapsed / f64::from(fade.duration)) as f32;
                (progress < 1.0).then_some((index, progress))
            });
        }
        true
    }
}

fn finite(value: f32) -> f64 { if value.is_finite() { f64::from(value) } else { 0.0 } }

fn clip_duration(clip: &AnimationClip) -> f64 { finite(clip.duration).max(0.0) }

fn state_motion<'a>(controller: &'a AnimatorController, cached_idx: &mut Option<usize>) -> (&'a str, f32, f64, bool) {
    let idx = controller.state_index_cached(*cached_idx);
    *cached_idx = idx;
    idx.and_then(|i| controller.states.get(i))
        .map_or(("", 1.0, 0.0, false), |state| (&state.motion, state.speed, finite(state.duration).max(0.0), state.looping))
}

pub(crate) fn update_skin_playback_system(time: Res<Time>, hierarchy: SceneHierarchy, mut query: Query<(Entity, &Skeleton, &mut AnimatorStateMachine, &mut SkinMatrices, Option<&mut AnimatorController>), (With<SkinPlayback3D>, Without<SkinBindPose3D>)>) {
    let dt = time.fixed_step_seconds().max(1e-4);
    for (entity, skeleton, mut animator, mut skin, mut controller) in &mut query {
        if !hierarchy.is_active(entity) { continue; }
        if animator.update_skin_playback(dt, controller.as_deref_mut()) || skin.palette.len() != skeleton.joints.len() {
            animator.sample_skin(skeleton, &mut skin);
        }
    }
}
