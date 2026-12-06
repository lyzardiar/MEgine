use crate::{Frame, MixerReverbDef};

const DELAYS_48K: [u64; 4] = [1423, 1789, 1999, 2221];

#[derive(Clone, Copy)]
struct Ramp {
    start: f32,
    target: f32,
    remaining: u32,
}

impl Ramp {
    fn steady(target: f32) -> Self { Self { start: target, target, remaining: 0 } }

    fn value(self, duration: u32) -> f32 {
        if self.remaining == 0 { return self.target; }
        let t = (duration - self.remaining) as f32 / duration as f32;
        self.start + (self.target - self.start) * t
    }

    fn retarget(&mut self, target: f32, duration: u32) {
        if self.target != target { *self = Self { start: self.value(duration), target, remaining: duration }; }
    }

    fn advance(&mut self) { self.remaining = self.remaining.saturating_sub(1); }
}

struct DelayLine {
    frames: Box<[Frame]>,
    next: usize,
    filled: usize,
    feedback: Ramp,
}

impl DelayLine {
    fn coefficient(frames: usize, rate: u32, decay: f32) -> f32 {
        10_f64.powf(-3.0 * frames as f64 / (f64::from(rate) * f64::from(decay))) as f32
    }

    fn new(delay_48k: u64, rate: u32, decay: f32) -> Self {
        let len = ((delay_48k * u64::from(rate) + 24_000) / 48_000).max(1) as usize;
        Self { frames: vec![Frame::ZERO; len].into_boxed_slice(), next: 0, filled: 0, feedback: Ramp::steady(Self::coefficient(len, rate, decay)) }
    }

    fn process(&mut self, input: Frame, duration: u32) -> Frame {
        let returned = if self.filled == self.frames.len() { self.frames[self.next] } else { Frame::ZERO };
        let written = input + returned * self.feedback.value(duration);
        let suppress_denormal = |sample: f32| if sample.abs() < 1e-20 { 0.0 } else { sample };
        self.frames[self.next] = Frame::new(suppress_denormal(written.left), suppress_denormal(written.right));
        self.next += 1;
        if self.next == self.frames.len() { self.next = 0; }
        self.filled = (self.filled + 1).min(self.frames.len());
        returned
    }
}

pub(crate) struct GroupReverb {
    target: MixerReverbDef,
    serial: u64,
    boundary: (u64, u64, u64),
    rate: u32,
    duration: u32,
    wet: Ramp,
    enabled: Ramp,
    lines: [DelayLine; 4],
}

impl GroupReverb {
    pub fn new(target: MixerReverbDef, serial: u64, rate: u32) -> Self {
        Self {
            target, serial, boundary: (0, u64::MAX, 0), rate, duration: ((u64::from(rate) + 100) / 200).max(1) as u32,
            wet: Ramp::steady(target.wet), enabled: Ramp::steady(Self::enabled(target)),
            lines: DELAYS_48K.map(|delay| DelayLine::new(delay, rate, target.decay_seconds)),
        }
    }

    fn enabled(target: MixerReverbDef) -> f32 { if target.bypass { 0.0 } else { 1.0 } }

    pub fn change_sample_rate(&mut self, rate: u32) {
        if rate != self.rate { *self = Self::new(self.target, self.serial, rate); }
    }

    fn clear(&mut self) {
        // Slots become readable only after every entry has been overwritten.
        for line in &mut self.lines { line.next = 0; line.filled = 0; }
    }

    pub fn process(&mut self, frames: &mut [Frame], advancing: usize, boundary: (u64, u64, u64), command: Option<(u64, MixerReverbDef)>) {
        if let Some((serial, target)) = command && serial > self.serial {
            self.wet.retarget(target.wet, self.duration);
            self.enabled.retarget(Self::enabled(target), self.duration);
            if target.decay_seconds != self.target.decay_seconds {
                for line in &mut self.lines {
                    line.feedback.retarget(DelayLine::coefficient(line.frames.len(), self.rate, target.decay_seconds), self.duration);
                }
            }
            self.target = target;
            self.serial = serial;
        }
        if boundary != self.boundary {
            self.clear();
            if boundary.2 != self.boundary.2 {
                self.wet = Ramp::steady(self.wet.target);
                self.enabled = Ramp::steady(self.enabled.target);
                for line in &mut self.lines { line.feedback = Ramp::steady(line.feedback.target); }
            }
            self.boundary = boundary;
        }
        frames[advancing..].fill(Frame::ZERO);
        for frame in &mut frames[..advancing] {
            let enabled = self.enabled.value(self.duration);
            if enabled != 0.0 || self.enabled.target != 0.0 {
                let mut returned = Frame::ZERO;
                for line in &mut self.lines { returned += line.process(*frame, self.duration); }
                let mix = self.wet.value(self.duration) * enabled;
                if mix != 0.0 { *frame = *frame * (1.0 - mix) + returned * (0.25 * mix); }
            }
            self.wet.advance();
            self.enabled.advance();
            for line in &mut self.lines { line.feedback.advance(); }
            // Reaching the bypass endpoint invalidates the history before any
            // command at that next sample can start a new fade-in.
            if self.enabled.remaining == 0 && self.enabled.target == 0.0 && self.lines[0].filled != 0 { self.clear(); }
        }
    }
}
