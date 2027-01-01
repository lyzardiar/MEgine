use crate::{MixerEchoDef, mixer_insert::{InsertBoundary, InsertRamp, InsertShell, suppress_denormal}};
use kira::Frame;

pub(crate) struct GroupEcho {
    shell: InsertShell<MixerEchoDef>,
    reset_rate: bool,
    feedback: InsertRamp,
    wet: InsertRamp,
    delay_from: usize,
    delay_to: usize,
    delay_target: usize,
    delay_remaining: u32,
    history: Box<[Frame]>,
    next: usize,
    filled: usize,
}

fn delay_frames(delay_ms: f32, rate: u32) -> usize {
    (f64::from(delay_ms) * f64::from(rate) / 1000.0).round().max(1.0) as usize
}

impl GroupEcho {
    pub fn new(target: MixerEchoDef, serial: u64, rate: u32) -> Self {
        let delay = delay_frames(target.delay_ms, rate);
        Self {
            shell: InsertShell::new(target, serial, rate, target.bypass),
            reset_rate: false,
            feedback: InsertRamp::steady(target.feedback),
            wet: InsertRamp::steady(target.wet),
            delay_from: delay,
            delay_to: delay,
            delay_target: delay,
            delay_remaining: 0,
            history: vec![Frame::ZERO; delay_frames(2000.0, rate)].into_boxed_slice(),
            next: 0,
            filled: 0,
        }
    }

    pub fn change_sample_rate(&mut self, rate: u32) {
        if rate != self.shell.rate {
            *self = Self::new(self.shell.target, self.shell.serial, rate);
            self.reset_rate = true;
        }
    }

    fn clear(&mut self) {
        self.filled = 0;
    }

    fn snap_delay(&mut self) {
        self.delay_from = self.delay_target;
        self.delay_to = self.delay_target;
        self.delay_remaining = 0;
    }

    fn tap(&self, delay: usize) -> Frame {
        if delay > self.filled {
            return Frame::ZERO;
        }
        let index = if self.next >= delay { self.next - delay } else { self.history.len() - (delay - self.next) };
        self.history[index]
    }

    fn process_frame(&mut self, input: Frame, enabled: f32) -> Frame {
        let duration = self.shell.duration;
        // Consume the latest target only after the active fade reaches its end.
        if self.delay_remaining == 0 && self.delay_target != self.delay_to {
            self.delay_from = self.delay_to;
            self.delay_to = self.delay_target;
            self.delay_remaining = duration;
        }
        let delayed = if self.delay_remaining == 0 {
            self.tap(self.delay_to)
        } else {
            let t = (duration - self.delay_remaining) as f32 / duration as f32;
            self.tap(self.delay_from) * (1.0 - t) + self.tap(self.delay_to) * t
        };
        let written = input + delayed * self.feedback.value(duration);
        self.history[self.next] = Frame::new(suppress_denormal(written.left), suppress_denormal(written.right));
        self.next += 1;
        if self.next == self.history.len() {
            self.next = 0;
        }
        self.filled = (self.filled + 1).min(self.history.len());
        self.delay_remaining = self.delay_remaining.saturating_sub(1);
        let mix = self.wet.value(duration) * enabled;
        if mix == 0.0 { input } else if mix == 1.0 { delayed } else { input * (1.0 - mix) + delayed * mix }
    }

    pub fn process(&mut self, frames: &mut [Frame], advancing: usize, boundary: InsertBoundary, command: Option<(u64, MixerEchoDef)>) {
        frames[advancing..].fill(Frame::ZERO);
        // Keep the render target pending until there is an audio frame to apply it to.
        if advancing == 0 {
            return;
        }
        let was_bypassed = self.shell.is_bypassed();
        if let Some((_, target)) = self.shell.latch(command, |t| t.bypass) {
            self.delay_target = delay_frames(target.delay_ms, self.shell.rate);
            if was_bypassed {
                self.snap_delay();
            }
            self.feedback.retarget(target.feedback, self.shell.duration);
            self.wet.retarget(target.wet, self.shell.duration);
        }
        let boundary_reset = self.shell.check_boundary(boundary);
        if boundary_reset.is_some() || self.reset_rate {
            self.clear();
            if boundary_reset == Some(true) || self.reset_rate {
                self.feedback = InsertRamp::steady(self.shell.target.feedback);
                self.wet = InsertRamp::steady(self.shell.target.wet);
                self.shell.enabled = InsertRamp::steady(if self.shell.target.bypass { 0.0 } else { 1.0 });
                self.snap_delay();
            }
            self.reset_rate = false;
        }
        if self.shell.is_bypassed() {
            if self.filled != 0 {
                self.clear();
                self.snap_delay();
            }
            self.feedback.advance_by(advancing);
            self.wet.advance_by(advancing);
            return;
        }
        let duration = self.shell.duration;
        for frame in &mut frames[..advancing] {
            let enabled = self.shell.enabled.value(duration);
            if enabled > 0.0 {
                *frame = self.process_frame(*frame, enabled);
            }
            self.feedback.advance();
            self.wet.advance();
            self.shell.enabled.advance();
            // Clear before a command on this endpoint frame can start a new fade-in.
            if enabled > 0.0 && self.shell.is_bypassed() {
                self.clear();
                self.snap_delay();
            }
        }
    }
}
