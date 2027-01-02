//! Kira audio mixer, clip residency, and scene-audio transport shared by Editor and Player.

#[cfg(feature = "native-audio")]
mod built_in;
#[cfg(feature = "native-audio")]
mod decoder;
#[cfg(feature = "native-audio")]
mod engine;
#[cfg(feature = "native-audio")]
mod headless_backend;
mod listener;
#[cfg(feature = "native-audio")]
mod mixer_echo;
#[cfg(feature = "native-audio")]
mod mixer_graph;
#[cfg(feature = "native-audio")]
mod mixer_insert;
#[cfg(feature = "native-audio")]
mod mixer_compressor;
#[cfg(feature = "native-audio")]
mod mixer_low_pass;
#[cfg(feature = "native-audio")]
mod mixer_processing;
#[cfg(feature = "native-audio")]
mod mixer_reverb;
#[cfg(feature = "native-audio")]
mod mixer_sends;
#[cfg(feature = "native-audio")]
mod mixer_session;
#[cfg(feature = "native-audio")]
mod mixer_snapshot;
#[cfg(feature = "native-audio")]
mod ogg_input;
#[cfg(feature = "native-audio")]
mod render_sound;
#[cfg(feature = "native-audio")]
mod residency;
mod reverb_zone;
#[cfg(feature = "native-audio")]
mod scene;
#[cfg(feature = "native-audio")]
mod streaming;
#[cfg(feature = "native-audio")]
mod voice;
#[cfg(feature = "native-audio")]
mod voice_routing;
#[cfg(feature = "native-audio")]
mod voice_occlusion;
#[cfg(feature = "native-audio")]
mod vorbis;

#[cfg(feature = "native-audio")]
pub use built_in::BuiltInAudioClip;
#[cfg(feature = "native-audio")]
pub use kira::Frame;
pub use me_asset::AudioLoadType;
#[cfg(feature = "native-audio")]
pub use headless_backend::{HeadlessAudioBackend, MOCK_SAMPLE_RATE};
pub use me_project::audio_mixer::{MAX_MIXER_SENDS_PER_GROUP, MixerCompressorDef, MixerEchoDef, MixerGroupId, MixerGroupRef, MixerLowPassDef, MixerReverbDef, MixerSendDef, MixerSnapshotId};
pub use reverb_zone::{AudioReverbZone, AudioReverbZoneDef, MAX_REVERB_ZONE_DECAY_SECONDS, MIN_REVERB_ZONE_DECAY_SECONDS, ResolvedReverbZone, ReverbZonePreset, evaluate_reverb_zones};
#[cfg(feature = "native-audio")]
pub use mixer_graph::AudioDeviceStatus;
#[cfg(feature = "native-audio")]
pub use mixer_snapshot::MixerCurve;
#[cfg(feature = "native-audio")]
pub use residency::AudioFileClip;
pub use listener::{ListenerCandidate, ListenerFrame, listener_pose, resolve_active_listener};
#[cfg(feature = "native-audio")]
pub use scene::{AudioPlugin, AudioVoiceCommand, ExternalHeadlessAudioClock, ListenerTelemetry, begin_play_session, end_play_session, stop_all_scene_voices, sync_audio_sources_system};
#[cfg(feature = "native-audio")]
pub use streaming::{COMPRESSED_SLOT_BUDGET_BYTES, STREAM_CHUNK_FRAMES, STREAM_POOL_BUDGET_BYTES, STREAM_READAHEAD_BYTES, STREAM_RING_CAPACITY_FRAMES, STREAM_SLOT_BUDGET_BYTES, STREAM_VOICE_LIMIT};
#[cfg(feature = "native-audio")]
pub use voice::{AudioEngine, AudioStats, VOICE_LIMIT, VoiceSpatial};
#[cfg(feature = "native-audio")]
pub use voice_occlusion::VoiceOcclusion;

#[cfg(not(feature = "native-audio"))]
pub mod stub {
    use me_app::{App, Plugin};
    use me_base::Vec3;
    use me_ecs::{Entity, World};

    pub const MOCK_SAMPLE_RATE: u32 = 48_000;
    pub const VOICE_LIMIT: usize = 32;

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct PcmFrame { pub left: f32, pub right: f32 }

    #[derive(Clone, Debug, PartialEq)]
    pub struct PcmClip { pub sample_rate: u32, pub frames: Vec<PcmFrame> }

    #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
    pub enum BuiltInAudioClip { Chime, Beep }

    impl BuiltInAudioClip {
        pub fn from_name(name: &str) -> Option<Self> {
            match name { "chime" => Some(Self::Chime), "beep" => Some(Self::Beep), _ => None }
        }

        pub fn pcm(self) -> PcmClip {
            let (freq_hz, duration_sec) = match self {
                Self::Chime => (523.25_f32, 0.25_f32),
                Self::Beep => (440.0_f32, 0.15_f32),
            };
            let total = (duration_sec.max(0.01) * MOCK_SAMPLE_RATE as f32) as usize;
            let frames = (0..total).map(|i| {
                let s = (std::f32::consts::TAU * freq_hz * i as f32 / MOCK_SAMPLE_RATE as f32).sin() * 0.25;
                PcmFrame { left: s, right: s }
            }).collect();
            PcmClip { sample_rate: MOCK_SAMPLE_RATE, frames }
        }
    }

    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub enum AudioDeviceStatus { Hardware, #[default] NoDevice, DeviceLost }

    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub enum MixerCurve { #[default] Linear, Smooth }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum AudioVoiceCommand { Stop, Play, Pause, Resume, Seek(u64) }

    #[derive(Clone, Debug, PartialEq)]
    pub struct ListenerTelemetry {
        pub active: Option<Entity>,
        pub position: Vec3,
        pub right: Vec3,
        pub conflicts: Vec<Entity>,
        pub active_record_id: Option<u64>,
        pub tier: Option<u8>,
        pub conflict_record_ids: Vec<u64>,
    }

    impl Default for ListenerTelemetry {
        fn default() -> Self {
            Self { active: None, position: Vec3::ZERO, right: Vec3::X, conflicts: Vec::new(), active_record_id: None, tier: None, conflict_record_ids: Vec::new() }
        }
    }

    #[derive(Default)]
    pub struct AudioPlugin { pub headless: bool }

    impl Plugin for AudioPlugin {
        fn name(&self) -> &'static str { "me.audio" }
        fn build(&self, _app: &mut App) {}
    }

    pub fn sync_audio_sources_system() {}
    pub fn begin_play_session(_world: &mut World) {}
    pub fn end_play_session(_world: &mut World) {}
    pub fn stop_all_scene_voices(_world: &mut World) {}
}

#[cfg(not(feature = "native-audio"))]
pub use stub::{AudioDeviceStatus, AudioPlugin, AudioVoiceCommand, BuiltInAudioClip, ListenerTelemetry, MOCK_SAMPLE_RATE, MixerCurve, VOICE_LIMIT, begin_play_session, end_play_session, stop_all_scene_voices, sync_audio_sources_system};

#[cfg(feature = "native-audio")]
use kira::sound::static_sound::{StaticSoundData, StaticSoundSettings};
use me_base::{AssetGuid, Vec3};
use me_ecs::{Component, bevy_ecs};
#[cfg(feature = "native-audio")]
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AudioError {
    #[error("audio clip `{0}` not found")]
    ClipNotFound(String),
    #[error("audio playback failed: {0}")]
    PlayFailed(String),
    #[error("audio voice {0:?} is no longer active")]
    InvalidVoice(VoiceId),
    #[error("invalid audio voice parameter: {0}")]
    InvalidVoiceParameter(&'static str),
    #[error("unsupported audio voice operation: {0}")]
    UnsupportedVoiceOperation(&'static str),
    #[error("audio clip `{clip_id}` is not registered")]
    AssetNotLoaded { clip_id: String },
    #[error("unsupported audio clip `{clip_id}`: {detail}")]
    UnsupportedFormat { clip_id: String, detail: String },
    #[error("could not open audio clip `{clip_id}`: {reason}")]
    StreamOpenFailed { clip_id: String, reason: String },
    #[error("audio decode failed for `{clip_id}` at frame {frame_offset}: {reason}")]
    StreamDecodeFailed { clip_id: String, frame_offset: u64, reason: String },
    #[error("{pool} audio voice capacity reached ({active}/{limit})")]
    VoiceLimitExceeded { pool: &'static str, active: usize, limit: usize },
    #[error("audio backend command queue is full: {operation}")]
    BackendCommandOverflow { operation: &'static str },
    #[error("audio preview is only available in Edit mode")]
    InvalidSession,
    #[error("audio mixer group {0:?} not found")]
    MixerGroupNotFound(MixerGroupId),
    #[error("audio mixer snapshot `{0}` not found")]
    SnapshotNotFound(String),
    #[error("invalid audio mixer configuration: {0}")]
    InvalidMixer(String),
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub enum AudioClipRef {
    #[default]
    None,
    BuiltIn(String),
    Asset { guid: AssetGuid, path: String },
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub enum AudioBus {
    Master,
    #[serde(alias = "Bgm")]
    Music,
    #[default]
    Sfx,
    Ui,
}

impl AudioBus {
    pub const ALL: [Self; 4] = [Self::Master, Self::Music, Self::Sfx, Self::Ui];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BusState {
    pub volume: f32,
    pub muted: bool,
}

impl Default for BusState {
    fn default() -> Self { Self { volume: 1.0, muted: false } }
}

impl BusState {
    pub fn effective_gain(self) -> f32 { if self.muted { 0.0 } else { self.volume } }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BusTelemetry {
    pub bus: AudioBus,
    pub state: BusState,
    pub effective_gain: f32,
    pub active_voices: usize,
    pub editor_muted: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AudioSessionMode { #[default] Edit, Play }

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PlaybackState { #[default] Stopped, Playing, Paused }

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum VoiceLimitPolicy { #[default] StealLowestPriority, RejectWhenFull }

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct VoiceId(pub u64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceTelemetry {
    pub id: VoiceId,
    pub state: PlaybackState,
    pub load_type: AudioLoadType,
    pub cursor: u64,
    pub total_frames: u64,
    pub sample_rate: u32,
    pub bus: AudioBus,
    pub loop_count: u64,
    pub underrun_count: u64,
    pub buffered_frames: usize,
    pub stream_reserved_bytes: usize,
    pub paused_by_editor_session: bool,
    pub fault_fade_frames: u32,
    pub error: Option<AudioError>,
    pub stream: Option<StreamTelemetry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamTelemetry {
    pub backing_file: Option<std::path::PathBuf>,
    pub payload_offset: u64,
    pub payload_bytes: u64,
    pub bytes_read: u64,
    pub decoder_bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceParams {
    pub bus: AudioBus,
    pub volume: f32,
    pub pan: f32,
    pub pitch: f64,
    pub looping: bool,
    pub loop_region: Option<[u64; 2]>,
    pub priority: u8,
}

impl Default for VoiceParams {
    fn default() -> Self { Self { bus: AudioBus::Sfx, volume: 1.0, pan: 0.0, pitch: 1.0, looping: false, loop_region: None, priority: 128 } }
}

impl VoiceParams {
    pub fn from_source(source: &AudioSource, gain: f32, pan: f32) -> Self {
        Self { bus: source.bus, volume: gain, pan, pitch: source.pitch, looping: source.looping, loop_region: source.loop_region, priority: source.priority }
    }

    pub(crate) fn region(self, total: u64) -> Option<[u64; 2]> {
        if !self.looping || total == 0 { return None; }
        let [start, end] = self.loop_region.unwrap_or([0, total]);
        let end = end.min(total);
        Some(if start < end { [start, end] } else { [0, total] })
    }
}

#[derive(Component, Clone, Copy, Debug)]
pub struct AudioListener { pub enabled: bool }

impl Default for AudioListener {
    fn default() -> Self { Self { enabled: true } }
}

/// Enabled listener used by existing presence-only scene and transaction constructors.
#[allow(non_upper_case_globals)]
pub const AudioListener: AudioListener = AudioListener { enabled: true };

#[derive(Component, Clone, Debug, PartialEq)]
pub struct AudioSource {
    pub output_group: Option<MixerGroupRef>,
    pub clip: AudioClipRef,
    pub clip_id: String,
    pub bus: AudioBus,
    pub volume: f32,
    pub pitch: f64,
    pub looping: bool,
    pub loop_region: Option<[u64; 2]>,
    pub priority: u8,
    pub play_on_awake: bool,
    pub spatial: bool,
    pub min_distance: f32,
    pub max_distance: f32,
    pub play_requested: bool,
}

impl Default for AudioSource {
    fn default() -> Self {
        Self {
            output_group: None, clip: AudioClipRef::None, clip_id: String::new(), bus: AudioBus::Sfx, volume: 1.0, pitch: 1.0,
            looping: false, loop_region: None, priority: 128, play_on_awake: false, spatial: true,
            min_distance: 1.0, max_distance: 40.0, play_requested: false,
        }
    }
}

impl AudioSource {
    pub fn one_shot_2d_gain(&self, volume_scale: f32) -> f32 {
        if !volume_scale.is_finite() {
            return 0.0;
        }
        sanitize_gain(self.volume) * volume_scale.clamp(0.0, 1.0)
    }

    pub fn effective_gain_pan(&self, listener: &ListenerTelemetry, position: Vec3) -> (f32, f32) {
        let volume = sanitize_gain(self.volume);
        if !self.spatial { return (volume, 0.0); }
        let (gain, pan) = evaluate_source_spatial(listener.position, listener.right, position, self.min_distance, self.max_distance);
        let gain = gain * volume;
        (if linear_to_decibels(gain) <= -60.0 { 0.0 } else { gain }, pan)
    }
}

#[inline]
pub fn linear_to_decibels(linear: f32) -> f32 {
    if linear <= 1e-4 { -80.0 } else { 20.0 * linear.log10() }
}

pub const MIN_PITCH: f64 = 0.05;
pub const MAX_PITCH: f64 = 4.0;

pub fn sanitize_pitch(pitch: f64) -> f64 {
    if pitch.is_finite() { pitch.clamp(MIN_PITCH, MAX_PITCH) } else { 1.0 }
}

pub(crate) fn sanitize_gain(gain: f32) -> f32 {
    if gain.is_finite() { gain.clamp(0.0, 2.0) } else { 1.0 }
}

/// Distance falloff and stereo pan in world space.
pub fn compute_spatial_gain_pan(listener_pos: Vec3, listener_right: Vec3, source_pos: Vec3, min_dist: f32, max_dist: f32) -> (f32, f32) {
    if !listener_pos.is_finite() || !source_pos.is_finite() || !min_dist.is_finite() || !max_dist.is_finite() {
        return (0.0, 0.0);
    }
    let delta = source_pos - listener_pos;
    let dist = delta.length();
    if !delta.is_finite() || !dist.is_finite() {
        return (0.0, 0.0);
    }
    let min_d = min_dist.max(0.01);
    let max_d = max_dist.max(min_d + 0.01);
    let gain = if dist <= min_d { 1.0 } else if dist >= max_d { 0.0 } else { 1.0 - (dist - min_d) / (max_d - min_d) };
    let pan = if dist > 1e-4 && listener_right.is_finite() {
        (delta / dist).dot(listener_right.normalize_or_zero()).clamp(-1.0, 1.0)
    } else {
        0.0
    };
    (gain, if pan.is_finite() { pan } else { 0.0 })
}

pub fn evaluate_source_spatial(listener_pos: Vec3, listener_right: Vec3, source_pos: Vec3, min_dist: f32, max_dist: f32) -> (f32, f32) {
    let listener_pos = if listener_pos.is_finite() { listener_pos } else { Vec3::ZERO };
    let source_pos = if source_pos.is_finite() { source_pos } else { listener_pos };
    let min_dist = if min_dist.is_finite() { min_dist.clamp(0.01, 100_000.0) } else { 1.0 };
    let lower_max = min_dist + 0.01;
    let max_dist = if max_dist.is_finite() { max_dist.clamp(lower_max, 100_000.01) } else { 40.0_f32.max(lower_max) };
    let (gain, pan) = compute_spatial_gain_pan(listener_pos, listener_right, source_pos, min_dist, max_dist);
    (gain, if pan.is_finite() { pan } else { 0.0 })
}

#[cfg(feature = "native-audio")]
pub fn generate_sine_clip(freq_hz: f32, duration_sec: f32, sample_rate: u32) -> StaticSoundData {
    let total = (duration_sec.max(0.01) * sample_rate as f32) as usize;
    let frames = (0..total).map(|i| Frame::from_mono((std::f32::consts::TAU * freq_hz * i as f32 / sample_rate as f32).sin() * 0.25)).collect::<Arc<[_]>>();
    StaticSoundData { sample_rate, frames, settings: StaticSoundSettings::default(), slice: None }
}

#[cfg(all(test, feature = "native-audio"))]
mod tests;
