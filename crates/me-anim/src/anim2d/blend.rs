//! Author data and fixed-step readouts for 2D Animator transitions.

use super::playback::FixedClock2D;
use serde::{Deserialize, Serialize};

pub const MAX_BLEND_DURATION_2D: f32 = 10.0;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum BlendCurve2D {
    #[default]
    Linear,
    SmoothStep,
}

impl BlendCurve2D {
    pub fn weight(self, progress: f64) -> f64 {
        let u = progress.clamp(0.0, 1.0);
        match self {
            Self::Linear => u,
            Self::SmoothStep => u * u * (3.0 - 2.0 * u),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(default)]
pub struct TransitionBlend2D {
    pub duration_sec: f32,
    pub curve: BlendCurve2D,
    pub discrete_switch_weight: f32,
    pub interruptible: bool,
}

impl Default for TransitionBlend2D {
    fn default() -> Self {
        Self { duration_sec: 0.0, curve: BlendCurve2D::Linear, discrete_switch_weight: 0.5, interruptible: true }
    }
}

impl TransitionBlend2D {
    pub fn sanitized(self) -> Self {
        let duration_sec = if self.duration_sec.is_finite() && self.duration_sec > 0.0 { self.duration_sec.min(MAX_BLEND_DURATION_2D) } else { 0.0 };
        let discrete_switch_weight = if self.discrete_switch_weight.is_finite() { self.discrete_switch_weight.clamp(0.0, 1.0) } else { 0.5 };
        Self { duration_sec, discrete_switch_weight, ..self }
    }

    pub fn is_default_hard_cut(&self) -> bool {
        self.sanitized().duration_sec == 0.0 && self.curve == BlendCurve2D::Linear
            && (self.discrete_switch_weight - 0.5).abs() <= 1e-6 && self.interruptible
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnimatorBlendFrame2D {
    pub transition_index: usize,
    pub steps: u64,
    pub progress: f64,
    pub weight: f64,
    /// The state supplying the live source, or the main state at the time a frozen source was captured.
    pub source_state_index: usize,
    /// A live pose tick. Empty and frozen poses both have no live tick.
    pub source_tick: Option<f64>,
    /// Unwrapped state time of the live source, including when its pose is empty.
    pub source_seconds: Option<f64>,
    pub target_tick: Option<f64>,
    pub source_is_frozen: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ActiveBlend2D {
    pub transition_index: usize,
    pub source_state_index: usize,
    pub source_clock: Option<FixedClock2D>,
    pub config: TransitionBlend2D,
    clock: FixedClock2D,
    steps: u64,
}

impl ActiveBlend2D {
    pub fn new(transition_index: usize, source_state_index: usize, source_clock: Option<FixedClock2D>, config: TransitionBlend2D, clock: FixedClock2D) -> Self {
        Self { transition_index, source_state_index, source_clock, config, clock, steps: 0 }
    }

    pub fn set_fixed_dt(&mut self, fixed_dt: f64) {
        self.clock.set_fixed_dt(fixed_dt);
        if let Some(source) = &mut self.source_clock { source.set_fixed_dt(fixed_dt); }
    }

    pub fn advance(&mut self, speed: f64) {
        self.clock.advance(speed);
        self.steps += 1;
    }

    pub fn readout(&self, source_tick: Option<f64>, target_tick: Option<f64>) -> AnimatorBlendFrame2D {
        let progress = self.clock.seconds() / f64::from(self.config.duration_sec);
        let progress = if progress >= 1.0 - 1e-8 { 1.0 } else { progress };
        AnimatorBlendFrame2D { transition_index: self.transition_index, steps: self.steps, progress,
            weight: self.config.curve.weight(progress), source_state_index: self.source_state_index,
            source_tick, source_seconds: self.source_clock.as_ref().map(FixedClock2D::seconds),
            target_tick, source_is_frozen: self.source_clock.is_none() }
    }
}
