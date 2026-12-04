use kira::backend::{Backend, Renderer};
use std::{collections::VecDeque, convert::Infallible};

pub const MOCK_SAMPLE_RATE: u32 = 48_000;
pub(crate) const MIX_BLOCK: usize = 128;

/// A fixed-rate Kira renderer for servers, verification, and device fallback.
#[derive(Default)]
pub struct HeadlessAudioBackend {
    renderer: Option<Renderer>,
    scratch_interleaved: Vec<f32>,
    captured_interleaved: VecDeque<f32>,
    capture_limit: usize,
}

impl Backend for HeadlessAudioBackend {
    type Settings = ();
    type Error = Infallible;

    fn setup(_: (), _: usize) -> Result<(Self, u32), Infallible> { Ok((Self::default(), MOCK_SAMPLE_RATE)) }

    fn start(&mut self, renderer: Renderer) -> Result<(), Infallible> {
        self.renderer = Some(renderer);
        self.scratch_interleaved.resize(MIX_BLOCK * 2, 0.0);
        Ok(())
    }
}

impl HeadlessAudioBackend {
    pub(crate) fn start_tick(&mut self) { self.renderer.as_mut().unwrap().on_start_processing(); }

    pub(crate) fn render(&mut self, frames: usize, destination: Option<&mut [f32]>) {
        let output = &mut self.scratch_interleaved[..frames * 2];
        self.renderer.as_mut().unwrap().process(output, 2);
        if let Some(target) = destination { target.copy_from_slice(output); }
        if self.capture_limit != 0 {
            let samples = &output[output.len().saturating_sub(self.capture_limit)..];
            let discard = (self.captured_interleaved.len() + samples.len()).saturating_sub(self.capture_limit);
            self.captured_interleaved.drain(..discard);
            self.captured_interleaved.extend(samples.iter().copied());
        }
    }

    pub(crate) fn set_capture_capacity(&mut self, frames: usize) {
        self.capture_limit = frames.saturating_mul(2);
        self.captured_interleaved = VecDeque::with_capacity(self.capture_limit);
    }

    pub(crate) fn drain_capture(&mut self, output: &mut [f32]) -> usize {
        let frames = (output.len() / 2).min(self.captured_interleaved.len() / 2);
        for (target, sample) in output.iter_mut().zip(self.captured_interleaved.drain(..frames * 2)) { *target = sample; }
        frames
    }

    pub(crate) fn take_capture(&mut self) -> VecDeque<f32> { std::mem::take(&mut self.captured_interleaved) }
    pub(crate) fn restore_capture(&mut self, samples: VecDeque<f32>) { self.captured_interleaved = samples; }
}

impl crate::AudioEngine {
    pub fn render_mock_into(&mut self, output: &mut [f32]) -> usize {
        if !self.is_headless() { return 0; }
        let frames = output.len() / 2;
        if frames == 0 { return 0; }
        self.mixer.flush();
        self.begin_mock_tick();
        for (index, block) in output[..frames * 2].chunks_mut(MIX_BLOCK * 2).enumerate() {
            if index != 0 { self.streams.pump(); }
            self.render_mock_block(block.len() / 2, Some(block));
        }
        self.reap_finished();
        frames
    }

    pub fn advance_mock(&mut self, seconds: f64) -> u64 {
        self.mixer.flush();
        if !self.is_headless() || !seconds.is_finite() || seconds <= 0.0 { return 0; }
        let exact = seconds * f64::from(MOCK_SAMPLE_RATE) + self.carry;
        if !exact.is_finite() { return 0; }
        let count = (exact + 1e-9).floor() as u64;
        self.carry = exact - count as f64;
        if count == 0 { return 0; }
        self.begin_mock_tick();
        let mut remaining = count;
        while remaining > 0 {
            if remaining != count { self.streams.pump(); }
            let block = remaining.min(MIX_BLOCK as u64);
            self.render_mock_block(block as usize, None);
            remaining -= block;
        }
        self.reap_finished();
        count
    }

    fn begin_mock_tick(&mut self) {
        self.streams.pump();
        self.mixer.headless().unwrap().start_tick();
    }

    fn render_mock_block(&mut self, frames: usize, output: Option<&mut [f32]>) {
        self.mixer.headless().unwrap().render(frames, output);
        self.totals.mock_frames += frames as u64;
    }

    /// Retains up to the requested number of stereo frames emitted by normal headless ticks.
    pub fn set_mock_capture_capacity(&mut self, frames: usize) {
        self.mock_capture_limit = frames;
        if let Some(backend) = self.mixer.headless() { backend.set_capture_capacity(frames); }
    }

    pub fn drain_mock_capture(&mut self, output: &mut [f32]) -> usize {
        self.mixer.headless().map_or(0, |backend| backend.drain_capture(output))
    }
}
