use super::{ActiveCrossFade, AnimationClip, AnimationLayers3D, AnimatorStateMachine, FadeMotion, FadePose, RootMotion3D, RootMotionDelta};
use super::{skin_blend::SkinBlend, skin_events::{SkinAnimationEvents3D, StepEvents}};
use crate::{AimConstraint3D, AnimatorController, BoneConstraint3D, FootGroundingHits3D, FootGroundingIk3D, JointPose, Skeleton, SkinMatrices, TwoBoneIk3D};
use me_app::Time;
use me_ecs::{bevy_ecs, Component, DetectChangesMut, Entity, LocalTransform, Mut, Query, Res, SceneHierarchy, With, Without};

/// Marks an instance whose skeletal animation runs in `Stage::FixedUpdate`.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct SkinPlayback3D;

/// The authored Clip could not be found. Keep the sampled bind pose even with a controller attached.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct SkinBindPose3D;

/// Model-bound modifiers derived from a scene's authored rig.
#[derive(Component, Debug, Default)]
pub struct AuthoredRigPlayback3D {
    pub layers: AnimationLayers3D,
    pub root_motion: Option<RootMotion3D>,
    pub two_bone_ik: Option<TwoBoneIk3D>,
    pub constraints: Vec<BoneConstraint3D>,
    pub foot_grounding: Option<FootGroundingIk3D>,
}

#[derive(Clone, Copy)]
pub(super) struct ClockAdvance {
    pub start: f64,
    pub end: f64,
    pub wraps: f64,
    pub crossed_loop: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ClipClock {
    time: f64,
    roundoff: f64,
    pub(super) cycles: f64,
    at_reverse_end: bool,
}

impl ClipClock {
    pub(super) fn at(time: f64) -> Self { Self { time, ..Self::default() } }

    pub(crate) fn seconds(&self) -> f64 { self.time }

    pub(super) fn advance(&mut self, step: f64, duration: f64, looping: bool) -> ClockAdvance {
        if step == 0.0 || !step.is_finite() {
            return ClockAdvance { start: self.time, end: self.time, wraps: 0.0, crossed_loop: false };
        }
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
        let crossed_loop = looping && duration > 0.0 && (step < 0.0 && next <= 0.0 || step > 0.0 && next >= duration);
        let mut wraps = 0.0;
        if crossed_loop {
            wraps = next.div_euclid(duration);
            self.cycles += wraps.abs();
            self.time = next.rem_euclid(duration);
            self.at_reverse_end = step < 0.0 && self.time == 0.0;
        } else if (!looping || duration == 0.0) && (next < 0.0 || next >= duration) {
            *self = Self::at(next.clamp(0.0, duration));
        }
        ClockAdvance { start, end: self.time, wraps, crossed_loop }
    }
}

#[cfg(test)]
#[test]
fn reverse_exact_zero_crosses_the_loop_without_a_quotient_wrap() {
    let mut clock = ClipClock::at(0.25);
    let interval = clock.advance(-0.25, 1.0, true);
    assert_eq!((interval.start, interval.end, interval.wraps), (0.25, 0.0, 0.0));
    assert!(interval.crossed_loop);
}

#[derive(Clone, Debug)]
pub(super) struct SkinPlayback {
    clock: ClipClock,
    playing: bool,
    looping: Option<bool>,
    standalone: Option<(String, f32)>,
    controller_state: Option<String>,
    controller_state_idx: Option<usize>,
    pub(super) blend: Option<Box<SkinBlend>>,
    head_pending: bool,
    state_speed: f32,
    had_modifiers: bool,
    ssm_cache: Option<crate::controller::ResolvedGraphCache3D>,
}

impl Default for SkinPlayback {
    fn default() -> Self {
        Self { clock: ClipClock::default(), playing: true, looping: None, standalone: None, controller_state: None, controller_state_idx: None, blend: None, head_pending: false, state_speed: 1.0, had_modifiers: false, ssm_cache: None }
    }
}

impl AnimatorStateMachine {
    /// Rebuilds playback from author settings. Call `sample_skin` to publish the initial palette.
    pub fn configure_playback(&mut self, clip_name: impl Into<String>, playing: bool, looping: bool, speed: f32, initial_time: f32) {
        self.current_state = clip_name.into();
        self.skin.controller_state = None;
        self.skin.blend = None;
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
        self.skin.head_pending = false;
        self.has_sampled = false;
        let duration = f64::from(self.effective_duration());
        self.set_skin_time(finite(time).clamp(0.0, duration));
    }

    /// Selects the active graph state's Motion before the first sample. The instance's initial time
    /// is interpreted against the Motion clip, including when the standalone clip is absent.
    pub fn bind_controller(&mut self, controller: &mut AnimatorController, initial_time: f32) {
        self.bind_controller_with_layers(controller, initial_time);
    }

    pub(super) fn bind_base_controller(&mut self, controller: &mut AnimatorController, initial_time: f32) {
        if controller.incompatible_3d_extension().is_some() { return; }
        if controller.state_index_cached(self.skin.controller_state_idx).is_none() {
            let entry_idx = controller.sub_state_machine_3d.as_ref().and_then(|ssm| {
                let cache = ssm.resolve_cached(&mut self.skin.ssm_cache, &controller.states, &controller.parameters);
                cache.resolved.issues.is_empty().then_some(cache.resolved.entry).flatten()
            });
            if let Some(idx) = entry_idx {
                controller.current_state.clone_from(&controller.states[idx].name);
            } else {
                controller.current_state.clone_from(&controller.default_state);
            }
            self.skin.controller_state_idx = None;
        }
        let (motion, speed, fallback_duration, looping) = state_motion(controller, &mut self.skin.controller_state_idx);
        self.refresh_blend(controller, self.skin.controller_state_idx);
        let (duration, _) = self.motion_timing(motion, fallback_duration, looping);
        self.current_state.clear();
        self.current_state.push_str(motion);
        self.skin.state_speed = speed;
        self.skin.controller_state.get_or_insert_with(String::new).clone_from(&controller.current_state);
        self.seek(initial_time);
        self.skin.head_pending = true;
        controller.active_transition = None;
        self.publish_controller_time(controller, duration);
    }

    /// Evaluates and writes this instance's palette without advancing either clip clock.
    pub fn sample_skin(&mut self, skeleton: &Skeleton, skin: &mut SkinMatrices) {
        self.sample_skin_with_modifiers(skeleton, skin, None, None, None, 0.0);
    }

    /// Samples a fresh author-configured rig and applies enabled root motion to the optional owner.
    /// Graphs and nonuniformly scaled root motion use whole fixed steps, up to 8192.
    /// The returned displacement excludes owner scale. Exceeding the step limit leaves all inputs unchanged.
    pub fn sample_authored_rig_preview(&mut self, skeleton: &Skeleton, skin: &mut SkinMatrices, rig: &mut AuthoredRigPlayback3D, elapsed: f32, controller: Option<&mut AnimatorController>, fixed_dt: f64, owner: Option<&mut LocalTransform>) -> Option<RootMotionDelta> {
        self.sample_rig_preview_with_aim(skeleton, skin, rig, elapsed, controller, fixed_dt, owner, None)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sample_rig_preview_with_aim(&mut self, skeleton: &Skeleton, skin: &mut SkinMatrices, rig: &mut AuthoredRigPlayback3D, elapsed: f32, controller: Option<&mut AnimatorController>, fixed_dt: f64, owner: Option<&mut LocalTransform>, aim: Option<&AimConstraint3D>) -> Option<RootMotionDelta> {
        const MAX_PREVIEW_STEPS: usize = 8192;
        let elapsed = finite(elapsed).max(0.0);
        let root = rig.root_motion.as_ref();
        let source = root.and_then(|root| root.source(skeleton));
        let mut controller = controller.filter(|controller| controller.incompatible_3d_extension().is_none());
        let owner = owner.filter(|_| source.is_some() && root.is_some_and(|root| root.apply_to_transform));
        let mut pose = owner.as_deref().copied();
        let nonuniform_scale = pose.is_some_and(|pose| {
            let [x, y, z] = pose.scale;
            x != y || x != z
        });
        let (delta, layer_dt) = if controller.is_some() || nonuniform_scale {
            let fixed_dt = fixed_dt.max(1e-4);
            if !fixed_dt.is_finite() { return None; }
            let requested_steps = elapsed / fixed_dt;
            let nearest = requested_steps.round();
            // A playhead stored as f32 may round an exact step boundary down.
            let steps = if (nearest * fixed_dt) as f32 == elapsed as f32 { nearest } else { requested_steps.floor() };
            if steps > MAX_PREVIEW_STEPS as f64 { return None; }
            let mut delta = RootMotionDelta::default();
            if steps == 0.0 {
                if let Some(ctrl) = controller.as_deref_mut() {
                    self.step_skin_controller(0.0, ctrl, source, skeleton, None);
                } else {
                    self.update_skin_playback(0.0, None, source, skeleton);
                }
            }
            for _ in 0..steps as usize {
                let (_, step_delta) = if let Some(ctrl) = controller.as_deref_mut() {
                    self.step_skin_controller(fixed_dt, ctrl, source, skeleton, None)
                } else {
                    self.update_skin_playback(fixed_dt, None, source, skeleton)
                };
                if step_delta != RootMotionDelta::default() && let Some(pose) = &mut pose { step_delta.apply(pose); }
                delta = delta.then(step_delta);
                self.clear_completed_fade();
                if self.skin.playing { self.advance_layer_clocks(&mut rig.layers, fixed_dt); }
            }
            (delta, 0.0)
        } else {
            let (_, delta) = self.update_skin_playback(elapsed, None, source, skeleton);
            if delta != RootMotionDelta::default() && let Some(pose) = &mut pose { delta.apply(pose); }
            (delta, elapsed)
        };
        let anim_layers = controller.as_deref().map_or(&[][..], |c| c.layers_3d.as_slice());
        self.sample_skin_with_rig_and_aim(skeleton, skin, anim_layers, Some(&mut rig.layers), root, rig.two_bone_ik.as_ref(), &rig.constraints, rig.foot_grounding.as_ref(), None, aim, layer_dt);
        if let (Some(owner), Some(pose)) = (owner, pose) { *owner = pose; }
        Some(delta)
    }

    /// Samples the base pose and its modifiers. A zero layer step preserves the layer playheads.
    pub fn sample_skin_with_modifiers(&mut self, skeleton: &Skeleton, skin: &mut SkinMatrices, layers: Option<&mut AnimationLayers3D>, root: Option<&RootMotion3D>, ik: Option<&TwoBoneIk3D>, layer_dt: f64) {
        self.sample_skin_with_aim(skeleton, skin, &[], layers, root, ik, None, layer_dt);
    }

    fn set_skin_time(&mut self, time: f64) {
        self.skin.clock = ClipClock::at(time);
        self.current_time = time as f32;
    }

    fn motion_timing(&self, name: &str, fallback_duration: f64, fallback_looping: bool) -> (f64, bool) {
        if let Some(blend) = &self.skin.blend { return (blend.duration, self.skin.looping.unwrap_or(blend.looping)); }
        let (duration, looping) = self.clips.get(name).map_or((fallback_duration, fallback_looping), |clip| (clip_duration(clip), clip.looping));
        (duration, self.skin.looping.unwrap_or(looping))
    }

    fn advance_skin_clocks(&mut self, dt: f64, duration: f64, looping: bool, root: Option<(usize, JointPose)>) -> (ClockAdvance, RootMotionDelta) {
        if self.current_time != self.skin.clock.seconds() as f32 {
            self.set_skin_time(finite(self.current_time).clamp(0.0, duration));
        }
        let step = dt * finite(self.speed);
        let interval = self.skin.clock.advance(step * finite(self.skin.state_speed), duration, looping);
        let motion = |name: &str, blend: Option<&SkinBlend>, interval, duration| {
            let Some((joint, rest)) = root else { return RootMotionDelta::default() };
            if let Some(blend) = blend { return blend.root_delta(&self.clips, joint, rest, interval); }
            let Some(clip) = self.clips.get(name) else { return RootMotionDelta::default() };
            RootMotionDelta::sample(clip, joint, rest, interval, duration)
        };
        let mut delta = motion(&self.current_state, self.skin.blend.as_deref(), interval, duration);
        self.current_time = self.skin.clock.seconds() as f32;
        if let Some(fade) = &mut self.fade {
            let clip = self.clips.get(&fade.from.state);
            let (duration, looping) = fade.from.blend.as_deref().map_or_else(|| (clip.map_or(0.0, clip_duration), clip.is_some_and(|clip| clip.looping)), |blend| (blend.duration, blend.looping));
            let looping = self.skin.looping.unwrap_or(looping);
            let interval = fade.from.clock.advance(step * finite(fade.from_speed), duration, looping);
            if root.is_some() {
                let fade_duration = f64::from(fade.duration);
                let start = (fade.elapsed / fade_duration).clamp(0.0, 1.0);
                let end = ((fade.elapsed + dt) / fade_duration).clamp(0.0, 1.0);
                let fading = ((fade_duration - fade.elapsed) / dt).clamp(0.0, 1.0);
                let weight = (1.0 - (2.0 - start - end) * 0.5 * fading) as f32;
                if weight < 1.0 { delta = motion(&fade.from.state, fade.from.blend.as_deref(), interval, duration).blend(delta, weight); }
            }
            fade.elapsed += dt;
        }
        (interval, delta)
    }

    fn publish_controller_time(&self, controller: &mut AnimatorController, duration: f64) {
        controller.state_time = self.current_time;
        controller.normalized_time = if duration > 0.0 { (self.skin.clock.seconds() / duration).clamp(0.0, 1.0) as f32 } else { 0.0 };
    }

    fn transition_skin_motion_to(&mut self, controller: &mut AnimatorController, index: usize, target_name: &str, duration: f32, skeleton: &Skeleton) {
        let fading = duration.is_finite() && duration > 1e-4;
        self.clear_completed_fade();
        // Clocks have advanced for this step. Capture the base before replacing the nominal root-motion source.
        let pose = if fading && self.fade.is_some() {
            let published = std::mem::take(&mut self.sampled_poses);
            self.sample_poses(skeleton.joints.len(), skeleton.joints.iter().map(|joint| joint.rest_pose), AnimationClip::sample_tracks_with_hints);
            Some(FadePose::Frozen(std::mem::replace(&mut self.sampled_poses, published)))
        } else { None };
        controller.current_state.clear();
        controller.current_state.push_str(target_name);
        let (motion, speed, fallback_duration, looping) = state_motion(controller, &mut self.skin.controller_state_idx);
        let from_state = std::mem::replace(&mut self.current_state, motion.to_owned());
        let from = FadeMotion { state: from_state, blend: self.skin.blend.take(), clock: self.skin.clock };
        self.fade = fading.then_some(ActiveCrossFade { from, pose, from_speed: self.skin.state_speed, elapsed: 0.0, duration });
        if fading {
            std::mem::swap(&mut self.track_hints, &mut self.fade_track_hints);
            std::mem::swap(&mut self.morph_hints, &mut self.fade_morph_hints);
        }
        self.refresh_blend(controller, self.skin.controller_state_idx);
        self.skin.controller_state.get_or_insert_with(String::new).clone_from(&controller.current_state);
        self.skin.state_speed = speed;
        let (clip_duration, _) = self.motion_timing(motion, fallback_duration, looping);
        self.set_skin_time(if finite(self.speed) * finite(speed) < 0.0 { clip_duration } else { 0.0 });
        controller.active_transition = self.fade.as_ref().map(|_| (index, 0.0));
        self.publish_controller_time(controller, clip_duration);
    }

    pub(super) fn skin_playing(&self) -> bool { self.skin.playing }

    pub(crate) fn update_skin_playback(&mut self, dt: f64, controller: Option<&mut AnimatorController>, root: Option<(usize, JointPose)>, skeleton: &Skeleton) -> (bool, RootMotionDelta) {
        self.step_skin(dt, controller, root, skeleton, None)
    }

    fn step_skin(&mut self, dt: f64, controller: Option<&mut AnimatorController>, root: Option<(usize, JointPose)>, skeleton: &Skeleton, mut events: Option<StepEvents<'_>>) -> (bool, RootMotionDelta) {
        self.step_skin_inner(dt, controller, root, skeleton, events.as_mut(), None)
    }

    pub(super) fn step_skin_inner(
        &mut self,
        dt: f64,
        controller: Option<&mut AnimatorController>,
        root: Option<(usize, JointPose)>,
        skeleton: &Skeleton,
        mut events: Option<&mut StepEvents<'_>>,
        defer_triggers: Option<&mut Vec<usize>>,
    ) -> (bool, RootMotionDelta) {
        self.resolve_deferred_fade(skeleton.joints.len(), skeleton.joints.iter().map(|joint| joint.rest_pose), AnimationClip::sample_tracks_with_hints);
        let advancing = self.skin.playing && finite(self.speed) != 0.0 && dt.is_finite() && dt > 0.0;
        let Some(controller) = controller.filter(|controller| controller.incompatible_3d_extension().is_none()) else {
            let unbound = self.skin.controller_state.take().is_some();
            if unbound {
                self.skin.controller_state_idx = None;
                self.skin.blend = None;
                self.skin.state_speed = 1.0;
                let initial_time = self.skin.standalone.as_ref().map_or(0.0, |(clip, time)| {
                    self.current_state.clone_from(clip);
                    *time
                });
                self.seek(initial_time);
            }
            let delta = if advancing {
                let (duration, looping) = self.motion_timing(&self.current_state, 0.0, false);
                self.advance_skin_clocks(dt, duration, looping, root).1
            } else { RootMotionDelta::default() };
            return (advancing || unbound, delta);
        };

        let (motion, speed, fallback_duration, fallback_looping) = state_motion(controller, &mut self.skin.controller_state_idx);
        let rebound = self.skin.controller_state.as_deref() != Some(&controller.current_state) || self.current_state != motion;
        let (speed, fallback_duration, fallback_looping) = if rebound {
            self.bind_base_controller(controller, self.current_time);
            if !advancing { return (true, RootMotionDelta::default()); }
            let (_, speed, fallback_duration, fallback_looping) = state_motion(controller, &mut self.skin.controller_state_idx);
            (speed, fallback_duration, fallback_looping)
        } else {
            let changed = self.refresh_blend(controller, self.skin.controller_state_idx);
            if !advancing && !changed { return (false, RootMotionDelta::default()); }
            if changed {
                let (duration, _) = self.motion_timing(&self.current_state, fallback_duration, fallback_looping);
                if self.skin.clock.seconds() > duration { self.set_skin_time(duration); }
                if !advancing {
                    self.publish_controller_time(controller, duration);
                    return (true, RootMotionDelta::default());
                }
            }
            (speed, fallback_duration, fallback_looping)
        };
        self.skin.state_speed = speed;
        let (duration, looping) = self.motion_timing(&self.current_state, fallback_duration, fallback_looping);
        let (interval, delta) = self.advance_skin_clocks(dt, duration, looping, root);
        self.publish_controller_time(controller, duration);
        let mut exit_time = f64::from(controller.normalized_time);
        let reverse = finite(self.speed) * finite(speed) < 0.0;
        if duration > 0.0 && reverse { exit_time = 1.0 - exit_time; }
        let elapsed = self.skin.clock.cycles + exit_time;
        if interval.crossed_loop { exit_time = 1.0; }
        let transition: Option<(usize, String, f32)> = if let Some(ssm) = &controller.sub_state_machine_3d {
            let cache = ssm.resolve_cached(&mut self.skin.ssm_cache, &controller.states, &controller.parameters);
            if cache.resolved.issues.is_empty() {
                let matched = self.skin.controller_state_idx
                    .and_then(|cur_idx| cache.scope_of(cur_idx).map(|scope| (cur_idx, scope)))
                    .and_then(|(cur_idx, scope)| {
                        ssm.match_edge_with_scope(&cache.resolved, cur_idx, scope, &controller.parameters, |threshold| {
                            let time = if threshold > 1.0 { elapsed } else { exit_time };
                            !threshold.is_finite() || time < f64::from(threshold)
                        })
                    });
                matched.map(|(edge_idx, target_idx, dur, trigger_idx)| {
                    if let Some(ti) = trigger_idx {
                        if let Some(consumed) = defer_triggers {
                            consumed.push(ti);
                        } else {
                            controller.parameters[ti].value = crate::AnimatorParamValue::Trigger(false);
                        }
                    }
                    (edge_idx, controller.states[target_idx].name.clone(), dur)
                })
            } else {
                None
            }
        } else {
            let tr_idx = if let Some(consumed) = defer_triggers {
                crate::controller::match_transition(&controller.current_state, &controller.transitions, &controller.parameters, |threshold| {
                    let time = if threshold > 1.0 { elapsed } else { exit_time };
                    !threshold.is_finite() || time < f64::from(threshold)
                }).map(|(tr_idx, trigger_idx)| {
                    if let Some(idx) = trigger_idx { consumed.push(idx); }
                    tr_idx
                })
            } else {
                controller.take_matching_transition(exit_time, elapsed)
            };
            tr_idx.map(|i| (i, controller.transitions[i].to_state.clone(), controller.transitions[i].duration))
        };
        if finite(speed) != 0.0 {
            let initial = std::mem::take(&mut self.skin.head_pending);
            if let (Some(events), Some(index)) = (events.as_deref_mut(), self.skin.controller_state_idx) {
                events.layer_index = 0;
                events.sweep(&controller.states[index], self, interval, reverse, initial, transition.is_some());
            }
        }
        if let Some((index, target_name, dur)) = transition {
            self.transition_skin_motion_to(controller, index, &target_name, dur, skeleton);
            self.skin.head_pending = false;
            if let (Some(events), Some(target)) = (events, self.skin.controller_state_idx) {
                events.layer_index = 0;
                events.head(&controller.states[target], self, finite(self.speed) * finite(self.skin.state_speed) < 0.0);
            }
        } else if let Some((index, _)) = controller.active_transition {
            controller.active_transition = self.fade.as_ref().and_then(|fade| {
                let progress = (fade.elapsed / f64::from(fade.duration)) as f32;
                (progress < 1.0).then_some((index, progress))
            });
        }
        (true, delta)
    }

    pub(crate) fn set_has_skin_modifiers(&mut self, has_modifiers: bool) -> bool {
        std::mem::replace(&mut self.skin.had_modifiers, has_modifiers) || has_modifiers
    }
}

pub(super) fn finite(value: f32) -> f64 { if value.is_finite() { f64::from(value) } else { 0.0 } }

pub(super) fn clip_duration(clip: &AnimationClip) -> f64 { finite(clip.duration).max(0.0) }

fn state_motion<'a>(controller: &'a AnimatorController, cached_idx: &mut Option<usize>) -> (&'a str, f32, f64, bool) {
    let idx = controller.state_index_cached(*cached_idx);
    *cached_idx = idx;
    idx.and_then(|i| controller.states.get(i))
        .map_or(("", 1.0, 0.0, false), |state| (&state.motion, state.speed, finite(state.duration).max(0.0), state.looping))
}

pub(crate) fn update_skin_playback_system(time: Res<Time>, hierarchy: SceneHierarchy, mut events: me_ecs::ResMut<SkinAnimationEvents3D>, mut query: Query<(
    Entity, &Skeleton, &mut AnimatorStateMachine, &mut SkinMatrices, Option<&mut AnimatorController>, Option<&mut AnimationLayers3D>, Option<&mut RootMotion3D>, Option<&TwoBoneIk3D>, Option<&mut LocalTransform>, Option<&mut AuthoredRigPlayback3D>, Option<&AimConstraint3D>, Option<&mut FootGroundingHits3D>,
), (With<SkinPlayback3D>, Without<SkinBindPose3D>)>) {
    let dt = time.fixed_step_seconds().max(1e-4);
    events.0.clear();
    for (entity, skeleton, mut animator, mut skin, mut controller, mut layers, root, ik, transform, rig, aim, mut foot_hits) in &mut query {
        if let Some(mut rig) = rig {
            let rig = &mut *rig;
            let delta = if hierarchy.is_active(entity) {
                let root = rig.root_motion.as_ref();
                let (_, delta) = if let Some(ctrl) = controller.as_deref_mut() {
                    animator.step_skin_controller(dt, ctrl, root.and_then(|root| root.source(skeleton)), skeleton, Some((&mut events, entity)))
                } else {
                    animator.step_skin(dt, None, root.and_then(|root| root.source(skeleton)), skeleton, Some(StepEvents::new(&mut events, entity)))
                };
                let anim_layers = controller.as_deref().map_or(&[][..], |c| c.layers_3d.as_slice());
                animator.set_has_skin_modifiers(true);
                animator.sample_skin_with_rig_and_aim(skeleton, &mut skin, anim_layers, Some(&mut rig.layers), root, rig.two_bone_ik.as_ref(), &rig.constraints, rig.foot_grounding.as_ref(), foot_hits.as_deref_mut(), aim, dt);
                delta
            } else { RootMotionDelta::default() };
            if let Some(root) = &mut rig.root_motion {
                root.delta = delta;
                apply_root_motion(root.apply_to_transform, transform, delta);
            }
            continue;
        }
        if !hierarchy.is_active(entity) {
            publish_root_motion(root, None, RootMotionDelta::default());
            continue;
        }
        let (updated, delta) = if let Some(ctrl) = controller.as_deref_mut() {
            animator.step_skin_controller(dt, ctrl, root.as_deref().and_then(|root| root.source(skeleton)), skeleton, Some((&mut events, entity)))
        } else {
            animator.step_skin(dt, None, root.as_deref().and_then(|root| root.source(skeleton)), skeleton, Some(StepEvents::new(&mut events, entity)))
        };
        let anim_layers = controller.as_deref().map_or(&[][..], |c| c.layers_3d.as_slice());
        let modifiers = animator.set_has_skin_modifiers(!anim_layers.is_empty() || layers.is_some() || root.is_some() || ik.is_some() || aim.is_some());
        if updated || modifiers || skin.palette.len() != skeleton.joints.len() {
            animator.sample_skin_with_aim(skeleton, &mut skin, anim_layers, layers.as_deref_mut(), root.as_deref(), ik, aim, dt);
        }
        publish_root_motion(root, transform, delta);
    }
}

pub(crate) fn publish_root_motion(root: Option<Mut<RootMotion3D>>, transform: Option<Mut<LocalTransform>>, delta: RootMotionDelta) {
    if let Some(mut root) = root {
        if root.delta != delta { root.delta = delta; }
        apply_root_motion(root.apply_to_transform, transform, delta);
    }
}

fn apply_root_motion(apply: bool, transform: Option<Mut<LocalTransform>>, delta: RootMotionDelta) {
    if apply && delta != RootMotionDelta::default() && let Some(mut transform) = transform {
        let mut pose = *transform;
        delta.apply(&mut pose);
        transform.set_if_neq(pose);
    }
}
