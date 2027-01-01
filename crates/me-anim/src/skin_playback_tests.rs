use super::*;
use me_base::{Mat4, Quat, Vec3};
use me_ecs::{ParentEntity, SceneActive};
use std::f32::consts::FRAC_PI_2;

fn skin_point(app: &App, entity: Entity) -> Vec3 {
    let skin = app.world.get::<SkinMatrices>(entity).unwrap();
    Mat4::from_cols_array_2d(&skin.palette[1].cols).transform_point3(Vec3::X * 2.0)
}

fn skeleton() -> Skeleton {
    Skeleton { joints: vec![
        Joint { name: "root".into(), parent: None, inverse_bind_matrix: Mat4::IDENTITY, rest_pose: JointPose::default() },
        Joint { name: "tip".into(), parent: Some(0), inverse_bind_matrix: Mat4::from_translation(-Vec3::X), rest_pose: JointPose { translation: Vec3::X, ..Default::default() } },
    ] }
}

#[test]
fn independent_joint_channels_preserve_step_linear_and_rest_values() {
    let rest = JointPose { scale: Vec3::new(2.0, 3.0, 4.0), ..Default::default() };
    let end = Quat::from_rotation_z(FRAC_PI_2);
    let track = JointTrack::from_trs_channels(2,
        Some(JointChannel { mode: CurveInterpMode::Stepped, keys: vec![(0.0, Vec3::ZERO), (0.5, Vec3::Y), (1.0, Vec3::X)] }),
        Some(JointChannel { mode: CurveInterpMode::Linear, keys: vec![(0.0, Quat::IDENTITY * 2.0), (1.0, -end * 3.0)] }), None);
    let mid = track.sample_with_rest(0.5, rest);
    assert_eq!(track.sample(0.49999).translation, Vec3::ZERO);
    assert_eq!(mid.translation, Vec3::Y);
    assert_eq!(mid.scale, rest.scale);
    assert!((mid.rotation.length() - 1.0).abs() < 1e-6);
    assert!((mid.rotation * Vec3::X).abs_diff_eq(Vec3::new(1.0, 1.0, 0.0).normalize(), 1e-6));
    assert!((track.sample(1.0).rotation * Vec3::X).abs_diff_eq(Vec3::Y, 1e-6));
    assert_eq!(track.sample(1.0).translation, Vec3::X);

    let stepped = JointTrack::from_pose_channel(0, JointChannel { mode: CurveInterpMode::Stepped, keys: vec![(0.0, rest), (1.0, JointPose::default())] });
    assert_eq!(stepped.sample(0.9).scale, rest.scale);
    assert_eq!(stepped.sample(1.0).scale, Vec3::ONE);
}

#[test]
fn inactive_hierarchy_preserves_fixed_and_frame_animated_skeleton_poses() {
    let mut app = App::new();
    app.add_plugin(AnimPlugin);
    let parent = app.world.spawn(SceneActive(true)).id();
    let mut player = AnimatorStateMachine::new("Walk");
    player.add_clip(AnimationClip { name: "Walk".into(), duration: 1.0, looping: true,
        tracks: vec![JointTrack::from_poses(0, vec![0.0, 1.0], vec![JointPose::default(), JointPose { translation: Vec3::Y, ..Default::default() }])], morph_tracks: Vec::new() });
    player.configure_playback("Walk", true, true, 1.0, 0.0);
    let frame = app.world.spawn((ParentEntity(parent), skeleton(), player.clone(), SkinMatrices::default())).id();
    let fixed = app.world.spawn((ParentEntity(parent), skeleton(), player, SkinMatrices::default(), SkinPlayback3D)).id();
    let sample = |app: &App| [frame, fixed].map(|e| (app.world.get::<AnimatorStateMachine>(e).unwrap().current_time, skin_point(app, e)));
    app.tick_fixed_once();
    let first = sample(&app);
    assert!(first.iter().all(|(time, point)| *time > 0.0 && point.y > 0.0));
    app.world.entity_mut(parent).insert(SceneActive(false));
    for _ in 0..4 { app.tick_fixed_once(); }
    assert_eq!(sample(&app), first);
    app.world.entity_mut(parent).insert(SceneActive(true));
    app.tick_fixed_once();
    for ((time, point), (before, pose)) in sample(&app).into_iter().zip(first) {
        assert!((time - before * 2.0).abs() < 1e-6 && point.y > pose.y);
    }
}

#[test]
fn fixed_instances_sample_f0_f30_and_both_directions_at_endpoints() {
    let mut app = App::new();
    app.add_plugin(AnimPlugin);
    let skeleton = skeleton();
    let mut player = AnimatorStateMachine::new("");
    player.add_clip(AnimationClip { name: "Bend90".into(), duration: 1.0, looping: true, tracks: vec![JointTrack::from_trs_channels(1, None,
        Some(JointChannel { mode: CurveInterpMode::Stepped, keys: vec![(0.0, Quat::IDENTITY), (0.5, Quat::from_rotation_z(FRAC_PI_2))] }), None)], morph_tracks: Vec::new() });
    player.configure_playback("Missing", true, true, 1.0, 0.5);
    let mut palette = SkinMatrices::default();
    player.sample_skin(&skeleton, &mut palette);
    let a = app.world.spawn((SkinPlayback3D, skeleton.clone(), player.clone(), palette.clone())).id();
    player.configure_playback("Bend90", true, false, 1.0, 0.0);
    player.sample_skin(&skeleton, &mut palette);
    let b = app.world.spawn((SkinPlayback3D, skeleton.clone(), player, palette)).id();
    assert_eq!(skin_point(&app, a), Vec3::X * 2.0);
    assert_eq!(skin_point(&app, b), skin_point(&app, a));
    assert_ne!(app.world.get::<SkinMatrices>(a).unwrap().palette.as_ptr(), app.world.get::<SkinMatrices>(b).unwrap().palette.as_ptr());

    for _ in 0..29 { app.tick_fixed_once(); }
    app.tick(0.01);
    app.tick_edit_only();
    assert_eq!(skin_point(&app, b), Vec3::X * 2.0);
    app.tick_fixed_once();
    let bent = Vec3::new(1.0, 1.0, 0.0);
    assert_eq!(app.world.get::<AnimatorStateMachine>(b).unwrap().current_time, 0.5);
    assert!(skin_point(&app, b).abs_diff_eq(bent, 1e-6));
    assert_eq!(skin_point(&app, a), Vec3::X * 2.0);
    assert_eq!(app.world.get::<SkinMatrices>(b).unwrap().as_gpu_bytes().len(), 128);

    let mut player = app.world.get::<AnimatorStateMachine>(b).unwrap().clone();
    player.set_playback_controls(false, true, 1.0);
    player.seek(1.0);
    player.sample_skin(&skeleton, &mut app.world.get_mut::<SkinMatrices>(b).unwrap());
    app.world.entity_mut(b).insert(player);
    app.tick_fixed_once();
    assert_eq!(app.world.get::<AnimatorStateMachine>(b).unwrap().current_time, 1.0);
    assert!(skin_point(&app, b).abs_diff_eq(bent, 1e-6));

    app.world.get_mut::<AnimatorStateMachine>(b).unwrap().set_playback_controls(true, true, -1e-15);
    app.tick_fixed_once();
    assert_eq!(app.world.get::<AnimatorStateMachine>(b).unwrap().current_time, 1.0);
    app.world.get_mut::<AnimatorStateMachine>(b).unwrap().set_playback_controls(true, true, -1.0);
    for _ in 0..30 { app.tick_fixed_once(); }
    assert_eq!(app.world.get::<AnimatorStateMachine>(b).unwrap().current_time, 0.5);
    assert!(skin_point(&app, b).abs_diff_eq(bent, 1e-6));
    app.tick_fixed_once();
    assert_eq!(skin_point(&app, b), Vec3::X * 2.0);
    for _ in 0..29 { app.tick_fixed_once(); }
    assert_eq!(app.world.get::<AnimatorStateMachine>(b).unwrap().current_time, 0.0);
    app.tick_fixed_once();
    assert!(skin_point(&app, b).abs_diff_eq(bent, 1e-6));

    let mut player = app.world.get_mut::<AnimatorStateMachine>(b).unwrap();
    player.set_playback_controls(true, true, 1.0);
    player.seek(0.5);
    for _ in 0..30 { app.tick_fixed_once(); }
    assert_eq!(app.world.get::<AnimatorStateMachine>(b).unwrap().current_time, 0.0);
    let mut player = app.world.get_mut::<AnimatorStateMachine>(b).unwrap();
    player.set_playback_controls(true, false, 1.0);
    player.seek(0.5);
    for _ in 0..31 { app.tick_fixed_once(); }
    assert_eq!(app.world.get::<AnimatorStateMachine>(b).unwrap().current_time, 1.0);
    assert!(skin_point(&app, b).abs_diff_eq(bent, 1e-6));
    app.world.get_mut::<AnimatorStateMachine>(b).unwrap().set_playback_controls(true, false, -1.0);
    app.tick_fixed_once();
    assert!(app.world.get::<AnimatorStateMachine>(b).unwrap().current_time < 1.0);
    for _ in 0..60 { app.tick_fixed_once(); }
    assert_eq!(skin_point(&app, b), Vec3::X * 2.0);
    assert_eq!(app.world.get::<AnimatorStateMachine>(b).unwrap().current_time, 0.0);
}

#[test]
fn fixed_controller_uses_motion_clocks_and_leaves_entity_transform_alone() {
    let mut app = App::new();
    app.add_plugin(AnimPlugin);
    app.world.resource_mut::<Time>().fixed_dt = 0.125;
    let mut controller = AnimatorController::default_locomotion();
    controller.states[0].motion = "Source".into();
    controller.states[0].speed = 0.5;
    controller.states[1].motion = "Target".into();
    controller.states[1].speed = 2.0;
    controller.states[2].motion = "Missing".into();
    controller.transitions[0].duration = 0.25;
    controller.transitions[2].duration = 0.0;

    let skeleton = skeleton();
    let mut player = AnimatorStateMachine::new("");
    player.add_clip(AnimationClip { name: "Source".into(), duration: 1.0, looping: false, tracks: vec![JointTrack::from_poses(0, vec![0.0, 1.0],
        vec![JointPose::default(), JointPose { translation: Vec3::X * 4.0, ..Default::default() }])], morph_tracks: Vec::new() });
    player.add_clip(AnimationClip { name: "Target".into(), duration: 1.0, looping: false, tracks: vec![JointTrack::from_poses(0, vec![0.0, 1.0],
        vec![JointPose::default(), JointPose { translation: Vec3::Y * 8.0, rotation: Quat::from_rotation_z(FRAC_PI_2), ..Default::default() }])], morph_tracks: Vec::new() });
    player.configure_playback("", true, false, 1.0, 0.25);
    player.bind_controller(&mut controller, 0.25);
    let mut skin = SkinMatrices::default();
    player.sample_skin(&skeleton, &mut skin);
    let root = LocalTransform::from_translation(Vec3::new(2.0, 3.0, 4.0));
    let entity = app.world.spawn((SkinPlayback3D, skeleton, player, skin, controller, root)).id();
    let mut demo = AnimatorController::default_locomotion();
    demo.current_state = "Walk".into();
    demo.set_float("Speed", 0.5);
    let demo = app.world.spawn((demo, root)).id();
    assert_eq!(skin_point(&app, entity), Vec3::X * 3.0);

    app.world.get_mut::<AnimatorController>(entity).unwrap().set_float("Speed", 0.5);
    app.tick_fixed_once();
    assert_eq!(app.world.get::<AnimatorController>(entity).unwrap().current_state, "Walk");
    assert_eq!(app.world.get::<AnimatorStateMachine>(entity).unwrap().current_state, "Target");
    assert_eq!(skin_point(&app, entity), Vec3::X * 3.25);
    app.tick_fixed_once();
    let sm = app.world.get::<AnimatorStateMachine>(entity).unwrap();
    assert!(sm.is_blending());
    assert_eq!(sm.current_time, 0.25);
    assert!(sm.sampled_poses[0].translation.abs_diff_eq(Vec3::new(0.75, 1.0, 0.0), 1e-6));
    assert!((sm.sampled_poses[0].rotation * Vec3::X).abs_diff_eq(Quat::from_rotation_z(FRAC_PI_2 * 0.125) * Vec3::X, 1e-6));

    let blended = skin_point(&app, entity);
    app.world.get_mut::<AnimatorStateMachine>(entity).unwrap().set_playback_controls(true, false, 0.0);
    app.tick(0.25);
    assert_eq!(skin_point(&app, entity), blended);
    assert_eq!(app.world.get::<AnimatorController>(entity).unwrap().active_transition, Some((0, 0.5)));
    app.world.get_mut::<AnimatorStateMachine>(entity).unwrap().set_playback_controls(true, false, 1.0);
    app.tick_fixed_once();
    assert!(!app.world.get::<AnimatorStateMachine>(entity).unwrap().is_blending());
    assert_eq!(app.world.get::<AnimatorController>(entity).unwrap().active_transition, None);

    app.world.get_mut::<AnimatorController>(entity).unwrap().set_bool("IsRunning", true);
    app.tick_fixed_once();
    assert_eq!(app.world.get::<AnimatorController>(entity).unwrap().current_state, "Run");
    assert_eq!(skin_point(&app, entity), Vec3::X * 2.0);
    let transform = app.world.get::<LocalTransform>(entity).unwrap();
    assert_eq!(transform.translation, root.translation);
    assert_eq!(transform.rotation, root.rotation);
    let demo_transform = app.world.get::<LocalTransform>(demo).unwrap();
    assert_ne!(demo_transform.translation, root.translation);
    assert_ne!(demo_transform.rotation, root.rotation);
}

fn constant_pose_player() -> AnimatorStateMachine {
    let mut player = AnimatorStateMachine::new("A");
    for (name, x) in [("A", 0.0), ("B", 4.0), ("C", 8.0), ("D", 12.0)] {
        let translation = JointChannel { mode: CurveInterpMode::Linear, keys: vec![(0.0, Vec3::X * x)] };
        player.add_clip(AnimationClip { name: name.into(), duration: 1.0, looping: false, tracks: vec![JointTrack::from_trs_channels(0, Some(translation), None, None)], morph_tracks: Vec::new() });
    }
    player
}

#[test]
fn interrupted_fixed_fade_keeps_the_advanced_base_pose_in_playback_and_preview() {
    let mut app = App::new();
    app.add_plugin(AnimPlugin);
    app.world.resource_mut::<Time>().fixed_dt = 0.125;
    let skeleton = skeleton();
    let mut player = constant_pose_player();
    let mut graph = AnimatorController::idle();
    graph.states[0].motion = "A".into();
    for name in ["B", "C"] {
        let mut state = AnimatorStateNode::empty(name.into(), [0.0; 2]);
        state.motion = name.into();
        graph.states.push(state);
    }
    for (from, to, exit_time) in [("Idle", "B", 0.125), ("B", "C", 0.25)] {
        graph.transitions.push(AnimatorTransition {
            from_state: from.into(), to_state: to.into(), duration: 0.5, blend_2d: Default::default(),
            has_exit_time: true, exit_time, condition: None,
        });
    }
    player.bind_controller(&mut graph, 0.0);
    let mut preview = player.clone();
    let mut preview_graph = graph.clone();
    let entity = app.world.spawn((SkinPlayback3D, skeleton.clone(), player, SkinMatrices::default(), graph)).id();

    for (state, time, x) in [("B", 0.0, 0.0), ("B", 0.125, 1.0), ("C", 0.0, 2.0), ("C", 0.125, 3.5)] {
        app.tick_fixed_once();
        let player = app.world.get::<AnimatorStateMachine>(entity).unwrap();
        assert_eq!(player.current_state, state);
        assert_eq!(player.current_time, time);
        assert_eq!(player.sampled_poses[0].translation, Vec3::X * x);
    }
    for _ in 0..3 { app.tick_fixed_once(); }
    let player = app.world.get::<AnimatorStateMachine>(entity).unwrap();
    assert_eq!(player.sampled_poses[0].translation, Vec3::X * 8.0);
    assert!(!player.is_blending());

    let mut preview_skin = SkinMatrices::default();
    let mut rig = AuthoredRigPlayback3D::default();
    assert!(preview.sample_authored_rig_preview(&skeleton, &mut preview_skin, &mut rig, 0.375, Some(&mut preview_graph), 0.125, None).is_some());
    assert_eq!(preview.current_state, "C");
    assert_eq!(preview.current_time, 0.0);
    assert_eq!(preview.sampled_poses[0].translation, Vec3::X * 2.0);
}

#[test]
fn interrupted_direct_fade_keeps_the_base_pose_across_repeated_switches() {
    let mut player = constant_pose_player();
    let rest = [JointPose { scale: Vec3::splat(2.0), ..Default::default() }];
    player.transition_to("B", 0.5);
    player.advance(0.25, rest.len(), &rest);
    assert_eq!(player.sampled_poses[0].translation, Vec3::X * 2.0);
    player.transition_to("C", 0.5);
    player.advance(0.0, rest.len(), &rest);
    assert_eq!(player.sampled_poses[0].translation, Vec3::X * 2.0);
    player.advance(0.125, rest.len(), &rest);
    assert_eq!(player.sampled_poses[0].translation, Vec3::X * 3.5);
    player.transition_to("A", 0.5);
    player.transition_to("D", 0.5);
    player.advance(0.0, rest.len(), &rest);
    assert_eq!(player.sampled_poses[0].translation, Vec3::X * 3.5);
    assert_eq!(player.sampled_poses[0].scale, rest[0].scale);
    player.advance(0.5, rest.len(), &rest);
    assert_eq!(player.sampled_poses[0].translation, Vec3::X * 12.0);
    assert!(!player.is_blending());
}

#[test]
fn fixed_controller_exits_after_multiple_loops_in_both_directions_and_resets_on_seek() {
    for speed in [1.0, -1.0] {
        let mut app = App::new();
        app.add_plugin(AnimPlugin);
        app.world.resource_mut::<Time>().fixed_dt = 0.25;
        let mut ctrl = AnimatorController::default();
        let state = &mut ctrl.states[0];
        state.motion = "Loop".into();
        let edge = &mut ctrl.transitions[0];
        edge.condition = None;
        edge.has_exit_time = true;
        edge.exit_time = 2.5;
        edge.duration = 0.0;
        let mut player = AnimatorStateMachine::new("Loop");
        player.add_clip(AnimationClip { name: "Loop".into(), duration: 1.0, looping: true, tracks: vec![], morph_tracks: Vec::new() });
        let start = if speed < 0.0 { 1.0 } else { 0.0 };
        player.configure_playback("Loop", true, true, speed, start);
        player.bind_controller(&mut ctrl, start);
        let entity = app.world.spawn((SkinPlayback3D, skeleton(), player, SkinMatrices::default(), ctrl)).id();
        for _ in 0..5 { app.tick_fixed_once(); }
        app.world.get_mut::<AnimatorStateMachine>(entity).unwrap().seek(start);
        for _ in 0..9 {
            app.tick_fixed_once();
            assert_eq!(app.world.get::<AnimatorController>(entity).unwrap().current_state, "Idle");
        }
        app.tick_fixed_once();
        let ctrl = app.world.get::<AnimatorController>(entity).unwrap();
        assert_eq!(ctrl.current_state, "Walk");
        assert_eq!(ctrl.active_transition, None);
    }
}

fn spawn_reverse_loop(dt: f32, start: f32, exit_time: f32, conditioned: bool) -> (App, Entity) {
    let mut app = App::new();
    app.add_plugin(AnimPlugin);
    app.world.resource_mut::<Time>().fixed_dt = dt;
    let mut ctrl = AnimatorController::default();
    ctrl.states[0].motion = "Loop".into();
    let edge = &mut ctrl.transitions[0];
    edge.has_exit_time = true;
    edge.exit_time = exit_time;
    edge.duration = 0.0;
    if !conditioned {
        edge.condition = None;
    }
    let mut player = AnimatorStateMachine::new("Loop");
    player.add_clip(AnimationClip { name: "Loop".into(), duration: 1.0, looping: true, tracks: vec![], morph_tracks: Vec::new() });
    player.configure_playback("Loop", true, true, -1.0, start);
    player.bind_controller(&mut ctrl, start);
    let entity = app.world.spawn((SkinPlayback3D, skeleton(), player, SkinMatrices::default(), ctrl)).id();
    (app, entity)
}

#[test]
fn reverse_loop_from_default_zero_counts_cycles_and_exit_time_accurately() {
    let (mut app, entity) = spawn_reverse_loop(0.25, 0.0, 0.8, false);
    for expected_time in [0.75, 0.5, 0.25] {
        app.tick_fixed_once();
        let ctrl = app.world.get::<AnimatorController>(entity).unwrap();
        assert_eq!(ctrl.current_state, "Idle");
        assert_eq!(ctrl.state_time, expected_time);
    }
    app.tick_fixed_once();
    assert_eq!(app.world.get::<AnimatorController>(entity).unwrap().current_state, "Walk");

    let (mut app, entity) = spawn_reverse_loop(0.25, 0.0, 1.25, false);
    for expected_time in [0.75, 0.5, 0.25, 0.0] {
        app.tick_fixed_once();
        let ctrl = app.world.get::<AnimatorController>(entity).unwrap();
        assert_eq!(ctrl.current_state, "Idle");
        assert_eq!(ctrl.state_time, expected_time);
    }
    app.tick_fixed_once();
    assert_eq!(app.world.get::<AnimatorController>(entity).unwrap().current_state, "Walk");
}

#[test]
fn reverse_loop_from_duration_does_not_fire_early_after_exact_zero() {
    let (mut app, entity) = spawn_reverse_loop(0.25, 1.0, 0.8, true);
    for expected_time in [0.75, 0.5, 0.25, 0.0] {
        app.tick_fixed_once();
        let ctrl = app.world.get::<AnimatorController>(entity).unwrap();
        assert_eq!(ctrl.current_state, "Idle");
        assert_eq!(ctrl.state_time, expected_time);
    }
    app.world.get_mut::<AnimatorController>(entity).unwrap().set_float("Speed", 1.0);
    for expected_time in [0.75, 0.5, 0.25] {
        app.tick_fixed_once();
        let ctrl = app.world.get::<AnimatorController>(entity).unwrap();
        assert_eq!(ctrl.current_state, "Idle");
        assert_eq!(ctrl.state_time, expected_time);
    }
    app.tick_fixed_once();
    assert_eq!(app.world.get::<AnimatorController>(entity).unwrap().current_state, "Walk");
}

#[test]
fn reverse_loop_non_aligned_step_crosses_zero_on_exact_tick() {
    for start in [0.0, 1.0] {
        let (mut app, entity) = spawn_reverse_loop(0.3, start, 0.95, false);
        for _ in 0..3 {
            app.tick_fixed_once();
            assert_eq!(app.world.get::<AnimatorController>(entity).unwrap().current_state, "Idle");
        }
        app.tick_fixed_once();
        assert_eq!(app.world.get::<AnimatorController>(entity).unwrap().current_state, "Walk");

        let (mut app, entity) = spawn_reverse_loop(0.3, start, 0.95, true);
        for _ in 0..4 {
            app.tick_fixed_once();
            assert_eq!(app.world.get::<AnimatorController>(entity).unwrap().current_state, "Idle");
        }
        assert!((app.world.get::<AnimatorController>(entity).unwrap().state_time - 0.8).abs() < 1e-5);
        app.world.get_mut::<AnimatorController>(entity).unwrap().set_float("Speed", 1.0);
        app.tick_fixed_once();
        let ctrl = app.world.get::<AnimatorController>(entity).unwrap();
        assert_eq!(ctrl.current_state, "Idle");
        assert!((ctrl.state_time - 0.5).abs() < 1e-5);
    }
}
