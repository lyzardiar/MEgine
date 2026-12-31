use crate::{Frame, MixerLowPassDef, mixer_insert::{InsertBoundary, InsertRamp, transition_frames}};

pub(crate) struct GroupLowPass {
    target: MixerLowPassDef,
    serial: u64,
    boundary: InsertBoundary,
    rate: u32,
    duration: u32,
    coefficient: InsertRamp,
    enabled: InsertRamp,
    history: Frame,
}

impl GroupLowPass {
    pub fn new(target: MixerLowPassDef, serial: u64, rate: u32) -> Self {
        Self {
            target, serial, boundary: InsertBoundary::default(), rate, duration: transition_frames(rate),
            coefficient: InsertRamp::steady(low_pass_coefficient(target.cutoff_hz, f64::from(rate))),
            enabled: InsertRamp::steady(Self::enabled(target)), history: Frame::ZERO,
        }
    }

    fn enabled(target: MixerLowPassDef) -> f32 { if target.bypass { 0.0 } else { 1.0 } }

    pub fn change_sample_rate(&mut self, rate: u32) {
        if rate != self.rate { *self = Self::new(self.target, self.serial, rate); }
    }

    pub fn process(&mut self, frames: &mut [Frame], advancing: usize, boundary: InsertBoundary, command: Option<(u64, MixerLowPassDef)>) {
        frames[advancing..].fill(Frame::ZERO);
        // Coalesce commands and Solo changes until an audio frame actually advances.
        if advancing == 0 { return; }
        if let Some((serial, target)) = command && serial > self.serial {
            if target.cutoff_hz != self.target.cutoff_hz {
                self.coefficient.retarget(low_pass_coefficient(target.cutoff_hz, f64::from(self.rate)), self.duration);
            }
            self.enabled.retarget(Self::enabled(target), self.duration);
            self.target = target;
            self.serial = serial;
        }
        if boundary != self.boundary {
            self.history = Frame::ZERO;
            if boundary.session != self.boundary.session {
                self.coefficient = InsertRamp::steady(self.coefficient.target);
                self.enabled = InsertRamp::steady(self.enabled.target);
            }
            self.boundary = boundary;
        }
        for frame in &mut frames[..advancing] {
            let enabled = self.enabled.value(self.duration);
            if enabled == 0.0 {
                self.history = Frame::ZERO;
            } else {
                let coefficient = self.coefficient.value(self.duration);
                self.history = filter_frame(*frame, self.history, coefficient);
                *frame = if enabled == 1.0 { self.history } else { *frame * (1.0 - enabled) + self.history * enabled };
            }
            self.coefficient.advance();
            self.enabled.advance();
        }
    }
}

pub(crate) fn low_pass_coefficient(cutoff_hz: f32, rate: f64) -> f32 {
    let cutoff = f64::from(cutoff_hz).min(0.45 * rate);
    let u = 2.0 * (std::f64::consts::PI * cutoff / rate).sin().powi(2);
    ((u * (u + 2.0)).sqrt() - u) as f32
}

pub(crate) fn filter_frame(sample: Frame, history: Frame, coefficient: f32) -> Frame {
    Frame::new(filter(sample.left, history.left, coefficient), filter(sample.right, history.right, coefficient))
}

fn filter(sample: f32, history: f32, coefficient: f32) -> f32 {
    let next = history + coefficient * (sample - history);
    if next.abs() < 1e-20 { 0.0 } else { next }
}
