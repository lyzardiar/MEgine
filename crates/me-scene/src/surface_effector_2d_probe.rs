//! Schema 1 fixed-step observations shared by the Editor Game and cooked Player probes.
mod cases;

use cases::Case;
use me_app::{App, PhysicsFixedUpdate, Stage, Time};
use me_ecs::{Entity, IntoScheduleConfigs, LocalTransform, Resource, SceneRecordId, World, bevy_ecs};
use me_physics::{PhysicsEventKind, PhysicsEvents2D, PhysicsWorld2D, sample_physics_2d};
use serde::Serialize;
use std::{collections::BTreeMap, ffi::OsString, path::{Path, PathBuf}};

const FLAG: &str = "--verify-surface-effector-2d";
const PROJECT_FLAG: &str = "--surface-effector-project";
const DT: f32 = 1.0 / 60.0;
pub(crate) const IDS: [u64; 2] = [1, 2];

pub trait Host {
    fn reset(&mut self) -> Result<&mut App, String>;
    fn app(&mut self) -> &mut App;
    /// Exercise a host presentation frame with simulation paused.
    fn paused_frame(&mut self, dt: f32) -> Result<(), String>;
}

pub fn arguments(args: &[OsString]) -> Option<Result<(PathBuf, PathBuf), String>> {
    args.iter().any(|arg| arg == FLAG || arg == PROJECT_FLAG).then(|| {
        let (mut output, mut project, mut headless) = (None, None, false);
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let target = match arg.to_str() {
                Some("--nographics") if !headless => { headless = true; continue; }
                Some(FLAG) if output.is_none() => &mut output,
                Some(PROJECT_FLAG) if project.is_none() => &mut project,
                _ => return Err(format!("unexpected surface effector argument {arg:?}")),
            };
            let value = args.next().filter(|value| !value.is_empty() && !value.to_string_lossy().starts_with("--"))
                .ok_or_else(|| format!("missing path for {arg:?}"))?;
            *target = Some(PathBuf::from(value));
        }
        if !headless { return Err(format!("{FLAG} requires --nographics")); }
        Ok((output.ok_or("missing surface effector report path")?, project.ok_or("missing surface effector project path")?))
    })
}

#[derive(Serialize)]
struct Report { schema: u32, fixed_dt: f32, cases: Vec<Trace> }

#[derive(Serialize)]
struct Trace { id: &'static str, variant: &'static str, frames: Vec<Frame> }

#[derive(Serialize, PartialEq)]
pub(crate) struct Frame { pub step: u64, pub actors: BTreeMap<u64, Actor>, pub events: Vec<Event> }

#[derive(Serialize, PartialEq)]
pub(crate) struct Actor { pub position: [f32; 2], pub velocity: [f32; 2] }

#[derive(Serialize, PartialEq)]
pub(crate) struct Event { pub kind: &'static str, pub a: u64, pub b: u64, point: Option<[f32; 2]>, pub normal: Option<[f32; 2]> }

pub fn run(host: &mut impl Host, output: &Path) -> Result<(), String> {
    let mut traces = Vec::with_capacity(Case::ALL.len());
    for case in Case::ALL {
        traces.push(record(host, case).map_err(|error| format!("{} {}: {error}", case.id(), case.variant()))?);
    }
    let count = traces.iter().map(|trace| trace.frames.len()).sum::<usize>();
    let report = Report { schema: 1, fixed_dt: DT, cases: traces };
    let bytes = serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?;
    if let Some(parent) = output.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|error| format!("create {}: {error}", parent.display()))?;
    }
    std::fs::write(output, bytes).map_err(|error| format!("write {}: {error}", output.display()))?;
    println!("SurfaceEffector2D: {} variants, {count} fixed-step samples, {}", report.cases.len(), output.display());
    Ok(())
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

fn record(host: &mut impl Host, case: Case) -> Result<Trace, String> {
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
    case.configure(world, entities)?;
    let mut time = world.resource_mut::<Time>();
    time.fixed_dt = DT;
    time.max_fixed_substeps = 8;
    world.resource_mut::<PhysicsWorld2D>().set_step_event_capture(true);
    let mut frames = Vec::with_capacity(case.steps() as usize + 1);
    frames.push(sample(world, entities, 0)?);
    world.insert_resource(Recorder { case, entities, step: 0, frames, error: None });

    let input = (|| {
        if case == Case::PositiveMultistep {
            // Four fixed steps per input, including a batch spanning the speed change at step 61.
            for _ in 0..14 { host.app().tick(DT * 4.0); }
            let before = sample(&host.app().world, entities, 56)?;
            host.paused_frame(DT * 4.0)?;
            if sample(&host.app().world, entities, 56)? != before { return Err("paused frame changed the fixed-step pose".into()); }
            host.app().tick(DT * 2.0);
            for _ in 0..15 { host.app().tick(DT * 4.0); }
            host.app().tick(DT * 2.0);
        } else {
            for _ in 0..case.steps() { host.app().tick_fixed_once(); }
        }
        Ok::<(), String>(())
    })();

    let world = &mut host.app().world;
    let mut recorder = world.remove_resource::<Recorder>().ok_or("missing fixed-step recorder")?;
    let mut physics = world.resource_mut::<PhysicsWorld2D>();
    let captured = physics.take_step_events();
    physics.set_step_event_capture(false);
    input?;
    if let Some(error) = recorder.error { return Err(error); }
    if recorder.frames.len() != case.steps() as usize + 1 || captured.len() + 1 != recorder.frames.len() {
        return Err(format!("expected {} fixed steps, observed {} frames and {} event slots", case.steps(), recorder.frames.len(), captured.len()));
    }
    for (frame, capture) in recorder.frames.iter_mut().skip(1).zip(captured) {
        if frame.step != capture.step { return Err(format!("step {} has event slot {}", frame.step, capture.step)); }
        frame.events = normalize(capture.events, entities)?;
    }
    Ok(Trace { id: case.id(), variant: case.variant(), frames: recorder.frames })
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
    let result = sample(world, recorder.entities, step)
        .and_then(|frame| recorder.case.check_step(world, recorder.entities, step).map(|()| frame));
    let mut recorder = world.resource_mut::<Recorder>();
    match result {
        Ok(frame) => recorder.frames.push(frame),
        Err(error) => recorder.error = Some(format!("step {step}: {error}")),
    }
}

pub(crate) fn sample(world: &World, entities: [Entity; 2], step: u64) -> Result<Frame, String> {
    let physics = sample_physics_2d(world, &[], &[], &entities);
    if physics.fixed_step != step { return Err(format!("expected fixed step {step}, observed {}", physics.fixed_step)); }
    let target = physics.bodies[1].ok_or("missing actor physics body")?;
    let platform = world.get::<LocalTransform>(entities[0]).ok_or("missing platform transform")?;
    let [x, y, _] = platform.translation;
    // The fixture platform stays centered at the origin, including its origin-centered parent variant.
    let platform = physics.bodies[0].map_or(Actor { position: [x, y], velocity: [0.0; 2] }, |body|
        Actor { position: body.position.to_array(), velocity: body.linear_velocity.to_array() });
    let target = Actor { position: target.position.to_array(), velocity: target.linear_velocity.to_array() };
    let actors = BTreeMap::from([(IDS[0], platform), (IDS[1], target)]);
    if actors.values().flat_map(|actor| actor.position.into_iter().chain(actor.velocity)).any(|value| !value.is_finite()) {
        return Err("non-finite actor sample".into());
    }
    Ok(Frame { step, actors, events: Vec::new() })
}

pub(crate) fn normalize(events: PhysicsEvents2D, entities: [Entity; 2]) -> Result<Vec<Event>, String> {
    let stable = |entity| entities.iter().position(|&candidate| candidate == entity).map(|index| IDS[index])
        .ok_or_else(|| format!("unmapped physics event entity {entity:?}"));
    let mut normalized = Vec::new();
    for event in events.collisions {
        let (a, b) = (stable(event.entity_a)?, stable(event.entity_b)?);
        let (a, b, normal) = if a <= b { (a, b, event.normal_a_to_b) } else { (b, a, -event.normal_a_to_b) };
        if !event.point.is_finite() || !normal.is_finite() { return Err("non-finite collision event sample".into()); }
        let kind = match event.kind { PhysicsEventKind::Enter => "collision_enter", PhysicsEventKind::Exit => "collision_exit" };
        normalized.push(Event { kind, a, b, point: Some(event.point.to_array()), normal: Some(normal.to_array()) });
    }
    for event in events.triggers {
        let kind = match event.kind { PhysicsEventKind::Enter => "trigger_enter", PhysicsEventKind::Exit => "trigger_exit" };
        normalized.push(Event { kind, a: stable(event.sensor)?, b: stable(event.other)?, point: None, normal: None });
    }
    Ok(normalized)
}
