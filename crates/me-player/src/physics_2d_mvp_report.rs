//! Cooked Player replay for the existing seven-entity Physics 2D MVP fixture.

use me_app::{App, PhysicsFixedUpdate, Stage, Time};
use me_base::Vec2;
use me_ecs::{Entity, LocalTransform, Resource, SceneRecordId, World, bevy_ecs::{self, schedule::IntoScheduleConfigs}};
use me_physics::{PhysicsEventKind, PhysicsEvents2D, PhysicsRayHit2D, PhysicsRayProbe2D, PhysicsWorld2D, QueryFilter2D,
    RigidBody2D, RigidBodyInterpolation2D, sample_physics_2d};
use me_scene::SceneName;
use serde::Serialize;
use std::{fs, path::Path};

const NAMES: [&str; 7] = ["MainCamera2D", "Static_Floor", "Sensor_DropGate", "Dynamic_Crate", "Kinematic_Slider", "Dynamic_SliderBox", "Sensor_Goal"];
const BODIES: [u64; 5] = [2, 4, 5, 6, 7];
const LAST_STEP: usize = 90;
const RAY_ORIGIN: Vec2 = Vec2::new(-3.0, 4.5);
const RAY_DISTANCE: f32 = 10.0;
const EPSILON: f32 = 1e-4;

#[derive(Clone, Copy)]
struct Fixture([Entity; 7]);

impl Fixture {
    fn find(world: &mut World) -> Result<Self, String> {
        let mut entities = [None; 7];
        for (entity, id, name) in world.query::<(Entity, &SceneRecordId, &SceneName)>().iter(world) {
            if let Some(i) = id.0.checked_sub(1).filter(|&i| i < NAMES.len() as u64).map(|i| i as usize) {
                require(name.0 == NAMES[i] && entities[i].replace(entity).is_none(), || format!("Unexpected entity for fixture ID {}: {}", id.0, name.0))?;
            }
        }
        for (entity, name) in entities.iter().zip(NAMES) { require(entity.is_some(), || format!("Cooked fixture entity missing: {name}"))?; }
        Ok(Self(entities.map(Option::unwrap)))
    }

    fn entity(self, id: u64) -> Entity { self.0[(id - 1) as usize] }

    fn stable(self, entity: Entity) -> Result<u64, String> {
        self.0.iter().position(|&value| value == entity).map(|i| i as u64 + 1)
            .ok_or_else(|| format!("Physics returned unknown fixture entity {entity:?}"))
    }
}

#[derive(Serialize, PartialEq)]
struct Body {
    id: u64,
    xy: [f32; 2],
    angle_radians: f32,
    velocity: [f32; 2],
    local_z: f32,
}

#[derive(Serialize, PartialEq)]
struct Hit {
    id: u64,
    toi: f32,
    point: [f32; 2],
    normal: [f32; 2],
    sensor: bool,
}

impl Hit {
    fn read(fixture: Fixture, hit: &PhysicsRayHit2D) -> Result<Self, String> {
        Ok(Self { id: fixture.stable(hit.entity)?, toi: hit.toi, point: hit.point.to_array(), normal: hit.normal.to_array(), sensor: hit.is_sensor })
    }

    fn matches(&self, id: u64, toi: f32, sensor: bool) -> bool {
        self.id == id && self.sensor == sensor && (self.toi - toi).abs() <= EPSILON
            && (Vec2::from_array(self.point) - (RAY_ORIGIN + Vec2::NEG_Y * toi)).length() <= EPSILON
            && (Vec2::from_array(self.normal) - Vec2::Y).length() <= EPSILON
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
enum EventKind { CollisionEnter, CollisionExit, TriggerEnter, TriggerExit }

#[derive(Serialize, PartialEq)]
struct Event {
    kind: EventKind,
    from: u64,
    to: u64,
    point: Option<[f32; 2]>,
    normal_from_to: Option<[f32; 2]>,
}

#[derive(Serialize, PartialEq)]
struct Step {
    number: u64,
    bodies: Vec<Body>,
    solid_hits: Vec<Hit>,
    first_hit_excluding_crate_with_sensors: Option<Hit>,
    events: Vec<Event>,
}

impl Step {
    fn body(&self, id: u64) -> &Body { &self.bodies[BODIES.iter().position(|&v| v == id).unwrap()] }
}

#[derive(Resource)]
struct Recorder {
    fixture: Fixture,
    pending: Vec<Result<Step, String>>,
}

#[derive(Serialize)]
struct Frame {
    input_seconds: f32,
    last_step: u64,
    substeps: u32,
    alpha: f32,
    published_collisions: usize,
    published_triggers: usize,
}

#[derive(Serialize)]
struct Replay {
    interpolation: &'static str,
    schedule: &'static str,
    frames: Vec<Frame>,
    steps: Vec<Step>,
}

pub(crate) fn run(app: &mut App, project: &Path, scene: Option<&Path>, script_entry: Option<String>, output: &Path) -> Result<(), String> {
    let scene = scene.ok_or("Physics 2D MVP report requires a cooked startup scene")?;
    let relative = scene.strip_prefix(project).map_err(|error| error.to_string())?;
    let bytes = fs::read(scene).map_err(|error| format!("read {}: {error}", scene.display()))?;
    let mut replays = Vec::new();
    let result = (|| {
        for (mode, interpolation) in [(RigidBodyInterpolation2D::None, "None"), (RigidBodyInterpolation2D::Interpolate, "Interpolate")] {
            for (batched, schedule) in [(false, "60Hz"), (true, "120Hz+40Hz")] {
                if !replays.is_empty() {
                    crate::end_player_session(app);
                    *app = crate::load_app(project, Some(scene), true)?;
                }
                replays.push(Replay { interpolation, schedule, frames: Vec::new(), steps: Vec::new() });
                let current = replays.last_mut().unwrap();
                replay(app, project, script_entry.clone(), mode, batched, current).map_err(|error| format!("{interpolation}/{schedule}: {error}"))?;
                verify_fixture(&current.steps).map_err(|error| format!("{interpolation}/{schedule}: {error}"))?;
            }
        }
        for current in &replays[1..] {
            for (expected, actual) in replays[0].steps.iter().zip(&current.steps) {
                require(expected == actual, || format!("Authoritative trace changed at S{} with {}/{}", actual.number, current.interpolation, current.schedule))?;
            }
        }
        Ok(())
    })();
    let report = serde_json::json!({
        "schema": 1, "fixture": "physics-2d-mvp", "source": "CookedStartupScene", "scene": relative.to_string_lossy().replace('\\', "/"),
        "archive_header": String::from_utf8_lossy(bytes.get(..8).unwrap_or(&bytes)), "scene_blake3": blake3::hash(&bytes).to_hex().as_str(),
        "fixed_dt": Time::default().fixed_dt, "ray_origin": RAY_ORIGIN.to_array(), "ray_direction": Vec2::NEG_Y.to_array(), "ray_max_toi": RAY_DISTANCE,
        "entities": NAMES.iter().enumerate().map(|(i, name)| (i + 1, *name)).collect::<std::collections::BTreeMap<_, _>>(),
        "passed": result.is_ok(), "error": result.as_ref().err(), "replays": replays,
    });
    if let Some(parent) = output.parent().filter(|path| !path.as_os_str().is_empty()) { fs::create_dir_all(parent).map_err(|error| error.to_string())?; }
    fs::write(output, serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?).map_err(|error| format!("write {}: {error}", output.display()))?;
    result
}

fn replay(app: &mut App, project: &Path, script_entry: Option<String>, mode: RigidBodyInterpolation2D, batched: bool, trace: &mut Replay) -> Result<(), String> {
    let fixture = Fixture::find(&mut app.world)?;
    for id in [4, 5, 6] {
        app.world.get_mut::<RigidBody2D>(fixture.entity(id)).ok_or_else(|| format!("Fixture body {id} missing"))?.interpolation = mode;
    }
    crate::begin_player_session(app, project, script_entry)?;
    let mut physics = app.world.resource_mut::<PhysicsWorld2D>();
    require((physics.rigid_body_count(), physics.collider_count()) == (5, 6), || "F0 expected five Rapier bodies and six colliders".into())?;
    physics.set_step_event_capture(true);
    app.insert_resource(Recorder { fixture, pending: Vec::new() });
    app.add_systems(Stage::FixedUpdate, record_step.after(PhysicsFixedUpdate).before(me_script::ScriptPhysicsEvents));
    let step = app.world.resource::<Time>().fixed_dt;
    require(step == Time::default().fixed_dt, || format!("Expected 60 Hz physics, got dt={step}"))?;
    tick(app, trace, 0.0, 0)?;
    trace.steps.push(sample(&app.world, fixture)?);
    let iterations = if batched { LAST_STEP / 2 } else { LAST_STEP };
    for _ in 0..iterations {
        if batched {
            tick(app, trace, 0.5 * step, 0)?;
            tick(app, trace, 1.5 * step, 2)?;
        } else {
            tick(app, trace, step, 1)?;
        }
    }
    Ok(())
}

fn record_step(world: &mut World) {
    let step = sample(world, world.resource::<Recorder>().fixture);
    world.resource_mut::<Recorder>().pending.push(step);
}

fn sample(world: &World, fixture: Fixture) -> Result<Step, String> {
    let entities = BODIES.map(|id| fixture.entity(id));
    let ray = PhysicsRayProbe2D { origin: RAY_ORIGIN, direction: Vec2::NEG_Y, max_toi: RAY_DISTANCE, solid: true, filter: QueryFilter2D::default() };
    let sensor_ray = PhysicsRayProbe2D { filter: QueryFilter2D { include_sensors: true, exclude_entity: Some(fixture.entity(4)), ..ray.filter }, ..ray };
    let raw = sample_physics_2d(world, &[ray, sensor_ray], &[], &entities);
    let mut bodies = Vec::with_capacity(BODIES.len());
    for ((id, entity), sample) in BODIES.into_iter().zip(entities).zip(raw.bodies) {
        let sample = sample.ok_or_else(|| format!("Missing Rapier body {id} at S{}", raw.fixed_step))?;
        let local = world.get::<LocalTransform>(entity).ok_or_else(|| format!("Missing LocalTransform for {id}"))?;
        bodies.push(Body { id, xy: sample.position.to_array(), angle_radians: sample.angle, velocity: sample.linear_velocity.to_array(), local_z: local.translation[2] });
    }
    let solid_hits = raw.rays[0].iter().map(|hit| Hit::read(fixture, hit)).collect::<Result<Vec<_>, _>>()?;
    let sensor_hit = raw.rays[1].first().map(|hit| Hit::read(fixture, hit)).transpose()?;
    Ok(Step { number: raw.fixed_step, bodies, solid_hits, first_hit_excluding_crate_with_sensors: sensor_hit, events: Vec::new() })
}

fn tick(app: &mut App, trace: &mut Replay, delta: f32, expected_substeps: u32) -> Result<(), String> {
    app.tick(delta);
    let time = *app.world.resource::<Time>();
    let mut recorder = app.world.resource_mut::<Recorder>();
    let fixture = recorder.fixture;
    let pending = std::mem::take(&mut recorder.pending);
    let captured = app.world.resource_mut::<PhysicsWorld2D>().take_step_events();
    let published = app.world.resource::<PhysicsEvents2D>();
    let last_step = trace.steps.last().map_or(0, |step| step.number) + u64::from(time.fixed_steps_this_frame);
    trace.frames.push(Frame { input_seconds: delta, last_step, substeps: time.fixed_steps_this_frame, alpha: time.fixed_interpolation_alpha(),
        published_collisions: published.collisions.len(), published_triggers: published.triggers.len() });
    require(time.fixed_steps_this_frame == expected_substeps && pending.len() == expected_substeps as usize && captured.len() == pending.len(),
        || format!("Frame {} expected {expected_substeps} substeps, got {} ticks, {} poses and {} event records", time.frame_count, time.fixed_steps_this_frame, pending.len(), captured.len()))?;
    require(captured.iter().flat_map(|step| &step.events.collisions).eq(&published.collisions)
        && captured.iter().flat_map(|step| &step.events.triggers).eq(&published.triggers),
        || format!("Frame {} published event buffer disagrees with fixed-step capture", time.frame_count))?;
    for (sample, events) in pending.into_iter().zip(captured) {
        let mut sample = sample?;
        require(sample.number == events.step && sample.number == trace.steps.len() as u64,
            || format!("Pose S{}, event S{}, expected S{}", sample.number, events.step, trace.steps.len()))?;
        for event in events.events.collisions {
            let kind = if event.kind == PhysicsEventKind::Enter { EventKind::CollisionEnter } else { EventKind::CollisionExit };
            sample.events.push(Event { kind, from: fixture.stable(event.entity_a)?, to: fixture.stable(event.entity_b)?,
                point: Some(event.point.to_array()), normal_from_to: Some(event.normal_a_to_b.to_array()) });
        }
        for event in events.events.triggers {
            let kind = if event.kind == PhysicsEventKind::Enter { EventKind::TriggerEnter } else { EventKind::TriggerExit };
            sample.events.push(Event { kind, from: fixture.stable(event.sensor)?, to: fixture.stable(event.other)?, point: None, normal_from_to: None });
        }
        trace.steps.push(sample);
    }
    Ok(())
}

fn verify_fixture(steps: &[Step]) -> Result<(), String> {
    require(steps.len() == LAST_STEP + 1, || format!("Expected F0 through S{LAST_STEP}, got {} samples", steps.len()))?;
    let start = &steps[0];
    for (id, xy) in [(2, [0.0, -3.5]), (4, [-3.0, 3.0]), (5, [0.5, -2.25]), (6, [1.8, -2.5]), (7, [3.5, -1.25])] {
        require((Vec2::from_array(start.body(id).xy) - Vec2::from_array(xy)).length() <= EPSILON, || format!("F0 pose differs for body {id}"))?;
    }
    for step in steps {
        let crate_top = step.body(4).xy[1] + 0.5;
        require(step.solid_hits.len() == 2 && step.solid_hits[0].matches(4, RAY_ORIGIN.y - crate_top, false)
            && step.solid_hits[1].matches(2, 7.5, false)
            && step.first_hit_excluding_crate_with_sensors.as_ref().is_some_and(|hit| hit.matches(3, 3.25, true)),
            || format!("S{} crate/floor/filtered gate rays differ from the fixture", step.number))?;
        require([4, 5, 6].into_iter().all(|id| step.body(id).angle_radians.abs() <= EPSILON && step.body(id).local_z == 0.0),
            || format!("S{} body rotation or Z changed", step.number))?;
    }
    require((1.15..=1.28).contains(&steps[36].body(4).xy[1]), || "S36 crate should be inside the drop gate".into())?;
    let last = &steps[LAST_STEP];
    let [crate_x, crate_y] = last.body(4).xy;
    let [slider_x, slider_y] = last.body(5).xy;
    require((-3.02..=-2.98).contains(&crate_x) && (-2.55..=-2.45).contains(&crate_y)
        && (3.48..=3.52).contains(&slider_x) && (-2.27..=-2.23).contains(&slider_y) && last.body(6).xy[0] >= 4.45,
        || "S90 crate, slider or pushed box differs from the Editor fixture bounds".into())?;
    let events_for = |from, to| steps.iter().flat_map(move |step| step.events.iter().filter(move |event| (event.from, event.to) == (from, to))
        .map(move |event| (step.number, event.kind))).collect::<Vec<_>>();
    let gate = events_for(3, 4);
    require(matches!(gate.as_slice(), [(enter, EventKind::TriggerEnter), (exit, EventKind::TriggerExit)] if (1..=36).contains(enter) && (37..=90).contains(exit)),
        || format!("Drop gate expected Enter by S36 and Exit afterward, got {gate:?}"))?;
    let goal = events_for(7, 5);
    require(matches!(goal.as_slice(), [(57..=90, EventKind::TriggerEnter)]) && events_for(7, 6).is_empty(),
        || format!("Goal expected one slider Enter and no box events, got {goal:?}"))?;
    for (from, to, by) in [(2, 4, 90), (5, 6, 36)] {
        require(events_for(from, to).iter().any(|&(step, kind)| (1..=by).contains(&step) && kind == EventKind::CollisionEnter),
            || format!("Missing collision Enter {from}→{to} by S{by}"))?;
    }
    Ok(())
}

fn require(condition: bool, message: impl FnOnce() -> String) -> Result<(), String> {
    if condition { Ok(()) } else { Err(message()) }
}
