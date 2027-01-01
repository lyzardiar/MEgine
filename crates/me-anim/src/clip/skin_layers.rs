//! Runtime state machines, pose blending, and event emission for additional 3D Animator layers.

use super::{
    ActiveCrossFade, AnimationClip, AnimationLayers3D, AnimatorStateMachine, DeferredFadePose, FadeMotion, FadePose,
    RootMotion3D, RootMotionDelta, blend_frozen_poses,
    skin_blend::SkinBlend,
    skin_events::{SkinAnimationEvents3D, StepEvents},
    skin_playback::{ClipClock, clip_duration, finite},
};
use crate::{
    AimConstraint3D, AnimatorController, AnimatorLayer3D, AnimatorParam, BoneConstraint3D, FootGroundingHits3D,
    FootGroundingIk3D, JointPose, LayerBlendMode3D, Skeleton, SkinMatrices, TwoBoneIk3D,
    skeleton::{normalize_joint_rotation, slerp_joint_rotation},
};
use me_base::Quat;
use me_ecs::Entity;
use std::collections::HashMap;

/// Runtime playback state for one additional 3D Animator layer (layer index `1..=N`).
#[derive(Clone, Debug, Default)]
pub(crate) struct AnimatorLayerRuntime3D {
    bound_name: String,
    current_state: String,
    state_idx: Option<usize>,
    current_clip: String,
    clock: ClipClock,
    blend: Option<Box<SkinBlend>>,
    fade: Option<ActiveCrossFade>,
    state_speed: f32,
    head_pending: bool,
    weight_override: Option<f32>,
    active_transition: Option<(usize, f32)>,
    ssm_cache: Option<crate::controller::ResolvedGraphCache3D>,
}

impl AnimatorLayerRuntime3D {
    fn state_index_cached(&self, layer: &AnimatorLayer3D) -> Option<usize> {
        if let Some(idx) = self.state_idx && layer.states.get(idx).is_some_and(|s| s.name == self.current_state) {
            return Some(idx);
        }
        layer.states.iter().position(|s| s.name == self.current_state)
    }

    fn state_motion<'a>(&mut self, layer: &'a AnimatorLayer3D) -> (&'a str, f32, f64, bool) {
        let idx = self.state_index_cached(layer);
        self.state_idx = idx;
        idx.and_then(|i| layer.states.get(i))
            .map_or(("", 1.0, 0.0, false), |state| (&state.motion, state.speed, finite(state.duration).max(0.0), state.looping))
    }

    fn refresh_blend(&mut self, clips: &HashMap<String, AnimationClip>, parameters: &[AnimatorParam], layer: &AnimatorLayer3D) -> bool {
        let next = self.state_idx.and_then(|i| layer.states.get(i)).and_then(|state| {
            let tree = state.blend_tree_3d.as_deref()?;
            if !state.duration.is_finite() || state.duration <= 0.0 { return None; }
            let samples = tree.samples(parameters)?;
            if tree.clips().any(|name| !clips.contains_key(name)) { return None; }
            Some((samples, f64::from(state.duration), state.looping))
        });
        let Some((samples, duration, looping)) = next else { return self.blend.take().is_some(); };
        let blend = self.blend.get_or_insert_with(Default::default);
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

    fn motion_timing(&self, clips: &HashMap<String, AnimationClip>, fallback_duration: f64, fallback_looping: bool) -> (f64, bool) {
        if let Some(blend) = &self.blend { return (blend.duration, blend.looping); }
        clips.get(&self.current_clip).map_or((fallback_duration, fallback_looping), |clip| (clip_duration(clip), clip.looping))
    }

    fn effective_clip_name(&self) -> &str {
        self.blend.as_deref().map_or(&self.current_clip, SkinBlend::dominant)
    }

    fn effective_duration(&self, clips: &HashMap<String, AnimationClip>) -> f32 {
        self.blend.as_deref().map_or_else(|| clips.get(&self.current_clip).map_or(0.0, |clip| clip_duration(clip) as f32), |blend| blend.duration as f32)
    }

    fn bind(&mut self, clips: &HashMap<String, AnimationClip>, parameters: &[AnimatorParam], layer: &AnimatorLayer3D, initial_time: f32) {
        self.bound_name.clone_from(&layer.name);
        if self.state_index_cached(layer).is_none() {
            let entry_name = layer.sub_state_machine_3d.as_ref().and_then(|ssm| {
                let cache = ssm.resolve_cached(&mut self.ssm_cache, &layer.states, parameters);
                cache.resolved.issues.is_empty().then_some(cache.resolved.entry).flatten().map(|idx| layer.states[idx].name.as_str())
            });
            if let Some(name) = entry_name {
                self.current_state = name.to_owned();
            } else {
                self.current_state.clone_from(&layer.default_state);
            }
            self.state_idx = None;
        }
        let (motion, speed, fallback_duration, fallback_looping) = self.state_motion(layer);
        self.current_clip.clear();
        self.current_clip.push_str(motion);
        self.refresh_blend(clips, parameters, layer);
        let (duration, _) = self.motion_timing(clips, fallback_duration, fallback_looping);
        self.state_speed = speed;
        self.fade = None;
        self.active_transition = None;
        self.clock = ClipClock::at(finite(initial_time).clamp(0.0, duration));
        self.head_pending = true;
    }

    fn clear_completed_fade(&mut self) {
        if self.fade.as_ref().is_some_and(|fade| (fade.elapsed / f64::from(fade.duration)) as f32 >= 1.0) {
            self.fade = None;
        }
    }

    fn defer_interrupted_pose(&mut self) -> Option<FadePose> {
        self.clear_completed_fade();
        let fade = self.fade.take()?;
        let weight = (fade.elapsed / f64::from(fade.duration)).clamp(0.0, 1.0) as f32;
        if weight == 0.0 && fade.pose.is_some() { return fade.pose; }
        let frozen_from = match fade.pose {
            Some(FadePose::Frozen(poses)) => Some(poses),
            Some(deferred @ FadePose::Deferred(_)) => return Some(deferred),
            None => None,
        };
        let to = FadeMotion { state: self.current_clip.clone(), blend: self.blend.clone(), clock: self.clock };
        Some(FadePose::Deferred(Box::new(DeferredFadePose { from: fade.from, to, frozen_from, weight })))
    }

    fn transition_to(&mut self, clips: &HashMap<String, AnimationClip>, parameters: &[AnimatorParam], layer: &AnimatorLayer3D, index: usize, target_name: &str, duration: f32, global_speed: f32) {
        let fading = duration.is_finite() && duration > 1e-4;
        self.clear_completed_fade();
        let pose = if fading { self.defer_interrupted_pose() } else { None };
        self.current_state.clear();
        self.current_state.push_str(target_name);
        self.state_idx = None;
        let (motion, speed, fallback_duration, fallback_looping) = self.state_motion(layer);
        let from_clip = std::mem::replace(&mut self.current_clip, motion.to_owned());
        let from = FadeMotion { state: from_clip, blend: self.blend.take(), clock: self.clock };
        self.fade = fading.then_some(ActiveCrossFade { from, pose, from_speed: self.state_speed, elapsed: 0.0, duration });
        self.refresh_blend(clips, parameters, layer);
        self.state_speed = speed;
        let (clip_duration, _) = self.motion_timing(clips, fallback_duration, fallback_looping);
        self.clock = ClipClock::at(if finite(global_speed) * finite(speed) < 0.0 { clip_duration } else { 0.0 });
        self.active_transition = self.fade.as_ref().map(|_| (index, 0.0));
        self.head_pending = false;
    }

    #[allow(clippy::too_many_arguments)]
    fn step(
        &mut self,
        clips: &HashMap<String, AnimationClip>,
        parameters: &[AnimatorParam],
        layer: &AnimatorLayer3D,
        layer_index: usize,
        dt: f64,
        global_speed: f32,
        advancing: bool,
        consumed_triggers: &mut Vec<usize>,
        mut events: Option<&mut StepEvents<'_>>,
    ) -> bool {
        let (motion, speed, fallback_duration, fallback_looping) = self.state_motion(layer);
        let rebound = self.bound_name != layer.name || (self.state_idx.is_none() && !layer.states.is_empty()) || self.current_clip != motion;
        let (speed, fallback_duration, fallback_looping) = if rebound {
            self.bind(clips, parameters, layer, 0.0);
            if !advancing { return true; }
            let (_, speed, fallback_duration, fallback_looping) = self.state_motion(layer);
            (speed, fallback_duration, fallback_looping)
        } else {
            let changed = self.refresh_blend(clips, parameters, layer);
            if !advancing && !changed { return false; }
            if changed {
                let (duration, _) = self.motion_timing(clips, fallback_duration, fallback_looping);
                if self.clock.seconds() > duration { self.clock = ClipClock::at(duration); }
                if !advancing { return true; }
            }
            (speed, fallback_duration, fallback_looping)
        };
        self.state_speed = speed;
        let (duration, looping) = self.motion_timing(clips, fallback_duration, fallback_looping);
        let step = dt * finite(global_speed);
        let interval = self.clock.advance(step * finite(speed), duration, looping);
        if let Some(fade) = &mut self.fade {
            let clip = clips.get(&fade.from.state);
            let (fade_dur, fade_loop) = fade.from.blend.as_deref().map_or_else(
                || (clip.map_or(0.0, clip_duration), clip.is_some_and(|clip| clip.looping)),
                |blend| (blend.duration, blend.looping),
            );
            fade.from.clock.advance(step * finite(fade.from_speed), fade_dur, fade_loop);
            fade.elapsed += dt;
        }
        let mut exit_time = if duration > 0.0 { (self.clock.seconds() / duration).clamp(0.0, 1.0) } else { 0.0 };
        let reverse = finite(global_speed) * finite(speed) < 0.0;
        if duration > 0.0 && reverse { exit_time = 1.0 - exit_time; }
        let elapsed = self.clock.cycles + exit_time;
        if interval.crossed_loop { exit_time = 1.0; }
        let transition: Option<(usize, String, f32)> = if let Some(ssm) = &layer.sub_state_machine_3d {
            let cache = ssm.resolve_cached(&mut self.ssm_cache, &layer.states, parameters);
            if cache.resolved.issues.is_empty() {
                let matched = self.state_idx
                    .and_then(|cur_idx| cache.scope_of(cur_idx).map(|scope| (cur_idx, scope)))
                    .and_then(|(cur_idx, scope)| {
                        ssm.match_edge_with_scope(&cache.resolved, cur_idx, scope, parameters, |threshold| {
                            let time = if threshold > 1.0 { elapsed } else { exit_time };
                            !threshold.is_finite() || time < f64::from(threshold)
                        })
                    });
                matched.map(|(edge_idx, target_idx, dur, trigger_idx)| {
                    if let Some(idx) = trigger_idx { consumed_triggers.push(idx); }
                    (edge_idx, layer.states[target_idx].name.clone(), dur)
                })
            } else {
                None
            }
        } else {
            crate::controller::match_transition(&self.current_state, &layer.transitions, parameters, |threshold| {
                let time = if threshold > 1.0 { elapsed } else { exit_time };
                !threshold.is_finite() || time < f64::from(threshold)
            }).map(|(tr_idx, trigger_idx)| {
                if let Some(idx) = trigger_idx { consumed_triggers.push(idx); }
                (tr_idx, layer.transitions[tr_idx].to_state.clone(), layer.transitions[tr_idx].duration)
            })
        };
        if finite(speed) != 0.0 {
            let initial = std::mem::take(&mut self.head_pending);
            if let (Some(events), Some(index)) = (events.as_deref_mut(), self.state_idx) {
                events.layer_index = layer_index;
                events.sweep_clip(&layer.states[index], self.effective_clip_name(), self.effective_duration(clips), interval, reverse, initial, transition.is_some());
            }
        }
        if let Some((index, target_name, dur)) = transition {
            self.transition_to(clips, parameters, layer, index, &target_name, dur, global_speed);
            if let (Some(events), Some(target)) = (events, self.state_idx) {
                events.layer_index = layer_index;
                let target_reverse = finite(global_speed) * finite(self.state_speed) < 0.0;
                events.head_clip(&layer.states[target], self.effective_clip_name(), self.effective_duration(clips), target_reverse);
            }
        } else if let Some((index, _)) = self.active_transition {
            self.active_transition = self.fade.as_ref().and_then(|fade| {
                let progress = (fade.elapsed / f64::from(fade.duration)) as f32;
                (progress < 1.0).then_some((index, progress))
            });
        }
        true
    }

    fn resolve_deferred_fade(&mut self, clips: &HashMap<String, AnimationClip>, joint_count: usize, rest: impl Iterator<Item = JointPose> + Clone, fade_scratch: &mut Vec<JointPose>, blend_scratch: &mut Vec<JointPose>) {
        let Some(fade) = &mut self.fade else { return; };
        let Some(FadePose::Deferred(pending)) = &fade.pose else { return; };
        let mut poses = Vec::new();
        pending.to.sample(clips, &mut poses, joint_count, rest.clone(), AnimationClip::sample_tracks, blend_scratch);
        let from = if let Some(frozen) = &pending.frozen_from {
            frozen
        } else {
            pending.from.sample(clips, fade_scratch, joint_count, rest.clone(), AnimationClip::sample_tracks, blend_scratch);
            fade_scratch
        };
        blend_frozen_poses(&mut poses, from, rest, pending.weight);
        fade.pose = Some(FadePose::Frozen(poses));
    }

    fn sample_pose(&mut self, clips: &HashMap<String, AnimationClip>, joint_count: usize, rest: impl Iterator<Item = JointPose> + Clone, out: &mut Vec<JointPose>, fade_scratch: &mut Vec<JointPose>, blend_scratch: &mut Vec<JointPose>) {
        out.clear();
        out.extend(rest.clone().take(joint_count));
        out.resize(joint_count, JointPose::default());
        if let Some(blend) = &self.blend {
            blend.sample(clips, self.clock.seconds(), rest.clone(), out, blend_scratch);
        } else if let Some(clip) = clips.get(&self.current_clip) {
            clip.sample_tracks(self.clock.seconds() as f32, out);
        }
        self.clear_completed_fade();
        self.resolve_deferred_fade(clips, joint_count, rest.clone(), fade_scratch, blend_scratch);
        let Some(fade) = &self.fade else { return; };
        let weight = (fade.elapsed / f64::from(fade.duration)).clamp(0.0, 1.0) as f32;
        if let Some(FadePose::Frozen(poses)) = &fade.pose {
            blend_frozen_poses(out, poses, rest, weight);
            return;
        }
        fade.from.sample(clips, fade_scratch, joint_count, rest, AnimationClip::sample_tracks, blend_scratch);
        for (pose, from) in out.iter_mut().zip(fade_scratch.iter()) {
            *pose = from.lerp(*pose, weight);
        }
    }

    fn normalized_time(&self, clips: &HashMap<String, AnimationClip>) -> f32 {
        let duration = f64::from(self.effective_duration(clips));
        if duration > 0.0 { (self.clock.seconds() / duration).clamp(0.0, 1.0) as f32 } else { 0.0 }
    }
}

impl AnimatorStateMachine {
    /// Bind the base controller (layer 0) and every additional 3D layer (`1..=layers.len()`).
    pub fn bind_controller_layers(&mut self, controller: &mut AnimatorController, layers: &[AnimatorLayer3D], initial_time: f32) {
        self.bind_base_controller(controller, initial_time);
        if controller.incompatible_3d_extension().is_some() {
            self.layer_runtimes.clear();
            return;
        }
        self.layer_runtimes.resize_with(layers.len(), AnimatorLayerRuntime3D::default);
        for (runtime, layer) in self.layer_runtimes.iter_mut().zip(layers) {
            runtime.current_state.clear();
            runtime.state_idx = None;
            runtime.weight_override = None;
            runtime.bind(&self.clips, &controller.parameters, layer, initial_time);
        }
    }

    /// Bind layer 0 together with `controller.layers_3d`.
    pub fn bind_controller_with_layers(&mut self, controller: &mut AnimatorController, initial_time: f32) {
        let layers = std::mem::take(&mut controller.layers_3d);
        self.bind_controller_layers(controller, &layers, initial_time);
        controller.layers_3d = layers;
    }

    /// Step layer 0 and `controller.layers_3d` in order using shared parameters.
    pub fn step_skin_controller(
        &mut self,
        dt: f64,
        controller: &mut AnimatorController,
        root: Option<(usize, JointPose)>,
        skeleton: &Skeleton,
        events: Option<(&mut SkinAnimationEvents3D, Entity)>,
    ) -> (bool, RootMotionDelta) {
        let layers = std::mem::take(&mut controller.layers_3d);
        let result = self.step_skin_with_layers(dt, controller, &layers, root, skeleton, events);
        controller.layers_3d = layers;
        result
    }

    /// Override the runtime weight of an additional layer (`1..=N`) without mutating the authored asset.
    /// Layer 0 is always the base layer at full weight and returns `false`.
    pub fn set_animator_layer_weight(&mut self, layer_index: usize, weight: f32) -> bool {
        if layer_index == 0 || !weight.is_finite() { return false; }
        let Some(runtime) = self.layer_runtimes.get_mut(layer_index - 1) else { return false; };
        runtime.weight_override = Some(weight.clamp(0.0, 1.0));
        true
    }

    /// Restore every additional layer to its authored weight.
    pub fn clear_animator_layer_weights(&mut self) {
        for runtime in &mut self.layer_runtimes {
            runtime.weight_override = None;
        }
    }

    /// Inspect runtime playback state for an additional layer (`1..=N`).
    pub fn animator_layer_state(&self, layer_index: usize) -> Option<(&str, f32, Option<(usize, f32)>)> {
        let runtime = self.layer_runtimes.get(layer_index.checked_sub(1)?)?;
        Some((&runtime.current_state, runtime.normalized_time(&self.clips), runtime.active_transition))
    }

    /// Step layer 0 and all additional 3D layers sharing `controller.parameters`.
    /// Trigger consumption is deferred until every layer finishes evaluating this step.
    pub fn step_skin_with_layers(
        &mut self,
        dt: f64,
        controller: &mut AnimatorController,
        layers: &[AnimatorLayer3D],
        root: Option<(usize, JointPose)>,
        skeleton: &Skeleton,
        events: Option<(&mut SkinAnimationEvents3D, Entity)>,
    ) -> (bool, RootMotionDelta) {
        if controller.incompatible_3d_extension().is_some() {
            self.layer_runtimes.clear();
            return (false, RootMotionDelta::default());
        }
        let mut step_events = events.map(|(sink, player)| StepEvents::new(sink, player));
        let mut consumed_triggers = Vec::new();
        let (mut updated, delta) = self.step_skin_inner(
            dt,
            Some(controller),
            root,
            skeleton,
            step_events.as_mut(),
            Some(&mut consumed_triggers),
        );
        self.layer_runtimes.resize_with(layers.len(), AnimatorLayerRuntime3D::default);
        let advancing = self.skin_playing() && finite(self.speed) != 0.0 && dt.is_finite() && dt > 0.0;
        for (offset, (runtime, layer)) in self.layer_runtimes.iter_mut().zip(layers).enumerate() {
            updated |= runtime.step(
                &self.clips,
                &controller.parameters,
                layer,
                offset + 1,
                dt,
                self.speed,
                advancing,
                &mut consumed_triggers,
                step_events.as_mut(),
            );
        }
        for idx in consumed_triggers {
            if let Some(param) = controller.parameters.get_mut(idx) {
                param.value = crate::AnimatorParamValue::Trigger(false);
            }
        }
        (updated, delta)
    }

    /// Sample base layer 0, blend additional 3D layers in order, then apply rig layers, root motion reset, and IK.
    #[allow(clippy::too_many_arguments)]
    pub fn sample_skin_with_animator_layers(
        &mut self,
        skeleton: &Skeleton,
        skin: &mut SkinMatrices,
        layers: &[AnimatorLayer3D],
        rig_layers: Option<&mut AnimationLayers3D>,
        root: Option<&RootMotion3D>,
        ik: Option<&TwoBoneIk3D>,
        rig_layer_dt: f64,
    ) {
        self.sample_skin_with_aim(skeleton, skin, layers, rig_layers, root, ik, None, rig_layer_dt);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sample_skin_with_aim(
        &mut self,
        skeleton: &Skeleton,
        skin: &mut SkinMatrices,
        layers: &[AnimatorLayer3D],
        rig_layers: Option<&mut AnimationLayers3D>,
        root: Option<&RootMotion3D>,
        ik: Option<&TwoBoneIk3D>,
        aim: Option<&AimConstraint3D>,
        rig_layer_dt: f64,
    ) {
        self.sample_skin_with_rig_and_aim(skeleton, skin, layers, rig_layers, root, ik, &[], None, None, aim, rig_layer_dt);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sample_skin_with_rig_and_aim(
        &mut self,
        skeleton: &Skeleton,
        skin: &mut SkinMatrices,
        layers: &[AnimatorLayer3D],
        rig_layers: Option<&mut AnimationLayers3D>,
        root: Option<&RootMotion3D>,
        ik: Option<&TwoBoneIk3D>,
        constraints: &[BoneConstraint3D],
        foot_grounding: Option<&FootGroundingIk3D>,
        foot_hits: Option<&mut FootGroundingHits3D>,
        aim: Option<&AimConstraint3D>,
        rig_layer_dt: f64,
    ) {
        let joint_count = skeleton.joints.len();
        self.sample_poses(joint_count, skeleton.joints.iter().map(|joint| joint.rest_pose), AnimationClip::sample_tracks);
        if !layers.is_empty() {
            self.layer_runtimes.resize_with(layers.len(), AnimatorLayerRuntime3D::default);
            for (runtime, layer) in self.layer_runtimes.iter_mut().zip(layers) {
                let weight = unit(runtime.weight_override.unwrap_or(layer.weight));
                if weight == 0.0 { continue; }
                let has_mask = if let Some(mask) = &layer.mask {
                    mask.resolve_into(skeleton, &mut self.layer_mask_scratch);
                    true
                } else {
                    false
                };
                match layer.blend_mode {
                    LayerBlendMode3D::Override => {
                        runtime.sample_pose(&self.clips, joint_count, self.sampled_poses.iter().copied(), &mut self.layer_pose_scratch, &mut self.blend_scratch, &mut self.layer_scratch);
                    }
                    LayerBlendMode3D::Additive => {
                        runtime.sample_pose(&self.clips, joint_count, skeleton.joints.iter().map(|j| j.rest_pose), &mut self.layer_pose_scratch, &mut self.blend_scratch, &mut self.layer_scratch);
                    }
                }
                for (index, (pose, &layer_pose)) in self.sampled_poses.iter_mut().zip(&self.layer_pose_scratch).enumerate() {
                    let mask_w = if has_mask { unit(self.layer_mask_scratch.get(index).copied().unwrap_or(0.0)) } else { 1.0 };
                    let influence = weight * mask_w;
                    if influence == 0.0 { continue; }
                    *pose = match layer.blend_mode {
                        LayerBlendMode3D::Override if influence == 1.0 => layer_pose,
                        LayerBlendMode3D::Override => pose.lerp(layer_pose, influence),
                        LayerBlendMode3D::Additive => additive_blend(*pose, layer_pose, skeleton.joints[index].rest_pose, influence),
                    };
                }
            }
        }
        if let Some(rig_layers) = rig_layers { self.apply_layers(rig_layers, if self.skin_playing() { rig_layer_dt } else { 0.0 }); }
        if let Some((index, rest)) = root.and_then(|root| root.source(skeleton)) {
            self.sampled_poses[index].translation = rest.translation;
            self.sampled_poses[index].rotation = rest.rotation;
        }
        if let Some(ik) = ik { ik.solve(skeleton, &mut self.sampled_poses); }
        for constraint in constraints { constraint.solve(skeleton, &mut self.sampled_poses); }
        if let (Some(fg), Some(hits)) = (foot_grounding, foot_hits) {
            fg.solve(skeleton, &mut self.sampled_poses, &hits.hits, &mut hits.state, rig_layer_dt as f32);
        }
        if let Some(aim) = aim { aim.solve(skeleton, &mut self.sampled_poses); }
        skin.evaluate(skeleton, &self.sampled_poses);
    }
}

/// Apply `layer - rest` scaled by `influence` onto `base`.
pub fn additive_blend(base: JointPose, layer: JointPose, rest: JointPose, influence: f32) -> JointPose {
    let t = influence.clamp(0.0, 1.0);
    if t == 0.0 { return base; }
    let rest_rot = normalize_joint_rotation(rest.rotation);
    let layer_rot = normalize_joint_rotation(layer.rotation);
    let base_rot = normalize_joint_rotation(base.rotation);
    let delta_rot = normalize_joint_rotation(layer_rot * rest_rot.conjugate());
    let weighted_rot = slerp_joint_rotation(Quat::IDENTITY, delta_rot, t);
    JointPose {
        translation: base.translation + (layer.translation - rest.translation) * t,
        rotation: normalize_joint_rotation(weighted_rot * base_rot),
        scale: base.scale + (layer.scale - rest.scale) * t,
    }
}

fn unit(weight: f32) -> f32 { finite(weight).clamp(0.0, 1.0) as f32 }
