use crate::{Frame, MixerReverbDef, mixer_insert::{InsertBoundary, InsertRamp, InsertShell, suppress_denormal}};

const DELAYS_48K: [u64; 4] = [1423, 1789, 1999, 2221];

struct DelayLine {
    frames: Box<[Frame]>,
    next: usize,
    filled: usize,
    feedback: InsertRamp,
}

impl DelayLine {
    fn coefficient(frames: usize, rate: u32, decay: f32) -> f32 {
        if decay <= 0.0 || !decay.is_finite() || rate == 0 {
            return 0.0;
        }
        10_f64.powf(-3.0 * frames as f64 / (f64::from(rate) * f64::from(decay))).clamp(0.0, 1.0) as f32
    }

    fn new(delay_48k: u64, rate: u32, decay: f32) -> Self {
        let len = ((delay_48k * u64::from(rate) + 24_000) / 48_000).max(1) as usize;
        Self {
            frames: vec![Frame::ZERO; len].into_boxed_slice(),
            next: 0,
            filled: 0,
            feedback: InsertRamp::steady(Self::coefficient(len, rate, decay)),
        }
    }

    fn process(&mut self, input: Frame, duration: u32) -> Frame {
        let returned = if self.filled == self.frames.len() { self.frames[self.next] } else { Frame::ZERO };
        let written = input + returned * self.feedback.value(duration);
        self.frames[self.next] = Frame::new(suppress_denormal(written.left), suppress_denormal(written.right));
        self.next += 1;
        if self.next == self.frames.len() {
            self.next = 0;
        }
        self.filled = (self.filled + 1).min(self.frames.len());
        returned
    }
}

pub(crate) struct GroupReverb {
    shell: InsertShell<MixerReverbDef>,
    wet: InsertRamp,
    lines: [DelayLine; 4],
}

impl GroupReverb {
    pub fn new(target: MixerReverbDef, serial: u64, rate: u32) -> Self {
        Self {
            shell: InsertShell::new(target, serial, rate, target.bypass),
            wet: InsertRamp::steady(target.wet),
            lines: DELAYS_48K.map(|delay| DelayLine::new(delay, rate, target.decay_seconds)),
        }
    }

    pub fn change_sample_rate(&mut self, rate: u32) {
        if rate != self.shell.rate {
            *self = Self::new(self.shell.target, self.shell.serial, rate);
        }
    }

    fn clear(&mut self) {
        // Slots become readable only after every entry has been overwritten.
        for line in &mut self.lines {
            line.next = 0;
            line.filled = 0;
        }
    }

    fn any_filled(&self) -> bool {
        self.lines.iter().any(|line| line.filled != 0)
    }

    pub fn process(&mut self, frames: &mut [Frame], advancing: usize, boundary: InsertBoundary, command: Option<(u64, MixerReverbDef)>) {
        if let Some((prev, target)) = self.shell.latch(command, |t| t.bypass) {
            self.wet.retarget(target.wet, self.shell.duration);
            if target.decay_seconds != prev.decay_seconds {
                for line in &mut self.lines {
                    line.feedback.retarget(DelayLine::coefficient(line.frames.len(), self.shell.rate, target.decay_seconds), self.shell.duration);
                }
            }
        }
        if let Some(new_session) = self.shell.check_boundary(boundary) {
            self.clear();
            if new_session {
                self.wet = InsertRamp::steady(self.wet.target);
                for line in &mut self.lines {
                    line.feedback = InsertRamp::steady(line.feedback.target);
                }
            }
        }
        frames[advancing..].fill(Frame::ZERO);
        if advancing == 0 {
            return;
        }
        if self.shell.is_bypassed() {
            if self.any_filled() {
                self.clear();
            }
            if !self.wet.is_finished() {
                self.wet.advance_by(advancing);
            }
            for line in &mut self.lines {
                if !line.feedback.is_finished() {
                    line.feedback.advance_by(advancing);
                }
            }
            return;
        }
        let duration = self.shell.duration;
        for frame in &mut frames[..advancing] {
            let enabled = self.shell.enabled.value(duration);
            if enabled != 0.0 || self.shell.enabled.target != 0.0 {
                let mut returned = Frame::ZERO;
                for line in &mut self.lines {
                    returned += line.process(*frame, duration);
                }
                let mix = self.wet.value(duration) * enabled;
                if mix != 0.0 {
                    *frame = *frame * (1.0 - mix) + returned * (0.25 * mix);
                }
            }
            self.wet.advance();
            self.shell.enabled.advance();
            for line in &mut self.lines {
                line.feedback.advance();
            }
            // Reaching the bypass endpoint invalidates the history before any
            // command at that next sample can start a new fade-in.
            if self.shell.is_bypassed() && self.any_filled() {
                self.clear();
            }
        }
    }
}
