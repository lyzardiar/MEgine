//! Fixed-step checks against the seven-object Physics 2D sample.

use super::{Verification, VerifyResult, key, open_sample, select};
use crate::state::FocusedInput;
use me_app::Time;
use me_base::Vec2;
use me_ecs::{Entity, LocalTransform, World};
use me_physics::{BodyKind, Collider2D, ColliderShape2D, PhysicsEventKind as Event, PhysicsEvents2D, PhysicsWorld2D, QueryFilter2D, RigidBody2D, sample_physics_2d, sync_bodies_and_colliders_2d};
use me_scene::{SceneActive, SceneLayer, TransactionLog};
use std::path::Path;
use winit::keyboard::{KeyCode, ModifiersState};

pub(super) fn verify(editor: &mut Verification, output: &Path) -> VerifyResult {
    let [floor, gate, falling, slider, pushed, goal] = ["Static_Floor", "Sensor_DropGate", "Dynamic_Crate", "Kinematic_Slider", "Dynamic_SliderBox", "Sensor_Goal"]
        .map(|name| editor.entity(name));
    select(editor, "Dynamic_Crate");
    let before = editor.snapshot();
    let dirty = editor.state.scene_dirty;
    editor.click("PlayButton");
    editor.click("PauseButton");
    assert!(editor.state.is_playing && editor.state.is_paused);
    verify_queries(&mut editor.app.world, floor, gate, falling);
    let tree = editor.tree();
    let game = super::region(&tree, "game_view");
    assert!(super::outlines(&tree).iter().all(|(r, _)| !game.contains(r.x, r.y)));
    let tx = editor.app.world.resource::<TransactionLog>().undo_len();
    editor.click("Menu_GameObject");
    editor.click("MenuSub_go-2d");
    assert!(find_disabled(&editor.tree(), "P2SpawnDynamic"));
    super::dismiss_submenu(editor, crate::state::OpenMenu::GameObject, "go-2d", key);
    editor.click("Menu_Component");
    editor.click("MenuSub_comp-physics-2d");
    assert!(find_disabled(&editor.tree(), "P2AddBox"));
    super::dismiss_submenu(editor, crate::state::OpenMenu::Component, "comp-physics-2d", key);
    key(editor, KeyCode::Delete, ModifiersState::empty());
    assert!(editor.app.world.get_entity(falling).is_ok());
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), tx);
    assert_eq!(editor.state.focused_input, FocusedInput::None);
    editor.capture(&output.join("03-play-000.png"))?;

    let mut gate_events = [0, 0];
    let mut goal_events = 0;
    let mut goal_box = 0;
    let mut floor_collision = false;
    let mut slider_collision = false;
    for frame in 1..=90 {
        editor.click("StepButton");
        let time = editor.app.world.resource::<Time>();
        assert_eq!(time.fixed_steps_this_frame, 1);
        assert_eq!(time.frame_count, frame);
        let events = editor.app.world.resource::<PhysicsEvents2D>();
        for event in &events.triggers {
            if (event.sensor, event.other) == (gate, falling) { gate_events[usize::from(event.kind == Event::Exit)] += 1; }
            if (event.sensor, event.other, event.kind) == (goal, slider, Event::Enter) { goal_events += 1; }
            if (event.sensor, event.other) == (goal, pushed) { goal_box += 1; }
        }
        for event in &events.collisions {
            if event.kind != Event::Enter { continue; }
            let pair = [event.entity_a, event.entity_b];
            floor_collision |= pair.contains(&floor) && pair.contains(&falling);
            slider_collision |= pair.contains(&slider) && pair.contains(&pushed);
        }
        if frame == 36 {
            let position = translation(&editor.app.world, falling);
            assert!((1.15..=1.28).contains(&position[1]));
            assert_eq!(gate_events, [1, 0]);
            assert!(slider_collision);
            let prepared = [falling, slider, pushed].map(|e| translation(&editor.app.world, e));
            for _ in 0..10 { editor.app.tick_edit_only(); }
            assert_eq!([falling, slider, pushed].map(|e| translation(&editor.app.world, e)), prepared);
            assert_eq!(editor.app.world.resource::<Time>().frame_count, 36);
            editor.capture(&output.join("04-play-036.png"))?;
            println!("Step 36 crate y={:.3}; trigger enter=1 exit=0; 10 paused refreshes preserved transforms", position[1]);
        }
    }
    let [crate_position, slider_position, pushed_position] = [falling, slider, pushed].map(|e| translation(&editor.app.world, e));
    assert_eq!(gate_events, [1, 1]);
    assert_eq!((goal_events, goal_box), (1, 0));
    assert!(floor_collision);
    assert!((-3.02..=-2.98).contains(&crate_position[0]) && (-2.55..=-2.45).contains(&crate_position[1]) && crate_position[2] == 0.0);
    assert!((3.48..=3.52).contains(&slider_position[0]) && (-2.27..=-2.23).contains(&slider_position[1]) && pushed_position[0] >= 4.45);
    editor.capture(&output.join("05-play-090.png"))?;
    println!("Step 90 crate={crate_position:?}, slider={slider_position:?}, pushed={pushed_position:?}; gate=1 enter/1 exit; goal slider=1, box=0");

    editor.app.world.entity_mut(slider).insert(SceneActive(false));
    cleanup_step(editor, goal, slider, Event::Exit);
    let hits = editor.app.world.resource::<PhysicsWorld2D>().raycast_all(Vec2::new(3.5, 4.5), Vec2::NEG_Y, 10.0, true, QueryFilter2D::default());
    assert!(hits.iter().all(|hit| hit.entity != slider));
    editor.app.world.entity_mut(slider).insert(SceneActive(true));
    cleanup_step(editor, goal, slider, Event::Enter);
    assert!(editor.app.world.despawn(slider));
    cleanup_step(editor, goal, slider, Event::Exit);
    let world = editor.app.world.resource::<PhysicsWorld2D>();
    assert!(world.body_handle(slider).is_none() && world.collider_handles(slider).next().is_none());
    verify_external_target(editor);
    editor.click("PlayButton");
    assert!(!editor.state.is_playing && !editor.state.is_paused);
    assert_eq!(editor.snapshot(), before);
    let selected = editor.entity("Dynamic_Crate");
    assert_eq!(editor.state.selected, Some(selected));
    assert_eq!(editor.state.scene_dirty, dirty);
    let time = editor.app.world.resource::<Time>();
    assert_eq!((time.frame_count, time.elapsed_seconds, time.fixed_accumulator), (0, 0.0, 0.0));
    let world = editor.app.world.resource::<PhysicsWorld2D>();
    assert_eq!((world.rigid_body_count(), world.collider_count()), (0, 0));
    let events = editor.app.world.resource::<PhysicsEvents2D>();
    assert!(events.triggers.is_empty() && events.collisions.is_empty());
    editor.capture(&output.join("06-stop.png"))?;
    println!("Disable/reactivate/despawn emitted Exit/Enter/Exit; external target pushed a dynamic ball; Stop restored authored snapshot");

    open_sample(editor);
    select(editor, "Dynamic_Crate");
    super::field(editor, "GravityScale_0", "2");
    assert!(editor.state.scene_dirty);
    let undo = editor.app.world.resource::<TransactionLog>().undo_len();
    editor.click("PlayButton");
    editor.click("StepButton");
    editor.click("PlayButton");
    let entity = editor.entity("Dynamic_Crate");
    assert!(editor.state.scene_dirty && editor.state.selected == Some(entity));
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), undo);
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(editor.app.world.get::<RigidBody2D>(entity).unwrap().gravity_scale, 1.0);
    key(editor, KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(editor.app.world.get::<RigidBody2D>(entity).unwrap().gravity_scale, 2.0);
    Ok(())
}

fn find_disabled(tree: &me_ui::UiTree, id: &str) -> bool {
    tree.iter().all(|(_, node)| node.name != id)
}

fn translation(world: &World, entity: Entity) -> [f32; 3] { world.get::<LocalTransform>(entity).unwrap().translation }

fn cleanup_step(editor: &mut Verification, sensor: Entity, other: Entity, expected: Event) {
    editor.click("StepButton");
    let events = &editor.app.world.resource::<PhysicsEvents2D>().triggers;
    assert_eq!(events.iter().filter(|event| (event.sensor, event.other, event.kind) == (sensor, other, expected)).count(), 1);
}

fn verify_queries(world: &mut World, floor: Entity, gate: Entity, falling: Entity) {
    assert_query_frame_zero(world);
    let physics = world.resource::<PhysicsWorld2D>();
    assert_eq!((physics.rigid_body_count(), physics.collider_count()), (5, 6));
    let origin = Vec2::new(-3.0, 4.5);
    let nearest = physics.raycast(origin, Vec2::NEG_Y, 10.0, true, QueryFilter2D::default()).expect("F0 default ray should hit Dynamic_Crate");
    assert_eq!((nearest.entity, nearest.toi, nearest.is_sensor), (falling, 1.0, false));
    let hits = physics.raycast_all(origin, Vec2::NEG_Y, 10.0, true, QueryFilter2D::default());
    assert_eq!(hits.iter().map(|h| (h.entity, h.toi)).collect::<Vec<_>>(), [(falling, 1.0), (floor, 7.5)]);
    let hit = physics.raycast(origin, Vec2::NEG_Y, 10.0, true, QueryFilter2D { include_sensors: true, exclude_entity: Some(falling), ..Default::default() }).unwrap();
    assert_eq!((hit.entity, hit.toi, hit.is_sensor), (gate, 3.25, true));
    let inside = Vec2::new(-3.0, 3.0);
    let hit = physics.raycast(inside, Vec2::NEG_Y, 10.0, true, QueryFilter2D::default()).unwrap();
    assert_eq!((hit.entity, hit.toi, hit.normal), (falling, 0.0, Vec2::Y));
    let hit = physics.raycast(inside, Vec2::NEG_Y, 10.0, false, QueryFilter2D::default()).unwrap();
    assert_eq!((hit.entity, hit.toi), (falling, 0.5));
    assert_eq!(physics.intersect_point(inside, QueryFilter2D::default()), [falling]);
    let sensor_center = Vec2::new(-3.0, 0.5);
    assert!(physics.intersect_point(sensor_center, QueryFilter2D::default()).is_empty());
    assert_eq!(physics.intersect_point(sensor_center, QueryFilter2D { include_sensors: true, ..Default::default() }), [gate]);
    assert!(physics.intersect_point(origin, QueryFilter2D::default()).is_empty());

    let original_layer = world.get::<SceneLayer>(falling).copied();
    world.entity_mut(falling).insert(SceneLayer(2));
    sync_bodies_and_colliders_2d(world);
    let physics = world.resource::<PhysicsWorld2D>();
    let layer_2 = 1 << 2;
    assert_eq!(physics.intersect_point(inside, QueryFilter2D { layer_mask: layer_2, ..Default::default() }), [falling]);
    let exclude_layer_2 = QueryFilter2D { layer_mask: !layer_2, ..Default::default() };
    let masked = physics.raycast(origin, Vec2::NEG_Y, 10.0, true, exclude_layer_2).expect("F0 ray excluding Layer 2 should hit Static_Floor");
    assert_eq!((masked.entity, masked.toi, masked.is_sensor), (floor, 7.5, false));
    assert!(physics.intersect_point(inside, exclude_layer_2).is_empty());

    if let Some(layer) = original_layer { world.entity_mut(falling).insert(layer); }
    else { world.entity_mut(falling).remove::<SceneLayer>(); }
    sync_bodies_and_colliders_2d(world);
    assert_query_frame_zero(world);
    let restored = world.resource::<PhysicsWorld2D>().raycast(origin, Vec2::NEG_Y, 10.0, true, exclude_layer_2).expect("F0 ray should hit Dynamic_Crate after restoring its layer");
    assert_eq!((restored.entity, restored.toi), (falling, nearest.toi));
    println!("Frame 0 / fixed step 0: default ray Dynamic_Crate toi={}, excluding Layer 2 Static_Floor toi={}, restored ray Dynamic_Crate toi={}; crate, sensor, and empty point queries passed", nearest.toi, masked.toi, restored.toi);
}

fn assert_query_frame_zero(world: &World) {
    assert_eq!(world.resource::<Time>().frame_count, 0);
    assert_eq!(sample_physics_2d(world, &[], &[], &[]).fixed_step, 0);
}

fn verify_external_target(editor: &mut Verification) {
    let world = &mut editor.app.world;
    let mut start = LocalTransform::IDENTITY;
    start.translation = [0.0, 2.5, 0.0];
    let pusher = world.spawn((start, RigidBody2D { kind: BodyKind::KinematicPosition, ..Default::default() }, Collider2D::default())).id();
    start.translation[0] = 1.5;
    let ball = world.spawn((start, RigidBody2D { gravity_scale: 0.0, ..Default::default() },
        Collider2D { shape: ColliderShape2D::Ball { radius: 0.4 }, restitution: 0.0, ..Default::default() })).id();
    let mut collision = false;
    for _ in 0..28 {
        editor.app.world.get_mut::<LocalTransform>(pusher).unwrap().translation[0] += 0.05;
        editor.state.step_play_frame(&mut editor.app);
        collision |= editor.app.world.resource::<PhysicsEvents2D>().collisions.iter().any(|e| {
            let pair = [e.entity_a, e.entity_b];
            e.kind == Event::Enter && pair.contains(&pusher) && pair.contains(&ball)
        });
    }
    assert!(collision && translation(&editor.app.world, ball)[0] > 1.8);
}
