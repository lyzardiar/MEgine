//! Headless fixed-step truth checks shared by the Editor Game and cooked Player.
mod cases;
mod truth;
#[cfg(test)]
mod tests;

use cases::Case;
use me_app::{App, PhysicsFixedUpdate, Stage, Time};
use me_ecs::{Entity, IntoScheduleConfigs, Resource, SceneRecordId, World, bevy_ecs};
use me_physics::{OneWayPlatform2D, PhysicsWorld2D};
use serde::Serialize;
use std::{ffi::OsString, path::PathBuf};

pub use crate::surface_effector_2d_probe::Host;
use crate::surface_effector_2d_probe::{Frame, IDS, normalize, sample};

const FLAG: &str = "--verify-platform-effector-2d";
const PROJECT: &str = "--platform-effector-project";
const ARCHIVE: &str = "--platform-effector-archive";
const DT: f32 = 1.0 / 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Archive {
    LegacyRon,
    LegacyBin,
    Omitted,
    Disabled,
    Enabled,
}

impl Archive {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "legacy-ron" => Ok(Self::LegacyRon),
            "legacy-bin" => Ok(Self::LegacyBin),
            "omitted" => Ok(Self::Omitted),
            "disabled" => Ok(Self::Disabled),
            "enabled" => Ok(Self::Enabled),
            _ => Err(format!("unknown archive variant {value:?}")),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::LegacyRon => "legacy-ron",
            Self::LegacyBin => "legacy-bin",
            Self::Omitted => "omitted",
            Self::Disabled => "disabled",
            Self::Enabled => "enabled",
        }
    }

    pub fn validate_source(self, editor: bool, bytes: &[u8]) -> Result<(), String> {
        let predecessor = b"MSCENE70";
        let current = crate::format::SCENE_BIN_MAGIC;
        match (editor, self) {
            (true, Self::LegacyBin) | (false, Self::LegacyRon) => Err(format!("{} is for the other runtime", self.name())),
            (false, Self::LegacyBin) if !bytes.starts_with(predecessor) => Err("legacy fixture requires a production v70 BIN".into()),
            (false, Self::Omitted | Self::Disabled | Self::Enabled) if !bytes.starts_with(current) => Err("new fixture requires a current production BIN".into()),
            (true, _) => {
                let text = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
                let versions = if self == Self::LegacyRon { 70 } else { crate::format::SCENE_SCHEMA_VERSION };
                let header = text.split_once("schema_version:").and_then(|(_, rest)| rest.split_once(','));
                if header.and_then(|(version, _)| version.trim().parse::<u32>().ok()) != Some(versions) {
                    return Err(format!("expected source RON schema {versions}"));
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

pub struct Options {
    pub output: PathBuf,
    pub project: PathBuf,
    pub archive: Option<Archive>,
}

pub fn arguments(args: &[OsString]) -> Option<Result<Options, String>> {
    args.iter().any(|arg| arg == FLAG || arg == PROJECT || arg == ARCHIVE).then(|| {
        let (mut output, mut project, mut archive, mut headless) = (None, None, None, false);
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            if arg == "--nographics" && !headless { headless = true; continue; }
            let next = args.next().filter(|value| !value.is_empty() && !value.to_string_lossy().starts_with("--"))
                .ok_or_else(|| format!("missing value for {arg:?}"))?;
            match arg.to_str() {
                Some(FLAG) if output.is_none() => output = Some(PathBuf::from(next)),
                Some(PROJECT) if project.is_none() => project = Some(PathBuf::from(next)),
                Some(ARCHIVE) if archive.is_none() => archive = Some(Archive::parse(next.to_str().ok_or("invalid archive variant")?)?),
                _ => return Err(format!("unexpected or duplicate argument {arg:?}")),
            }
        }
        if !headless { return Err(format!("{FLAG} requires --nographics")); }
        Ok(Options { output: output.ok_or("missing report path")?, project: project.ok_or("missing project path")?, archive })
    })
}

#[derive(Serialize)]
struct Report { schema: u32, host: &'static str, fixed_dt: f32, cases: Vec<Trace> }

#[derive(Serialize)]
struct Trace {
    id: &'static str,
    variant: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    authored: Option<OneWayPlatform2D>,
    passed: bool,
    error: Option<String>,
    frames: Vec<Frame>,
}

pub fn run(host: &mut impl Host, options: &Options, name: &'static str) -> Result<(), String> {
    let archive_case = options.archive.map(Case::Archive);
    let cases = archive_case.as_ref().map_or(Case::RUNTIME, std::slice::from_ref);
    let mut traces = Vec::with_capacity(cases.len());
    for &case in cases {
        let (id, variant) = case.names();
        let (authored, frames, error) = match record(host, case) {
            Ok((authored, frames)) => {
                let error = truth::check(case, &frames).err();
                (authored, frames, error)
            }
            Err(error) => (None, Vec::new(), Some(error)),
        };
        traces.push(Trace { id, variant, authored, passed: error.is_none(), error, frames });
    }
    let report = Report { schema: 1, host: name, fixed_dt: DT, cases: traces };
    let bytes = serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?;
    let output = &options.output;
    if let Some(parent) = output.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|error| format!("create {}: {error}", parent.display()))?;
    }
    std::fs::write(output, bytes).map_err(|error| format!("write {}: {error}", output.display()))?;
    let failures: Vec<_> = report.cases.iter().filter_map(|case| case.error.as_ref().map(|error| format!("{} {}: {error}", case.id, case.variant))).collect();
    let frames = report.cases.iter().map(|case| case.frames.len()).sum::<usize>();
    println!("PlatformEffector2D {name}: {} passed, {} failed, {frames} samples, {}", report.cases.len() - failures.len(), failures.len(), output.display());
    if failures.is_empty() { Ok(()) } else { Err(failures.join("\n")) }
}

#[derive(Resource)]
struct Recorder {
    case: Case,
    entities: [Entity; 2],
    step: u64,
    frames: Vec<Frame>,
    error: Option<String>,
}

#[derive(Resource)]
struct Installed;

fn record(host: &mut impl Host, case: Case) -> Result<(Option<OneWayPlatform2D>, Vec<Frame>), String> {
    let app = host.reset()?;
    if !app.world.contains_resource::<Installed>() {
        app.add_systems(Stage::FixedUpdate, before_step.after(me_script::ScriptFixedUpdate).before(PhysicsFixedUpdate));
        app.add_systems(Stage::FixedUpdate, after_step.after(PhysicsFixedUpdate).before(me_script::ScriptPhysicsEvents));
        app.world.insert_resource(Installed);
    }
    let world = &mut app.world;
    let mut entities = [None; 2];
    for (entity, id) in world.query::<(Entity, &SceneRecordId)>().iter(world) {
        if let Some(index) = IDS.iter().position(|&wanted| wanted == id.0) {
            if entities[index].replace(entity).is_some() { return Err(format!("duplicate stable ID {}", id.0)); }
        }
    }
    let entities = [entities[0].ok_or("missing platform stable ID 1")?, entities[1].ok_or("missing actor stable ID 2")?];
    let authored = case.configure(world, entities)?;
    let mut time = world.resource_mut::<Time>();
    time.fixed_dt = DT;
    time.max_fixed_substeps = 8;
    world.resource_mut::<PhysicsWorld2D>().set_step_event_capture(true);
    let mut frames = Vec::with_capacity(case.steps() as usize + 1);
    frames.push(sample(world, entities, 0)?);
    world.insert_resource(Recorder { case, entities, step: 0, frames, error: None });
    if case.multistep() {
        for _ in 0..case.steps() / 4 { host.app().tick(4.0 * DT); }
        for _ in 0..case.steps() % 4 { host.app().tick_fixed_once(); }
    } else {
        for _ in 0..case.steps() { host.app().tick_fixed_once(); }
    }

    let world = &mut host.app().world;
    let mut recorder = world.remove_resource::<Recorder>().ok_or("missing fixed-step recorder")?;
    let mut physics = world.resource_mut::<PhysicsWorld2D>();
    let captured = physics.take_step_events();
    physics.set_step_event_capture(false);
    if let Some(error) = recorder.error { return Err(error); }
    if recorder.frames.len() != case.steps() as usize + 1 || captured.len() + 1 != recorder.frames.len() {
        return Err(format!("expected {} fixed steps, observed {} frames and {} event slots", case.steps(), recorder.frames.len(), captured.len()));
    }
    for (frame, capture) in recorder.frames.iter_mut().skip(1).zip(captured) {
        if frame.step != capture.step { return Err(format!("step {} has event slot {}", frame.step, capture.step)); }
        frame.events = normalize(capture.events, entities)?;
    }
    Ok((authored, recorder.frames))
}

fn before_step(world: &mut World) {
    let Some(recorder) = world.get_resource::<Recorder>() else { return; };
    if recorder.error.is_some() { return; }
    let (case, entities, step) = (recorder.case, recorder.entities, recorder.step + 1);
    let error = case.apply(world, entities, step).err().map(|error| format!("step {step}: {error}"));
    let mut recorder = world.resource_mut::<Recorder>();
    recorder.step = step;
    recorder.error = error;
}

fn after_step(world: &mut World) {
    let Some(recorder) = world.get_resource::<Recorder>() else { return; };
    if recorder.error.is_some() { return; }
    let step = recorder.step;
    let result = sample(world, recorder.entities, step);
    let mut recorder = world.resource_mut::<Recorder>();
    match result {
        Ok(frame) => recorder.frames.push(frame),
        Err(error) => recorder.error = Some(format!("step {step}: {error}")),
    }
}
