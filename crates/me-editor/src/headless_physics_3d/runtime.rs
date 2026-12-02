use super::{Replay, run_replay, evidence::{Event, Fixture, MUTATED_FRAMES, Result, frame, physics, require}};
use me_app::{PhysicsFixedUpdate, Stage, Time};
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform, Resource, World, bevy_ecs, bevy_ecs::schedule::IntoScheduleConfigs};
use me_physics::{BodyKind, Collider3D, QueryFilter3D, RigidBody3D};
use me_scene::{TransactionBatch, TransactionLog, capture_scene_document, scene_record_id};
use serde_json::{Value, json};
use std::path::Path;

const DROP: u64 = 101;
const SENSOR: u64 = 102;
const FLOOR: u64 = 103;
const CRATE: u64 = 201;
const REJECT: u64 = 202;
const CATCH: u64 = 203;
const HOT: u64 = 301;
const GATE: u64 = 302;
const BLOCKER: u64 = 401;
const ZONE: u64 = 402;

fn near(actual: f32, expected: f32, epsilon: f32, label: &str) -> Result {
    require((actual - expected).abs() <= epsilon, || format!("{label}: expected {expected} ± {epsilon}, got {actual}"))
}

fn height(fixture: &Fixture, world: &World, entity: u64) -> Result<f32> { Ok(fixture.translation(world, entity)?[1]) }

fn history(world: &World) -> (usize, usize, Option<String>, Option<String>) {
    let log = world.resource::<TransactionLog>();
    (log.undo_len(), log.redo_len(), log.last_undo_label().map(str::to_owned), log.last_redo_label().map(str::to_owned))
}

pub(super) fn verify(project: &Path, scene: &Path, output: &Path, capture: bool) -> Result<Value> {
    let mut replay = Replay::open(project, scene)?;
    let fixture = Fixture::read(&mut replay.app.world)?;
    replay.state.select_entity(Some(fixture.entity(BLOCKER)), &replay.app);
    let before = capture_scene_document(&mut replay.app.world, "mutated stop");
    let authored_history = history(&replay.app.world);
    replay.pause_at_zero()?;
    let events = run_replay(&mut replay, &MUTATED_FRAMES, true, output, capture)?;
    check_timeline(&events)?;
    let world = &replay.app.world;
    near(height(&fixture, world, DROP)?, 0.40, 0.02, "F90 ball resting height")?;
    near(height(&fixture, world, CRATE)?, 0.40, 0.02, "F90 crate resting height")?;
    require(height(&fixture, world, HOT)? < -2.0, || "F90 hot box did not pass through the gate".into())?;
    replay.state.exit_play_mode(&mut replay.app);
    let world = &mut replay.app.world;
    require(capture_scene_document(world, "mutated stop") == before && history(world) == authored_history, || "Stop lost document fields or undo/redo history".into())?;
    require(!replay.state.scene_dirty && !replay.state.is_playing && !replay.state.is_paused
        && replay.state.selected.and_then(|entity| scene_record_id(world, entity)) == Some(BLOCKER), || "Stop lost clean state, selected ID, or Edit state".into())?;
    let restored = Fixture::read(world)?;
    require(world.get::<Collider3D>(restored.entity(GATE)).is_some_and(|shape| shape.collision_mask == 16), || "Stop lost gate mask".into())?;
    let engine = physics(world)?;
    require(engine.rigid_body_set.is_empty() && engine.collider_set.is_empty() && frame(world) == 0
        && restored.events(world, 0)?.is_empty(), || "Stop left runtime physics handles, frame or events".into())?;
    Ok(json!({ "frames": MUTATED_FRAMES, "events": events.len(), "reports": ["editor-mutated-f46.json", "editor-mutated-f90.json"] }))
}

fn check_timeline(events: &[Event]) -> Result {
    let observed = |first, second| events.iter().filter(move |event| (event.first, event.second) == (first, second));
    let pair = |first, second, expected: &[(&str, &str)]| {
        let actual: Vec<_> = observed(first, second).map(|event| (event.stream, event.kind)).collect();
        require(actual == expected, || format!("pair #{first}/#{second} expected {expected:?}, got {actual:?}"))
    };
    pair(SENSOR, DROP, &[("trigger", "enter"), ("trigger", "exit")])?;
    pair(DROP, FLOOR, &[("collision", "enter")])?;
    pair(CRATE, CATCH, &[("collision", "enter")])?;
    require(events.iter().all(|event| event.first != REJECT && event.second != REJECT), || "reject platform emitted a forbidden event".into())?;
    pair(HOT, GATE, &[("collision", "enter"), ("collision", "exit")])?;
    pair(ZONE, BLOCKER, &[("trigger", "enter"), ("trigger", "exit")])?;
    let sensor_steps: Vec<_> = observed(SENSOR, DROP).map(|event| event.step).collect();
    let impact = observed(DROP, FLOOR).next().unwrap();
    require(sensor_steps[0] < sensor_steps[1] && sensor_steps[1] < impact.step && impact.step <= 60
        && observed(CRATE, CATCH).next().unwrap().step <= 60
        && observed(HOT, GATE).next().unwrap().step < 45
        && observed(ZONE, BLOCKER).next().unwrap().step == 1 && events.len() == 8,
        || format!("unexpected first-contact ordering or event count: {events:?}"))?;
    let (point, normal) = impact.contact.ok_or("F0–60 ball collision lacked contact data")?;
    require(point.iter().all(|axis| axis.is_finite()) && normal[1] < -0.99 && normal[0].abs() < 0.01 && normal[2].abs() < 0.01,
        || format!("ball-floor contact normal must point from ball to floor: {normal:?}"))
}

pub(super) fn verify_mutations(project: &Path, scene: &Path) -> Result<Value> {
    let mut replay = Replay::open(project, scene)?;
    let fixture = Fixture::read(&mut replay.app.world)?;
    replay.pause_at_zero()?;
    replay.step(1)?;
    let blocker = fixture.entity(BLOCKER);
    let previous = physics(&replay.app.world)?.collider_handle(blocker).ok_or("missing blocker handle")?;
    replay.app.world.entity_mut(blocker).remove::<Collider3D>();
    replay.step(2)?;
    let removed_counts = fixture.audit(&replay.app.world, None, Some(BLOCKER), None)?;
    require(physics(&replay.app.world)?.collider_set.get(previous).is_none(), || "Collider-only remove left old handle alive".into())?;
    let exit: Vec<_> = fixture.events(&replay.app.world, 2)?.iter().map(Event::signature).collect();
    require(exit == [("trigger", "exit", ZONE, BLOCKER)], || format!("Collider-only removal failed to send single exit: {exit:?}"))?;
    fixture.track_d_ray(&replay.app.world, true)?;

    let floor = fixture.entity(FLOOR);
    let previous = physics(&replay.app.world)?.body_handle(floor).ok_or("missing original floor body")?;
    replay.app.world.entity_mut(floor).remove::<RigidBody3D>();
    replay.step(3)?;
    let detached_counts = fixture.audit(&replay.app.world, Some(FLOOR), Some(BLOCKER), None)?;
    require(physics(&replay.app.world)?.rigid_body_set.get(previous).is_none(), || "detached static floor kept the removed body".into())?;
    let center = Vec3::from_array(fixture.translation(&replay.app.world, DROP)?);
    fixture.ray(&replay.app.world, center, Vec3::NEG_Y, QueryFilter3D { exclude_entity: Some(fixture.entity(DROP)), ..Default::default() }, FLOOR, center.y)?;
    replay.state.exit_play_mode(&mut replay.app);

    for start_sensor in [true, false] { verify_reclassification(project, scene, start_sensor)?; }
    let mutually_allowed = verify_reciprocated(project, scene)?;
    Ok(json!({ "collider_only_remove": removed_counts, "body_only_remove": detached_counts, "reclassification": ["trigger-to-solid", "solid-to-trigger"],
        "reciprocated_upper_contact": mutually_allowed }))
}

fn verify_reciprocated(project: &Path, scene: &Path) -> Result<Value> {
    let mut replay = Replay::open(project, scene)?;
    let fixture = Fixture::read(&mut replay.app.world)?;
    let op = me_scene::transaction::reciprocate_collision_mask_3d(&mut replay.app.world, fixture.entity(CRATE), 2).map_err(|err| err.to_string())?;
    replay.state.commit_tx(&mut replay.app, TransactionBatch { label: "Mutual filter verification".into(), ops: vec![op] })
        .ok_or("could not reciprocate B track layers")?;
    require(replay.app.world.get::<Collider3D>(fixture.entity(REJECT)).is_some_and(|collider| collider.collision_mask == 1 << 1),
        || "one-step reciprocation did not enable layer 1 on the upper platform".into())?;
    replay.pause_at_zero()?;
    let mut events = Vec::new();
    for step in 1..=60 {
        replay.step(step)?;
        events.extend(fixture.events(&replay.app.world, step)?.into_iter().filter(|event| event.first == CRATE || event.second == CRATE));
    }
    let signature: Vec<_> = events.iter().map(Event::signature).collect();
    require(signature == [("collision", "enter", CRATE, REJECT)], || format!("reciprocated track B contact differs: {signature:?}"))?;
    near(height(&fixture, &replay.app.world, CRATE)?, 2.10, 0.02, "reciprocated upper platform height")?;
    Ok(events[0].json())
}

fn verify_reclassification(project: &Path, scene: &Path, start_sensor: bool) -> Result {
    let mut replay = Replay::open(project, scene)?;
    let fixture = Fixture::read(&mut replay.app.world)?;
    replay.app.world.get_mut::<Collider3D>(fixture.entity(ZONE)).unwrap().is_sensor = start_sensor;
    // A stationary kinematic body keeps the test pair overlapping across reclassification.
    replay.app.world.get_mut::<RigidBody3D>(fixture.entity(BLOCKER)).unwrap().kind = BodyKind::KinematicPosition;
    replay.pause_at_zero()?;
    replay.step(1)?;
    let start: Vec<_> = fixture.events(&replay.app.world, 1)?.iter().map(Event::signature).collect();
    let initial = if start_sensor { ("trigger", "enter", ZONE, BLOCKER) } else { ("collision", "enter", BLOCKER, ZONE) };
    require(start == [initial], || format!("reclassification F1 expected {initial:?}, got {start:?}"))?;
    replay.app.world.get_mut::<Collider3D>(fixture.entity(ZONE)).unwrap().is_sensor = !start_sensor;
    replay.step(2)?;
    let raw: Vec<_> = fixture.events(&replay.app.world, 2)?.iter().map(Event::signature).collect();
    let expected = if start_sensor { [("trigger", "exit", ZONE, BLOCKER), ("collision", "enter", BLOCKER, ZONE)] }
        else { [("collision", "exit", BLOCKER, ZONE), ("trigger", "enter", ZONE, BLOCKER)] };
    require(raw == expected, || format!("reclassification F2 runtime order differs: {raw:?}"))?;
    fixture.audit(&replay.app.world, None, None, None)?;
    Ok(())
}

#[derive(Resource)]
struct Pulse { entity: Entity, step: u32 }

fn move_blocker(world: &mut World) {
    let (entity, step) = {
        let mut pulse = world.resource_mut::<Pulse>();
        pulse.step += 1;
        (pulse.entity, pulse.step)
    };
    world.get_mut::<LocalTransform>(entity).unwrap().translation[2] = if step == 2 { 4.0 } else { 2.0 };
}

pub(super) fn verify_multiple_substeps(project: &Path, scene: &Path) -> Result<Value> {
    let mut replay = Replay::open(project, scene)?;
    let fixture = Fixture::read(&mut replay.app.world)?;
    replay.app.world.insert_resource(Pulse { entity: fixture.entity(BLOCKER), step: 0 });
    replay.app.add_systems(Stage::FixedUpdate, move_blocker.before(PhysicsFixedUpdate));
    replay.pause_at_zero()?;
    let dt = (3.0 * replay.app.world.resource::<Time>().fixed_dt).next_up();
    replay.app.tick(dt);
    let world = &replay.app.world;
    let time = world.resource::<Time>();
    require(time.frame_count == 1 && time.fixed_steps_this_frame == 3 && world.resource::<Pulse>().step == 3,
        || format!("one frame expected three substeps, got F{} with {}", time.frame_count, time.fixed_steps_this_frame))?;
    let counts = fixture.audit(world, None, None, None)?;
    let observed: Vec<_> = fixture.events(world, 1)?.iter().map(Event::signature).collect();
    require(observed == [("trigger", "enter", ZONE, BLOCKER), ("trigger", "exit", ZONE, BLOCKER), ("trigger", "enter", ZONE, BLOCKER)],
        || format!("three-substep queue omitted, reordered or duplicated a pulse: {observed:?}"))?;
    Ok(json!({ "fixed_substeps": 3, "frame_input_dt": dt, "counts": counts, "trigger_sequence": observed }))
}
