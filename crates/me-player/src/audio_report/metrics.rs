use crate::audio_session::{engine, engine_mut};
use me_app::App;
use me_audio::{AudioStats, PlaybackState};
use me_ecs::Entity;
use serde::Serialize;

pub(super) const BLOCK: usize = 800;

#[derive(Default)]
pub(super) struct Pcm {
    count: usize,
    sums: [f64; 2],
    previous: Option<[f32; 2]>,
    seam: Option<f32>,
}

impl Pcm {
    pub(super) fn drain(&mut self, app: &mut App, start: u64, period: Option<u64>) -> Result<(), String> {
        let mut data = [0.0; BLOCK * 2];
        let frames = engine_mut(&mut app.world).drain_mock_capture(&mut data);
        for sample in data[..frames * 2].chunks_exact(2) {
            let [left, right] = [sample[0], sample[1]];
            if !left.is_finite() || !right.is_finite() { return Err("nonfinite PCM from Kira".into()); }
            let frame_no = start + self.count as u64;
            if let Some(previous) = self.previous && frame_no > 0 && period.is_some_and(|period| frame_no % period == 0) {
                let delta = (left - previous[0]).abs().max((right - previous[1]).abs());
                self.seam = Some(delta.max(self.seam.unwrap_or(0.0)));
            }
            self.sums[0] += f64::from(left).powi(2);
            self.sums[1] += f64::from(right).powi(2);
            self.previous = Some([left, right]);
            self.count += 1;
        }
        Ok(())
    }
}

#[derive(Serialize)]
pub(super) struct Point {
    state: &'static str,
    pub(super) position_frames: u64,
    pub(super) loops: u64,
    pub(super) voice_id: Option<u64>,
    fixed_steps: u32,
    pub(super) active_voices: usize,
    pub(super) active_streams: usize,
    pub(super) open_stream_files: u64,
    pub(super) cached_bytes: usize,
    compressed_cached_bytes: usize,
    active_static_pcm_bytes: usize,
    pub(super) reserved_bytes: usize,
    peak_reserved_bytes: usize,
    stream_ring_allocated_bytes: usize,
    pub(super) read_bytes: u64,
    read_ranges: Vec<[u64; 2]>,
    pub(super) file_bytes_read: u64,
    payload_offset: Option<u64>,
    payload_bytes: Option<u64>,
    pub(super) source_frames: Option<u64>,
    pub(super) source_sample_rate: Option<u32>,
    decoder_reserved_bytes: Option<usize>,
    buffered_frames: usize,
    pub(super) underruns: u64,
    pub(super) pcm_frames: usize,
    pub(super) rms: [f64; 2],
    pcm_source: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) seam_delta: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) overwrite_remove_same_stack: Option<bool>,
}

impl Point {
    pub(super) fn sample(app: &App, entity: Entity, peak: usize, fixed_steps: u32, pcm: Pcm) -> Result<Self, String> {
        let audio = engine(&app.world);
        let telemetry = audio.entity_voice_telemetry(entity);
        if let Some(error) = telemetry.as_ref().and_then(|v| v.error.as_ref()) { return Err(error.to_string()); }
        let voice = telemetry.filter(|voice| audio.entity_voice(entity) == Some(voice.id));
        let stream = voice.as_ref().and_then(|v| v.stream.as_ref());
        let stats = audio.stats();
        Ok(Self {
            state: match voice.as_ref().map_or(PlaybackState::Stopped, |v| v.state) {
                PlaybackState::Stopped => "Stopped", PlaybackState::Playing => "Playing", PlaybackState::Paused => "Paused",
            },
            position_frames: voice.as_ref().map_or(0, |v| v.cursor),
            loops: voice.as_ref().map_or(0, |v| v.loop_count),
            voice_id: voice.as_ref().map(|v| v.id.0), fixed_steps,
            active_voices: stats.active_voices,
            active_streams: stats.active_streams,
            open_stream_files: stats.open_stream_files,
            cached_bytes: stats.cached_bytes,
            compressed_cached_bytes: stats.compressed_cached_bytes,
            active_static_pcm_bytes: stats.active_static_pcm_bytes,
            reserved_bytes: stats.stream_pool_reserved_bytes,
            peak_reserved_bytes: peak.max(stats.stream_pool_reserved_bytes),
            stream_ring_allocated_bytes: stats.stream_ring_allocated_bytes,
            read_bytes: stats.file_bytes_read, read_ranges: audio.stream_read_ranges(),
            file_bytes_read: stats.file_bytes_read,
            payload_offset: stream.map(|v| v.payload_offset),
            payload_bytes: stream.map(|v| v.payload_bytes),
            source_frames: voice.as_ref().map(|v| v.total_frames),
            source_sample_rate: voice.as_ref().map(|v| v.sample_rate),
            decoder_reserved_bytes: stream.map(|v| v.decoder_bytes),
            buffered_frames: voice.as_ref().map_or(0, |v| v.buffered_frames),
            underruns: voice.as_ref().map_or(0, |v| v.underrun_count),
            pcm_frames: pcm.count,
            rms: pcm.sums.map(|sum| (sum / pcm.count.max(1) as f64).sqrt()),
            pcm_source: "KiraMockBackend",
            seam_delta: pcm.seam,
            overwrite_remove_same_stack: None,
        })
    }

    pub(super) fn verify(&self, expected: (&str, u64, u64, usize)) -> Result<(), String> {
        let got = (self.state, self.position_frames, self.loops, self.pcm_frames);
        if got != expected {
            return Err(format!("audio state/cursor/loops/PCM: got {got:?}, expected {expected:?}"));
        }
        Ok(())
    }

    pub(super) fn check_stream(&self) -> Result<(), String> {
        if self.active_voices != 1 || self.active_streams != 1 || self.open_stream_files != 1 || self.cached_bytes != 0
            || self.reserved_bytes == 0 || self.peak_reserved_bytes > me_audio::STREAM_SLOT_BUDGET_BYTES || self.underruns != 0 {
            return Err("stream exceeded the one-slot, one-handle, zero-static-cache contract".into());
        }
        Ok(())
    }
}

pub(super) fn released(stats: AudioStats, before: u64) -> Result<(), String> {
    if (stats.active_voices, stats.active_streams, stats.open_stream_files, stats.stream_pool_reserved_bytes) != (0, 0, 0, 0)
        || stats.file_bytes_read != before {
        return Err(format!("old audio survived cleanup or read after stopping: {stats:?}"));
    }
    Ok(())
}
