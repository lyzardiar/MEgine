//! Fixed-step playback clocks and Animator transition sampling.

use super::asset::{AnimationClip2D, ClipRef, WrapMode2D};
use super::blend::{ActiveBlend2D, AnimatorBlendFrame2D};
use super::event_sweep::snap_raw_tick;
use crate::controller::{AnimatorController, AnimatorParamValue, AnimatorStateNode, ResolvedGraph2D};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipTiming2D {
    pub ticks_per_second: u32,
    pub duration_ticks: u32,
    pub wrap_mode: WrapMode2D,
}

impl AnimationClip2D {
    pub fn timing(&self) -> ClipTiming2D {
        ClipTiming2D {
            ticks_per_second: self.ticks_per_second,
            duration_ticks: self.duration_ticks,
            wrap_mode: self.wrap_mode,
        }
    }
}

impl ClipTiming2D {
    pub fn playback_tick(self, elapsed_seconds: f64) -> f64 {
        wrap_time(self.raw_tick(elapsed_seconds), f64::from(self.duration_ticks), self.wrap_mode)
    }

    /// Convert a recurring or absolute normalized exit to the current step's unwrapped seconds.
    pub fn exit_seconds(self, previous: f64, current: f64, exit: f64) -> f64 {
        let duration = f64::from(self.duration_ticks);
        let cycle = if self.wrap_mode == WrapMode2D::Loop && exit <= 1.0 { (self.raw_tick(previous) / duration).floor() } else { 0.0 };
        (((cycle + exit) * duration) / f64::from(self.ticks_per_second)).clamp(previous, current)
    }

    pub fn raw_tick(self, elapsed_seconds: f64) -> f64 {
        snap_raw_tick(elapsed_seconds * f64::from(self.ticks_per_second))
    }
}

fn wrap_time(time: f64, duration: f64, wrap_mode: WrapMode2D) -> f64 {
    if !duration.is_finite() || duration <= 0.0 || !time.is_finite() {
        return 0.0;
    }
    match wrap_mode {
        WrapMode2D::Once => time.clamp(0.0, duration),
        WrapMode2D::Loop => time.rem_euclid(duration),
    }
}

/// Counts completed steps from the latest speed change. The initial pose is at zero steps.
#[derive(Clone, Copy, Debug)]
pub struct FixedClock2D {
    fixed_dt: f64,
    segment_start: f64,
    steps: u64,
    speed: f64,
}

impl Default for FixedClock2D {
    fn default() -> Self {
        Self::new(Self::DEFAULT_DT)
    }
}

impl FixedClock2D {
    pub const DEFAULT_DT: f64 = 1.0 / 60.0;

    pub fn new(fixed_dt: f64) -> Self {
        assert!(fixed_dt.is_finite() && fixed_dt > 0.0, "2D fixed step must be finite and positive");
        Self { fixed_dt, segment_start: 0.0, steps: 0, speed: 0.0 }
    }

    /// me-app stores its default step in f32. Recover the exact 60 Hz step for that setting.
    pub fn host_fixed_dt(fixed_dt: f32) -> f64 {
        if fixed_dt == Self::DEFAULT_DT as f32 { Self::DEFAULT_DT } else { f64::from(fixed_dt.max(1e-4)) }
    }

    /// Change the host step without changing the current playhead.
    pub fn set_fixed_dt(&mut self, fixed_dt: f64) {
        assert!(fixed_dt.is_finite() && fixed_dt > 0.0, "2D fixed step must be finite and positive");
        if self.fixed_dt != fixed_dt {
            self.segment_start = self.seconds();
            self.steps = 0;
            self.fixed_dt = fixed_dt;
        }
    }

    pub fn seconds(&self) -> f64 {
        self.segment_start + (self.steps as f64 * self.fixed_dt) * self.speed
    }

    pub fn advance(&mut self, speed: f64) -> f64 {
        let speed = if speed.is_finite() { speed.max(0.0) } else { 0.0 };
        if speed != self.speed {
            self.segment_start = self.seconds();
            self.steps = 0;
            self.speed = speed;
        }
        if speed > 0.0 {
            self.steps += 1;
        }
        self.seconds()
    }

    pub fn reset(&mut self) {
        *self = Self::new(self.fixed_dt);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AnimatorFrame2D {
    /// None denotes a state with an empty pose.
    pub tick: Option<f64>,
    pub switched: bool,
    pub blend: Option<AnimatorBlendFrame2D>,
    /// The replaced blend, sampled after advancing its clocks on the switching step.
    pub interrupted: Option<AnimatorBlendFrame2D>,
    pub started_transition: Option<usize>,
    /// Hard cuts and blends that finish on their first step report both events.
    pub completed_transition: Option<usize>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AnimatorStepPolicy2D {
    #[default]
    Natural,
    Suppress,
    /// Select an outgoing edge by index, bypassing its exit time and parameter condition.
    Force(usize),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AnimatorError2D {
    MissingState(String),
    MissingClip(ClipRef),
}

impl fmt::Display for AnimatorError2D {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingState(state) => write!(f, "2D Animator state {state:?} is missing"),
            Self::MissingClip(clip) => write!(f, "2D Animator clip {} ({}) is missing", clip.guid, clip.path),
        }
    }
}

impl std::error::Error for AnimatorError2D {}

/// Uses a dedicated runtime copy of the controller graph. Its authored parameters
/// remain available through the existing AnimatorController setters.
#[derive(Clone, Debug)]
pub struct AnimatorClock2D {
    clock: FixedClock2D,
    blend: Option<ActiveBlend2D>,
    exit_source_seconds: Option<f64>,
    graph: Option<ResolvedGraph2D>,
}

impl AnimatorClock2D {
    pub fn seconds(&self) -> f64 { self.clock.seconds() }

    /// Synchronize the state, outgoing source, and blend duration clocks.
    pub fn set_fixed_dt(&mut self, fixed_dt: f64) {
        self.clock.set_fixed_dt(fixed_dt);
        if let Some(blend) = &mut self.blend { blend.set_fixed_dt(fixed_dt); }
    }

    pub fn graph(&self) -> Option<&ResolvedGraph2D> { self.graph.as_ref() }

    /// Unwrapped outgoing clock when the latest fixed step selected a transition.
    pub fn exit_source_seconds(&self) -> Option<f64> { self.exit_source_seconds }

    pub fn new(controller: &mut AnimatorController, fixed_dt: f64) -> Self {
        let mut animator = Self { clock: FixedClock2D::new(fixed_dt), blend: None, exit_source_seconds: None, graph: None };
        animator.reset(controller);
        animator
    }

    pub fn reset(&mut self, controller: &mut AnimatorController) {
        self.clock.reset();
        self.blend = None;
        self.exit_source_seconds = None;
        self.graph = controller.sub_state_machine_2d.as_ref().map(|graph| graph.resolve(controller));
        if let Some(graph) = &self.graph {
            controller.transitions = controller.sub_state_machine_2d.as_ref().unwrap().runtime_transitions(graph, &controller.states);
            controller.current_state = graph.entry.map_or_else(String::new, |index| controller.states[index].name.clone());
        } else { controller.current_state.clone_from(&controller.default_state); }
        controller.state_time = 0.0;
        controller.normalized_time = 0.0;
        controller.active_transition = None;
        controller.reset_motion();
        for param in &mut controller.parameters {
            if let AnimatorParamValue::Trigger(fired) = &mut param.value {
                *fired = false;
            }
        }
    }

    pub fn sample(&self, controller: &AnimatorController, resolve: impl Fn(&ClipRef) -> Option<ClipTiming2D>) -> Result<AnimatorFrame2D, AnimatorError2D> {
        self.sample_with_state_motion(controller, |state| resolve_clip_motion(state, &resolve))
    }

    /// Sample using the host-selected reference timing for each state, including Blend Tree motions.
    pub fn sample_with_state_motion(&self, controller: &AnimatorController, resolve: impl Fn(&AnimatorStateNode) -> Result<Option<ClipTiming2D>, AnimatorError2D>) -> Result<AnimatorFrame2D, AnimatorError2D> {
        if self.graph.is_some() && controller.current_state.is_empty() { return Ok(AnimatorFrame2D::default()); }
        let timing = state_timing(&controller.states[current_state_index(controller)?], &resolve)?;
        let tick = timing.pose_tick(self.clock.seconds());
        let blend = if let Some(blend) = &self.blend {
            let source_tick = source_timing(blend, controller, &resolve)?.and_then(|(timing, clock)| timing.pose_tick(clock.seconds()));
            Some(blend.readout(source_tick, tick))
        } else {
            None
        };
        Ok(AnimatorFrame2D { tick, blend, ..Default::default() })
    }

    /// Evaluate one fixed substep. A winning edge publishes the new target at tick 0.
    pub fn step(&mut self, controller: &mut AnimatorController, player_speed: f32, resolve: impl Fn(&ClipRef) -> Option<ClipTiming2D>) -> Result<AnimatorFrame2D, AnimatorError2D> {
        self.step_with_policy(controller, player_speed, AnimatorStepPolicy2D::Natural, resolve)
    }

    /// The policy controls edge selection. Clocks still advance and blends still complete under `Suppress`.
    pub fn step_with_policy(&mut self, controller: &mut AnimatorController, player_speed: f32, policy: AnimatorStepPolicy2D, resolve: impl Fn(&ClipRef) -> Option<ClipTiming2D>) -> Result<AnimatorFrame2D, AnimatorError2D> {
        self.step_with_state_motion(controller, player_speed, policy, |state| resolve_clip_motion(state, &resolve))
    }

    /// Advance using host-selected state reference timings. Transition evaluation still uses the runtime controller.
    pub fn step_with_state_motion(&mut self, controller: &mut AnimatorController, player_speed: f32, policy: AnimatorStepPolicy2D, resolve: impl Fn(&AnimatorStateNode) -> Result<Option<ClipTiming2D>, AnimatorError2D>) -> Result<AnimatorFrame2D, AnimatorError2D> {
        self.exit_source_seconds = None;
        if self.graph.is_some() && controller.current_state.is_empty() || !player_speed.is_finite() || player_speed <= 0.0 {
            return self.sample_with_state_motion(controller, resolve);
        }

        let speed = f64::from(player_speed.min(16.0));
        let state_index = current_state_index(controller)?;
        let timing = state_timing(&controller.states[state_index], &resolve)?;
        let source = self.blend.as_ref().map(|blend| source_timing(blend, controller, &resolve)).transpose()?.flatten();
        let previous_time = self.clock.seconds();
        let time = self.clock.advance(speed * timing.speed);
        let tick = timing.pose_tick(time);
        let normalized_time = timing.normalized_time(time);
        let advanced_blend = self.blend.as_mut().map(|blend| {
            let source_tick = source.and_then(|(timing, mut clock)| {
                let time = clock.advance(speed * timing.speed);
                blend.source_clock = Some(clock);
                timing.pose_tick(time)
            });
            blend.advance(speed);
            blend.readout(source_tick, tick)
        });
        let frame = AnimatorFrame2D { tick, blend: advanced_blend, ..Default::default() };

        // An edge locked at the start of this step stays locked through its completion step.
        if self.blend.is_none_or(|blend| blend.config.interruptible) {
            let exit_time = if timing.crossed_loop_tail(previous_time, time) { 1.0 } else { normalized_time };
            let unwrapped_exit_time = if timing.wrap_mode == WrapMode2D::Loop { timing.raw_time(time) / timing.duration } else { normalized_time };
            if let Some(index) = allowed_transition(controller, policy, exit_time, unwrapped_exit_time, self.graph.as_ref().map(|graph| (graph, state_index))) {
                return self.start_transition(controller, index, state_index, frame, speed, resolve);
            }
        }

        controller.state_time = time as f32;
        controller.normalized_time = normalized_time as f32;
        Ok(self.publish(controller, frame))
    }

    fn start_transition(&mut self, controller: &mut AnimatorController, index: usize, source_state_index: usize, previous: AnimatorFrame2D, speed: f64, resolve: impl Fn(&AnimatorStateNode) -> Result<Option<ClipTiming2D>, AnimatorError2D>) -> Result<AnimatorFrame2D, AnimatorError2D> {
        let transition = &controller.transitions[index];
        let config = transition.blend_2d.sanitized();
        let interrupted = previous.blend;
        let source_clock = self.clock;
        controller.current_state.clone_from(&transition.to_state);
        controller.state_time = 0.0;
        controller.normalized_time = 0.0;
        controller.active_transition = None;
        self.clock.reset();
        self.blend = None;

        let target = state_timing(&controller.states[current_state_index(controller)?], resolve)?;
        let tick = target.pose_tick(0.0);
        self.exit_source_seconds = Some(source_clock.seconds());
        let mut frame = AnimatorFrame2D { tick, switched: true, interrupted, started_transition: Some(index), ..Default::default() };
        if config.duration_sec == 0.0 {
            frame.completed_transition = Some(index);
        } else {
            let mut blend = ActiveBlend2D::new(index, source_state_index, interrupted.is_none().then_some(source_clock), config, self.clock);
            blend.advance(speed);
            let source_tick = if interrupted.is_none() { previous.tick } else { None };
            frame.blend = Some(blend.readout(source_tick, tick));
            self.blend = Some(blend);
        }
        Ok(self.publish(controller, frame))
    }

    fn publish(&mut self, controller: &mut AnimatorController, mut frame: AnimatorFrame2D) -> AnimatorFrame2D {
        if let Some(blend) = frame.blend.filter(|blend| blend.progress == 1.0) {
            self.blend = None;
            frame.blend = None;
            frame.completed_transition = Some(blend.transition_index);
        }
        controller.active_transition = frame.blend.map(|blend| (blend.transition_index, blend.weight as f32));
        frame
    }
}

fn allowed_transition(controller: &mut AnimatorController, policy: AnimatorStepPolicy2D, exit_time: f64, unwrapped_exit_time: f64, graph: Option<(&ResolvedGraph2D, usize)>) -> Option<usize> {
    if let Some((graph, state)) = graph {
        let (_, scope) = graph.state_identity(state)?;
        let matches = |index: usize| graph.edges.get(index).copied().flatten().is_some_and(|edge| edge.matches(state, scope));
        return match policy {
            AnimatorStepPolicy2D::Natural => controller.take_matching_transition_where(
                |threshold| { let time = if threshold > 1.0 { unwrapped_exit_time } else { exit_time }; time < f64::from(threshold) },
                |index, _, _| matches(index)),
            AnimatorStepPolicy2D::Suppress => None,
            AnimatorStepPolicy2D::Force(index) => matches(index).then_some(index),
        };
    }
    match policy {
        AnimatorStepPolicy2D::Natural => controller.take_matching_transition_with(|threshold| {
            // Thresholds within the first cycle keep the recurring exit window.
            let time = if threshold > 1.0 { unwrapped_exit_time } else { exit_time };
            !threshold.is_finite() || time < f64::from(threshold)
        }),
        AnimatorStepPolicy2D::Suppress => None,
        AnimatorStepPolicy2D::Force(index) => {
            let edge = controller.transitions.get(index)?;
            let matches_source = if edge.from_state == "Any State" { edge.to_state != controller.current_state } else { edge.from_state == controller.current_state };
            matches_source.then_some(index)
        }
    }
}

struct StateTiming {
    clip: Option<ClipTiming2D>,
    speed: f64,
    duration: f64,
    wrap_mode: WrapMode2D,
}

fn current_state_index(controller: &AnimatorController) -> Result<usize, AnimatorError2D> {
    controller.states.iter().position(|state| state.name == controller.current_state)
        .ok_or_else(|| AnimatorError2D::MissingState(controller.current_state.clone()))
}

fn source_timing(blend: &ActiveBlend2D, controller: &AnimatorController, resolve: impl Fn(&AnimatorStateNode) -> Result<Option<ClipTiming2D>, AnimatorError2D>) -> Result<Option<(StateTiming, FixedClock2D)>, AnimatorError2D> {
    blend.source_clock.map(|clock| {
        let state = controller.states.get(blend.source_state_index)
            .ok_or_else(|| AnimatorError2D::MissingState(format!("source at index {}", blend.source_state_index)))?;
        Ok((state_timing(state, resolve)?, clock))
    }).transpose()
}

fn resolve_clip_motion(state: &AnimatorStateNode, resolve: impl Fn(&ClipRef) -> Option<ClipTiming2D>) -> Result<Option<ClipTiming2D>, AnimatorError2D> {
    state.motion_2d.as_ref().map(|reference| resolve(reference).ok_or_else(|| AnimatorError2D::MissingClip(reference.clone()))).transpose()
}

fn state_timing(state: &AnimatorStateNode, resolve: impl Fn(&AnimatorStateNode) -> Result<Option<ClipTiming2D>, AnimatorError2D>) -> Result<StateTiming, AnimatorError2D> {
    let wrap_mode = if state.looping { WrapMode2D::Loop } else { WrapMode2D::Once };
    let clip = resolve(state)?.map(|timing| ClipTiming2D { wrap_mode, ..timing });
    let duration = if let Some(clip) = clip {
        f64::from(clip.duration_ticks)
    } else if state.duration.is_finite() && state.duration > 0.0 {
        f64::from(state.duration)
    } else {
        0.1
    };
    Ok(StateTiming { clip, duration, speed: f64::from(state.speed), wrap_mode })
}

impl StateTiming {
    fn raw_time(&self, seconds: f64) -> f64 {
        self.clip.map_or(seconds, |clip| clip.raw_tick(seconds))
    }

    fn pose_tick(&self, seconds: f64) -> Option<f64> {
        self.clip.map(|clip| clip.playback_tick(seconds))
    }

    fn normalized_time(&self, seconds: f64) -> f64 {
        if !self.duration.is_finite() || self.duration <= 0.0 {
            return 0.0;
        }
        wrap_time(self.raw_time(seconds), self.duration, self.wrap_mode) / self.duration
    }

    fn crossed_loop_tail(&self, previous: f64, current: f64) -> bool {
        self.wrap_mode == WrapMode2D::Loop
            && (self.raw_time(current) / self.duration).floor() > (self.raw_time(previous) / self.duration).floor()
    }
}
