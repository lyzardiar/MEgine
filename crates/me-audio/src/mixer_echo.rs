use crate::{MixerEchoDef, mixer_insert::{InsertBoundary, InsertRamp, transition_frames}};
use kira::Frame;

pub(crate) struct GroupEcho {
    rate: u32,
    duration: u32,
    target: MixerEchoDef,
    serial: u64,
    boundary: InsertBoundary,
    reset_rate: bool,
    feedback: InsertRamp,
    wet: InsertRamp,
    enabled: InsertRamp,
    delay_from: usize,
    delay_to: usize,
    delay_target: usize,
    delay_remaining: u32,
    history: Box<[Frame]>,
    next: usize,
    filled: usize,
}

fn delay_frames(delay_ms: f32, rate: u32) -> usize { (f64::from(delay_ms) * f64::from(rate) / 1000.0).round().max(1.0) as usize }

fn participation(target: MixerEchoDef) -> f32 { if target.bypass { 0.0 } else { 1.0 } }

fn suppress_tiny(sample: f32) -> f32 { if sample.abs() < 1e-20 { 0.0 } else { sample } }

impl GroupEcho {
    pub fn new(target: MixerEchoDef, serial: u64, rate: u32) -> Self {
        let delay = delay_frames(target.delay_ms, rate);
        Self {
            rate, duration: transition_frames(rate), target, serial, boundary: InsertBoundary::default(), reset_rate: false,
            feedback: InsertRamp::steady(target.feedback), wet: InsertRamp::steady(target.wet), enabled: InsertRamp::steady(participation(target)),
            delay_from: delay, delay_to: delay, delay_target: delay, delay_remaining: 0,
            history: Box::new([]), next: 0, filled: 0,
        }
    }

    fn ensure_history(&mut self) {
        if self.history.is_empty() {
            self.history = vec![Frame::ZERO; delay_frames(2000.0, self.rate)].into_boxed_slice();
            self.next = 0;
            self.filled = 0;
        }
    }

    pub fn change_sample_rate(&mut self, rate: u32) {
        if rate != self.rate {
            *self = Self::new(self.target, self.serial, rate);
            self.reset_rate = true;
        }
    }

    fn clear(&mut self) { self.filled = 0; }

    fn snap_delay(&mut self) {
        self.delay_from = self.delay_target;
        self.delay_to = self.delay_target;
        self.delay_remaining = 0;
    }

    fn tap(&self, delay: usize) -> Frame {
        if delay > self.filled { return Frame::ZERO; }
        let index = if self.next >= delay { self.next - delay } else { self.history.len() - (delay - self.next) };
        self.history[index]
    }

    fn process_frame(&mut self, input: Frame, enabled: f32) -> Frame {
        // Consume the latest target only after the active fade reaches its end.
        if self.delay_remaining == 0 && self.delay_target != self.delay_to {
            self.delay_from = self.delay_to;
            self.delay_to = self.delay_target;
            self.delay_remaining = self.duration;
        }
        let delayed = if self.delay_remaining == 0 { self.tap(self.delay_to) } else {
            let t = (self.duration - self.delay_remaining) as f32 / self.duration as f32;
            self.tap(self.delay_from) * (1.0 - t) + self.tap(self.delay_to) * t
        };
        let written = input + delayed * self.feedback.value(self.duration);
        self.history[self.next] = Frame::new(suppress_tiny(written.left), suppress_tiny(written.right));
        self.next += 1;
        if self.next == self.history.len() { self.next = 0; }
        self.filled = (self.filled + 1).min(self.history.len());
        self.delay_remaining = self.delay_remaining.saturating_sub(1);
        let mix = self.wet.value(self.duration) * enabled;
        if mix == 0.0 { input } else if mix == 1.0 { delayed } else { input * (1.0 - mix) + delayed * mix }
    }

    pub fn process(&mut self, frames: &mut [Frame], advancing: usize, boundary: InsertBoundary, command: Option<(u64, MixerEchoDef)>) {
        frames[advancing..].fill(Frame::ZERO);
        // Keep the render target pending until there is an audio frame to apply it to.
        if advancing == 0 { return; }
        let bypassed = self.enabled.is_finished() && self.enabled.target == 0.0;
        if let Some((serial, target)) = command && serial > self.serial {
            self.target = target;
            self.serial = serial;
            self.delay_target = delay_frames(target.delay_ms, self.rate);
            if bypassed { self.snap_delay(); }
            self.feedback.retarget(target.feedback, self.duration);
            self.wet.retarget(target.wet, self.duration);
            self.enabled.retarget(participation(target), self.duration);
        }
        if boundary != self.boundary || self.reset_rate {
            self.clear();
            if boundary.session != self.boundary.session || self.reset_rate {
                self.feedback = InsertRamp::steady(self.target.feedback);
                self.wet = InsertRamp::steady(self.target.wet);
                self.enabled = InsertRamp::steady(participation(self.target));
                self.snap_delay();
            }
            self.boundary = boundary;
            self.reset_rate = false;
        }
        if self.enabled.is_finished() && self.enabled.target == 0.0 {
            if self.filled != 0 {
                self.clear();
                self.snap_delay();
            }
            self.feedback.advance_by(advancing);
            self.wet.advance_by(advancing);
            return;
        }
        self.ensure_history();
        for frame in &mut frames[..advancing] {
            let enabled = self.enabled.value(self.duration);
            if enabled > 0.0 { *frame = self.process_frame(*frame, enabled); }
            self.feedback.advance();
            self.wet.advance();
            self.enabled.advance();
            // Clear before a command on this endpoint frame can start a new fade-in.
            if enabled > 0.0 && self.enabled.is_finished() && self.enabled.target == 0.0 {
                self.clear();
                self.snap_delay();
            }
        }
    }
}
