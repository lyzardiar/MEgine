use super::*;
use crate::{AnimationClip, AnimatorParam, AnimatorParamValue, AnimatorStateNode, AnimatorTransition, ConditionOp, CurveInterpMode, Joint, JointChannel, JointPose, JointTrack, ParamCondition};
use me_app::App;
use me_base::{Mat4, Quat, Vec3};
use me_ecs::{Entity, LocalTransform};
use std::f32::consts::FRAC_PI_2;

const DT: f32 = 1.0 / 60.0;

fn close(actual: f32, expected: f32) {
    assert!((actual - expected).abs() <= 1e-5, "{actual} != {expected}");
}

fn close_vec(actual: Vec3, expected: Vec3) {
    assert!(actual.abs_diff_eq(expected, 1e-5), "{actual:?} != {expected:?}");
}

fn matrix(app: &App, entity: Entity, joint: usize) -> Mat4 {
    Mat4::from_cols_array_2d(&app.world.get::<SkinMatrices>(entity).unwrap().palette[joint].cols)
}

fn two_joint_bar() -> (Skeleton, AnimatorStateMachine) {
    let identity = Mat4::IDENTITY.to_cols_array_2d();
    let tip_rest = JointPose { translation: Vec3::X, ..Default::default() };
    let tip_ibm = Mat4::from_translation(-Vec3::X).to_cols_array_2d();
    let skeleton = Skeleton { joints: vec![
        Joint::from_gltf("Root", None, &identity, JointPose::default(), &identity),
        Joint::from_gltf("Tip", Some(0), &tip_ibm, tip_rest, &identity),
    ] };
    let mut animator = AnimatorStateMachine::new("Rest");
    for (name, bend) in [("Rest", Quat::IDENTITY), ("Bend90", Quat::from_rotation_z(FRAC_PI_2))] {
        animator.add_clip(AnimationClip { name: name.into(), duration: 1.0, looping: true, tracks: vec![JointTrack {
            joint_index: 1,
            translation: None,
            rotation: Some(JointChannel::from_samples(CurveInterpMode::Linear, &[0.0, 0.5, 1.0], &[Quat::IDENTITY.to_array(), bend.to_array(), Quat::IDENTITY.to_array()], Quat::from_array)),
            scale: None,
        }] });
    }
    (skeleton, animator)
}

fn spawn_bar(app: &mut App, skeleton: Skeleton, mut animator: AnimatorStateMachine, playback: SkinnedPlayback) -> Entity {
    let mut skin = SkinMatrices::default();
    assert_eq!(playback.reset(&skeleton, &mut animator, &mut skin, None), SkinClipStatus::Sampled);
    app.world.spawn((skeleton, animator, skin, playback)).id()
}

#[test]
fn two_joint_instances_hit_f0_f29_f30_with_pause_and_single_step() {
    let mut app = App::new();
    app.add_plugin(crate::AnimPlugin);
    let (skeleton, animator) = two_joint_bar();
    let arm_a = spawn_bar(&mut app, skeleton.clone(), animator.clone(), SkinnedPlayback { clip_name: "Rest".into(), ..Default::default() });
    let arm_b = spawn_bar(&mut app, skeleton, animator, SkinnedPlayback { clip_name: "Bend90".into(), ..Default::default() });
    let tip = Vec3::new(2.0, 0.0, 0.0);
    for entity in [arm_a, arm_b] {
        close_vec(matrix(&app, entity, 1).transform_point3(tip), tip);
    }

    // Alternate multi-step and render-only frames before pausing at F29.
    for _ in 0..14 {
        app.tick(2.0 * DT);
    }
    app.tick(0.0);
    app.tick(DT);
    let bent_f29 = matrix(&app, arm_b, 1);
    let angle29 = FRAC_PI_2 * (29.0 / 30.0);
    close_vec(bent_f29.transform_point3(tip), Vec3::new(1.0 + angle29.cos(), angle29.sin(), 0.0));
    close(app.world.get::<AnimatorStateMachine>(arm_b).unwrap().current_time, 29.0 / 60.0);
    for _ in 0..3 {
        app.tick_edit_only();
    }
    assert_eq!(app.world.resource::<Time>().frame_count, 16);
    assert_eq!(matrix(&app, arm_b, 1), bent_f29);
    app.tick(DT);

    assert_eq!(app.world.get::<AnimatorStateMachine>(arm_b).unwrap().current_time, 0.5);
    close_vec(matrix(&app, arm_a, 1).transform_point3(tip), tip);
    close_vec(matrix(&app, arm_b, 1).transform_point3(tip), Vec3::new(1.0, 1.0, 0.0));

    // CPU skinning and ground projection of the face vertices specified by TwoJointBar.
    let samples = [
        (0.0, 0.2, 0.0, [0.5, 0.4, 0.2], -0.85),
        (0.0, -0.2, 0.0, [0.5, 0.0, 0.2], -0.55),
        (1.0, 0.2, 0.5, [1.4, 0.3, 0.2], -0.775),
        (1.0, -0.2, 0.5, [1.6, 0.1, 0.2], -0.625),
        (2.0, 0.2, 1.0, [1.3, 1.2, 0.2], -1.45),
        (2.0, -0.2, 1.0, [1.7, 1.2, 0.2], -1.45),
    ];
    for (x, y, tip_weight, bent, shadow_z) in samples {
        let vertex = Vec3::new(x, y, 0.2);
        for (entity, origin, expected, expected_shadow_z) in [
            (arm_a, Vec3::new(-2.5, 0.2, 0.0), Vec3::new(x - 2.5, y + 0.2, 0.2), if y > 0.0 { -0.85 } else { -0.55 }),
            (arm_b, Vec3::new(0.5, 0.2, 0.0), bent.into(), shadow_z),
        ] {
            let root = matrix(&app, entity, 0).transform_point3(vertex);
            let tip = matrix(&app, entity, 1).transform_point3(vertex);
            let world = origin + root.lerp(tip, tip_weight);
            let shadow = world + Vec3::new(0.0, -0.8, -0.6) * ((world.y + 1.0) / 0.8);
            close_vec(world, expected);
            close_vec(shadow, Vec3::new(expected.x, -1.0, expected_shadow_z));
        }
    }
}

#[test]
fn static_scrub_preserves_channel_times_rest_and_parent_transform() {
    let (mut skeleton, mut animator) = two_joint_bar();
    skeleton.joints[1].parent_transform = Mat4::from_translation(Vec3::Y * 2.0);
    // The clip uses distinct per-channel times and leaves the tip's scale at rest.
    skeleton.joints[1].rest_pose.scale = Vec3::splat(3.0);
    animator.add_clip(AnimationClip { name: "Channels".into(), duration: 1.0, looping: true, tracks: vec![JointTrack {
        joint_index: 1,
        translation: Some(JointChannel::from_samples(CurveInterpMode::Stepped, &[0.0, 0.5, 1.0], &[[1.0, 0.0, 0.0], [4.0, 0.0, 0.0], [7.0, 0.0, 0.0]], Vec3::from_array)),
        rotation: Some(JointChannel::from_samples(CurveInterpMode::Linear, &[0.25, 0.75], &[Quat::IDENTITY.to_array(), (Quat::from_rotation_z(FRAC_PI_2) * -3.0).to_array()], Quat::from_array)),
        scale: None,
    }] });
    let mut skin = SkinMatrices::default();
    for (time, position, angle) in [(0.49, 1.0, FRAC_PI_2 * 0.48), (0.5, 4.0, FRAC_PI_2 * 0.5), (1.0, 7.0, FRAC_PI_2), (0.5, 4.0, FRAC_PI_2 * 0.5)] {
        assert_eq!(sample_skin_pose(&skeleton, &animator, Some("Channels"), time, &mut skin), SkinClipStatus::Sampled);
        close_vec(skin.model_space[1].transform_point3(Vec3::ZERO), Vec3::new(position, 2.0, 0.0));
        close_vec(skin.model_space[1].transform_vector3(Vec3::X), Vec3::new(angle.cos(), angle.sin(), 0.0) * 3.0);
    }
    assert_eq!(animator.current_state, "Rest");
    assert_eq!(animator.current_time, 0.0);
    assert!(animator.sampled_poses.is_empty());
    for (name, status) in [(None, SkinClipStatus::BindPose), (Some("Deleted"), SkinClipStatus::MissingClip)] {
        assert_eq!(sample_skin_pose(&skeleton, &animator, name, 0.5, &mut skin), status);
        assert!(skin.palette.iter().all(|entry| entry.cols == Mat4::IDENTITY.to_cols_array_2d()));
    }
}

#[test]
fn reverse_loop_endpoints_playing_speed_and_author_reset() {
    let mut app = App::new();
    app.add_plugin(crate::AnimPlugin);
    let (skeleton, animator) = two_joint_bar();
    let author = SkinnedPlayback { clip_name: "Bend90".into(), looping: false, speed: -1.0, initial_time: 0.5, ..Default::default() };
    let actor = spawn_bar(&mut app, skeleton.clone(), animator, author.clone());
    assert_eq!(app.world.get::<AnimatorStateMachine>(actor).unwrap().current_time, 0.5);
    for _ in 0..5 {
        app.tick(8.0 * DT);
    }
    assert_eq!(app.world.get::<AnimatorStateMachine>(actor).unwrap().current_time, 0.0);
    app.world.get_mut::<SkinnedPlayback>(actor).unwrap().looping = true;
    app.tick(DT);
    close(app.world.get::<AnimatorStateMachine>(actor).unwrap().current_time, 59.0 / 60.0);

    let frozen = matrix(&app, actor, 1);
    app.world.get_mut::<SkinnedPlayback>(actor).unwrap().playing = false;
    app.tick(3.0 * DT);
    assert_eq!(matrix(&app, actor, 1), frozen);
    {
        let mut playback = app.world.get_mut::<SkinnedPlayback>(actor).unwrap();
        playback.playing = true;
        playback.speed = 0.0;
    }
    app.tick(DT);
    assert_eq!(matrix(&app, actor, 1), frozen);

    let mut entity = app.world.entity_mut(actor);
    let mut animator = entity.take::<AnimatorStateMachine>().unwrap();
    let mut skin = SkinMatrices::default();
    assert_eq!(author.reset(&skeleton, &mut animator, &mut skin, None), SkinClipStatus::Sampled);
    assert_eq!(animator.current_time, 0.5);
    let mut missing = author.clone();
    missing.clip_name = "Deleted".into();
    assert_eq!(missing.reset(&skeleton, &mut animator, &mut skin, None), SkinClipStatus::MissingClip);
    entity.insert((animator, skin, missing));
    app.tick(DT);
    assert_eq!(matrix(&app, actor, 1), Mat4::IDENTITY);
    let animator = app.world.get::<AnimatorStateMachine>(actor).unwrap();
    assert_eq!(animator.current_state, "Deleted");
    assert_eq!(animator.skin_clip_status(), SkinClipStatus::MissingClip);
}

fn graph_node(name: &str, motion: &str) -> AnimatorStateNode {
    AnimatorStateNode { name: name.into(), motion: motion.into(), speed: 1.0, duration: 1.0, looping: false, position: [0.0, 0.0], bob_amp: 3.0, spin_deg: 120.0 }
}

#[test]
fn graph_motion_crossfade_blends_trs_without_demo_transform() {
    let mut app = App::new();
    app.add_plugin(crate::AnimPlugin);
    let (skeleton, mut animator) = two_joint_bar();
    let target_pose = JointPose { translation: Vec3::new(2.0, 4.0, 6.0), scale: Vec3::new(3.0, 5.0, 7.0), rotation: Quat::from_rotation_z(FRAC_PI_2) * 2.0 };
    animator.add_clip(AnimationClip { name: "TargetClip".into(), duration: 1.0, looping: true, tracks: vec![JointTrack::from_poses(0, &[0.0], &[target_pose])] });
    let authored = LocalTransform::from_translation(Vec3::new(3.0, 4.0, 5.0));
    let mut ctrl = AnimatorController {
        default_state: "EntryState".into(),
        states: vec![graph_node("EntryState", "Rest"), graph_node("TargetState", "TargetClip")],
        transitions: vec![AnimatorTransition {
            from_state: "EntryState".into(), to_state: "TargetState".into(), duration: 2.0 * DT,
            has_exit_time: true, exit_time: 0.03,
            condition: Some(ParamCondition { param: "Go".into(), op: ConditionOp::IfTrue, threshold: 0.0 }),
        }],
        parameters: vec![AnimatorParam { name: "Go".into(), value: AnimatorParamValue::Bool(false) }],
        ..Default::default()
    };
    let playback = SkinnedPlayback { clip_name: "Bend90".into(), ..Default::default() };
    let mut skin = SkinMatrices::default();
    assert_eq!(playback.reset(&skeleton, &mut animator, &mut skin, Some(&mut ctrl)), SkinClipStatus::Sampled);
    assert_eq!(animator.current_state, "Rest");
    let actor = app.world.spawn((skeleton.clone(), animator, skin, playback.clone(), ctrl.clone(), authored)).id();
    let ordinary = app.world.spawn((ctrl, authored)).id();
    app.world.get_mut::<AnimatorController>(actor).unwrap().set_bool("Go", true);
    app.tick(DT);
    assert_eq!(app.world.get::<AnimatorController>(actor).unwrap().current_state, "EntryState");
    app.tick(DT);
    let ctrl = app.world.get::<AnimatorController>(actor).unwrap();
    assert_eq!(ctrl.current_state, "TargetState");
    assert_eq!(ctrl.skinned_motion("TargetState"), Some("TargetClip"));
    assert_eq!(ctrl.active_transition, Some((0, 0.0)));
    assert_eq!(matrix(&app, actor, 0), Mat4::IDENTITY);
    app.tick_edit_only();
    assert_eq!(app.world.get::<AnimatorController>(actor).unwrap().active_transition, Some((0, 0.0)));

    app.tick(DT);
    let pose = app.world.get::<AnimatorStateMachine>(actor).unwrap().sampled_poses[0];
    close_vec(pose.translation, Vec3::new(1.0, 2.0, 3.0));
    close_vec(pose.scale, Vec3::new(2.0, 3.0, 4.0));
    close(pose.rotation.length(), 1.0);
    close_vec(pose.rotation * Vec3::X, Vec3::splat(std::f32::consts::FRAC_1_SQRT_2).with_z(0.0));
    let mut restored_ctrl = app.world.get::<AnimatorController>(actor).unwrap().clone();
    assert_eq!(restored_ctrl.active_transition, Some((0, 0.5)));
    let mut restored_animator = app.world.get::<AnimatorStateMachine>(actor).unwrap().clone();
    let mut restored_skin = SkinMatrices::default();
    playback.reset(&skeleton, &mut restored_animator, &mut restored_skin, Some(&mut restored_ctrl));
    assert_eq!(restored_ctrl.current_state, "EntryState");
    assert!(restored_ctrl.active_transition.is_none());
    assert!(!restored_animator.is_blending());
    assert_eq!(restored_animator.current_state, "Rest");
    assert_eq!(restored_animator.current_time, 0.0);
    assert_eq!(restored_skin.palette[0].cols, Mat4::IDENTITY.to_cols_array_2d());

    app.tick(DT);
    let ctrl = app.world.get::<AnimatorController>(actor).unwrap();
    assert!(ctrl.active_transition.is_none());
    assert!(!app.world.get::<AnimatorStateMachine>(actor).unwrap().is_blending());
    let tr = app.world.get::<LocalTransform>(actor).unwrap();
    assert_eq!((tr.translation, tr.rotation, tr.scale), (authored.translation, authored.rotation, authored.scale));
    assert_ne!(app.world.get::<LocalTransform>(ordinary).unwrap().translation, authored.translation);
}
