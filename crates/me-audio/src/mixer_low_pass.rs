use crate::{Frame, MixerLowPassDef, mixer_insert::{InsertBoundary, InsertRamp, InsertShell, suppress_denormal}};

pub(crate) struct GroupLowPass {
    shell: InsertShell<MixerLowPassDef>,
    coefficient: InsertRamp,
    history: Frame,
}

impl GroupLowPass {
    pub fn new(target: MixerLowPassDef, serial: u64, rate: u32) -> Self {
        Self {
            shell: InsertShell::new(target, serial, rate, target.bypass),
            coefficient: InsertRamp::steady(low_pass_coefficient(target.cutoff_hz, f64::from(rate))),
            history: Frame::ZERO,
        }
    }

    pub fn change_sample_rate(&mut self, rate: u32) {
        if rate != self.shell.rate {
            *self = Self::new(self.shell.target, self.shell.serial, rate);
        }
    }

    pub fn process(&mut self, frames: &mut [Frame], advancing: usize, boundary: InsertBoundary, command: Option<(u64, MixerLowPassDef)>) {
        frames[advancing..].fill(Frame::ZERO);
        // Coalesce commands and Solo changes until an audio frame actually advances.
        if advancing == 0 {
            return;
        }
        if let Some((prev, target)) = self.shell.latch(command, |t| t.bypass) && target.cutoff_hz != prev.cutoff_hz {
            self.coefficient.retarget(low_pass_coefficient(target.cutoff_hz, f64::from(self.shell.rate)), self.shell.duration);
        }
        if let Some(new_session) = self.shell.check_boundary(boundary) {
            self.history = Frame::ZERO;
            if new_session {
                self.coefficient = InsertRamp::steady(self.coefficient.target);
            }
        }
        let duration = self.shell.duration;
        for frame in &mut frames[..advancing] {
            let enabled = self.shell.enabled.value(duration);
            if enabled == 0.0 {
                self.history = Frame::ZERO;
            } else {
                let coefficient = self.coefficient.value(duration);
                self.history = filter_frame(*frame, self.history, coefficient);
                *frame = if enabled == 1.0 { self.history } else { *frame * (1.0 - enabled) + self.history * enabled };
            }
            self.coefficient.advance();
            self.shell.enabled.advance();
        }
    }
}

pub(crate) fn low_pass_coefficient(cutoff_hz: f32, rate: f64) -> f32 {
    let cutoff = f64::from(cutoff_hz).min(0.45 * rate);
    let u = 2.0 * (std::f64::consts::PI * cutoff / rate).sin().powi(2);
    ((u * (u + 2.0)).sqrt() - u) as f32
}

pub(crate) fn filter_frame(sample: Frame, history: Frame, coefficient: f32) -> Frame {
    Frame::new(
        suppress_denormal(history.left + coefficient * (sample.left - history.left)),
        suppress_denormal(history.right + coefficient * (sample.right - history.right)),
    )
}
