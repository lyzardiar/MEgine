use super::*;
use me_ecs::SceneActive;

fn marker(tick: u32, function: &str) -> AnimationEvent3D {
    AnimationEvent3D { tick, slot: 0, function: function.into(), param: Default::default() }
}

fn events() -> Vec<AnimationEvent3D> {
    vec![marker(0, "start"), marker(250, "a"), marker(250, "b"), marker(750, "late"), marker(1000, "end")]
}

fn fixture(speed: f32, looping: bool, markers: Vec<AnimationEvent3D>) -> (App, Entity) {
    let mut app = App::new();
    app.add_plugin(AnimPlugin);
    app.world.resource_mut::<Time>().fixed_dt = 0.25;
    let mut graph = AnimatorController::idle();
    graph.states[0].motion = "Walk".into();
    graph.states[0].events_3d = markers;
    let mut player = AnimatorStateMachine::new("Walk");
    for name in ["Walk", "Run"] {
        player.add_clip(AnimationClip { name: name.into(), duration: 1.0, looping, tracks: vec![], morph_tracks: Vec::new() });
    }
    let initial = if speed < 0.0 { 1.0 } else { 0.0 };
    player.configure_playback("Walk", true, looping, speed, initial);
    player.bind_controller(&mut graph, initial);
    let entity = app.world.spawn((SkinPlayback3D, Skeleton { joints: vec![] }, SkinMatrices::default(), player, graph)).id();
    (app, entity)
}

fn step(app: &mut App) -> Vec<&str> {
    app.tick_fixed_once();
    app.world.resource::<SkinAnimationEvents3D>().0.iter().map(|event| event.marker.function.as_str()).collect()
}

#[test]
fn markers_preserve_ties_and_order_both_sides_of_the_loop_seam() {
    let (mut app, _) = fixture(1.0, true, events());
    assert_eq!(step(&mut app), ["start", "a", "b"]);
    assert!(step(&mut app).is_empty());
    assert_eq!(step(&mut app), ["late"]);
    assert_eq!(step(&mut app), ["end", "start"]);
    assert_eq!(step(&mut app), ["a", "b"]);

    let (mut app, _) = fixture(-1.0, true, events());
    assert_eq!(step(&mut app), ["end", "late"]);
    assert!(step(&mut app).is_empty());
    assert_eq!(step(&mut app), ["a", "b"]);
    assert_eq!(step(&mut app), ["start", "end"]);
    assert_eq!(step(&mut app), ["late"]);
}

#[test]
fn multi_loop_steps_include_complete_cycles_and_the_partial_final_interval() {
    let (mut app, _) = fixture(9.0, true, events());
    assert_eq!(step(&mut app), ["start", "a", "b", "late", "end", "start", "a", "b", "late", "end", "start", "a", "b"]);
    let (mut app, _) = fixture(-9.0, true, events());
    assert_eq!(step(&mut app), ["end", "late", "a", "b", "start", "end", "late", "a", "b", "start", "end", "late"]);
    let (mut app, _) = fixture(-8.0, true, events());
    assert_eq!(step(&mut app), ["end", "late", "a", "b", "start", "end", "late", "a", "b", "start", "end"]);
}

#[test]
fn pause_disable_seek_and_preview_do_not_replay_skipped_markers() {
    let (mut app, owner) = fixture(0.0, false, events());
    assert!(step(&mut app).is_empty());
    app.world.get_mut::<AnimatorStateMachine>(owner).unwrap().set_playback_controls(false, false, 1.0);
    assert!(step(&mut app).is_empty());
    app.world.entity_mut(owner).insert(SceneActive(false));
    app.world.get_mut::<AnimatorStateMachine>(owner).unwrap().set_playback_controls(true, false, 1.0);
    assert!(step(&mut app).is_empty());
    app.world.entity_mut(owner).insert(SceneActive(true));
    assert_eq!(step(&mut app), ["start", "a", "b"]);
    app.world.get_mut::<AnimatorStateMachine>(owner).unwrap().seek(0.5);
    assert_eq!(step(&mut app), ["late"]);
    assert_eq!(step(&mut app), ["end"]);
    assert!(step(&mut app).is_empty());
    let mut preview = app.world.get::<AnimatorStateMachine>(owner).unwrap().clone();
    let mut graph = app.world.get::<AnimatorController>(owner).unwrap().clone();
    preview.bind_controller(&mut graph, 0.0);
    preview.update_skin_playback(1.0, Some(&mut graph), None, app.world.get::<Skeleton>(owner).unwrap());
    assert!(app.world.resource::<SkinAnimationEvents3D>().0.is_empty());
    app.world.get_mut::<AnimatorStateMachine>(owner).unwrap().seek(0.0);
    assert_eq!(step(&mut app), ["a", "b"]);
}

fn transition(app: &mut App, owner: Entity) {
    let mut graph = app.world.get_mut::<AnimatorController>(owner).unwrap();
    let mut target = AnimatorStateNode::empty("Running".into(), [0.0; 2]);
    target.motion = "Run".into();
    target.events_3d = vec![marker(0, "enter"), marker(250, "foot"), marker(1000, "reverseEnter")];
    graph.states.push(target);
    graph.transitions.push(AnimatorTransition {
        from_state: "Idle".into(), to_state: "Running".into(), duration: 0.5, blend_2d: Default::default(),
        has_exit_time: true, exit_time: 1.0, condition: None,
    });
}

#[test]
fn transition_keeps_source_tail_then_target_head_without_advancing_or_reentering() {
    for (speed, order, phase) in [(4.0, ["start", "a", "b", "late", "end", "enter"], 0.0),
        (-4.0, ["end", "late", "a", "b", "start", "reverseEnter"], 1.0)] {
        let (mut app, owner) = fixture(speed, true, events());
        transition(&mut app, owner);
        assert_eq!(step(&mut app), order);
        let queue = &app.world.resource::<SkinAnimationEvents3D>().0;
        assert!(queue[..5].iter().all(|event| event.player == owner && event.state_name == "Idle" && event.clip_name == "Walk"));
        assert_eq!((&*queue[5].state_name, &*queue[5].clip_name), ("Running", "Run"));
        assert_eq!(app.world.get::<AnimatorController>(owner).unwrap().normalized_time, phase);
        app.world.get_mut::<AnimatorStateMachine>(owner).unwrap().speed = speed * 0.25;
        let next = step(&mut app);
        if speed > 0.0 { assert_eq!(next, ["foot"]); } else { assert!(next.is_empty()); }
    }
}

#[test]
fn reverse_exact_zero_emits_the_seam_once_and_suppresses_source_reentry_on_transition() {
    let (mut app, owner) = fixture(-1.0, true, events());
    app.world.get_mut::<AnimatorStateMachine>(owner).unwrap().seek(0.25);
    assert_eq!(step(&mut app), ["start", "end"]);
    assert_eq!(app.world.get::<AnimatorStateMachine>(owner).unwrap().current_time, 0.0);
    assert_eq!(step(&mut app), ["late"]);

    let (mut app, owner) = fixture(-1.0, true, events());
    app.world.get_mut::<AnimatorStateMachine>(owner).unwrap().seek(0.25);
    transition(&mut app, owner);
    assert_eq!(step(&mut app), ["start", "reverseEnter"]);
    assert_eq!(app.world.get::<AnimatorStateMachine>(owner).unwrap().current_time, 1.0);
    assert!(step(&mut app).is_empty());
}

#[test]
fn per_player_cap_includes_transition_and_discards_overflow() {
    let limit = anim2d::MAX_EVENTS_PER_STEP_PER_PLAYER;
    let (mut app, owner) = fixture(4.0, true, vec![marker(500, "bulk"); limit + 1]);
    transition(&mut app, owner);
    assert_eq!(step(&mut app), vec!["bulk"; limit]);
    app.world.get_mut::<AnimatorStateMachine>(owner).unwrap().speed = 1.0;
    assert_eq!(step(&mut app), ["foot"]);
    let (mut app, _) = fixture(4.0e9, true, vec![marker(750, "bounded")]);
    assert_eq!(step(&mut app).len(), limit);
}
