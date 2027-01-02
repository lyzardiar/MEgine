use crate::{Frame, MixerCompressorDef, mixer_insert::{InsertBoundary, InsertShell}};

pub(crate) struct GroupCompressor {
    shell: InsertShell<MixerCompressorDef>,
    attack: f64,
    release: f64,
    attenuation_db: f64,
}

impl GroupCompressor {
    pub fn new(target: MixerCompressorDef, serial: u64, rate: u32) -> Self {
        Self {
            shell: InsertShell::new(target, serial, rate, target.bypass),
            attenuation_db: 0.0,
            attack: Self::coefficient(rate, target.attack_ms),
            release: Self::coefficient(rate, target.release_ms),
        }
    }

    fn coefficient(rate: u32, time_ms: f32) -> f64 {
        if rate == 0 || !time_ms.is_finite() || time_ms <= 0.0 {
            0.0
        } else {
            (-1000.0 / (f64::from(rate) * f64::from(time_ms))).exp()
        }
    }

    pub fn change_sample_rate(&mut self, rate: u32) {
        if rate != self.shell.rate {
            *self = Self::new(self.shell.target, self.shell.serial, rate);
        }
    }

    pub fn process(&mut self, frames: &mut [Frame], advancing: usize, boundary: InsertBoundary, command: Option<(u64, MixerCompressorDef)>) {
        frames[advancing..].fill(Frame::ZERO);
        if advancing == 0 {
            return;
        }
        let valid_command = command.filter(|(_, target)| target.is_valid());
        if let Some((prev, target)) = self.shell.latch(valid_command, |t| t.bypass) {
            if target.attack_ms != prev.attack_ms {
                self.attack = Self::coefficient(self.shell.rate, target.attack_ms);
            }
            if target.release_ms != prev.release_ms {
                self.release = Self::coefficient(self.shell.rate, target.release_ms);
            }
        }
        if self.shell.check_boundary(boundary).is_some() {
            self.attenuation_db = 0.0;
        }
        let ratio = f64::from(self.shell.target.ratio);
        let duration = self.shell.duration;
        for frame in &mut frames[..advancing] {
            let enabled = f64::from(self.shell.enabled.value(duration));
            self.shell.enabled.advance();
            if enabled == 0.0 {
                self.attenuation_db = 0.0;
                continue;
            }
            let peak = f64::from(frame.left.abs().max(frame.right.abs()));
            let desired_db = if peak.is_finite() && peak > 0.0 && ratio > 1.0 {
                (20.0 * peak.log10() - f64::from(self.shell.target.threshold_db)).max(0.0) * (1.0 - ratio.recip())
            } else {
                0.0
            };
            if !self.attenuation_db.is_finite() {
                self.attenuation_db = 0.0;
            }
            let coefficient = if desired_db > self.attenuation_db { self.attack } else { self.release };
            self.attenuation_db = desired_db + (self.attenuation_db - desired_db) * coefficient;
            if self.attenuation_db != 0.0 {
                let gain = 10.0_f64.powf(-self.attenuation_db / 20.0);
                *frame *= if enabled == 1.0 { gain } else { 1.0 + enabled * (gain - 1.0) } as f32;
            }
        }
    }
}
