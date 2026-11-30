//! Fixed-step playback clocks and hard-cut Animator sampling.

use super::asset::{AnimationClip2D, ClipRef, WrapMode2D};
use crate::controller::{AnimatorController, AnimatorParamValue};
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

    fn raw_tick(self, elapsed_seconds: f64) -> f64 {
        let tick = elapsed_seconds * f64::from(self.ticks_per_second);
        let rounded = tick.round();
        if (tick - rounded).abs() <= 1e-8 { rounded } else { tick }
    }
}

fn wrap_time(time: f64, duration: f64, wrap_mode: WrapMode2D) -> f64 {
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnimatorFrame2D {
    /// None denotes a state with an empty pose.
    pub tick: Option<f64>,
    pub switched: bool,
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
#[derive(Clone, Copy, Debug)]
pub struct AnimatorClock2D {
    clock: FixedClock2D,
}

impl AnimatorClock2D {
    pub fn new(controller: &mut AnimatorController, fixed_dt: f64) -> Self {
        let mut animator = Self { clock: FixedClock2D::new(fixed_dt) };
        animator.reset(controller);
        animator
    }

    pub fn reset(&mut self, controller: &mut AnimatorController) {
        self.clock.reset();
        controller.current_state.clone_from(&controller.default_state);
        controller.state_time = 0.0;
        controller.normalized_time = 0.0;
        controller.active_transition = None;
        controller.base_y = None;
        for param in &mut controller.parameters {
            if let AnimatorParamValue::Trigger(fired) = &mut param.value {
                *fired = false;
            }
        }
    }

    pub fn sample(&self, controller: &AnimatorController, resolve: impl Fn(&ClipRef) -> Option<ClipTiming2D>) -> Result<AnimatorFrame2D, AnimatorError2D> {
        let timing = state_timing(controller, &resolve)?;
        Ok(AnimatorFrame2D { tick: timing.pose_tick(self.clock.seconds()), switched: false })
    }

    /// Evaluate one fixed substep. A winning transition publishes the target at tick 0 on this step.
    pub fn step(&mut self, controller: &mut AnimatorController, player_speed: f32, resolve: impl Fn(&ClipRef) -> Option<ClipTiming2D>) -> Result<AnimatorFrame2D, AnimatorError2D> {
        let timing = state_timing(controller, &resolve)?;
        let previous_time = self.clock.seconds();
        if !player_speed.is_finite() || player_speed <= 0.0 {
            return Ok(AnimatorFrame2D { tick: timing.pose_tick(previous_time), switched: false });
        }

        let time = self.clock.advance(f64::from(player_speed.min(16.0)) * timing.speed);
        let normalized_time = timing.normalized_time(time);
        let exit_time = if timing.crossed_loop_tail(previous_time, time) { 1.0 } else { normalized_time };
        if let Some(index) = controller.take_matching_transition(exit_time) {
            controller.current_state.clone_from(&controller.transitions[index].to_state);
            controller.state_time = 0.0;
            controller.normalized_time = 0.0;
            controller.active_transition = None;
            self.clock.reset();
            return Ok(AnimatorFrame2D { tick: state_timing(controller, &resolve)?.pose_tick(0.0), switched: true });
        }

        controller.state_time = time as f32;
        controller.normalized_time = normalized_time as f32;
        Ok(AnimatorFrame2D { tick: timing.pose_tick(time), switched: false })
    }
}

struct StateTiming {
    clip: Option<ClipTiming2D>,
    speed: f64,
    duration: f64,
    wrap_mode: WrapMode2D,
}

fn state_timing(controller: &AnimatorController, resolve: impl Fn(&ClipRef) -> Option<ClipTiming2D>) -> Result<StateTiming, AnimatorError2D> {
    let state = controller.states.iter().find(|state| state.name == controller.current_state)
        .ok_or_else(|| AnimatorError2D::MissingState(controller.current_state.clone()))?;
    let wrap_mode = if state.looping { WrapMode2D::Loop } else { WrapMode2D::Once };
    let clip = state.motion_2d.as_ref().map(|reference| {
        resolve(reference).ok_or_else(|| AnimatorError2D::MissingClip(reference.clone())).map(|timing| ClipTiming2D { wrap_mode, ..timing })
    }).transpose()?;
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
        wrap_time(self.raw_time(seconds), self.duration, self.wrap_mode) / self.duration
    }

    fn crossed_loop_tail(&self, previous: f64, current: f64) -> bool {
        self.wrap_mode == WrapMode2D::Loop
            && (self.raw_time(current) / self.duration).floor() > (self.raw_time(previous) / self.duration).floor()
    }
}
