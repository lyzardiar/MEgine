use crate::{AnimationClip, AnimatorController, AnimatorParam, AnimatorParamValue, AnimatorStateMachine, BlendTree3D, CurveInterpMode, Joint, JointChannel, JointPose, JointTrack, Skeleton, SkinMatrices};
use crate::controller::{BlendTree1D, BlendTree2DDirectional, BlendTreeChild1D, BlendTreeDirection2D};
use me_base::{Mat4, Vec3};

fn linear(low: &str, high: &str) -> Box<BlendTree3D> {
    Box::new(BlendTree3D::Linear(BlendTree1D { parameter: "Speed".into(), children: vec![
        BlendTreeChild1D { threshold: 0.0, clip: low.into() },
        BlendTreeChild1D { threshold: 1.0, clip: high.into() },
    ] }))
}

fn parameter(name: &str, value: f32) -> AnimatorParam {
    AnimatorParam { name: name.into(), value: AnimatorParamValue::Float(value) }
}

fn channel(duration: f32, start: Vec3, end: Vec3) -> JointChannel<Vec3> {
    JointChannel { mode: CurveInterpMode::Linear, keys: vec![(0.0, start), (duration, end)] }
}

fn translation_clip(name: &str, duration: f32, start: Vec3, end: Vec3) -> AnimationClip {
    AnimationClip { name: name.into(), duration, looping: false, tracks: vec![
        JointTrack::from_trs_channels(0, Some(channel(duration, start, end)), None, None),
    ], morph_tracks: Vec::new() }
}

fn skeleton(root: JointPose) -> Skeleton {
    Skeleton { joints: vec![
        Joint { name: "root".into(), parent: None, inverse_bind_matrix: Mat4::IDENTITY, rest_pose: root },
        Joint { name: "tip".into(), parent: Some(0), inverse_bind_matrix: Mat4::IDENTITY, rest_pose: JointPose { translation: Vec3::Y * 2.0, ..Default::default() } },
    ] }
}

fn assert_vec(actual: Vec3, expected: Vec3) {
    assert!(actual.abs_diff_eq(expected, 1e-6), "{actual:?} != {expected:?}");
}

#[test]
fn linear_blend_resamples_partial_tracks_and_falls_back_when_a_child_is_missing() {
    let mut graph = AnimatorController::idle();
    graph.parameters.push(parameter("Speed", 0.25));
    graph.states[0].motion = "Fallback".into();
    graph.states[0].duration = 2.0;
    graph.states[0].blend_tree_3d = Some(linear("Short", "Long"));
    let rest = JointPose { translation: Vec3::X * 10.0, scale: Vec3::splat(2.0), ..Default::default() };
    let skeleton = skeleton(rest);
    let mut player = AnimatorStateMachine::new("");
    player.add_clip(translation_clip("Short", 0.5, Vec3::ZERO, Vec3::X * 4.0));
    player.add_clip(AnimationClip { name: "Long".into(), duration: 4.0, looping: false, tracks: vec![
        JointTrack::from_trs_channels(0, None, None, Some(channel(4.0, rest.scale, Vec3::splat(6.0)))),
        JointTrack::from_trs_channels(1, Some(channel(4.0, Vec3::Y * 2.0, Vec3::Y * 6.0)), None, None),
    ], morph_tracks: Vec::new() });
    player.add_clip(translation_clip("Fallback", 0.25, Vec3::X * 24.0, Vec3::X * 32.0));
    let mut skin = SkinMatrices::default();
    player.bind_controller(&mut graph, 0.5);
    player.sample_skin(&skeleton, &mut skin);
    assert_eq!(player.effective_clip_name(), "Short");
    assert_eq!(player.effective_duration(), 2.0);
    assert_eq!(graph.normalized_time, 0.25);
    assert_vec(player.sampled_poses[0].translation, Vec3::X * 3.25);
    assert_vec(player.sampled_poses[0].scale, Vec3::splat(2.25));
    assert_vec(player.sampled_poses[1].translation, Vec3::Y * 2.25);

    graph.set_float("Speed", 1.0);
    assert!(player.update_skin_playback(0.0, Some(&mut graph), None, &skeleton).0);
    player.sample_skin(&skeleton, &mut skin);
    assert_eq!(player.effective_clip_name(), "Long");
    assert_eq!(graph.current_state, "Idle");
    assert_eq!(graph.state_time, 0.5);
    assert_eq!(graph.normalized_time, 0.25);
    assert_vec(player.sampled_poses[0].translation, rest.translation);
    assert_vec(player.sampled_poses[0].scale, Vec3::splat(3.0));
    assert_vec(player.sampled_poses[1].translation, Vec3::Y * 3.0);
    assert!(!player.update_skin_playback(0.0, Some(&mut graph), None, &skeleton).0);

    let short = player.clips.remove("Short").unwrap();
    assert!(player.update_skin_playback(0.0, Some(&mut graph), None, &skeleton).0);
    player.sample_skin(&skeleton, &mut skin);
    assert_eq!(player.effective_clip_name(), "Fallback");
    assert_eq!(player.effective_duration(), 0.25);
    assert_eq!(graph.state_time, 0.25);
    assert_eq!(graph.normalized_time, 1.0);
    assert_vec(player.sampled_poses[0].translation, Vec3::X * 32.0);
    assert_vec(player.sampled_poses[1].translation, Vec3::Y * 2.0);

    player.add_clip(short);
    assert!(player.update_skin_playback(0.0, Some(&mut graph), None, &skeleton).0);
    assert_eq!(player.effective_clip_name(), "Long");
    assert_eq!(graph.state_time, 0.25);
    assert_eq!(graph.normalized_time, 0.125);
}

#[test]
fn directional_blend_uses_one_phase_for_three_unequal_clips() {
    let mut graph = AnimatorController::idle();
    graph.parameters = vec![parameter("X", 0.25), parameter("Y", 0.25)];
    graph.states[0].duration = 4.0;
    graph.states[0].blend_tree_3d = Some(Box::new(BlendTree3D::Directional(BlendTree2DDirectional {
        parameter_x: "X".into(), parameter_y: "Y".into(), center: Some("Center".into()),
        directions: vec![
            BlendTreeDirection2D { x: 1.0, y: 0.0, clip: "East".into() },
            BlendTreeDirection2D { x: 0.0, y: 1.0, clip: "North".into() },
        ],
    })));
    let mut player = AnimatorStateMachine::new("");
    for (name, duration, end) in [("Center", 0.5, Vec3::Z * 12.0), ("East", 2.0, Vec3::X * 4.0), ("North", 8.0, Vec3::Y * 8.0)] {
        player.add_clip(translation_clip(name, duration, Vec3::ZERO, end));
    }
    player.bind_controller(&mut graph, 1.0);
    player.sample_skin(&skeleton(JointPose::default()), &mut SkinMatrices::default());
    let radius = 0.25_f32.hypot(0.25);
    assert_vec(player.sampled_poses[0].translation, Vec3::new(radius * 0.5, radius, 3.0 * (1.0 - radius)));
    assert_eq!(graph.normalized_time, 0.25);
    assert_eq!(player.effective_clip_name(), "Center");
}

#[test]
fn blended_root_motion_crosses_loops_in_both_directions() {
    let mut graph = AnimatorController::idle();
    graph.parameters.push(parameter("Speed", 0.25));
    graph.states[0].duration = 2.0;
    graph.states[0].looping = true;
    graph.states[0].blend_tree_3d = Some(linear("Short", "Long"));
    let mut player = AnimatorStateMachine::new("");
    player.add_clip(translation_clip("Short", 0.5, Vec3::ZERO, Vec3::X * 2.0));
    player.add_clip(translation_clip("Long", 4.0, Vec3::ZERO, Vec3::Y * 6.0));
    player.bind_controller(&mut graph, 1.75);
    let root = Some((0, JointPose::default()));
    let skeleton = skeleton(JointPose::default());

    let (_, forward) = player.update_skin_playback(2.5, Some(&mut graph), root, &skeleton);
    assert_vec(forward.translation, Vec3::new(1.875, 1.875, 0.0));
    assert_eq!(graph.state_time, 0.25);
    assert_eq!(graph.normalized_time, 0.125);
    player.speed = -1.0;
    let (_, reverse) = player.update_skin_playback(2.5, Some(&mut graph), root, &skeleton);
    assert_vec(reverse.translation, -forward.translation);
    assert_eq!(graph.state_time, 1.75);
    assert_eq!(graph.normalized_time, 0.875);
}

#[test]
fn transition_freezes_source_weights_and_starts_target_after_trigger_step() {
    let mut graph = AnimatorController::default_locomotion();
    graph.set_float("Speed", 0.25);
    graph.states[0].blend_tree_3d = Some(linear("SourceShort", "SourceLong"));
    graph.states[1].blend_tree_3d = Some(linear("TargetShort", "TargetLong"));
    graph.states[1].duration = 2.0;
    graph.states[1].speed = 1.0;
    graph.transitions.truncate(1);
    graph.transitions[0].condition = None;
    graph.transitions[0].has_exit_time = true;
    graph.transitions[0].exit_time = 0.25;
    graph.transitions[0].duration = 1.0;
    let mut player = AnimatorStateMachine::new("");
    for (name, duration, end) in [
        ("SourceShort", 0.5, Vec3::X * 4.0), ("SourceLong", 4.0, Vec3::X * 12.0),
        ("TargetShort", 1.0, Vec3::Y * 8.0), ("TargetLong", 8.0, Vec3::Y * 16.0),
    ] {
        player.add_clip(translation_clip(name, duration, Vec3::ZERO, end));
    }
    let skeleton = skeleton(JointPose::default());
    let mut skin = SkinMatrices::default();
    let root = Some((0, JointPose::default()));
    player.bind_controller(&mut graph, 0.0);

    let (_, trigger) = player.update_skin_playback(0.5, Some(&mut graph), root, &skeleton);
    player.sample_skin(&skeleton, &mut skin);
    assert_eq!(graph.current_state, "Walk");
    assert_eq!(graph.state_time, 0.0);
    assert_eq!(graph.normalized_time, 0.0);
    assert_eq!(graph.active_transition, Some((0, 0.0)));
    assert_eq!(player.effective_clip_name(), "TargetShort");
    assert_vec(trigger.translation, Vec3::X * 1.5);
    assert_vec(player.sampled_poses[0].translation, Vec3::X * 1.5);

    graph.set_float("Speed", 1.0);
    let (_, mid) = player.update_skin_playback(0.5, Some(&mut graph), root, &skeleton);
    player.sample_skin(&skeleton, &mut skin);
    assert_eq!(graph.state_time, 0.5);
    assert_eq!(graph.active_transition, Some((0, 0.5)));
    assert_eq!(player.effective_clip_name(), "TargetLong");
    assert_vec(mid.translation, Vec3::new(1.125, 1.0, 0.0));
    assert_vec(player.sampled_poses[0].translation, Vec3::new(1.5, 2.0, 0.0));

    let (_, end) = player.update_skin_playback(0.5, Some(&mut graph), root, &skeleton);
    player.sample_skin(&skeleton, &mut skin);
    assert_eq!(graph.state_time, 1.0);
    assert_eq!(graph.active_transition, None);
    assert!(!player.is_blending());
    assert_vec(end.translation, Vec3::new(0.375, 3.0, 0.0));
    assert_vec(player.sampled_poses[0].translation, Vec3::Y * 8.0);
}
