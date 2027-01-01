use super::*;
use me_base::{Mat4, Quat, Vec3};
use std::f32::consts::FRAC_PI_2;

fn joint(name: &str, parent: Option<usize>, translation: Vec3) -> Joint {
    Joint { name: name.into(), parent, inverse_bind_matrix: Mat4::IDENTITY, rest_pose: JointPose { translation, ..Default::default() } }
}

fn translations(index: usize, end: Vec3) -> JointTrack {
    JointTrack::from_trs_channels(index, Some(JointChannel { mode: CurveInterpMode::Linear, keys: vec![(0.0, Vec3::ZERO), (1.0, end)] }), None, None)
}

fn vector_near(actual: Vec3, expected: Vec3) { assert!(actual.abs_diff_eq(expected, 1e-5), "{actual:?} != {expected:?}"); }

#[test]
fn authored_rig_preview_matches_fixed_playback_across_an_automatic_transition() {
    let skeleton = Skeleton { joints: vec![joint("root", None, Vec3::ZERO), joint("tip", Some(0), Vec3::Y)] };
    let mut animator = AnimatorStateMachine::new("Source");
    for (name, translation, rotation) in [("Source", Vec3::X, Quat::from_rotation_z(FRAC_PI_2)), ("Target", Vec3::Y, Quat::from_rotation_x(FRAC_PI_2))] {
        animator.add_clip(AnimationClip { name: name.into(), duration: 1.0, looping: false, tracks: vec![
            JointTrack::from_poses(0, vec![0.0, 1.0], vec![JointPose::default(), JointPose { translation, rotation, ..Default::default() }]),
            translations(1, translation * 2.0),
        ], morph_tracks: Vec::new() });
    }
    let mut controller = AnimatorController::default_locomotion();
    controller.states[0].motion = "Source".into();
    controller.states[1].motion = "Target".into();
    controller.transitions.truncate(1);
    controller.transitions[0].condition = None;
    controller.transitions[0].has_exit_time = true;
    controller.transitions[0].exit_time = 0.25;
    controller.transitions[0].duration = 0.25;
    let mut layer = AnimationLayer3D::new("Source", AvatarMask::from_subtrees(&skeleton, &[1]));
    layer.weight = 0.5;
    layer.speed = -1.0;
    layer.looping = Some(true);
    let layers = AnimationLayers3D { layers: vec![layer] };
    let rig = || AuthoredRigPlayback3D { layers: layers.clone(), root_motion: Some(RootMotion3D::new(0)), two_bone_ik: None, ..Default::default() };
    animator.configure_playback("Source", true, false, 1.0, 0.0);
    animator.bind_controller(&mut controller, 0.0);

    let mut app = App::new();
    app.add_plugin(AnimPlugin);
    let fixed_dt = app.world.resource::<Time>().fixed_step_seconds();
    let owner = LocalTransform::from_trs(Vec3::new(1.0, 2.0, 3.0), Quat::from_rotation_y(0.3), Vec3::new(2.0, 1.0, 3.0));
    let entity = app.world.spawn((SkinPlayback3D, skeleton.clone(), animator.clone(), SkinMatrices::default(), controller.clone(), rig(), owner)).id();
    let rigid = app.world.spawn((SkinPlayback3D, skeleton.clone(), animator.clone(), SkinMatrices::default(), controller.clone(), rig(), LocalTransform::IDENTITY)).id();
    let mut elapsed_steps = 0;
    for (steps, elapsed, state, blending) in [(14, 14.0_f32 / 60.0, "Idle", false), (22, 0.375, "Walk", true), (45, 0.75, "Walk", false)] {
        for _ in elapsed_steps..steps { app.tick_fixed_once(); }
        elapsed_steps = steps;
        let mut preview = animator.clone();
        let mut preview_controller = controller.clone();
        let mut preview_rig = rig();
        let mut preview_skin = SkinMatrices::default();
        let mut preview_owner = owner;
        let delta = preview.sample_authored_rig_preview(&skeleton, &mut preview_skin, &mut preview_rig, elapsed, Some(&mut preview_controller), fixed_dt, Some(&mut preview_owner)).unwrap();
        let running_controller = app.world.get::<AnimatorController>(entity).unwrap();
        let running_animator = app.world.get::<AnimatorStateMachine>(entity).unwrap();
        let running_skin = app.world.get::<SkinMatrices>(entity).unwrap();
        let running_rig = app.world.get::<AuthoredRigPlayback3D>(entity).unwrap();
        let transform = app.world.get::<LocalTransform>(rigid).unwrap();
        assert_eq!(preview_controller.current_state, state);
        assert_eq!(&preview_controller, running_controller);
        assert_eq!(&preview_owner, app.world.get::<LocalTransform>(entity).unwrap());
        assert_eq!(preview.current_time, running_animator.current_time);
        assert_eq!(preview.is_blending(), blending);
        assert_eq!(preview_rig.layers.layers[0].time(), running_rig.layers.layers[0].time());
        assert_eq!(preview_skin.model_space.len(), running_skin.model_space.len());
        for (actual, expected) in preview_skin.model_space.iter().zip(&running_skin.model_space) {
            assert!(actual.abs_diff_eq(*expected, 1e-5));
        }
        vector_near(delta.translation, transform.translation_vec());
        vector_near(delta.rotation * Vec3::X, transform.rotation_quat() * Vec3::X);
        vector_near(delta.rotation * Vec3::Y, transform.rotation_quat() * Vec3::Y);
    }

    let mut preview_skin = SkinMatrices::default();
    let mut preview_rig = rig();
    let mut preview_owner = owner;
    let start = controller.clone();
    assert!(animator.sample_authored_rig_preview(&skeleton, &mut preview_skin, &mut preview_rig, 1024.125, Some(&mut controller), 0.125, Some(&mut preview_owner)).is_none());
    assert_eq!(controller, start);
    assert_eq!(preview_owner, owner);
    assert_eq!(animator.current_time, 0.0);
    assert_eq!(preview_rig.layers.layers[0].time(), 0.0);
    assert!(preview_skin.model_space.is_empty());
}

#[test]
fn authored_rig_preview_matches_scaled_fixed_playback_without_a_controller() {
    let skeleton = Skeleton { joints: vec![joint("root", None, Vec3::ZERO)] };
    let mut animator = AnimatorStateMachine::new("Turn");
    animator.add_clip(AnimationClip { name: "Turn".into(), duration: 1.0, looping: true, tracks: vec![
        JointTrack::from_poses(0, vec![0.0, 1.0], vec![JointPose::default(), JointPose { translation: Vec3::X, rotation: Quat::from_rotation_z(FRAC_PI_2), ..Default::default() }]),
    ], morph_tracks: Vec::new() });
    animator.configure_playback("Turn", true, true, -1.0, 1.0);
    let rig = || AuthoredRigPlayback3D { root_motion: Some(RootMotion3D::new(0)), ..Default::default() };
    let owner = LocalTransform::from_trs(Vec3::ZERO, Quat::from_rotation_y(0.3), Vec3::new(2.0, 1.0, 3.0));
    let mut app = App::new();
    app.add_plugin(AnimPlugin);
    app.world.resource_mut::<Time>().fixed_dt = 0.125;
    let entity = app.world.spawn((SkinPlayback3D, skeleton.clone(), animator.clone(), SkinMatrices::default(), rig(), owner)).id();
    for _ in 0..6 { app.tick_fixed_once(); }

    let mut preview_skin = SkinMatrices::default();
    let mut preview_rig = rig();
    let mut preview_owner = owner;
    assert!(animator.sample_authored_rig_preview(&skeleton, &mut preview_skin, &mut preview_rig, 1024.125, None, 0.125, Some(&mut preview_owner)).is_none());
    assert_eq!(preview_owner, owner);
    assert_eq!(animator.current_time, 1.0);
    let delta = animator.sample_authored_rig_preview(&skeleton, &mut preview_skin, &mut preview_rig, 0.75, None, 0.125, Some(&mut preview_owner)).unwrap();
    assert_eq!(&preview_owner, app.world.get::<LocalTransform>(entity).unwrap());
    assert_eq!(animator.current_time, app.world.get::<AnimatorStateMachine>(entity).unwrap().current_time);
    let mut combined = owner;
    delta.apply(&mut combined);
    assert!(!combined.translation_vec().abs_diff_eq(preview_owner.translation_vec(), 1e-5));
}

#[test]
fn animation3d_layers_mask_subtrees_blend_in_order_and_keep_unkeyed_channels() {
    let skeleton = Skeleton { joints: vec![joint("root", None, Vec3::ZERO), joint("torso", Some(0), Vec3::Y), joint("arm", Some(1), Vec3::X), joint("leg", Some(0), -Vec3::Y)] };
    let upper = AvatarMask::from_subtrees(&skeleton, &[1, 100]);
    let lower = upper.inverted(&skeleton);
    assert_eq!(upper.weights, [0.0, 1.0, 1.0, 0.0]);
    assert_eq!(lower.weights, [1.0, 0.0, 0.0, 1.0]);
    let mut animator = AnimatorStateMachine::new("base");
    let rotation = Quat::from_rotation_z(FRAC_PI_2);
    animator.add_clip(AnimationClip { name: "base".into(), duration: 1.0, looping: true, tracks: vec![
        JointTrack::from_poses(2, vec![0.0], vec![JointPose { translation: Vec3::X, rotation, scale: Vec3::splat(2.0) }]), translations(3, Vec3::X),
    ], morph_tracks: Vec::new() });
    animator.add_clip(AnimationClip { name: "upper".into(), duration: 1.0, looping: true, tracks: vec![translations(2, Vec3::Y * 4.0), translations(3, Vec3::Y * 99.0)], morph_tracks: Vec::new() });
    animator.add_clip(AnimationClip { name: "lower".into(), duration: 1.0, looping: false, tracks: vec![translations(2, Vec3::Y * 99.0), translations(3, Vec3::Z * 6.0)], morph_tracks: Vec::new() });
    let mut top = AnimationLayer3D::new("upper", upper);
    top.weight = 0.5;
    let layers = AnimationLayers3D { layers: vec![top, AnimationLayer3D::new("lower", lower)] };
    let mut app = App::new();
    app.add_plugin(AnimPlugin);
    app.world.resource_mut::<Time>().fixed_dt = 0.5;
    let entity = app.world.spawn((SkinPlayback3D, skeleton, animator, SkinMatrices::default(), layers)).id();
    app.tick_fixed_once();
    let poses = &app.world.get::<AnimatorStateMachine>(entity).unwrap().sampled_poses;
    vector_near(poses[2].translation, Vec3::new(0.5, 1.0, 0.0));
    vector_near(poses[2].rotation * Vec3::X, Vec3::Y);
    vector_near(poses[2].scale, Vec3::splat(2.0));
    vector_near(poses[3].translation, Vec3::Z * 3.0);
    let palette = app.world.get::<SkinMatrices>(entity).unwrap();
    vector_near(palette.model_space[2].transform_point3(Vec3::ZERO), Vec3::new(0.5, 2.0, 0.0));
    app.tick_fixed_once();
    let layers = app.world.get::<AnimationLayers3D>(entity).unwrap();
    assert_eq!([layers.layers[0].time(), layers.layers[1].time()], [0.0, 1.0]);
}

#[test]
fn animation3d_root_motion_composes_multi_loop_turns_and_reverses_them() {
    let skeleton = Skeleton { joints: vec![joint("root", None, Vec3::ZERO)] };
    let mut animator = AnimatorStateMachine::new("move");
    let turn = Quat::from_rotation_z(FRAC_PI_2);
    animator.add_clip(AnimationClip { name: "move".into(), duration: 1.0, looping: true,
        tracks: vec![JointTrack::from_poses(0, vec![0.0, 1.0], vec![JointPose::default(), JointPose { translation: Vec3::X, rotation: turn, scale: Vec3::splat(2.0) }])], morph_tracks: Vec::new() });
    animator.configure_playback("move", true, true, 2.0, 0.0);
    let mut app = App::new();
    app.add_plugin(AnimPlugin);
    app.world.resource_mut::<Time>().fixed_dt = 1.0;
    let entity = app.world.spawn((SkinPlayback3D, skeleton, animator, SkinMatrices::default(), RootMotion3D::new(0), LocalTransform::IDENTITY)).id();
    app.tick_fixed_once();
    let pose = app.world.get::<LocalTransform>(entity).unwrap();
    vector_near(pose.translation_vec(), Vec3::X + Vec3::Y);
    vector_near(pose.rotation_quat() * Vec3::X, -Vec3::X);
    let skeleton = app.world.get::<SkinMatrices>(entity).unwrap();
    assert!(skeleton.model_space[0].abs_diff_eq(Mat4::IDENTITY, 1e-5));
    app.world.get_mut::<AnimatorStateMachine>(entity).unwrap().set_playback_controls(true, true, -2.0);
    app.tick_fixed_once();
    let pose = app.world.get::<LocalTransform>(entity).unwrap();
    vector_near(pose.translation_vec(), Vec3::ZERO);
    vector_near(pose.rotation_quat() * Vec3::X, Vec3::X);

    let mut animator = app.world.get_mut::<AnimatorStateMachine>(entity).unwrap();
    animator.set_playback_controls(false, true, 1.0);
    animator.seek(0.5);
    app.tick_fixed_once();
    assert_eq!(app.world.get::<RootMotion3D>(entity).unwrap().delta, RootMotionDelta::default());
    let joint_pose = app.world.get::<AnimatorStateMachine>(entity).unwrap().sampled_poses[0];
    vector_near(joint_pose.translation, Vec3::ZERO);
    vector_near(joint_pose.scale, Vec3::splat(1.5));
}

#[test]
fn animation3d_root_motion_blends_clip_velocity_and_can_be_consumed_without_transform() {
    let skeleton = Skeleton { joints: vec![joint("root", None, Vec3::ZERO)] };
    let mut animator = AnimatorStateMachine::new("walk");
    for (name, distance) in [("walk", Vec3::X), ("strafe", Vec3::Y * 2.0)] {
        animator.add_clip(AnimationClip { name: name.into(), duration: 1.0, looping: false, tracks: vec![translations(0, distance)], morph_tracks: Vec::new() });
    }
    animator.transition_to("strafe", 1.0);
    let mut root = RootMotion3D::new(0);
    root.apply_to_transform = false;
    let mut app = App::new();
    app.add_plugin(AnimPlugin);
    app.world.resource_mut::<Time>().fixed_dt = 0.5;
    let entity = app.world.spawn((skeleton, animator, SkinMatrices::default(), root)).id();
    app.tick_fixed_once();
    let delta = app.world.get::<RootMotion3D>(entity).unwrap().delta;
    vector_near(delta.translation, Vec3::X * 0.375 + Vec3::Y * 0.25);
    assert_eq!(delta.rotation, Quat::IDENTITY);
}

#[test]
fn animation3d_two_bone_ik_uses_model_space_target_and_pole_before_palette() {
    let skeleton = Skeleton { joints: vec![joint("actor", None, Vec3::Z), joint("root", Some(0), Vec3::ZERO), joint("mid", Some(1), Vec3::X), joint("tip", Some(2), Vec3::X)] };
    let mut ik = TwoBoneIk3D { root: 1, mid: 2, tip: 3, target: Vec3::Y + Vec3::Z, pole: Vec3::NEG_Z, weight: 1.0 };
    let mut app = App::new();
    app.add_plugin(AnimPlugin);
    let entity = app.world.spawn((SkinPlayback3D, skeleton, AnimatorStateMachine::new(""), SkinMatrices::default(), ik)).id();
    app.tick_fixed_once();
    let matrices = app.world.get::<SkinMatrices>(entity).unwrap();
    vector_near(matrices.model_space[3].transform_point3(Vec3::ZERO), ik.target);
    assert!(matrices.model_space[2].transform_point3(Vec3::ZERO).z < 0.5);

    ik.target = Vec3::Y * 10.0 + Vec3::Z;
    app.world.entity_mut(entity).insert(ik);
    app.tick_fixed_once();
    let matrices = app.world.get::<SkinMatrices>(entity).unwrap();
    vector_near(matrices.model_space[3].transform_point3(Vec3::ZERO), Vec3::Y * 2.0 + Vec3::Z);

    ik.mid = 3;
    app.world.entity_mut(entity).insert(ik);
    app.tick_fixed_once();
    let matrices = app.world.get::<SkinMatrices>(entity).unwrap();
    vector_near(matrices.model_space[3].transform_point3(Vec3::ZERO), Vec3::X * 2.0 + Vec3::Z);
}
