//! Common AF and AE2 fixed-step replay for Editor Game and Player.
mod cases;
mod contacts;

use crate::{SceneAsset, load_scene_ron};
use cases::{Case, apply_action};
use contacts::{SOLID_FIXED_ID, SOLID_TARGET_ID};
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
const REPORT_VERSION: u32 = 2;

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
    pub sensor_angle: Option<f32>,
    pub solid_contact: bool,
    pub triggers: Vec<Trigger>,
    pub collisions: Vec<Collision>,
}

#[derive(Debug, Deserialize, PartialEq, Serialize)]
pub struct Trigger {
    pub kind: String,
    pub sensor_id: u64,
    pub other_id: u64,
}

#[derive(Debug, Deserialize, PartialEq, Serialize)]
pub struct Collision {
    pub kind: String,
    pub entity_a_id: u64,
    pub entity_b_id: u64,
    pub normal_a_to_b: [f32; 2],
}

/// Replay each track through the host's regular App schedules. Save the returned evidence before validating it.
pub fn run(host: &mut impl ProbeHost, project: &Path) -> Result<Report, String> {
    run_with_loader(host, project, |path| load_scene_ron(path).map_err(|error| error.to_string()))
}

pub fn run_with_loader(
    host: &mut impl ProbeHost,
    project: &Path,
    load_scene: impl Fn(&Path) -> Result<SceneAsset, String>,
) -> Result<Report, String> {
    let load = |relative: &str| load_scene(&project.join(relative)).map_err(|error| format!("{relative}: {error}"));
    let (box_scene, polygon_scene) = (load(BOX_SCENE)?, load(POLYGON_SCENE)?);
    let mut tracks = Vec::new();
    for case in Case::ALL {
        let (path, source) = if case.polygon() { (POLYGON_SCENE, &polygon_scene) } else { (BOX_SCENE, &box_scene) };
        let mut scene = source.clone();
        case.configure(&mut scene)?;
        host.reset(&project.join(path), &scene).map_err(|error| format!("{}: {error}", case.name()))?;
        tracks.push(record(host.app(), case).map_err(|error| format!("{}: {error}", case.name()))?);
    }
    Ok(Report { version: REPORT_VERSION, tracks })
}

pub fn validate(report: &Report) -> Result<(), String> { cases::validate(report) }

#[derive(Resource)]
struct Recorder {
    case: Case,
    regions: [Entity; 2],
    target: Entity,
    solid_pair: Option<[Entity; 2]>,
    ids: HashMap<Entity, u64>,
    step: u64,
    before: [f32; 2],
    action: Option<&'static str>,
    records: Vec<Step>,
    error: Option<String>,
    retired_body: Option<(Entity, (u32, u32))>,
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
    let solid_pair = if case.contact_replay() { Some([entity(SOLID_FIXED_ID)?, entity(SOLID_TARGET_ID)?]) } else { None };
    let mut physics = world.get_resource_mut::<PhysicsWorld2D>().ok_or("missing PhysicsWorld2D")?;
    if case.sleep() && !physics.set_probe_body_motion(target, me_base::Vec2::ZERO, 0.0, true) { return Err("could not sleep target at F0".into()); }
    physics.set_step_event_capture(true);
    let mut time = world.resource_mut::<Time>();
    time.fixed_dt = STEP_SECONDS;
    time.max_fixed_substeps = 8;
    app.tick(0.0);
    let world = &mut app.world;
    let mut recorder = Recorder { case, regions, target, solid_pair, ids, step: 0, before: position(world, target)?, action: case.initial_action(), records: Vec::new(), error: None, retired_body: None };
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
        let stable = |entity| recorder.ids.get(&entity).copied().ok_or_else(|| format!("unmapped physics event entity {entity:?}"));
        let kind = |kind| match kind { PhysicsEventKind::Enter => "enter".into(), PhysicsEventKind::Exit => "exit".into() };
        for event in events.events.triggers {
            sample.triggers.push(Trigger { kind: kind(event.kind), sensor_id: stable(event.sensor)?, other_id: stable(event.other)? });
        }
        for event in events.events.collisions {
            sample.collisions.push(Collision { kind: kind(event.kind), entity_a_id: stable(event.entity_a)?, entity_b_id: stable(event.entity_b)?,
                normal_a_to_b: event.normal_a_to_b.to_array() });
        }
    }
    Ok(Track { name: case.name().into(), steps: recorder.records })
}

fn position(world: &World, entity: Entity) -> Result<[f32; 2], String> {
    if let Some(sample) = world.resource::<PhysicsWorld2D>().display_sample(entity) { return Ok(sample.current.position.to_array()); }
    local_position(world, entity)
}

fn local_position(world: &World, entity: Entity) -> Result<[f32; 2], String> {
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
        let before = if recorder.case.contact_replay() || recorder.case.reenters(recorder.step) { local_position } else { position };
        match before(world, recorder.target) {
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
    if let Some((old, (old_index, old_generation))) = recorder.retired_body {
        let handle = physics.body_handle(target).ok_or("replacement body is not registered")?;
        let (index, generation) = handle.into_raw_parts();
        if index != old_index || generation == old_generation || physics.body_handle(old).is_some() || physics.body_entity(handle) != Some(target) {
            return Err(format!("body handle reuse mismatch: {old:?} ({old_index}, {old_generation}) -> {target:?} ({index}, {generation})"));
        }
    }
    let sensor_angle = if recorder.case.direction_variant() {
        Some(physics.relative_joint_body_pose(recorder.regions[0]).ok_or("missing direction fixture Sensor body")?.angle_rad)
    } else { None };
    let solid_contact = recorder.solid_pair.is_some_and(|[a, b]| sample.contacts.iter().any(|contact| contact.entity_a == a && contact.entity_b == b));
    Ok(Step { fixed_step: sample.fixed_step, fixed_dt: sample.fixed_dt, action: recorder.action.map(str::to_owned),
        stable_id: world.get::<SceneRecordId>(target).ok_or("missing target stable ID")?.0,
        position_before: recorder.before, position_after: body.center_of_mass.to_array(), angle_after: body.angle,
        velocity: body.linear_velocity.to_array(), mass: body.mass, sleeping: physics.body_is_sleeping(target).unwrap_or(false),
        contributions: physics.body_area_force_contributions(target), sensor_angle, solid_contact, triggers: Vec::new(), collisions: Vec::new() })
}
