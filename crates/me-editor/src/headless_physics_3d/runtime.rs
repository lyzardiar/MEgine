use super::{Replay, evidence::{Event, Fixture, Result, frame, physics, require, write_json}};
use me_app::{PhysicsFixedUpdate, Stage, Time};
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, Resource, World, WorldTransform, bevy_ecs, bevy_ecs::schedule::IntoScheduleConfigs};
use me_physics::{BodyKind, Collider3D, ColliderShape3D, QueryFilter3D, RigidBody3D};
use me_scene::{SceneOp, TransactionBatch, TransactionLog, capture_scene_document, scene_record_id};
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

fn seed_dirty_history(replay: &mut Replay, entity: Entity) -> Result {
    for name in ["Authored gate rename", "Redo gate rename"] {
        replay.state.commit_tx(&mut replay.app, TransactionBatch {
            label: name.into(),
            ops: vec![SceneOp::SetName { entity_bits: entity.to_bits(), name: name.into() }],
        }).ok_or("could not seed two authoring transactions")?;
    }
    replay.state.undo(&mut replay.app).ok_or("could not seed redo history")?;
    let counts = history(&replay.app.world);
    require(counts.0 == 1 && counts.1 == 1 && replay.state.scene_dirty, || "seeded history must have one undo and one redo in a dirty scene".into())
}

pub(super) fn verify(project: &Path, scene: &Path, output: &Path) -> Result<Value> {
    let mut replay = Replay::open(project, scene)?;
    let fixture = Fixture::read(&mut replay.app.world)?;
    let marker = find(&mut replay.app.world, "Track_C_Switch")?;
    seed_dirty_history(&mut replay, marker)?;
    replay.state.select_entity(Some(fixture.entity(BLOCKER)), &replay.app);
    let before = capture_scene_document(&mut replay.app.world, "dirty stop");
    let authored_history = history(&replay.app.world);
    replay.pause_at_zero()?;
    let counts_zero = fixture.audit(&replay.app.world, None, None, None)?;
    let rays_zero = fixture.rays_zero(&replay.app.world)?;
    require(fixture.events(&replay.app.world, 0)?.is_empty(), || "F0 emitted events before a physics step".into())?;
    for (id, expected) in [(DROP, 4.0), (CRATE, 3.0), (HOT, 1.2)] { near(height(&fixture, &replay.app.world, id)?, expected, 1e-6, "F0 authored height")?; }

    let mut events = Vec::new();
    let mut hot_y = 0.0;
    let mut old_handles = None;
    let (mut f46, mut rested_before) = (Value::Null, false);
    for step in 1..=90 {
        replay.step(step)?;
        let current = fixture.events(&replay.app.world, step)?;
        if step == 30 {
            let counts = fixture.audit(&replay.app.world, None, None, None)?;
            let frozen = fixture.snapshot(&replay.app.world, counts, &current)?;
            for _ in 0..10 { replay.app.tick_edit_only(); }
            let refreshed = fixture.snapshot(&replay.app.world, fixture.audit(&replay.app.world, None, None, None)?, &fixture.events(&replay.app.world, step)?)?;
            require(frozen == refreshed && replay.state.is_paused, || "ten paused refreshes changed frame, events, poses or handles".into())?;
        }
        if step == 45 {
            hot_y = height(&fixture, &replay.app.world, HOT)?;
            near(hot_y, 0.60, 0.02, "F45 box on gate")?;
            let engine = physics(&replay.app.world)?;
            let body = engine.body_handle(fixture.entity(BLOCKER)).ok_or("F45 blocker body missing")?;
            let collider = engine.collider_handle(fixture.entity(BLOCKER)).ok_or("F45 blocker collider missing")?;
            let hot = engine.body_handle(fixture.entity(HOT)).ok_or("F45 hot box body missing")?;
            old_handles = Some((body, collider, hot));
            {
                let mut engine = replay.app.world.resource_mut::<me_physics::PhysicsWorld3D>();
                let rb = engine.rigid_body_set.get_mut(hot).ok_or("missing hot box in Rapier set")?;
                rested_before = rb.is_sleeping();
                rb.sleep();
                require(rb.is_sleeping(), || "F45 failed to seed a sleeping box".into())?;
            }
            replay.app.world.get_mut::<Collider3D>(fixture.entity(GATE)).ok_or("missing gate collider")?.collision_mask = 0;
            require(replay.app.world.despawn(fixture.entity(BLOCKER)), || "F45 blocker already despawned".into())?;
            // The explicit visual child carries no physics and is removed with its fixture actor.
            if let Ok(visual) = find(&mut replay.app.world, "Coral_Front_Wall") { replay.app.world.despawn(visual); }
        }
        if step == 46 {
            let counts = fixture.audit(&replay.app.world, None, None, Some(BLOCKER))?;
            let engine = physics(&replay.app.world)?;
            let (body, collider, hot) = old_handles.ok_or("missing F45 handle checkpoint")?;
            require(engine.rigid_body_set.get(body).is_none() && engine.collider_set.get(collider).is_none(), || "stale F45 Rapier handles survived removal".into())?;
            require(engine.rigid_body_set.get(hot).is_some_and(|body| !body.is_sleeping()), || "mask change did not wake hot box".into())?;
            let after = height(&fixture, &replay.app.world, HOT)?;
            require(after < hot_y && after < 0.60, || format!("woken box failed to descend on F46 ({hot_y:.6} -> {after:.6})"))?;
            let matching: Vec<_> = current.iter().filter(|event| [HOT, GATE, BLOCKER, ZONE].contains(&event.first)).map(Event::signature).collect();
            require(matching == [("collision", "exit", HOT, GATE), ("trigger", "exit", ZONE, BLOCKER)],
                || format!("F46 mutation events differ: {matching:?}"))?;
            require(current.iter().find(|event| event.signature() == ("collision", "exit", HOT, GATE)).and_then(|event| event.contact)
                == Some(([0.0; 3], [0.0; 3])), || "F46 CollisionExit contact payload was not zero".into())?;
            f46 = json!({ "counts": counts, "track_d": fixture.track_d_ray(&replay.app.world, true)?,
                "gate_y_before": hot_y, "gate_y_after": after, "natural_sleep_at_f45": rested_before, "sleep_injected": true });
        }
        if step == 60 {
            near(height(&fixture, &replay.app.world, DROP)?, 0.40, 0.02, "F60 ball resting height")?;
            near(height(&fixture, &replay.app.world, CRATE)?, 0.40, 0.02, "F60 crate resting height")?;
        }
        events.extend(current);
    }
    check_timeline(&events)?;
    let world = &replay.app.world;
    near(height(&fixture, world, DROP)?, 0.40, 0.02, "F90 ball resting height")?;
    near(height(&fixture, world, CRATE)?, 0.40, 0.02, "F90 crate resting height")?;
    require(height(&fixture, world, HOT)? < -2.0, || "F90 hot box did not pass through the gate".into())?;
    let counts_90 = fixture.audit(world, None, None, Some(BLOCKER))?;
    let mut terminal = fixture.snapshot(world, counts_90, &events)?;
    terminal["track_d"] = fixture.track_d_ray(world, true)?;
    write_json(&output.join("editor-mutated-f90.json"), &terminal)?;
    replay.state.exit_play_mode(&mut replay.app);
    let world = &mut replay.app.world;
    require(capture_scene_document(world, "dirty stop") == before && history(world) == authored_history, || "dirty Stop lost document fields or undo/redo history".into())?;
    require(replay.state.scene_dirty && !replay.state.is_playing && !replay.state.is_paused
        && replay.state.selected.and_then(|entity| scene_record_id(world, entity)) == Some(BLOCKER), || "dirty Stop lost dirty flag, selected ID, or Edit state".into())?;
    let restored = Fixture::read(world)?;
    require(world.get::<Collider3D>(restored.entity(GATE)).is_some_and(|shape| shape.collision_mask == 16), || "Stop lost gate mask".into())?;
    let engine = physics(world)?;
    require(engine.rigid_body_set.is_empty() && engine.collider_set.is_empty() && frame(world) == 0
        && restored.events(world, 0)?.is_empty(), || "Stop left runtime physics handles, frame or events".into())?;
    Ok(json!({ "initial_counts": counts_zero, "F0": rays_zero, "F46": f46, "events": events.iter().map(Event::json).collect::<Vec<_>>(), "terminal": "editor-mutated-f90.json" }))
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
    use me_script::{ScriptHostAdapter, ScriptPhysicsEvent3D, ScriptPhysicsEventCursor3D, ScriptPhysicsEventKind3D};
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
    let previous = me_scene::SceneScriptHost;
    replay.app.world.get_mut::<Collider3D>(fixture.entity(ZONE)).unwrap().is_sensor = !start_sensor;
    replay.step(2)?;
    let script_events = previous.physics_events_3d(&replay.app.world, &mut ScriptPhysicsEventCursor3D::default());
    let dispatch: Vec<_> = script_events.iter().map(|event| match event {
        ScriptPhysicsEvent3D::Trigger { kind, .. } => ("trigger", *kind),
        ScriptPhysicsEvent3D::Collision { kind, .. } => ("collision", *kind),
    }).collect();
    let (retiring, entering) = if start_sensor { ("trigger", "collision") } else { ("collision", "trigger") };
    use ScriptPhysicsEventKind3D::{Enter, Exit};
    require(dispatch == [(retiring, Exit), (entering, Enter)], || format!("reclassification F2 script order differs: {dispatch:?}"))?;
    let raw: Vec<_> = fixture.events(&replay.app.world, 2)?.iter().map(Event::signature).collect();
    let mut expected = [("collision", if start_sensor { "enter" } else { "exit" }, BLOCKER, ZONE),
                        ("trigger", if start_sensor { "exit" } else { "enter" }, ZONE, BLOCKER)];
    expected.sort_unstable();
    let mut raw_sorted = raw.clone();
    raw_sorted.sort_unstable();
    require(raw_sorted == expected, || format!("reclassification F2 runtime pair differs: {raw:?}"))?;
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

fn find(world: &mut World, name: &str) -> Result<Entity> {
    world.query::<(Entity, &me_scene::SceneName)>().iter(world).find_map(|(entity, label)| (label.0 == name).then_some(entity))
        .ok_or_else(|| format!("missing fixture entity {name}"))
}

pub(super) fn verify_outlines(project: &Path, scene: &Path, capture: bool) -> Result<Value> {
    let mut replay = Replay::open(project, scene)?;
    let fixture = Fixture::read(&mut replay.app.world)?;
    replay.state.scene_is_2d = false;
    replay.state.scene_is_iso = false;
    replay.state.show_gizmos = true;
    let outlines = crate::overlay_cfg(&replay.app, &replay.state).physics_outlines;
    require(outlines.len() == 11 && outlines.iter().filter(|item| item.sensor).count() == 2, || "Scene 3D did not expose nine solids and two sensors".into())?;
    let game = capture.then(|| compare_game_gizmos(&replay)).transpose()?;
    replay.state.scene_is_2d = true;
    require(crate::overlay_cfg(&replay.app, &replay.state).physics_outlines.is_empty(), || "3D outlines leaked into Scene 2D".into())?;
    replay.state.scene_is_2d = false;
    replay.state.show_gizmos = false;
    let entity = fixture.entity(SENSOR);
    replay.state.select_entity(Some(entity), &replay.app);
    let parent = replay.app.world.spawn((LocalTransform::from_trs(Vec3::new(-1.0, 0.0, 0.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
        Vec3::new(-2.0, 3.0, 1.0)), WorldTransform::IDENTITY)).id();
    replay.app.world.entity_mut(entity).insert((ParentEntity(parent), LocalTransform::IDENTITY, me_scene::SceneLayer(40)));
    let mut collider = replay.app.world.get_mut::<Collider3D>(entity).unwrap();
    collider.offset = [0.25, -0.5, 0.2];
    collider.shape = ColliderShape3D::Cuboid { half_extents: Vec3::new(0.75, 0.25, 0.5) };
    replay.app.tick_edit_only();
    let outlines = crate::overlay_cfg(&replay.app, &replay.state).physics_outlines;
    require(outlines.len() == 1 && outlines[0].sensor && outlines[0].selected, || "selected sensor-only outline or selection mismatch".into())?;
    let item = outlines[0];
    require(item.center.abs_diff_eq(Vec3::new(0.5, -0.5, 0.2), 1e-5)
        && matches!(item.shape, me_render::ColliderOutlineShape3D::Box(extents) if extents.abs_diff_eq(Vec3::new(1.5, 0.75, 0.5), 1e-5)),
        || format!("signed parent scale produced unexpected center or shape: {item:?}"))?;
    replay.app.world.get_mut::<Collider3D>(entity).unwrap().shape = ColliderShape3D::Ball { radius: -0.5 };
    require(crate::overlay_cfg(&replay.app, &replay.state).physics_outlines.is_empty(), || "invalid radius retained its outline".into())?;
    for _ in 0..10 { crate::inspector_components::physics_3d::report_diagnostics(&mut replay.state, &mut replay.app); }
    replay.app.world.get_mut::<Collider3D>(entity).unwrap().shape = ColliderShape3D::Ball { radius: 0.5 };
    replay.app.world.get_mut::<LocalTransform>(parent).unwrap().scale[1] = 0.0;
    replay.app.tick_edit_only();
    require(crate::overlay_cfg(&replay.app, &replay.state).physics_outlines.is_empty(), || "degenerate ancestor scale retained its outline".into())?;
    for _ in 0..10 { crate::inspector_components::physics_3d::report_diagnostics(&mut replay.state, &mut replay.app); }
    for issue in ["InvalidSceneLayer3D", "InvalidColliderShape3D", "DegenerateColliderScale3D"] {
        let count = replay.state.console_logs.iter().filter(|entry| entry.message.ends_with(issue)).count();
        require(count == 1, || format!("{issue} warning should be deduplicated, got {count}"))?;
    }
    replay.app.world.get_mut::<LocalTransform>(parent).unwrap().scale[1] = 3.0;
    replay.app.tick_edit_only();
    require(crate::overlay_cfg(&replay.app, &replay.state).physics_outlines.len() == 1 && replay.app.world.get::<me_scene::SceneLayer>(entity).unwrap().0 == 40,
        || "restoring ancestor scale did not restore the wireframe or changed the authored layer".into())?;
    Ok(json!({ "scene_3d": 11, "scene_2d": 0, "game_capture": game, "selected": 1, "signed_center": item.center.to_array(), "diagnostic_warnings": 3 }))
}

fn compare_game_gizmos(replay: &Replay) -> Result<Value> {
    let (gpu, mut compositor) = super::new_renderer()?;
    let [width, height] = super::evidence::DIMENSIONS;
    let game = crate::build_viewport_scene(&replay.app, &replay.state, false, width as f32 / height as f32);
    require(game.active_camera.is_some(), || "Game fixture camera unavailable".into())?;
    let mut paint = me_ui::paint::PaintOutput::default();
    paint.viewports.push(me_ui::paint::ViewportSlotRect { view_id: 2, rect: me_ui::UiRect {
        x: 0.0, y: 0.0, width: width as f32, height: height as f32,
    } });
    let target = me_gpu::OffscreenCaptureTarget::new(&gpu, width, height);
    let mut draw = |desc| -> Result<Vec<u8>> {
        let _ = compositor.render_frame(&[(2, &game, width, height)], desc, true, &paint, &target.view, [width, height]);
        target.readback_rgba8(&gpu).map_err(|error| error.to_string())
    };
    let mut overlay = crate::overlay_cfg(&replay.app, &replay.state);
    let scene_outlines = draw(overlay.clone())?;
    overlay.physics_outlines = Default::default();
    let no_outlines = draw(overlay)?;
    require(no_outlines.len() == (width * height * 4) as usize && no_outlines.chunks_exact(4).any(|pixel| pixel != &no_outlines[..4]),
        || "Game isolation comparison did not receive a rendered frame".into())?;
    let maximum = scene_outlines.iter().zip(&no_outlines).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(u8::MAX);
    require(maximum <= 2 && scene_outlines.len() == no_outlines.len(), || format!("Game viewport changed with 3D outlines enabled, channel delta {maximum}"))?;
    Ok(json!({ "maximum_channel_delta": maximum, "gizmos_enabled": true }))
}
