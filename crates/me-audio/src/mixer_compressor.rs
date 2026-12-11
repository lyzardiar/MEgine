use crate::{Frame, MixerCompressorDef, mixer_insert::{InsertBoundary, InsertRamp, transition_frames}};

pub(crate) struct GroupCompressor {
    target: MixerCompressorDef,
    serial: u64,
    boundary: InsertBoundary,
    rate: u32,
    duration: u32,
    enabled: InsertRamp,
    attack: f64,
    release: f64,
    attenuation_db: f64,
}

impl GroupCompressor {
    pub fn new(target: MixerCompressorDef, serial: u64, rate: u32) -> Self {
        Self {
            target, serial, boundary: InsertBoundary::default(), rate, duration: transition_frames(rate),
            enabled: InsertRamp::steady(Self::enabled(target)), attenuation_db: 0.0,
            attack: Self::coefficient(rate, target.attack_ms), release: Self::coefficient(rate, target.release_ms),
        }
    }

    fn coefficient(rate: u32, time_ms: f32) -> f64 { (-1000.0 / (f64::from(rate) * f64::from(time_ms))).exp() }
    fn enabled(target: MixerCompressorDef) -> f32 { if target.bypass { 0.0 } else { 1.0 } }

    pub fn change_sample_rate(&mut self, rate: u32) {
        if rate != self.rate { *self = Self::new(self.target, self.serial, rate); }
    }

    pub fn process(&mut self, frames: &mut [Frame], advancing: usize, boundary: InsertBoundary, command: Option<(u64, MixerCompressorDef)>) {
        frames[advancing..].fill(Frame::ZERO);
        if advancing == 0 { return; }
        if let Some((serial, target)) = command && serial > self.serial && target.is_valid() {
            if target.attack_ms != self.target.attack_ms { self.attack = Self::coefficient(self.rate, target.attack_ms); }
            if target.release_ms != self.target.release_ms { self.release = Self::coefficient(self.rate, target.release_ms); }
            self.enabled.retarget(Self::enabled(target), self.duration);
            self.target = target;
            self.serial = serial;
        }
        if boundary != self.boundary {
            self.attenuation_db = 0.0;
            if boundary.session != self.boundary.session { self.enabled = InsertRamp::steady(self.enabled.target); }
            self.boundary = boundary;
        }
        let ratio = f64::from(self.target.ratio);
        for frame in &mut frames[..advancing] {
            let enabled = f64::from(self.enabled.value(self.duration));
            self.enabled.advance();
            if enabled == 0.0 {
                self.attenuation_db = 0.0;
                continue;
            }
            let peak = f64::from(frame.left.abs().max(frame.right.abs()));
            let desired_db = if peak > 0.0 && ratio > 1.0 {
                (20.0 * peak.log10() - f64::from(self.target.threshold_db)).max(0.0) * (1.0 - ratio.recip())
            } else { 0.0 };
            let coefficient = if desired_db > self.attenuation_db { self.attack } else { self.release };
            self.attenuation_db = desired_db + (self.attenuation_db - desired_db) * coefficient;
            if self.attenuation_db != 0.0 {
                let gain = 10.0_f64.powf(-self.attenuation_db / 20.0);
                *frame *= if enabled == 1.0 { gain } else { 1.0 + enabled * (gain - 1.0) } as f32;
            }
        }
    }
}
