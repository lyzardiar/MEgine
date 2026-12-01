//! MEngine v2 Layer-4 Spatial Audio crate (`me-audio`), built on Kira with automatic
//! headless fallback, bounded LRU clip cache, and ECS spatial listener/emitter sync.

use kira::backend::cpal::CpalBackend;
use kira::backend::mock::{MockBackend, MockBackendSettings};
use kira::sound::static_sound::{StaticSoundData, StaticSoundSettings};
use kira::{AudioManager, AudioManagerSettings, Decibels, Frame, Panning};
use me_app::{App, Plugin, Stage};
use me_base::Vec3;
use me_ecs::{bevy_ecs, Component, Query, WorldTransform};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error("audio clip `{0}` not found")]
    ClipNotFound(String),
    #[error("audio playback failed: {0}")]
    PlayFailed(String),
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct AudioListener;

#[derive(Component, Clone, Debug)]
pub struct AudioSource {
    pub clip_id: String,
    pub volume: f32,
    pub pitch: f64,
    pub spatial: bool,
    pub min_distance: f32,
    pub max_distance: f32,
    pub play_requested: bool,
}

impl Default for AudioSource {
    fn default() -> Self {
        Self {
            clip_id: String::new(),
            volume: 1.0,
            pitch: 1.0,
            spatial: true,
            min_distance: 1.0,
            max_distance: 40.0,
            play_requested: false,
        }
    }
}

enum AudioBackend {
    Cpal(Box<AudioManager<CpalBackend>>),
    Mock(Box<AudioManager<MockBackend>>),
}

struct CachedClip {
    data: StaticSoundData,
    bytes: usize,
}

/// Bounded-memory audio manager supporting live hardware (`cpal`) and headless (`mock`) backends.
pub struct AudioEngine {
    backend: AudioBackend,
    clips: HashMap<String, CachedClip>,
    lru: VecDeque<String>,
    cached_bytes: usize,
    max_cache_bytes: usize,
    max_clips: usize,
    played_count: u64,
}

impl AudioEngine {
    /// Attempt to open the system audio device; cleanly fall back to headless `MockBackend`.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_auto() -> Self {
        match AudioManager::<CpalBackend>::new(AudioManagerSettings::default()) {
            Ok(mgr) => {
                tracing::info!("initialized me-audio with CpalBackend");
                Self::with_backend(AudioBackend::Cpal(Box::new(mgr)))
            }
            Err(err) => {
                tracing::warn!(error = %err, "no audio output device; falling back to MockBackend");
                Self::new_headless()
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn new_auto() -> Self { Self::new_headless() }

    /// Call within the first browser input gesture. Leave the silent mixer
    /// installed if opening WebAudio fails.
    #[cfg(target_arch = "wasm32")]
    pub fn try_activate_web_audio(&mut self) -> Result<(), AudioError> {
        if !self.is_headless() { return Ok(()); }
        let manager = AudioManager::<CpalBackend>::new(AudioManagerSettings::default())
            .map_err(|error| AudioError::PlayFailed(error.to_string()))?;
        self.backend = AudioBackend::Cpal(Box::new(manager));
        Ok(())
    }

    /// Deterministic headless audio engine (ideal for CI, servers, and headless MCP runs).
    pub fn new_headless() -> Self {
        let mgr = AudioManager::<MockBackend>::new(AudioManagerSettings {
            backend_settings: MockBackendSettings { sample_rate: 48_000 },
            ..Default::default()
        })
        .expect("MockBackend initialization cannot fail");
        Self::with_backend(AudioBackend::Mock(Box::new(mgr)))
    }

    fn with_backend(backend: AudioBackend) -> Self {
        Self {
            backend,
            clips: HashMap::new(),
            lru: VecDeque::new(),
            cached_bytes: 0,
            max_cache_bytes: 128 * 1024 * 1024,
            max_clips: 256,
            played_count: 0,
        }
    }

    pub fn is_headless(&self) -> bool {
        matches!(self.backend, AudioBackend::Mock(_))
    }

    pub fn set_cache_limits(&mut self, max_bytes: usize, max_clips: usize) {
        self.max_cache_bytes = max_bytes.max(1);
        self.max_clips = max_clips.max(1);
        self.evict_if_needed();
    }

    pub fn cached_clip_count(&self) -> usize {
        self.clips.len()
    }

    pub fn cached_bytes(&self) -> usize {
        self.cached_bytes
    }

    pub fn played_count(&self) -> u64 {
        self.played_count
    }

    pub fn register_clip(&mut self, id: impl Into<String>, data: StaticSoundData) {
        let id = id.into();
        let bytes = data.frames.len() * std::mem::size_of::<Frame>();
        if let Some(old) = self.clips.remove(&id) {
            self.cached_bytes = self.cached_bytes.saturating_sub(old.bytes);
            self.lru.retain(|k| k != &id);
        }
        self.clips.insert(id.clone(), CachedClip { data, bytes });
        self.lru.push_back(id);
        self.cached_bytes += bytes;
        self.evict_if_needed();
    }

    fn evict_if_needed(&mut self) {
        while self.clips.len() > self.max_clips || self.cached_bytes > self.max_cache_bytes {
            let Some(oldest) = self.lru.pop_front() else {
                break;
            };
            if let Some(removed) = self.clips.remove(&oldest) {
                self.cached_bytes = self.cached_bytes.saturating_sub(removed.bytes);
            }
        }
    }

    pub fn play_clip(
        &mut self,
        id: &str,
        linear_gain: f32,
        pan: f32,
        pitch: f64,
    ) -> Result<(), AudioError> {
        let clip = self
            .clips
            .get(id)
            .ok_or_else(|| AudioError::ClipNotFound(id.to_string()))?;
        let db = linear_to_decibels(linear_gain);
        let settings = StaticSoundSettings::new()
            .volume(Decibels(db))
            .panning(Panning(pan.clamp(-1.0, 1.0)))
            .playback_rate(pitch.max(0.05));
        let sound = clip.data.with_settings(settings);
        match &mut self.backend {
            AudioBackend::Cpal(mgr) => {
                mgr.play(sound)
                    .map_err(|e| AudioError::PlayFailed(e.to_string()))?;
            }
            AudioBackend::Mock(mgr) => {
                mgr.play(sound)
                    .map_err(|e| AudioError::PlayFailed(e.to_string()))?;
            }
        }
        self.played_count += 1;
        Ok(())
    }
}

#[inline]
pub fn linear_to_decibels(linear: f32) -> f32 {
    if linear <= 1e-4 {
        -80.0
    } else {
        20.0 * linear.log10()
    }
}

/// Compute inverse-distance spatial attenuation gain `[0, 1]` and stereo pan `[-1, 1]`.
pub fn compute_spatial_gain_pan(
    listener_pos: Vec3,
    listener_right: Vec3,
    source_pos: Vec3,
    min_dist: f32,
    max_dist: f32,
) -> (f32, f32) {
    let delta = source_pos - listener_pos;
    let dist = delta.length();
    let min_d = min_dist.max(0.01);
    let max_d = max_dist.max(min_d + 0.01);
    let gain = if dist <= min_d {
        1.0
    } else if dist >= max_d {
        0.0
    } else {
        1.0 - (dist - min_d) / (max_d - min_d)
    };
    let pan = if dist > 1e-4 {
        (delta / dist).dot(listener_right.normalize_or_zero()).clamp(-1.0, 1.0)
    } else {
        0.0
    };
    (gain, pan)
}

/// Generate a procedural mono-to-stereo sine wave clip for zero-asset testing & UI feedback.
pub fn generate_sine_clip(freq_hz: f32, duration_sec: f32, sample_rate: u32) -> StaticSoundData {
    let total = ((duration_sec.max(0.01)) * sample_rate as f32) as usize;
    let mut frames = Vec::with_capacity(total);
    for i in 0..total {
        let t = i as f32 / sample_rate as f32;
        let s = (2.0 * std::f32::consts::PI * freq_hz * t).sin() * 0.25;
        frames.push(Frame::new(s, s));
    }
    StaticSoundData {
        sample_rate,
        frames: Arc::from(frames),
        settings: StaticSoundSettings::default(),
        slice: None,
    }
}

pub fn sync_audio_sources_system(
    mut engine: Option<me_ecs::NonSendMut<AudioEngine>>,
    q_listener: Query<&WorldTransform, me_ecs::With<AudioListener>>,
    mut q_sources: Query<(&WorldTransform, &mut AudioSource)>,
) {
    let Some(engine) = engine.as_deref_mut() else {
        return;
    };
    let (listener_pos, listener_right) = q_listener
        .iter()
        .next()
        .map(|wt| {
            let right = Vec3::new(wt.matrix[0], wt.matrix[1], wt.matrix[2]);
            (wt.translation(), if right.length_squared() > 1e-4 { right } else { Vec3::X })
        })
        .unwrap_or((Vec3::ZERO, Vec3::X));

    for (wt, mut src) in &mut q_sources {
        if !src.play_requested {
            continue;
        }
        src.play_requested = false;
        let (gain, pan) = if src.spatial {
            let (g, p) = compute_spatial_gain_pan(
                listener_pos,
                listener_right,
                wt.translation(),
                src.min_distance,
                src.max_distance,
            );
            (g * src.volume, p)
        } else {
            (src.volume, 0.0)
        };
        if let Err(err) = engine.play_clip(&src.clip_id, gain, pan, src.pitch) {
            tracing::warn!(clip = %src.clip_id, error = %err, "failed to play AudioSource");
        }
    }
}

/// Plugin installing `AudioEngine` (headless or hardware) and `Stage::PostUpdate` spatial sync.
#[derive(Default)]
pub struct AudioPlugin {
    pub headless: bool,
}

impl Plugin for AudioPlugin {
    fn name(&self) -> &'static str {
        "me.audio"
    }

    fn build(&self, app: &mut App) {
        let engine = if self.headless {
            AudioEngine::new_headless()
        } else {
            AudioEngine::new_auto()
        };
        app.world.insert_non_send(engine);
        app.add_systems(Stage::PostUpdate, sync_audio_sources_system);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_ecs::LocalTransform;

    #[test]
    fn headless_audio_spatial_playback_and_lru_eviction() {
        let mut app = App::new();
        app.add_plugin(AudioPlugin { headless: true });

        {
            let mut engine = app.world.non_send_mut::<AudioEngine>();
            assert!(engine.is_headless());
            engine.set_cache_limits(1024 * 1024, 2);
            engine.register_clip("c1", generate_sine_clip(440.0, 0.05, 48_000));
            engine.register_clip("c2", generate_sine_clip(660.0, 0.05, 48_000));
            engine.register_clip("beep", generate_sine_clip(880.0, 0.05, 48_000));
            assert_eq!(engine.cached_clip_count(), 2); // c1 evicted
        }

        app.world
            .spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, AudioListener));
        app.world.spawn((
            LocalTransform::from_translation(Vec3::new(10.0, 0.0, 0.0)),
            WorldTransform::IDENTITY,
            AudioSource {
                clip_id: "beep".into(),
                play_requested: true,
                ..Default::default()
            },
        ));

        app.tick(1.0 / 60.0);
        assert_eq!(app.world.non_send::<AudioEngine>().played_count(), 1);

        let (gain, pan) =
            compute_spatial_gain_pan(Vec3::ZERO, Vec3::X, Vec3::new(10.0, 0.0, 0.0), 1.0, 21.0);
        assert!((gain - 0.55).abs() < 1e-4);
        assert!((pan - 1.0).abs() < 1e-4);
    }
}
