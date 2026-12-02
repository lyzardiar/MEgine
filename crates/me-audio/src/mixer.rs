use crate::{AudioBus, AudioError, BusState, linear_to_decibels};
use kira::backend::{Backend, Renderer, cpal::CpalBackend, mock::MockBackendSettings};
use kira::sound::SoundData;
use kira::track::{MainTrackBuilder, TrackBuilder, TrackHandle};
use kira::{AudioManager, AudioManagerSettings, Decibels, Tween};
use std::convert::Infallible;
use std::time::Duration;

pub const MOCK_SAMPLE_RATE: u32 = 48_000;
pub(crate) const MOCK_BLOCK: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioDeviceStatus { Hardware, Headless, NoDevice, DeviceLost }

impl AudioDeviceStatus {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Hardware => "Audio Device",
            Self::Headless => "Mock 48kHz",
            Self::NoDevice => "Mock 48kHz (No Device)",
            Self::DeviceLost => "Mock 48kHz (Device Lost)",
        }
    }
}

/// Kira's mock backend model with direct access to Renderer output. Kira 0.12's
/// stock MockBackend keeps its rendered samples private.
struct CaptureMockBackend(Option<Renderer>);

impl Backend for CaptureMockBackend {
    type Settings = MockBackendSettings;
    type Error = Infallible;

    fn setup(settings: Self::Settings, _: usize) -> Result<(Self, u32), Self::Error> {
        Ok((Self(None), settings.sample_rate))
    }

    fn start(&mut self, renderer: Renderer) -> Result<(), Self::Error> {
        self.0 = Some(renderer);
        Ok(())
    }
}

enum Output {
    Hardware(Box<AudioManager<CpalBackend>>),
    Mock(Box<AudioManager<CaptureMockBackend>>),
}

pub(crate) struct Mixer {
    scene: TrackHandle,
    tracks: [TrackHandle; 3],
    output: Output,
    pub status: AudioDeviceStatus,
}

fn volume(gain: f32) -> Decibels {
    if gain <= 0.0 { Decibels::SILENCE } else { Decibels(linear_to_decibels(gain)) }
}

fn settings<B: Backend>(backend_settings: B::Settings, master: BusState) -> AudioManagerSettings<B> {
    AudioManagerSettings {
        backend_settings,
        internal_buffer_size: MOCK_BLOCK,
        main_track_builder: MainTrackBuilder::new().sound_capacity(64).volume(volume(master.effective_gain())),
        capacities: Default::default(),
    }
}

fn tracks<B: Backend>(manager: &mut AudioManager<B>, buses: &[BusState; 4], mute: bool) -> (TrackHandle, [TrackHandle; 3]) {
    let mut scene = manager.add_sub_track(TrackBuilder::new().sound_capacity(64).sub_track_capacity(3).volume(volume(if mute { 0.0 } else { 1.0 }))).expect("scene track capacity");
    let tracks = std::array::from_fn(|i| scene.add_sub_track(TrackBuilder::new().sound_capacity(64).volume(volume(buses[i + 1].effective_gain()))).expect("bus track capacity"));
    (scene, tracks)
}

impl Mixer {
    pub fn hardware(buses: &[BusState; 4], mute: bool) -> Result<Self, String> {
        let mut manager = Box::new(AudioManager::<CpalBackend>::new(settings(Default::default(), buses[0])).map_err(|e| e.to_string())?);
        let (scene, tracks) = tracks(&mut manager, buses, mute);
        Ok(Self { scene, tracks, output: Output::Hardware(manager), status: AudioDeviceStatus::Hardware })
    }

    pub fn mock(status: AudioDeviceStatus, buses: &[BusState; 4], mute: bool) -> Self {
        let mut manager = Box::new(AudioManager::<CaptureMockBackend>::new(settings(MockBackendSettings { sample_rate: MOCK_SAMPLE_RATE }, buses[0])).unwrap());
        let (scene, tracks) = tracks(&mut manager, buses, mute);
        Self { scene, tracks, output: Output::Mock(manager), status }
    }

    pub fn set_bus(&mut self, bus: AudioBus, state: BusState) {
        let value = volume(state.effective_gain());
        let tween = Tween { duration: Duration::from_millis(5), ..Default::default() };
        match bus {
            AudioBus::Master => match &mut self.output {
                Output::Hardware(manager) => manager.main_track().set_volume(value, tween),
                Output::Mock(manager) => manager.main_track().set_volume(value, tween),
            },
            _ => self.tracks[bus as usize - 1].set_volume(value, tween),
        }
    }

    pub fn mute_scene(&mut self, muted: bool) {
        self.scene.set_volume(volume(if muted { 0.0 } else { 1.0 }), Tween { duration: Duration::from_millis(5), ..Default::default() });
    }

    pub fn play<D: SoundData<Error = Infallible>>(&mut self, bus: AudioBus, preview: bool, sound: D) -> Result<D::Handle, AudioError> {
        let result = if preview {
            match &mut self.output {
                Output::Hardware(manager) => manager.play(sound),
                Output::Mock(manager) => manager.play(sound),
            }
        } else if bus == AudioBus::Master {
            self.scene.play(sound)
        } else {
            self.tracks[bus as usize - 1].play(sound)
        };
        result.map_err(|_| AudioError::BackendCommandOverflow { operation: "play" })
    }

    pub fn poll_error(&mut self) -> Option<String> {
        match &mut self.output {
            #[cfg(not(target_arch = "wasm32"))]
            Output::Hardware(manager) => manager.backend_mut().pop_error().map(|e| e.to_string()),
            #[cfg(target_arch = "wasm32")]
            Output::Hardware(_) => None,
            Output::Mock(_) => None,
        }
    }

    pub fn render(&mut self, interleaved: &mut [f32]) {
        if let Output::Mock(manager) = &mut self.output {
            let renderer = manager.backend_mut().0.as_mut().unwrap();
            renderer.on_start_processing();
            renderer.process(interleaved, 2);
        }
    }
}

impl crate::AudioEngine {
    pub fn render_mock_into(&mut self, output: &mut [f32]) -> usize {
        if !self.is_headless() { return 0; }
        let frame_count = output.len() / 2;
        for block in output[..frame_count * 2].chunks_mut(MOCK_BLOCK * 2) { self.render_mock_block(block); }
        self.reap_finished();
        frame_count
    }

    pub fn advance_mock(&mut self, seconds: f64) -> u64 {
        if !self.is_headless() || !seconds.is_finite() || seconds <= 0.0 { return 0; }
        let exact = seconds * f64::from(MOCK_SAMPLE_RATE) + self.carry;
        if !exact.is_finite() { return 0; }
        let count = (exact + 1e-9).floor() as u64;
        self.carry = exact - count as f64;
        let mut buffer = [0.0; MOCK_BLOCK * 2];
        let mut remaining = count;
        while remaining > 0 {
            let block = remaining.min(MOCK_BLOCK as u64);
            self.render_mock_block(&mut buffer[..block as usize * 2]);
            remaining -= block;
        }
        self.reap_finished();
        count
    }

    fn render_mock_block(&mut self, output: &mut [f32]) {
        self.streams.pump();
        self.mixer.render(output);
        self.totals.mock_frames += (output.len() / 2) as u64;
        if self.mock_capture_limit != 0 {
            let samples = &output[output.len().saturating_sub(self.mock_capture_limit)..];
            let discard = (self.mock_capture.len() + samples.len()).saturating_sub(self.mock_capture_limit);
            self.mock_capture.drain(..discard);
            self.mock_capture.extend(samples.iter().copied());
        }
    }
    /// Retains up to the requested number of stereo frames emitted by normal mock ticks.
    /// A zero limit disables capture. On overflow the oldest PCM frames are discarded.
    pub fn set_mock_capture_capacity(&mut self, frames: usize) {
        self.mock_capture_limit = frames.saturating_mul(2);
        self.mock_capture = std::collections::VecDeque::with_capacity(self.mock_capture_limit);
    }

    pub fn drain_mock_capture(&mut self, output: &mut [f32]) -> usize {
        let frames = (output.len() / 2).min(self.mock_capture.len() / 2);
        for (target, sample) in output.iter_mut().zip(self.mock_capture.drain(..frames * 2)) { *target = sample; }
        frames
    }
}
