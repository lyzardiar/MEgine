use crate::{AudioError, Frame, MixerLowPassDef, mixer_insert::InsertRamp, mixer_low_pass::{filter_frame, low_pass_coefficient}};
use me_ecs::Entity;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceOcclusion {
    pub source: Entity,
    pub layer_mask: u32,
    pub blocked_gain: f32,
    pub cutoff_hz: f32,
}

impl VoiceOcclusion {
    pub(crate) fn validate(self) -> Result<(), AudioError> {
        let cutoff = MixerLowPassDef { cutoff_hz: self.cutoff_hz, bypass: false };
        if !(0.0..=1.0).contains(&self.blocked_gain) || !cutoff.is_valid() {
            return Err(AudioError::InvalidVoiceParameter("voice occlusion"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Occlusion {
    pub settings: VoiceOcclusion,
    pub blocked: bool,
}

impl Occlusion {
    pub fn gain(self) -> f32 { if self.blocked { self.settings.blocked_gain } else { 1.0 } }
    pub fn cutoff(self) -> f32 { if self.blocked { self.settings.cutoff_hz } else { 0.0 } }
}

pub(crate) struct VoiceLowPass {
    cutoff: f32,
    dt: f64,
    frames: u32,
    wet: InsertRamp,
    coefficient: InsertRamp,
    history: Frame,
}

impl VoiceLowPass {
    pub fn new(cutoff: f32, dt: f64, already_blocked: bool) -> Self {
        Self {
            cutoff, dt, frames: ramp_frames(dt), wet: InsertRamp::steady(if already_blocked { 1.0 } else { 0.0 }),
            coefficient: InsertRamp::steady(low_pass_coefficient(cutoff, dt.recip())), history: Frame::ZERO,
        }
    }

    pub fn update(&mut self, target: f32, dt: f64) {
        if self.dt != dt {
            self.wet = InsertRamp::steady(self.wet.value(self.frames));
            self.coefficient = InsertRamp::steady(self.coefficient.value(self.frames));
            self.frames = ramp_frames(dt);
        }
        let cutoff = if target > 0.0 { target } else { self.cutoff };
        if cutoff != self.cutoff || dt != self.dt {
            self.coefficient.retarget(low_pass_coefficient(cutoff, dt.recip()), self.frames);
        }
        self.cutoff = cutoff;
        self.dt = dt;
        self.wet.retarget(if target > 0.0 { 1.0 } else { 0.0 }, self.frames);
    }

    pub fn process(&mut self, sample: Frame) -> Frame {
        self.history = filter_frame(sample, self.history, self.coefficient.value(self.frames));
        let wet = self.wet.value(self.frames);
        self.wet.advance();
        self.coefficient.advance();
        sample * (1.0 - wet) + self.history * wet
    }

    pub fn bypassed(&self) -> bool { self.wet.target == 0.0 && self.wet.is_finished() }
}

fn ramp_frames(dt: f64) -> u32 { (0.010 / dt).round().max(1.0) as u32 }
