use crate::{
    AudioDeviceStatus, AudioEngine, AudioError, AudioFileClip, AudioLoadType, AudioSessionMode, AudioStats,
    BuiltInAudioClip, mixer_graph::Mixer,
    residency::{Clip, StaticKey},
};
use kira::sound::static_sound::StaticSoundData;
use me_base::AssetGuid;
use me_project::audio_mixer::AudioMixerAsset;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::Ordering::Relaxed;

impl AudioEngine {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_auto() -> Self { Self::new_auto_using(|| Mixer::new(AudioDeviceStatus::Hardware, AudioMixerAsset::builtin_default(), false, None)) }

    fn new_auto_using(open: impl FnOnce() -> Result<Mixer, String>) -> Self {
        match open() {
            Ok(mixer) => {
                let mut engine = Self::with_mixer(mixer);
                if let Err(error) = engine.streams.start_worker() { return Self::device_fallback(error.to_string()); }
                engine
            }
            Err(error) => Self::device_fallback(error),
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn new_auto() -> Self { Self::new_headless() }

    /// Called from a browser gesture to request a WebAudio output device.
    #[cfg(target_arch = "wasm32")]
    pub fn try_activate_web_audio(&mut self) -> Result<(), AudioError> { self.retry_audio_device() }

    pub fn new_headless() -> Self { Self::new_mock(AudioDeviceStatus::Headless) }

    /// Device initialization failure injection used by fixed-host verification.
    pub fn new_device_fallback(reason: impl std::fmt::Display) -> Self {
        Self::new_auto_using(|| Err(reason.to_string()))
    }

    fn device_fallback(reason: String) -> Self {
        tracing::warn!(error = %reason, "no audio output device; falling back to HeadlessAudioBackend");
        let mut engine = Self::new_mock(AudioDeviceStatus::NoDevice);
        engine.totals.device_fallback_count = 1;
        engine
    }

    fn new_mock(status: AudioDeviceStatus) -> Self { Self::with_mixer(Mixer::new(status, AudioMixerAsset::builtin_default(), false, None).unwrap()) }

    fn with_mixer(mut mixer: Mixer) -> Self {
        mixer.activate_renderer();
        Self {
            mixer, mixer_diagnostics: Default::default(), mixer_backup: None, editor_mute: false, residency: Default::default(), streams: Default::default(),
            voices: HashMap::new(), entities: HashMap::new(), recent: VecDeque::new(), preview_slot: None,
            built_ins: BuiltInAudioClip::ALL.map(BuiltInAudioClip::pcm),
            ordinal: 0, totals: Default::default(), carry: 0.0, policy: Default::default(),
            session: AudioSessionMode::Edit, session_paused: false, session_stepping: false, awake: HashSet::new(),
            listener: Default::default(), warned_listeners: HashSet::new(), warned_no_listener: false, record_ids: HashMap::new(), device_loss: false, commands: HashMap::new(), inactive_scratch: Vec::new(), reap_scratch: Vec::new(), last_app_frame: 0, mock_capture_limit: 0,
            reverb_zones: Vec::new(), effective_reverb: Default::default(), reverb_zone_target: None,
        }
    }

    pub fn set_cache_limits(&mut self, max_bytes: usize, max_clips: usize) { self.residency.set_static_limits(max_bytes, max_clips); }
    /// Active voices retain their shared backing when their cache entries are evicted.
    pub fn trim_unused_clips(&mut self) { self.residency.trim_unused(); }

    pub fn set_compressed_cache_limits(&mut self, max_bytes: usize, max_clips: usize) {
        self.residency.compressed.set_limits(max_bytes, max_clips);
    }

    pub fn cached_clip_count(&self) -> usize { self.residency.cached_count() }
    pub fn cached_bytes(&self) -> usize { self.residency.cached_bytes() }
    pub fn compressed_cached_clip_count(&self) -> usize { self.residency.compressed.len() }
    pub fn compressed_cached_bytes(&self) -> usize { self.residency.compressed.bytes }
    pub fn played_count(&self) -> u64 { self.totals.played_count }
    pub fn active_voice_count(&self) -> usize { self.voices.len() }
    pub fn active_stream_count(&self) -> usize { self.streams.active() }
    pub fn stream_pool_reserved_bytes(&self) -> usize {
        self.voices.values().map(|voice| voice.reserved_stream_bytes()).sum()
    }

    /// Opt-in backing telemetry for headless acceptance. Enable before playback.
    pub fn enable_stream_read_trace(&mut self) { self.streams.read_trace = Some(Default::default()); }

    pub fn stream_read_ranges(&self) -> Vec<[u64; 2]> {
        self.streams.read_trace.as_ref().map_or_else(Vec::new, |trace| trace.lock().unwrap().clone())
    }

    pub fn stats(&self) -> AudioStats {
        let mut static_arcs = HashSet::new();
        let mut compressed_arcs = HashSet::new();
        let mut active_static_pcm_bytes = 0;
        let mut active_compressed_payload_bytes = 0;
        for voice in self.voices.values() {
            match voice.resident_clip() {
                Clip::Static(clip) if static_arcs.insert(clip.frames.as_ptr()) => active_static_pcm_bytes += size_of_val(&*clip.frames),
                Clip::File(_, Some(bytes)) if compressed_arcs.insert(bytes.as_ptr()) => active_compressed_payload_bytes += bytes.len(),
                _ => {}
            }
        }
        AudioStats {
            active_static_pcm_bytes, active_compressed_payload_bytes,
            active_voices: self.active_voice_count(), active_streams: self.active_stream_count(),
            stream_pool_reserved_bytes: self.stream_pool_reserved_bytes(), stream_ring_allocated_bytes: self.streams.ring_bytes(),
            open_stream_files: self.residency.open_files.load(Relaxed), file_bytes_read: self.residency.file_bytes.load(Relaxed),
            cached_bytes: self.cached_bytes(), compressed_cached_bytes: self.compressed_cached_bytes(), ..self.totals
        }
    }

    pub fn register_clip(&mut self, id: impl Into<String>, data: StaticSoundData) {
        self.residency.insert_static(StaticKey::Name(id.into()), data);
    }

    /// Registers the validated header and region returned by the asset cook/index.
    pub fn register_file_clip(&mut self, file: AudioFileClip) -> Result<(), AudioError> {
        let header = &file.header;
        let guid = header.guid;
        if header.total_frames == 0 || header.total_frames > i64::MAX as u64 || !(8_000..=96_000).contains(&header.sample_rate_hz)
            || !(1..=2).contains(&header.source_channels) || !(1..=2).contains(&header.effective_channels) {
            return Err(AudioError::UnsupportedFormat { clip_id: guid.to_string(), detail: "invalid audio clip header".into() });
        }
        self.residency.invalidate(guid);
        let preload = header.preload_audio_data && header.load_type != AudioLoadType::Streaming;
        let old = self.residency.assets.insert(guid, file);
        if preload {
            if let Err(error) = self.preload_clip(guid) {
                self.residency.assets.remove(&guid);
                if let Some(old) = old { self.residency.assets.insert(guid, old); }
                return Err(error);
            }
        }
        Ok(())
    }

    pub fn preload_clip(&mut self, guid: AssetGuid) -> Result<(), AudioError> { self.residency.resolve(guid).map(|_| ()) }

    pub fn unregister_file_clip(&mut self, guid: AssetGuid) {
        self.residency.invalidate(guid);
        self.residency.assets.remove(&guid);
    }

}
