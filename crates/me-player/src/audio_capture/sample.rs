//! Absolute-frame commands for the production headless mixer.

use super::{CHANNELS, MOCK_SAMPLE_RATE, STEP_FRAMES, trace::StagedReport};
use crate::audio_session::{engine, engine_mut};
use me_audio::{AudioSessionMode, AudioSource, MixerCurve};
use me_ecs::{Entity, SceneRecordId, World};
use me_project::audio_mixer::{MixerCompressorDef, MixerEchoDef, MixerGroupId, MixerLowPassDef, MixerReverbDef, PROJECT_AUDIO_MIXER_REL_PATH};
use me_script::{SceneSwitchQueue, SceneSwitchTarget};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::VecDeque, fs, path::{Path, PathBuf}};

pub(super) const VERSION: u32 = 2;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    version: u32,
    calibration_origin_frame: Option<u64>,
    actions: Vec<Action>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Action {
    frame: u64,
    action: Operation,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Operation {
    StopSource { record_id: u64 },
    SetMute { group_id: String, muted: bool },
    SetSolo { group_id: String, solo: bool },
    Snapshot { key: String, #[serde(default)] duration_frames: u32 },
    SetReverb { group_id: String, bypass: bool, wet: f32, decay_seconds: f32 },
    SetLowPass { group_id: String, cutoff_hz: f32, bypass: bool },
    SetCompressor { group_id: String, threshold_db: f32, ratio: f32, attack_ms: f32, release_ms: f32, bypass: bool },
    SetEcho { group_id: String, delay_ms: f32, feedback: f32, wet: f32, bypass: bool },
    SwitchScene { path: String },
}

impl Operation {
    fn apply(&self, world: &mut World) -> Result<(), String> {
        let parse_group = |key: &str| key.parse::<me_base::AssetGuid>().map(MixerGroupId).map_err(|error| error.to_string());
        match self {
            Self::StopSource { record_id } => {
                let mut query = world.query::<(Entity, &SceneRecordId, &AudioSource)>();
                let mut matches = query.iter(world).filter(|(_, id, _)| id.0 == *record_id);
                let (entity, _, _) = matches.next().ok_or_else(|| format!("no AudioSource with record ID {record_id}"))?;
                if matches.next().is_some() { return Err(format!("ambiguous AudioSource record ID {record_id}")); }
                engine_mut(world).stop_entity_voice(entity);
                return Ok(());
            }
            Self::Snapshot { key, duration_frames } => {
                let seconds = f64::from(*duration_frames) / f64::from(MOCK_SAMPLE_RATE);
                engine_mut(world).transition_to_snapshot(key, seconds, MixerCurve::LinearAmplitude)
            }
            Self::SetMute { group_id, muted } => engine_mut(world).set_mixer_group_muted(parse_group(group_id)?, *muted, 0.0),
            Self::SetSolo { group_id, solo } => engine_mut(world).set_mixer_group_solo(parse_group(group_id)?, *solo),
            Self::SetReverb { group_id, bypass, wet, decay_seconds } => engine_mut(world).set_mixer_group_reverb(parse_group(group_id)?, MixerReverbDef { bypass: *bypass, wet: *wet, decay_seconds: *decay_seconds }),
            Self::SetLowPass { group_id, cutoff_hz, bypass } => engine_mut(world).set_mixer_group_low_pass(parse_group(group_id)?, MixerLowPassDef { cutoff_hz: *cutoff_hz, bypass: *bypass }),
            Self::SetCompressor { group_id, threshold_db, ratio, attack_ms, release_ms, bypass } => {
                let compressor = MixerCompressorDef { threshold_db: *threshold_db, ratio: *ratio, attack_ms: *attack_ms, release_ms: *release_ms, bypass: *bypass };
                engine_mut(world).set_mixer_group_compressor(parse_group(group_id)?, compressor)
            }
            Self::SetEcho { group_id, delay_ms, feedback, wet, bypass } => engine_mut(world).set_mixer_group_echo(parse_group(group_id)?, MixerEchoDef { delay_ms: *delay_ms, feedback: *feedback, wet: *wet, bypass: *bypass }),
            Self::SwitchScene { path } => {
                let mut queue = world.get_resource_mut::<SceneSwitchQueue>().ok_or("missing runtime scene catalog")?;
                if !queue.request(SceneSwitchTarget::PathOrName(path.clone())) { return Err("scene switch rejected".into()); }
                let change = crate::scene_switch::advance_with(world, |_, _| Ok(()));
                if let Some(error) = &world.resource::<SceneSwitchQueue>().last_error { return Err(error.to_string()); }
                if change != Some(me_scene::scene_switch::SceneChangeKind::Single) { return Err("scene switch was not applied".into()); }
                return Ok(());
            }
        }.map_err(|error| error.to_string())
    }
}

#[derive(Serialize)]
struct AppliedAction {
    actual_frame: u64,
    #[serde(flatten)]
    scheduled: Action,
    state: Value,
}

pub(super) struct SampleCapture {
    pending: VecDeque<Action>,
    applied: Vec<AppliedAction>,
    frames: u64,
    render_origin: u64,
    total_frames: u64,
    calibration_origin_frame: Option<u64>,
    first_nonzero_frame_by_channel: [Option<u64>; CHANNELS],
    output: PathBuf,
    mixer_path: PathBuf,
    mixer_bytes: Option<Vec<u8>>,
    start_state: Value,
}

impl SampleCapture {
    pub(super) fn load(bytes: &[u8], output: &Path, steps: u32, project: &Path) -> Result<Self, String> {
        let plan: Plan = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
        if plan.version != VERSION { return Err(format!("expected version {VERSION}, got {}", plan.version)); }
        let total_frames = u64::from(steps) * STEP_FRAMES as u64;
        if let Some(frame) = plan.calibration_origin_frame && frame >= total_frames {
            return Err(format!("calibration origin {frame} is outside 0..{total_frames}"));
        }
        let mut previous = 0;
        for (index, action) in plan.actions.iter().enumerate() {
            let frame = action.frame;
            if frame < previous || frame >= total_frames {
                return Err(format!("action {} frame {frame} must be ordered and inside 0..{total_frames}", index + 1));
            }
            if let Operation::Snapshot { duration_frames, .. } = action.action && duration_frames > 3600 * MOCK_SAMPLE_RATE {
                return Err(format!("action {} snapshot duration exceeds 3600 seconds", index + 1));
            }
            if matches!(action.action, Operation::SwitchScene { .. }) && frame % STEP_FRAMES as u64 != 0 {
                return Err(format!("action {} scene switch at frame {frame} must be on a fixed-step boundary", index + 1));
            }
            previous = frame;
        }
        let mixer_path = project.join(PROJECT_AUDIO_MIXER_REL_PATH);
        let mixer_bytes = read_mixer(&mixer_path)?;
        Ok(Self { pending: plan.actions.into(), applied: Vec::new(), frames: 0, render_origin: 0, total_frames,
            calibration_origin_frame: plan.calibration_origin_frame, first_nonzero_frame_by_channel: [None; CHANNELS], output: output.into(),
            mixer_path, mixer_bytes, start_state: Value::Null })
    }

    pub(super) fn begin(&mut self, world: &World) {
        self.render_origin = engine(world).stats().mock_frames;
        self.start_state = observe(world);
    }

    pub(super) fn before_step(&mut self, world: &mut World) -> Result<(), String> {
        // Tick the new scene at the switch boundary. Apply earlier commands at that frame in plan order.
        let boundary = self.pending.iter().take_while(|action| action.frame == self.frames);
        if let Some(last_switch) = boundary.enumerate().filter(|(_, action)| matches!(action.action, Operation::SwitchScene { .. })).map(|(index, _)| index).last() {
            for _ in 0..=last_switch { self.apply_next(world)?; }
        }
        Ok(())
    }

    pub(super) fn render_step(&mut self, world: &mut World, pcm: &mut [f32]) -> Result<(), String> {
        let start = self.frames;
        let end = start + STEP_FRAMES as u64;
        // Render each half-open range, then submit all commands before the sample at their boundary.
        while let Some(frame) = self.pending.front().map(|action| action.frame).filter(|&frame| frame < end) {
            self.render_to(world, start, frame, pcm)?;
            self.apply_next(world)?;
        }
        self.render_to(world, start, end, pcm)?;
        for (channel, first) in self.first_nonzero_frame_by_channel.iter_mut().enumerate().filter(|(_, first)| first.is_none()) {
            *first = pcm.chunks_exact(CHANNELS).position(|frame| frame[channel] != 0.0).map(|offset| start + offset as u64);
        }
        Ok(())
    }

    fn apply_next(&mut self, world: &mut World) -> Result<(), String> {
        let scheduled = self.pending.pop_front().unwrap();
        let frame = scheduled.frame;
        let actual_frame = self.clock_at(world, frame)?;
        scheduled.action.apply(world).map_err(|error| format!("audio capture action {} at frame {frame}: {error}", self.applied.len() + 1))?;
        self.applied.push(AppliedAction { actual_frame, scheduled, state: observe(world) });
        Ok(())
    }

    fn clock_at(&self, world: &World, frame: u64) -> Result<u64, String> {
        let actual = engine(world).stats().mock_frames.checked_sub(self.render_origin);
        actual.filter(|&actual| actual == frame).ok_or_else(|| format!("production mixer clock mismatch at frame {frame}: {actual:?}"))
    }

    fn render_to(&mut self, world: &mut World, start: u64, end: u64, pcm: &mut [f32]) -> Result<(), String> {
        if self.frames == end { return Ok(()); }
        let from = (self.frames - start) as usize * CHANNELS;
        let to = (end - start) as usize * CHANNELS;
        if engine(world).device_status() != me_audio::AudioDeviceStatus::Headless { return Err("sample capture lost the headless backend".into()); }
        let rendered = engine_mut(world).render_mock_into(&mut pcm[from..to]);
        self.frames += rendered as u64;
        if self.frames != end { return Err(format!("sample capture reached frame {}, expected {end}", self.frames)); }
        Ok(())
    }

    pub(super) fn finish(self, world: &World) -> Result<StagedReport, String> {
        if self.frames != self.total_frames { return Err(format!("sample capture rendered {} of {} frames", self.frames, self.total_frames)); }
        self.clock_at(world, self.total_frames)?;
        if read_mixer(&self.mixer_path)? != self.mixer_bytes { return Err("capture changed the package Mixer file".into()); }
        let report = StagedReport::new(self.output)?;
        let receipt = json!({
            "version": VERSION, "host": "player", "process_id": std::process::id(), "step_hz": 60, "sample_rate": MOCK_SAMPLE_RATE, "channels": CHANNELS,
            "frames_per_step": STEP_FRAMES, "frame_count": self.frames, "sample_count": self.frames * CHANNELS as u64,
            "first_capture_frame": 0, "calibration_origin_frame": self.calibration_origin_frame,
            "first_nonzero_frame_by_channel": self.first_nonzero_frame_by_channel, "actions": self.applied,
            "mixer_file_present": self.mixer_bytes.is_some(), "mixer_file_unchanged": true,
            "start_state": self.start_state, "end_state": observe(world),
        });
        let writer = fs::File::create(report.temporary()).map_err(|error| report.error(error))?;
        serde_json::to_writer(writer, &receipt).map_err(|error| report.error(error))?;
        Ok(report)
    }
}

fn observe(world: &World) -> Value {
    let audio = engine(world);
    json!({"playing": audio.session_mode() == AudioSessionMode::Play, "paused": audio.session_paused(),
        "mock_frames": audio.stats().mock_frames, "snapshot": audio.active_mixer_snapshot().1,
        "scene": world.get_resource::<SceneSwitchQueue>().map(|queue| &queue.current.path)})
}

fn read_mixer(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("read {}: {error}", path.display())),
    }
}
