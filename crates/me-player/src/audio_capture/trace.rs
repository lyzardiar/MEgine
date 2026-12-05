//! Fixed-step fixture operations and telemetry for the production audio capture.

use super::{CHANNELS, MOCK_SAMPLE_RATE, STEP_FRAMES};
use crate::{audio_session::{engine, engine_mut}, create_output_parent};
use me_audio::{AudioListener, AudioSource, AudioVoiceCommand, PlaybackState};
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, SceneActive, SceneRecordId, World, WorldTransform};
use me_project::StagingDir;
use me_render::Camera3D;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{collections::{BTreeMap, BTreeSet}, fs, io::{BufWriter, Write}, path::{Path, PathBuf}};

const VERSION: u32 = 1;
const WINDOW: std::ops::Range<usize> = 512..768;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    version: u32,
    sources: Vec<u64>,
    #[serde(default)]
    steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    step: u32,
    label: Option<String>,
    #[serde(default)]
    ops: Vec<Operation>,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Operation {
    SetPosition { record_id: u64, position: [f32; 3] },
    SetYaw { record_id: u64, degrees: f32 },
    SetCameraActive { record_id: u64, active: bool },
    SetEntityActive { record_id: u64, active: bool },
    SetListenerEnabled { record_id: u64, enabled: bool },
    PlaySource { record_id: u64 },
    RemoveListener { record_id: u64 },
    DespawnEntity { record_id: u64 },
    CreateListener { record_id: u64, position: [f32; 3] },
}

impl Operation {
    fn apply(&self, world: &mut World) -> Result<(), String> {
        match *self {
            Self::SetPosition { position, .. } | Self::CreateListener { position, .. } if !Vec3::from_array(position).is_finite() => {
                return Err("position must contain finite coordinates".into());
            }
            Self::SetYaw { degrees, .. } if !degrees.is_finite() => return Err("yaw degrees must be finite".into()),
            _ => {}
        }
        let record_id = match *self {
            Self::SetPosition { record_id, .. } | Self::SetYaw { record_id, .. } | Self::SetCameraActive { record_id, .. }
            | Self::SetEntityActive { record_id, .. } | Self::SetListenerEnabled { record_id, .. } | Self::RemoveListener { record_id }
            | Self::PlaySource { record_id } | Self::DespawnEntity { record_id } | Self::CreateListener { record_id, .. } => record_id,
        };
        let entity = resolve_entity(world, record_id)?;
        if let Self::CreateListener { position, .. } = *self {
            if entity.is_some() { return Err(format!("record ID {record_id} already exists")); }
            world.spawn((SceneRecordId(record_id), LocalTransform::from_translation(Vec3::from_array(position)),
                WorldTransform::IDENTITY, AudioListener::default()));
            return Ok(());
        }
        let entity = entity.ok_or_else(|| format!("record ID {record_id} does not exist"))?;
        let missing = |component| format!("record ID {record_id} has no {component}");
        match *self {
            Self::SetPosition { position, .. } => world.get_mut::<LocalTransform>(entity).ok_or_else(|| missing("LocalTransform"))?.translation = position,
            Self::SetYaw { degrees, .. } => {
                world.get_mut::<LocalTransform>(entity).ok_or_else(|| missing("LocalTransform"))?.rotation = Quat::from_rotation_y(degrees.to_radians()).to_array();
            }
            Self::SetCameraActive { active, .. } => world.get_mut::<Camera3D>(entity).ok_or_else(|| missing("Camera3D"))?.active = active,
            Self::SetEntityActive { active, .. } => { world.entity_mut(entity).insert(SceneActive(active)); }
            Self::SetListenerEnabled { enabled, .. } => world.get_mut::<AudioListener>(entity).ok_or_else(|| missing("AudioListener"))?.enabled = enabled,
            Self::PlaySource { .. } => {
                world.get::<AudioSource>(entity).ok_or_else(|| missing("AudioSource"))?;
                engine_mut(world).queue_entity_voice(entity, AudioVoiceCommand::Play);
            }
            Self::RemoveListener { .. } => { world.entity_mut(entity).take::<AudioListener>().ok_or_else(|| missing("AudioListener"))?; }
            Self::DespawnEntity { .. } => {
                if world.query::<&ParentEntity>().iter(world).any(|parent| parent.0 == entity) {
                    return Err(format!("record ID {record_id} has children; despawn_entity requires a leaf"));
                }
                world.despawn(entity);
            }
            Self::CreateListener { .. } => unreachable!("handled before entity lookup"),
        }
        Ok(())
    }
}

fn resolve_entity(world: &mut World, record_id: u64) -> Result<Option<Entity>, String> {
    let mut query = world.query::<(Entity, &SceneRecordId)>();
    let mut matches = query.iter(world).filter_map(|(entity, id)| (id.0 == record_id).then_some(entity));
    let first = matches.next();
    if matches.next().is_some() { return Err(format!("record ID {record_id} is ambiguous")); }
    Ok(first)
}

pub(super) struct CaptureTrace {
    steps: BTreeMap<u32, Step>,
    sources: Vec<u64>,
    output: PathBuf,
}

impl CaptureTrace {
    pub(super) fn load(input: &Path, output: &Path, steps: u32) -> Result<Self, String> {
        let invalid = |error| format!("audio capture actions {}: {error}", input.display());
        let reader = fs::File::open(input).map_err(|error| invalid(error.to_string()))?;
        let plan: Plan = serde_json::from_reader(std::io::BufReader::new(reader)).map_err(|error| invalid(error.to_string()))?;
        if plan.version != VERSION { return Err(invalid(format!("expected version {VERSION}, got {}", plan.version))); }
        if plan.sources.is_empty() || plan.sources.iter().collect::<BTreeSet<_>>().len() != plan.sources.len() {
            return Err(invalid("sources must contain distinct AudioSource record IDs".into()));
        }
        let mut schedule = BTreeMap::new();
        for row in plan.steps {
            let step = row.step;
            if step == 0 || step > steps { return Err(invalid(format!("step {step} is outside 1..={steps}"))); }
            if schedule.insert(step, row).is_some() { return Err(invalid(format!("duplicate step {step}"))); }
        }
        Ok(Self { steps: schedule, sources: plan.sources, output: output.into() })
    }

    pub(super) fn begin(self, world: &mut World) -> Result<TraceWriter, String> {
        let sources = self.sources.iter().map(|&id| {
            let entity = resolve_entity(world, id)?.filter(|&entity| world.get::<AudioSource>(entity).is_some())
                .ok_or_else(|| format!("audio capture source record ID {id} does not have an AudioSource"))?;
            Ok((id, entity))
        }).collect::<Result<Vec<_>, String>>()?;
        create_output_parent(&self.output)?;
        let parent = self.output.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let stage = StagingDir::new(parent).map_err(|error| error.to_string())?;
        let report = StagedReport { stage, output: self.output };
        let mut writer = BufWriter::new(fs::File::create(report.temporary()).map_err(|error| report.error(error))?);
        write!(writer, "{{\"version\":{VERSION},\"step_hz\":60,\"sample_rate\":{MOCK_SAMPLE_RATE},\"frames_per_step\":{STEP_FRAMES},\"window\":[{},{}],\"steps\":[", WINDOW.start, WINDOW.end)
            .map_err(|error| report.error(error))?;
        Ok(TraceWriter { sources, steps: self.steps, report, writer })
    }
}

pub(super) struct StagedReport {
    stage: StagingDir,
    output: PathBuf,
}

impl StagedReport {
    fn temporary(&self) -> PathBuf { self.stage.path().join("capture.json") }
    fn error(&self, error: impl std::fmt::Display) -> String { format!("write {}: {error}", self.output.display()) }
    pub(super) fn publish(self) -> Result<(), String> { fs::rename(self.temporary(), &self.output).map_err(|error| self.error(error)) }
}

pub(super) struct TraceWriter {
    sources: Vec<(u64, Entity)>,
    steps: BTreeMap<u32, Step>,
    report: StagedReport,
    writer: BufWriter<fs::File>,
}

impl TraceWriter {
    pub(super) fn apply(&self, world: &mut World, step: u32) -> Result<(), String> {
        if let Some(row) = self.steps.get(&step) {
            for (index, operation) in row.ops.iter().enumerate() {
                operation.apply(world).map_err(|error| format!("audio capture step {step}, op {}: {error}", index + 1))?;
            }
        }
        Ok(())
    }

    pub(super) fn record(&mut self, world: &World, step: u32, pcm: &[f32]) -> Result<(), String> {
        let audio = engine(world);
        let listener = audio.listener_telemetry();
        let row = self.steps.get(&step);
        let voices = self.sources.iter().map(|&(record_id, entity)| {
            let voice = audio.entity_voice_telemetry(entity);
            json!({
                "record_id": record_id,
                "voice_id": voice.as_ref().map(|voice| voice.id.0),
                "cursor": voice.as_ref().map(|voice| voice.cursor),
                "loop_count": voice.as_ref().map(|voice| voice.loop_count),
                "state": match voice.map(|voice| voice.state) {
                    Some(PlaybackState::Playing) => "Playing",
                    Some(PlaybackState::Paused) => "Paused",
                    Some(PlaybackState::Stopped) | None => "Stopped",
                },
            })
        }).collect::<Vec<_>>();
        let (peak, rms) = window_metrics(pcm);
        let trace = json!({
            "step": step,
            "label": row.and_then(|row| row.label.as_deref()),
            "ops": row.map_or(&[][..], |row| row.ops.as_slice()),
            "listener": {
                "active_record_id": listener.active_record_id,
                "tier": listener.tier,
                "conflict_record_ids": listener.conflict_record_ids,
                "fallback_origin": listener.active_record_id.is_none(),
                "position": listener.position.to_array(),
                "right": listener.right.to_array(),
            },
            "voices": voices,
            "peak": peak,
            "rms": rms,
        });
        self.writer.write_all(if step == 1 { b"\n" } else { b",\n" }).map_err(|error| self.report.error(error))?;
        serde_json::to_writer(&mut self.writer, &trace).map_err(|error| self.report.error(error))
    }

    pub(super) fn finish(mut self) -> Result<StagedReport, String> {
        self.writer.write_all(b"\n]}\n").and_then(|()| self.writer.flush()).map_err(|error| self.report.error(error))?;
        Ok(self.report)
    }
}

fn window_metrics(pcm: &[f32]) -> ([f32; CHANNELS], [f64; CHANNELS]) {
    let mut peak = [0.0_f32; CHANNELS];
    let mut squared = [0.0; CHANNELS];
    for frame in pcm[WINDOW.start * CHANNELS..WINDOW.end * CHANNELS].chunks_exact(CHANNELS) {
        for (channel, &sample) in frame.iter().enumerate() {
            peak[channel] = peak[channel].max(sample.abs());
            squared[channel] += f64::from(sample).powi(2);
        }
    }
    (peak, squared.map(|sum| (sum / WINDOW.len() as f64).sqrt()))
}
