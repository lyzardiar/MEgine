use crate::{PlaybackState, streaming::{StreamReader, pack}, voice_occlusion::VoiceLowPass};
use kira::{Frame, Panning, sound::static_sound::StaticSoundData};
use std::sync::{Arc, Mutex, atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering::{Acquire, Relaxed, Release}}};

pub(crate) struct Shared {
    state: AtomicU8,
    position: AtomicU64,
    pub loops: AtomicU64,
    pub underruns: AtomicU64,
    pub corrupted: AtomicBool,
    pub fault_fade_frames: AtomicU32,
    pub eof: AtomicBool,
    pub finished: AtomicBool,
    pub last: AtomicU64,
    stop_fade: AtomicBool,
    pub session_suspended: AtomicBool,
    gain: AtomicU32,
    pan: AtomicU32,
    pitch: AtomicU64,
    occlusion_cutoff: AtomicU32,
}

impl Shared {
    pub fn new(state: PlaybackState, position: f64, gain: f32, pan: f32, pitch: f64) -> Self {
        Self {
            state: AtomicU8::new(state as u8), position: AtomicU64::new(position.to_bits()),
            loops: AtomicU64::new(0), underruns: AtomicU64::new(0),
            corrupted: AtomicBool::new(false), eof: AtomicBool::new(false), finished: AtomicBool::new(false), last: AtomicU64::new(0),
            session_suspended: AtomicBool::new(false),
            fault_fade_frames: AtomicU32::new(0), stop_fade: AtomicBool::new(false), gain: AtomicU32::new(gain.to_bits()), pan: AtomicU32::new(pan.to_bits()), pitch: AtomicU64::new(pitch.to_bits()), occlusion_cutoff: AtomicU32::new(0),
        }
    }

    pub fn state(&self) -> PlaybackState {
        if self.finished.load(Acquire) { return PlaybackState::Stopped; }
        match self.state.load(Acquire) { 1 => PlaybackState::Playing, 2 => PlaybackState::Paused, _ => PlaybackState::Stopped }
    }

    pub fn set_state(&self, state: PlaybackState) { self.state.store(state as u8, Release); }

    pub fn stop(&self, fade: bool) {
        self.stop_fade.store(fade, Relaxed);
        self.set_state(PlaybackState::Stopped);
        if !fade { self.finished.store(true, Release); }
    }

    pub fn position(&self) -> f64 { f64::from_bits(self.position.load(Acquire)) }

    pub fn set_occlusion_cutoff(&self, cutoff: f32) { self.occlusion_cutoff.store(cutoff.to_bits(), Relaxed); }

    pub fn params(&self, gain: f32, pan: f32, pitch: f64) {
        self.gain.store(gain.to_bits(), Relaxed);
        self.pan.store(pan.to_bits(), Relaxed);
        self.pitch.store(pitch.to_bits(), Relaxed);
    }
}

pub(crate) enum Input {
    Static(StaticSoundData),
    Stream(StreamReader),
}

pub(crate) struct GainFade {
    gain: f32,
    from: f32,
    to: f32,
    seconds: f64,
    elapsed: f64,
}

impl Default for GainFade {
    fn default() -> Self { Self { gain: 1.0, from: 1.0, to: 1.0, seconds: 0.0, elapsed: 0.0 } }
}

impl GainFade {
    pub fn schedule(&mut self, from: Option<f32>, to: f32, seconds: f64) {
        let from = from.unwrap_or(self.gain);
        let gain = if seconds == 0.0 { to } else { from };
        *self = Self { gain, from, to, seconds, elapsed: 0.0 };
    }

    fn advance(&mut self, dt: f64) -> f32 {
        let gain = self.gain;
        if self.elapsed < self.seconds {
            self.elapsed = (self.elapsed + dt).min(self.seconds);
            self.gain = self.from + (self.to - self.from) * (self.elapsed / self.seconds) as f32;
        }
        gain
    }
}

pub(crate) struct VoiceSound {
    pub shared: Arc<Shared>,
    pub input: Input,
    pub rate: u32,
    pub total: u64,
    pub region: Option<[u64; 2]>,
    pub initial: (f32, f32, f64),
    pub crossfade: Option<Frame>,
    pub gain_fade: Arc<Mutex<GainFade>>,
}

impl VoiceSound {
    pub fn into_render(self) -> RenderSound {
        let position = self.shared.position();
        let fade_gain = self.gain_fade.lock().unwrap_or_else(|e| e.into_inner()).gain;
        RenderSound {
            cursor: position.floor() as u64, fraction: position.fract(), source: self,
            previous: None, last: Frame::ZERO, state: PlaybackState::Playing,
            fade_left: 0, fade_total: 0, recovery: 64, failed: false,
            params: None, param_frames: 0, param_step: (0.0, 0.0, 0.0), target: (0.0, 0.0, 0.0), fade_gain, low_pass: None,
        }
    }
}

pub(crate) struct RenderSound {
    source: VoiceSound,
    cursor: u64,
    fraction: f64,
    previous: Option<Frame>,
    last: Frame,
    state: PlaybackState,
    fade_left: usize,
    fade_total: usize,
    recovery: u8,
    failed: bool,
    params: Option<(f32, f32, f64)>,
    param_frames: usize,
    param_step: (f32, f32, f64),
    target: (f32, f32, f64),
    fade_gain: f32,
    low_pass: Option<VoiceLowPass>,
}

impl RenderSound {
    fn fade(&mut self, frames: usize) {
        self.fade_left = frames;
        self.fade_total = frames;
    }

    fn publish(&self) {
        self.source.shared.position.store((self.cursor as f64 + self.fraction).to_bits(), Release);
        self.source.shared.last.store(pack(self.last), Release);
    }

    fn render(&mut self, dt: f64, step: f64) -> Frame {
        let shared = &self.source.shared;
        let state = match shared.state() {
            PlaybackState::Paused if shared.session_suspended.load(Acquire) => PlaybackState::Playing,
            state => state,
        };
        if !self.failed && shared.corrupted.load(Acquire) {
            self.failed = true;
            self.fade(32);
        } else if !self.failed && state != self.state {
            self.state = state;
            match state {
                PlaybackState::Playing => self.fade(0),
                PlaybackState::Paused => self.fade((0.005 / dt).round() as usize),
                PlaybackState::Stopped => self.fade(if self.source.shared.stop_fade.load(Relaxed) { (0.005 / dt).round() as usize } else { 0 }),
            }
            if state == PlaybackState::Playing { self.recovery = 0; }
        }
        if self.failed || state != PlaybackState::Playing {
            if self.fade_left != 0 {
                self.fade_left -= 1;
                if self.failed { self.source.shared.fault_fade_frames.fetch_add(1, Relaxed); }
                return self.last * (self.fade_left as f32 / self.fade_total as f32);
            }
            if self.failed || state == PlaybackState::Stopped { self.source.shared.finished.store(true, Release); }
            return Frame::ZERO;
        }

        let shared = &self.source.shared;
        let advance = self.fraction + step;
        let whole = (advance + 1e-12).floor() as usize;
        let end = self.source.region.map_or(self.source.total, |r| r[1]);
        let limited = if self.source.region.is_none() { whole.min(usize::try_from(end.saturating_sub(self.cursor)).unwrap_or(whole)) } else { whole };
        // At an integral position only the current sample needs interpolation data.
        let lookahead = if self.fraction == 0.0 { 1 } else { 3 };
        let required = limited.max(lookahead);
        let (current, next, after_next, previous) = match &mut self.source.input {
            Input::Static(data) => {
                let total = self.source.total;
                if total == 0 { return Frame::ZERO; }
                let max_idx = total - 1;
                let span_limit = self.source.region.map_or(total, |[_, r_end]| r_end.min(total));
                let no_wrap = self.cursor.saturating_add(limited.max(3) as u64) < span_limit;
                if no_wrap {
                    let c = self.cursor as usize;
                    let current = data.frame_at_index(c).unwrap_or(Frame::ZERO);
                    let (next, after_next) = if self.fraction == 0.0 {
                        (current, current)
                    } else {
                        (
                            data.frame_at_index(c + 1).unwrap_or(Frame::ZERO),
                            data.frame_at_index(c + 2).unwrap_or(Frame::ZERO),
                        )
                    };
                    let prev = (limited != 0).then(|| data.frame_at_index(c + limited - 1).unwrap_or(Frame::ZERO));
                    (current, next, after_next, prev)
                } else {
                    let at = |ahead| {
                        let (frame, _) = advance_cursor(self.cursor, ahead, total, self.source.region);
                        data.frame_at_index(frame.min(max_idx) as usize).unwrap_or(Frame::ZERO)
                    };
                    let (next, after_next) = if self.fraction == 0.0 { (Frame::ZERO, Frame::ZERO) } else { (at(1), at(2)) };
                    (at(0), next, after_next, (limited != 0).then(|| at(limited - 1)))
                }
            }
            Input::Stream(reader) => {
                let available = reader.available();
                let eof = shared.eof.load(Acquire);
                if available == 0 || (available < required && !eof) || available < limited {
                    shared.underruns.fetch_add(1, Relaxed);
                    self.recovery = 0;
                    self.last = Frame::ZERO;
                    return Frame::ZERO;
                }
                let at = |ahead: usize| reader.peek(ahead.min(available - 1));
                let frames = (at(0), at(1), at(2), (limited != 0).then(|| at(limited - 1)));
                if !reader.consume(limited) { return Frame::ZERO; }
                frames
            }
        };

        let mut frame = if self.fraction == 0.0 { current } else { interpolate(self.previous.unwrap_or(current), current, next, after_next, self.fraction as f32) };
        if let Some(previous) = previous { self.previous = Some(previous); }
        let (cursor, wraps) = advance_cursor(self.cursor, limited, self.source.total, self.source.region);
        self.cursor = cursor;
        self.fraction = (advance - whole as f64).max(0.0);
        if wraps != 0 { shared.loops.fetch_add(wraps, Relaxed); }
        if self.cursor >= self.source.total {
            self.fraction = 0.0;
            shared.finished.store(true, Release);
        }
        if self.recovery < 64 {
            self.recovery += 1;
            frame = frame * (self.recovery as f32 / 64.0);
        }
        frame
    }
}

impl RenderSound {
    pub fn process(&mut self, out: &mut [Frame], dt: f64) {
        if !dt.is_finite() || dt <= 0.0 {
            out.fill(Frame::ZERO);
            return;
        }
        if self.source.shared.finished.load(Relaxed) {
            out.fill(Frame::ZERO);
            return;
        }
        let gain_fade = self.source.gain_fade.clone();
        // A control call can overlap this block. Keep the previous gain until the next block.
        let mut gain_fade = gain_fade.try_lock().ok();
        let shared = &self.source.shared;
        let target = (f32::from_bits(shared.gain.load(Relaxed)), f32::from_bits(shared.pan.load(Relaxed)), f64::from_bits(shared.pitch.load(Relaxed)));
        let mut params = self.params.unwrap_or(self.source.initial);
        if self.target != target {
            self.target = target;
            let frames = (0.010 / dt).round().max(1.0) as usize;
            self.param_frames = frames;
            let inv = 1.0 / frames as f32;
            let inv64 = 1.0 / frames as f64;
            self.param_step = (
                (target.0 - params.0) * inv,
                (target.1 - params.1) * inv,
                (target.2 - params.2) * inv64,
            );
        }
        let cutoff = f32::from_bits(shared.occlusion_cutoff.load(Relaxed));
        if cutoff > 0.0 && self.low_pass.is_none() { self.low_pass = Some(VoiceLowPass::new(cutoff, dt, self.params.is_none())); }
        if let Some(low_pass) = &mut self.low_pass { low_pass.update(cutoff, dt); }
        let mut finished_at = None;
        for (idx, sample_out) in out.iter_mut().enumerate() {
            if self.param_frames > 0 {
                self.param_frames -= 1;
                if self.param_frames == 0 {
                    params = target;
                } else {
                    params.0 += self.param_step.0;
                    params.1 += self.param_step.1;
                    params.2 += self.param_step.2;
                }
            }
            let (gain, pan, pitch) = params;
            let mut frame = self.render(dt, dt * f64::from(self.source.rate) * pitch);
            if self.state == PlaybackState::Playing && !self.failed {
                if let Some(fade) = gain_fade.as_deref_mut() { self.fade_gain = fade.advance(dt); }
                if let Some(low_pass) = &mut self.low_pass { frame = low_pass.process(frame); }
                let mut frame = frame.panned(Panning(pan)) * (gain * self.fade_gain);
                if let Some(previous) = self.source.crossfade {
                    if self.fade_total != 32 { self.fade(32); }
                    self.fade_left -= 1;
                    let ratio = self.fade_left as f32 / 32.0;
                    frame = frame * (1.0 - ratio) + previous * ratio;
                    if self.fade_left == 0 { self.source.crossfade = None; }
                }
                self.last = frame;
                *sample_out = frame;
            } else {
                *sample_out = frame;
            }
            if self.source.shared.finished.load(Relaxed) {
                finished_at = Some(idx + 1);
                break;
            }
        }
        if let Some(rest) = finished_at {
            out[rest..].fill(Frame::ZERO);
        }
        if self.low_pass.as_ref().is_some_and(VoiceLowPass::bypassed) { self.low_pass = None; }
        self.params = Some(params);
        self.publish();
    }

    pub fn finished(&self) -> bool { self.source.shared.finished.load(Acquire) }
}

pub(crate) fn advance_cursor(cursor: u64, count: usize, total: u64, region: Option<[u64; 2]>) -> (u64, u64) {
    let next = cursor.saturating_add(count as u64);
    if let Some([start, end]) = region {
        if end <= start {
            return (start.min(total), 0);
        }
        if next >= end {
            let width = end - start;
            return (start + (next - end) % width, 1 + (next - end) / width);
        }
    }
    (next.min(total), 0)
}

fn interpolate(a: Frame, b: Frame, c: Frame, d: Frame, t: f32) -> Frame {
    b + ((c - a) + ((a * 2.0 - b * 5.0 + c * 4.0 - d) + (d - a + (b - c) * 3.0) * t) * t) * (0.5 * t)
}
