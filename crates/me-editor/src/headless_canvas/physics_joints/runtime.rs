//! Fixed-step truth, runtime invalidation and exact-size Game capture.

use super::*;
use me_app::Time;
use me_base::Vec3;
use me_ecs::{LocalTransform, World, WorldTransform};
use me_physics::{BodyKind, Collider2D, FixedJoint2D, HingeJoint2D, PhysicsEventKind as Event, PhysicsEvents2D, PhysicsSettings2D, PhysicsWorld2D, RigidBody2D, RuntimeBodyBinding};
use serde_json::Map;

const BODY_NAMES: [(u64, &str); 8] = [(10, "Carrier_Body"), (11, "Fixed_Payload"), (20, "Hinge_Pivot"), (21, "Limited_Arm"),
    (30, "Disable_Anchor"), (31, "Drop_Crate"), (40, "Removable_Anchor"), (41, "Orphaned_Crate")];

pub(super) fn position(world: &World, entity: Entity) -> Vec3 { world.get::<WorldTransform>(entity).unwrap().translation() }

fn physics(editor: &Verification) -> &PhysicsWorld2D { editor.app.world.resource() }

fn time(editor: &Verification) -> &Time { editor.app.world.resource() }

pub(super) fn play(editor: &mut Verification) {
    editor.click("PlayButton");
    editor.click("PauseButton");
    assert!(editor.state.is_playing && editor.state.is_paused);
    assert_eq!(time(editor).frame_count, 0);
    assert_eq!(time(editor).fixed_dt, 1.0 / 60.0);
}

pub(super) fn step(editor: &mut Verification, count: u64) {
    let from = time(editor).frame_count;
    for frame in from + 1..=from + count {
        // Same fixed-step handler as the toolbar. Exercise the actual Step button in JU-11.
        editor.state.step_play_frame(&mut editor.app);
        assert_eq!((time(editor).frame_count, time(editor).fixed_steps_this_frame), (frame, 1));
    }
}

fn state(editor: &mut Verification, dimensions: [u32; 2]) -> Value {
    let mut bodies = Map::new();
    for (id, name) in BODY_NAMES {
        let world = &mut editor.app.world;
        let Some(entity) = world.query::<(Entity, &me_scene::SceneName)>().iter(world).find_map(|(entity, record)| (record.0 == name).then_some(entity)) else { continue };
        assert_eq!(me_scene::scene_record_id(world, entity), Some(id), "{name} stable ID");
        let physics = world.resource::<PhysicsWorld2D>();
        assert!(physics.body_handle(entity).is_some(), "{name} has no Rapier body");
        let transform = world.get::<WorldTransform>(entity).unwrap();
        let angle = transform.to_mat4().to_scale_rotation_translation().1 * Vec3::X;
        bodies.insert(id.to_string(), json!({
            "position": transform.translation().to_array(), "angle_deg": angle.y.atan2(angle.x).to_degrees(),
            "hinge_deg": physics.hinge_angle_deg(entity),
        }));
    }
    json!({ "fixed_steps": time(editor).frame_count, "fixed_dt": time(editor).fixed_dt,
        "dimensions": dimensions, "joint_count": physics(editor).joint_count(), "bodies": bodies })
}

fn number(value: &Value) -> f64 { value.as_f64().expect("expected finite numerical state") }

fn near(value: &Value, expected: f64, tolerance: f64, label: &str) {
    let actual = number(value);
    assert!((actual - expected).abs() <= tolerance, "{label}: {actual} vs {expected} (卤{tolerance})");
}

fn between(value: &Value, min: f64, max: f64, label: &str) {
    let actual = number(value);
    assert!((min..=max).contains(&actual), "{label}: {actual} outside [{min}, {max}]");
}

fn truth(value: &Value, frame: u64, broken: bool) {
    let counts = if broken { 2 } else { 4 };
    assert_eq!(value["joint_count"], counts);
    let objects = &value["bodies"];
    near(&objects["10"]["position"][0], -9.0 + frame as f64 * 0.025, 0.001, "Carrier x");
    near(&objects["11"]["position"][0], -9.0 + frame as f64 * 0.025, 0.02, "Payload x");
    near(&objects["11"]["position"][1], 1.0, 0.02, "Payload y");
    near(&objects["11"]["angle_deg"], 0.0, 0.5, "Payload yaw");
    let arm = &objects["21"];
    match frame {
        0 => {
            near(&arm["hinge_deg"], 0.0, 0.0, "Initial hinge angle");
            near(&arm["position"][0], -1.5, 0.0, "Initial arm x");
            near(&arm["position"][1], 3.0, 0.0, "Initial arm y");
        }
        30 => between(&arm["hinge_deg"], -62.0, -35.0, "F30 hinge angle"),
        60 | 90 => between(&arm["hinge_deg"], -62.0, -58.0, "Hinge limit stop"),
        _ => unreachable!(),
    }
    if frame == 90 {
        near(&arm["position"][0], -2.25, 0.05, "F90 arm x");
        near(&arm["position"][1], 1.70, 0.05, "F90 arm y");
    }
    for id in ["31", "41"] {
        if broken { between(&objects[id]["position"][1], -3.50, -3.25, "F60 released body y"); }
        else { near(&objects[id]["position"][1], 1.5, 0.02, "Attached body y"); }
    }
    assert_eq!(objects.get("40").is_none(), broken, "BrokenRef lacks the D pivot");
}

pub(super) fn capture_cases(editor: &mut Verification, output: &Path) -> VerifyResult {
    let cases = [("main-f0-720p", MAIN, 0, [1280, 720]), ("main-f90-720p", MAIN, 90, [1280, 720]),
        ("main-f90-768p", MAIN, 90, [1024, 768]), ("broken-f60-720p", BROKEN, 60, [1280, 720])];
    for (tag, scene, steps, [w, h]) in cases {
        open(editor, scene)?;
        play(editor);
        step(editor, steps);
        let observed = state(editor, [w, h]);
        write_json(&output.join(format!("{tag}.json")), &observed)?;
        truth(&observed, steps, scene == BROKEN);
        if scene == BROKEN {
            let orphan = editor.entity("Orphaned_Crate");
            let drop = editor.entity("Drop_Crate");
            assert_eq!(editor.app.world.get::<HingeJoint2D>(orphan).unwrap().connected_body, RuntimeBodyBinding::Missing(40));
            assert!(!editor.app.world.get::<FixedJoint2D>(drop).unwrap().enabled);
        }
        let view = UiRect { x: 0.0, y: 0.0, width: w as f32, height: h as f32 };
        let image = editor.compositor.capture_game(&mut editor.app, &mut editor.state, view)?;
        assert_eq!(image.dimensions(), (w, h));
        let background = *image.get_pixel(0, 0);
        assert!(image.pixels().filter(|p| **p != background).take(100).count() == 100, "empty Game capture");
        image.save(output.join(format!("{tag}.png")))?;
    }
    Ok(())
}

pub(super) fn release(editor: &mut Verification) -> VerifyResult {
    println!("JU-09 dynamic begin");
    assert_eq!(editor.app.world.resource::<PhysicsSettings2D>().gravity, [0.0, -9.81]);
    let [drop, orphan, pivot, sensor] = ["Drop_Crate", "Orphaned_Crate", "Removable_Anchor", "Catch_Sensor"].map(|name| editor.entity(name));
    play(editor);
    let f0 = state(editor, WIDE);
    truth(&f0, 0, false);
    let mut enters = 0;
    let mut trace = vec![f0];
    for frame in 1..=90 {
        step(editor, 1);
        enters += editor.app.world.resource::<PhysicsEvents2D>().triggers.iter().filter(|e| (e.kind, e.sensor, e.other) == (Event::Enter, sensor, drop)).count();
        if frame == 30 {
            let observed = state(editor, WIDE);
            truth(&observed, 30, false);
            trace.push(observed);
            assert_eq!(enters, 0, "trigger fired before release");
            editor.app.world.get_mut::<FixedJoint2D>(drop).unwrap().enabled = false;
            assert!(editor.app.world.despawn(pivot));
        }
        if frame == 31 {
            assert_eq!(physics(editor).joint_count(), 2);
            assert!(physics(editor).fixed_joint_handle(drop).is_none() && physics(editor).hinge_joint_handle(orphan).is_none());
            assert!(physics(editor).body_handle(pivot).is_none());
            assert_eq!(editor.app.world.get::<HingeJoint2D>(orphan).unwrap().connected_body, RuntimeBodyBinding::Missing(40));
            for entity in [drop, orphan] { assert!(physics(editor).body_velocity(entity).unwrap().y < 0.0, "released body failed to fall at F31"); }
            trace.push(state(editor, WIDE));
        }
        if [65, 90].contains(&frame) {
            let observed = state(editor, WIDE);
            assert_eq!(observed["joint_count"], 2);
            for id in ["31", "41"] { assert!(number(&observed["bodies"][id]["position"][1]) < 0.0, "F{frame} body {id} did not fall"); }
            assert_eq!(enters, 1, "F{frame} expected one C trigger enter");
            if frame == 90 { between(&observed["bodies"]["21"]["hinge_deg"], -62.0, -58.0, "F90 hinge stop"); }
            trace.push(observed);
        }
    }
    let path = editor.state.project_root.parent().unwrap().join("dynamic.json");
    write_json(&path, &json!({ "frames": trace, "catch_sensor_enters": enters }))?;
    editor.click("PlayButton");
    println!("JU-09 dynamic end");
    sleeping_release(editor)?;
    collision_exit(editor)
}

fn sleeping_release(editor: &mut Verification) -> VerifyResult {
    open(editor, MAIN)?;
    let [drop, orphan, pivot] = ["Drop_Crate", "Orphaned_Crate", "Removable_Anchor"].map(|name| editor.entity(name));
    play(editor);
    for _ in 0..5 {
        step(editor, 60);
        if [drop, orphan].into_iter().all(|entity| physics(editor).body_is_sleeping(entity) == Some(true)) { break; }
    }
    for entity in [drop, orphan] {
        assert_eq!(physics(editor).body_is_sleeping(entity), Some(true), "body never slept while attached");
    }
    let sleep_step = time(editor).frame_count;
    editor.app.world.get_mut::<FixedJoint2D>(drop).unwrap().enabled = false;
    assert!(editor.app.world.despawn(pivot));
    step(editor, 1);
    for entity in [drop, orphan] {
        assert_eq!(physics(editor).body_is_sleeping(entity), Some(false), "released body stayed asleep");
        assert!(physics(editor).body_velocity(entity).unwrap().y < 0.0);
    }
    let path = editor.state.project_root.parent().unwrap().join("wake.json");
    let y_velocity = [drop, orphan].map(|entity| physics(editor).body_velocity(entity).unwrap().y);
    write_json(&path, &json!({ "sleep_step": sleep_step, "wake_step": time(editor).frame_count,
        "body_ids": [31, 41], "before_sleeping": [true, true], "after_sleeping": [false, false], "after_velocity_y": y_velocity }))?;
    editor.click("PlayButton");
    Ok(())
}

fn collision_exit(editor: &mut Verification) -> VerifyResult {
    let world = &mut editor.app.world;
    let pose = LocalTransform::from_translation(Vec3::new(0.0, 8.0, 0.0));
    let b = world.spawn((pose, RigidBody2D { kind: BodyKind::Fixed, ..Default::default() }, Collider2D::default())).id();
    let a = world.spawn((pose, RigidBody2D { gravity_scale: 0.0, ..Default::default() }, Collider2D::default(),
        FixedJoint2D { collide_connected: true, auto_configure_connected_anchor: false,
            connected_body: RuntimeBodyBinding::Entity { entity: b, stable_id: 1000 }, ..Default::default() })).id();
    play(editor);
    let count = |editor: &Verification, kind| editor.app.world.resource::<PhysicsEvents2D>().collisions.iter()
        .filter(|event| event.kind == kind && [event.entity_a, event.entity_b].contains(&a) && [event.entity_a, event.entity_b].contains(&b)).count();
    step(editor, 1);
    assert_eq!(count(editor, Event::Enter), 1);
    assert!(physics(editor).has_active_collision_pair(a, b));
    editor.app.world.get_mut::<FixedJoint2D>(a).unwrap().collide_connected = false;
    step(editor, 1);
    assert_eq!(count(editor, Event::Exit), 1);
    assert!(!physics(editor).has_active_collision_pair(a, b), "connected collision pair survived suppression");
    step(editor, 1);
    assert_eq!(count(editor, Event::Exit), 0, "duplicate CollisionExit2D");
    let path = editor.state.project_root.parent().unwrap().join("collision.json");
    write_json(&path, &json!({ "enter_step": 1, "exit_step": 2, "enter_count": 1, "exit_count": 1, "active_after_exit": false }))?;
    editor.click("PlayButton");
    Ok(())
}

pub(super) fn snapshot(editor: &mut Verification) -> VerifyResult {
    select(editor, "Limited_Arm");
    check_stop(editor, false)?;
    let arm = select(editor, "Limited_Arm");
    let original_joint = *editor.app.world.get::<HingeJoint2D>(arm).unwrap();
    click(editor, "P2HingeCollide", true);
    let edited_joint = *editor.app.world.get::<HingeJoint2D>(arm).unwrap();
    assert_ne!(edited_joint, original_joint);
    check_stop(editor, true)?;
    let arm = editor.entity("Limited_Arm");
    let pivot = editor.entity("Hinge_Pivot");
    let connected_body = RuntimeBodyBinding::Entity { entity: pivot, stable_id: 20 };
    undo(editor);
    assert_eq!(editor.app.world.get::<HingeJoint2D>(arm), Some(&HingeJoint2D { connected_body, ..original_joint }));
    redo(editor);
    assert_eq!(editor.app.world.get::<HingeJoint2D>(arm), Some(&HingeJoint2D { connected_body, ..edited_joint }));
    Ok(())
}

fn check_stop(editor: &mut Verification, dirty: bool) -> VerifyResult {
    let before = me_scene::capture_scene_document(&mut editor.app.world, "Before Play");
    let history = (super::history(editor), editor.app.world.resource::<TransactionLog>().redo_len());
    assert_eq!(editor.state.scene_dirty, dirty);
    let [drop, pivot] = ["Drop_Crate", "Removable_Anchor"].map(|name| editor.entity(name));
    play(editor);
    assert_eq!(physics(editor).joint_count(), 4);
    let tree = editor.tree();
    assert!(tree.iter().all(|(_, n)| !n.name.starts_with("P2Handle_")));

    let telemetry_ok = text_present(&tree, "Read-only while playing") && text_present(&tree, "Runtime Telemetry");
    let f0 = state(editor, WIDE);
    for _ in 0..4 { editor.app.tick_edit_only(); }
    assert_eq!(state(editor, WIDE), f0, "pause advanced or moved bodies");
    editor.click("StepButton");
    assert_eq!((time(editor).frame_count, time(editor).fixed_steps_this_frame), (1, 1));
    editor.app.world.get_mut::<FixedJoint2D>(drop).unwrap().enabled = false;
    assert!(editor.app.world.despawn(pivot));
    step(editor, 64);
    assert_eq!(physics(editor).joint_count(), 2);
    editor.click("PlayButton");
    assert!(!editor.state.is_playing && !editor.state.is_paused);
    assert_eq!(physics(editor).joint_count(), 0);
    assert_eq!(time(editor).frame_count, 0);
    let after = me_scene::capture_scene_document(&mut editor.app.world, "Before Play");
    assert_eq!(after, before, "Stop must restore the authored world and stable bindings");
    assert_eq!(editor.state.scene_dirty, dirty);
    assert_eq!((super::history(editor), editor.app.world.resource::<TransactionLog>().redo_len()), history);
    let path = editor.state.project_root.parent().unwrap().join(if dirty { "stop-dirty.json" } else { "stop-clean.json" });
    write_json(&path, &json!({ "dirty": dirty, "history": history, "restored_snapshot": true, "frozen_pause": true,
        "step_count": 1, "stop_active_joints": physics(editor).joint_count(), "telemetry_labels_present": telemetry_ok }))?;
    assert!(telemetry_ok, "Play did not show read-only joint telemetry");
    Ok(())
}
