//! Common AF-01–03 fixed-step replay and AF-05 report for Editor Game and Player.
mod cases;

use crate::{SceneAsset, load_scene_ron};
use cases::{Case, apply_action};
use me_app::{App, PhysicsFixedUpdate, Plugin, Stage, Time};
use me_ecs::{Entity, IntoScheduleConfigs, LocalTransform, Resource, SceneRecordId, World, bevy_ecs};
use me_physics::{PhysicsEventKind, PhysicsWorld2D, sample_physics_2d};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::Path};

pub const FIXTURE_PROJECT: &str = "assets/physics-2d-area-force";
pub const BOX_SCENE: &str = "assets/scenes/Main.mscene.ron";
pub const POLYGON_SCENE: &str = "assets/scenes/Concave.mscene.ron";
pub const REPORT_FILE: &str = "trace.json";
pub const STEP_SECONDS: f32 = 1.0 / 60.0;
pub const AREA_ID: u64 = 2;
pub const TARGET_ID: u64 = 3;
pub const SECOND_AREA_ID: u64 = 4;
pub const REPLACEMENT_ID: u64 = 5;

pub trait ProbeHost {
    /// Open the supplied scene through the host, enter a fresh Game/Player session and synchronize F0.
    fn reset(&mut self, scene_path: &Path, scene: &SceneAsset) -> Result<(), String>;
    fn app(&mut self) -> &mut App;
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Report {
    pub version: u32,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Track {
    pub name: String,
    pub steps: Vec<Step>,
}

#[derive(Debug, Deserialize, PartialEq, Serialize)]
pub struct Step {
    pub fixed_step: u64,
    pub fixed_dt: f32,
    pub action: Option<String>,
    pub stable_id: u64,
    pub position_before: [f32; 2],
    pub position_after: [f32; 2],
    pub angle_after: f32,
    pub velocity: [f32; 2],
    pub mass: f32,
    pub sleeping: bool,
    pub contributions: u32,
    pub triggers: Vec<Trigger>,
}

#[derive(Debug, Deserialize, PartialEq, Serialize)]
pub struct Trigger {
    pub kind: String,
    pub sensor_id: u64,
    pub other_id: u64,
}

/// Replay each track through the host's regular App schedules. Save the returned evidence before validating it.
pub fn run(host: &mut impl ProbeHost, project: &Path) -> Result<Report, String> {
    let load = |relative: &str| load_scene_ron(&project.join(relative)).map_err(|error| format!("{relative}: {error}"));
    let (box_scene, polygon_scene) = (load(BOX_SCENE)?, load(POLYGON_SCENE)?);
    let mut tracks = Vec::new();
    for case in Case::ALL {
        let (path, source) = if case.polygon() { (POLYGON_SCENE, &polygon_scene) } else { (BOX_SCENE, &box_scene) };
        let mut scene = source.clone();
        case.configure(&mut scene)?;
        host.reset(&project.join(path), &scene).map_err(|error| format!("{}: {error}", case.name()))?;
        tracks.push(record(host.app(), case).map_err(|error| format!("{}: {error}", case.name()))?);
    }
    Ok(Report { version: 1, tracks })
}

pub fn validate(report: &Report) -> Result<(), String> { cases::validate(report) }

#[derive(Resource)]
struct Recorder {
    case: Case,
    regions: [Entity; 2],
    target: Entity,
    ids: HashMap<Entity, u64>,
    step: u64,
    before: [f32; 2],
    action: Option<&'static str>,
    records: Vec<Step>,
    error: Option<String>,
    retired_body_handle: Option<(u32, u32)>,
}

struct ProbeSystems;

impl Plugin for ProbeSystems {
    fn name(&self) -> &'static str { "me.scene.area-force-2d-probe" }
    fn build(&self, app: &mut App) {
        app.add_systems(Stage::FixedUpdate, before_step.after(me_script::ScriptFixedUpdate).before(PhysicsFixedUpdate));
        app.add_systems(Stage::FixedUpdate, after_step.after(PhysicsFixedUpdate).before(me_script::ScriptPhysicsEvents));
    }
}

fn record(app: &mut App, case: Case) -> Result<Track, String> {
    app.add_plugin(ProbeSystems);
    let world = &mut app.world;
    let mut ids = HashMap::new();
    for (entity, id) in world.query::<(Entity, &SceneRecordId)>().iter(world) { ids.insert(entity, id.0); }
    let entity = |id| {
        let mut found = ids.iter().filter(|&(_, &value)| value == id).map(|(&entity, _)| entity);
        let entity = found.next().ok_or_else(|| format!("missing stable ID {id}"))?;
        if found.next().is_some() { return Err(format!("duplicate stable ID {id}")); }
        Ok(entity)
    };
    let (regions, target) = ([entity(AREA_ID)?, entity(SECOND_AREA_ID)?], entity(TARGET_ID)?);
    let mut physics = world.get_resource_mut::<PhysicsWorld2D>().ok_or("missing PhysicsWorld2D")?;
    if case.sleep() && !physics.set_probe_body_motion(target, me_base::Vec2::ZERO, 0.0, true) { return Err("could not sleep target at F0".into()); }
    physics.set_step_event_capture(true);
    let mut time = world.resource_mut::<Time>();
    time.fixed_dt = STEP_SECONDS;
    time.max_fixed_substeps = 8;
    app.tick(0.0);
    let world = &mut app.world;
    let mut recorder = Recorder { case, regions, target, ids, step: 0, before: position(world, target)?, action: case.initial_action(), records: Vec::new(), error: None, retired_body_handle: None };
    recorder.records.push(sample(world, &recorder)?);
    world.insert_resource(recorder);
    if case.batched() { app.tick(STEP_SECONDS * case.steps() as f32); }
    else { for _ in 0..case.steps() { app.tick_fixed_once(); } }
    let mut recorder = app.world.remove_resource::<Recorder>().ok_or("missing recorder")?;
    let mut physics = app.world.resource_mut::<PhysicsWorld2D>();
    let events = physics.take_step_events();
    physics.set_step_event_capture(false);
    if let Some(error) = recorder.error { return Err(error); }
    if recorder.records.len() != case.steps() + 1 || events.len() + 1 != recorder.records.len() { return Err("fixed-step report length mismatch".into()); }
    for (sample, events) in recorder.records.iter_mut().skip(1).zip(events) {
        if sample.fixed_step != events.step { return Err("physics event step mismatch".into()); }
        for event in events.events.triggers {
            let stable = |entity| recorder.ids.get(&entity).copied().ok_or_else(|| format!("unmapped Trigger entity {entity:?}"));
            sample.triggers.push(Trigger { kind: match event.kind { PhysicsEventKind::Enter => "enter", PhysicsEventKind::Exit => "exit" }.into(),
                sensor_id: stable(event.sensor)?, other_id: stable(event.other)? });
        }
    }
    Ok(Track { name: case.name().into(), steps: recorder.records })
}

fn position(world: &World, entity: Entity) -> Result<[f32; 2], String> {
    if let Some(sample) = world.resource::<PhysicsWorld2D>().display_sample(entity) { return Ok(sample.current.position.to_array()); }
    let pose = world.get::<LocalTransform>(entity).ok_or("target transform is missing")?;
    Ok([pose.translation[0], pose.translation[1]])
}

fn before_step(world: &mut World) {
    if !world.contains_resource::<Recorder>() { return; }
    world.resource_scope(|world, mut recorder: me_ecs::Mut<Recorder>| {
        if recorder.error.is_some() { return; }
        recorder.step += 1;
        recorder.action = match apply_action(world, &mut recorder) {
            Ok(action) => action,
            Err(error) => { recorder.error = Some(error); return; }
        };
        match position(world, recorder.target) {
            Ok(position) => recorder.before = position,
            Err(error) => recorder.error = Some(error),
        }
    });
}

fn after_step(world: &mut World) {
    if !world.contains_resource::<Recorder>() { return; }
    world.resource_scope(|world, mut recorder: me_ecs::Mut<Recorder>| {
        if recorder.error.is_some() { return; }
        match sample(world, &recorder) {
            Ok(step) => recorder.records.push(step),
            Err(error) => recorder.error = Some(error),
        }
    });
}

fn sample(world: &World, recorder: &Recorder) -> Result<Step, String> {
    let target = recorder.target;
    let sample = sample_physics_2d(world, &[], &[], &[target]);
    let body = sample.bodies[0].ok_or("target physics body is missing")?;
    let physics = world.resource::<PhysicsWorld2D>();
    if sample.fixed_step != recorder.step { return Err(format!("expected F{}, sampled F{}", recorder.step, sample.fixed_step)); }
    if let Some((old_index, old_generation)) = recorder.retired_body_handle {
        let (index, generation) = physics.body_handle(target).ok_or("replacement body is not registered")?.into_raw_parts();
        if index != old_index || generation == old_generation { return Err("replacement did not exercise physics handle-slot reuse".into()); }
    }
    Ok(Step { fixed_step: sample.fixed_step, fixed_dt: sample.fixed_dt, action: recorder.action.map(str::to_owned),
        stable_id: recorder.ids[&target], position_before: recorder.before, position_after: body.position.to_array(), angle_after: body.angle,
        velocity: body.linear_velocity.to_array(), mass: body.mass, sleeping: physics.body_is_sleeping(target).unwrap_or(false),
        contributions: physics.body_area_force_contributions(target), triggers: Vec::new() })
}
