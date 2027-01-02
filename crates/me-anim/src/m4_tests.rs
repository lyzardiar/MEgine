//! Stream M4-3 safety, cache/hint parity tests, and release microbenchmark for `me-anim`.

use super::*;
use me_base::{Mat4, Quat, Vec3};

fn make_skeleton(joint_count: usize) -> Skeleton {
    let mut joints = Vec::with_capacity(joint_count);
    for i in 0..joint_count {
        let name = if i == 0 {
            "Root".into()
        } else if i == joint_count / 2 {
            "Spine".into()
        } else {
            format!("Bone_{i}")
        };
        joints.push(Joint {
            name,
            parent: i.checked_sub(1),
            inverse_bind_matrix: Mat4::IDENTITY,
            rest_pose: JointPose {
                translation: Vec3::new(0.0, 0.1, 0.0),
                rotation: Quat::IDENTITY,
                scale: Vec3::ONE,
            },
        });
    }
    Skeleton { joints }
}

fn make_keyed_clip(name: &str, joint_count: usize, key_count: usize) -> AnimationClip {
    let mut tracks = Vec::with_capacity(joint_count);
    for j in 0..joint_count {
        let mut t_keys = Vec::with_capacity(key_count);
        let mut r_keys = Vec::with_capacity(key_count);
        for k in 0..key_count {
            let t = k as f32 / (key_count - 1).max(1) as f32;
            let phase = t * std::f32::consts::TAU + j as f32 * 0.13;
            t_keys.push((t, Vec3::new(phase.sin() * 0.05, 0.1 + phase.cos() * 0.02, 0.0)));
            r_keys.push((t, Quat::from_rotation_z(phase.sin() * 0.25)));
        }
        tracks.push(JointTrack::from_trs_channels(
            j,
            Some(JointChannel { mode: CurveInterpMode::Linear, keys: t_keys }),
            Some(JointChannel { mode: CurveInterpMode::Linear, keys: r_keys }),
            None,
        ));
    }
    AnimationClip {
        name: name.into(),
        duration: 1.0,
        looping: true,
        tracks,
        morph_tracks: Vec::new(),
    }
}

fn make_ssm_controller(tag: &str, pos_offset: f32) -> AnimatorController {
    let mut ssm = SubStateMachine3D::empty();
    let idle_id = ssm.allocate().unwrap();
    let run_id = ssm.allocate().unwrap();
    let group_id = ssm.allocate().unwrap();
    let edge_id = ssm.allocate().unwrap();
    ssm.groups.push(GraphGroup3D {
        id: group_id,
        name: format!("Group_{tag}"),
        parent: GraphScope3D::Root,
        position: [pos_offset, pos_offset * 2.0],
        entry_pos: [pos_offset, 0.0],
        exit_pos: [0.0, pos_offset],
        any_state_pos: [pos_offset * 3.0, pos_offset],
        default_entry: Some(GraphEntry3D::Leaf(idle_id)),
    });
    ssm.leaves.push(GraphLeaf3D { id: idle_id, state: format!("Idle_{tag}"), scope: GraphScope3D::Group(group_id) });
    ssm.leaves.push(GraphLeaf3D { id: run_id, state: format!("Run_{tag}"), scope: GraphScope3D::Group(group_id) });
    ssm.root_entry = Some(GraphEntry3D::GroupEntry(group_id));
    ssm.edges.push(GraphEdge3D {
        id: edge_id,
        source: GraphSource3D::Leaf(idle_id),
        target: GraphTarget3D::Leaf(run_id),
        duration: 0.2,
        has_exit_time: false,
        exit_time: 0.0,
        condition: Some(ParamCondition { param: "Speed".into(), op: ConditionOp::Greater, threshold: 0.5 }),
    });
    AnimatorController {
        controller_name: format!("Ctrl_{tag}"),
        default_state: format!("Idle_{tag}"),
        current_state: format!("Idle_{tag}"),
        states: vec![
            AnimatorStateNode { motion: "Idle".into(), ..AnimatorStateNode::empty(format!("Idle_{tag}"), [0.0, 0.0]) },
            AnimatorStateNode { motion: "Run".into(), ..AnimatorStateNode::empty(format!("Run_{tag}"), [100.0, 0.0]) },
        ],
        transitions: Vec::new(),
        parameters: vec![AnimatorParam { name: "Speed".into(), value: AnimatorParamValue::Float(0.0) }],
        sub_state_machine_3d: Some(ssm),
        ..AnimatorController::idle()
    }
}

#[test]
fn transition_infinite_fade_and_invalid_advance_dt_are_safe() {
    let rest = [JointPose::default()];
    let mut sm = AnimatorStateMachine::new("A");
    sm.add_clip(make_keyed_clip("A", 1, 2));
    sm.add_clip(make_keyed_clip("B", 1, 2));
    sm.transition_to("B", f32::INFINITY);
    assert!(!sm.is_blending(), "infinite fade duration must not create a stuck crossfade");
    assert_eq!(sm.current_state, "B");

    sm.advance(0.1, 1, &rest);
    let time_before = sm.current_time;
    let pose_before = sm.sampled_poses[0];
    sm.advance(f32::NAN, 1, &rest);
    assert_eq!(sm.current_time, time_before);
    assert_eq!(sm.sampled_poses[0].translation, pose_before.translation);
    sm.advance(-0.5, 1, &rest);
    assert_eq!(sm.current_time, time_before);

    sm.speed = f32::NAN;
    sm.advance(0.1, 1, &rest);
    assert!(sm.current_time.is_finite());
    assert_eq!(sm.current_time, time_before);
}

#[test]
fn clip_normalized_time_and_timeline_quat_guard_non_finite_and_stepped() {
    for dur in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let clip = AnimationClip { name: "Bad".into(), duration: dur, looping: true, tracks: Vec::new(), morph_tracks: Vec::new() };
        assert_eq!(clip.normalized_time(0.5), 0.0);
        assert_eq!(clip.normalized_time(f32::NAN), 0.0);
        assert_eq!(clip.normalized_time(f32::INFINITY), 0.0);
    }
    let valid = AnimationClip { name: "Ok".into(), duration: 2.0, looping: true, tracks: Vec::new(), morph_tracks: Vec::new() };
    assert_eq!(valid.normalized_time(f32::NAN), 0.0);

    let q0 = Quat::from_xyzw(0.0, 2.0, 0.0, 0.0); // unnormalized intentionally
    let q1 = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
    let tl = TimelinePlayer {
        duration: 1.0,
        curve_mode: CurveInterpMode::Stepped,
        translation_keys: vec![(0.0, Vec3::new(1.0, 2.0, 3.0)), (1.0, Vec3::new(9.0, 8.0, 7.0))],
        rotation_keys: vec![(0.0, q0), (1.0, q1)],
        ..Default::default()
    };
    let nan_rot = tl.evaluate_rotation_at(f32::NAN).unwrap();
    assert!(nan_rot.is_normalized(), "NaN time must return normalized first rotation key");
    assert_eq!(tl.evaluate_translation_at(f32::NAN), Some(Vec3::new(1.0, 2.0, 3.0)));
    assert_eq!(tl.evaluate_translation_at(0.75), Some(Vec3::new(1.0, 2.0, 3.0)));
    let stepped_rot = tl.evaluate_rotation_at(0.75).unwrap();
    assert!(stepped_rot.is_normalized());
    assert!(stepped_rot.abs_diff_eq(q0.normalize(), 1e-5));

    // Zero-duration 2D clip timing must never yield NaN.
    let zero_2d = ClipTiming2D { ticks_per_second: 60, duration_ticks: 0, wrap_mode: WrapMode2D::Loop };
    assert_eq!(zero_2d.playback_tick(1.0), 0.0);
    assert_eq!(zero_2d.playback_tick(f64::NAN), 0.0);
}

#[test]
fn near_singular_ik_parent_and_non_finite_weight_are_rejected() {
    let skeleton = make_skeleton(4);
    let mut poses = vec![JointPose::default(); 4];
    poses[0].scale = Vec3::new(1e-5, 1e-5, 1e-5); // det = 1e-15 <= 1e-12
    let before = poses[1].rotation;
    let aim = AimConstraint3D { joint: 1, local_axis: Vec3::Z, target: Vec3::new(0.0, 0.0, 5.0), weight: 1.0 };
    assert!(!aim.solve(&skeleton, &mut poses));
    assert_eq!(poses[1].rotation, before);

    let ik = TwoBoneIk3D { root: 1, mid: 2, tip: 3, target: Vec3::new(1.0, 0.0, 0.0), pole: Vec3::Z, weight: 1.0 };
    assert!(!ik.solve(&skeleton, &mut poses));

    poses[0].scale = Vec3::ONE;
    let inf_aim = AimConstraint3D { weight: f32::INFINITY, ..aim };
    assert!(!inf_aim.solve(&skeleton, &mut poses));
    let inf_ik = TwoBoneIk3D { weight: f32::INFINITY, ..ik };
    assert!(!inf_ik.solve(&skeleton, &mut poses));
}

#[test]
fn multi_actor_ssm_cache_parity_and_position_invariance() {
    let ctrls: Vec<_> = ["A", "B", "C", "D"].iter().enumerate().map(|(i, tag)| make_ssm_controller(tag, i as f32 * 50.0)).collect();
    let moved_a = make_ssm_controller("A", 999.0);
    let ssm_a = ctrls[0].sub_state_machine_3d.as_ref().unwrap();
    let ssm_moved = moved_a.sub_state_machine_3d.as_ref().unwrap();
    let key_a = ssm_a.with_resolved_cached(&ctrls[0].states, &ctrls[0].parameters, |c| c.key);
    let key_moved = ssm_moved.with_resolved_cached(&moved_a.states, &moved_a.parameters, |c| c.key);
    assert_eq!(key_a, key_moved, "editor visual positions must not invalidate structural SSM cache key");

    for round in 0..4 {
        for ctrl in &ctrls {
            let ssm = ctrl.sub_state_machine_3d.as_ref().unwrap();
            let direct = ssm.resolve(&ctrl.states, &ctrl.parameters);
            let cached_entry = ssm.with_resolved_cached(&ctrl.states, &ctrl.parameters, |c| (c.resolved.entry, c.resolved.issues.len()));
            assert_eq!(cached_entry, (direct.entry, direct.issues.len()), "round {round}");
        }
    }
}

#[test]
fn cached_avatar_mask_invalidates_on_skeleton_and_mask_change() {
    let skel_a = make_skeleton(6);
    let mut skel_b = make_skeleton(6);
    skel_b.joints[2].name = "RenamedJoint".into();
    let mask_a = AnimatorMask3D { roots: vec!["Spine".into()], inverted: false };
    let mask_b = AnimatorMask3D { roots: vec!["Spine".into()], inverted: true };

    let mut ctrl = AnimatorController {
        controller_name: "MaskTest".into(),
        default_state: "Base".into(),
        current_state: "Base".into(),
        states: vec![AnimatorStateNode { motion: "Base".into(), ..AnimatorStateNode::empty("Base".into(), [0.0, 0.0]) }],
        layers_3d: vec![AnimatorLayer3D {
            name: "Upper".into(),
            weight: 1.0,
            blend_mode: LayerBlendMode3D::Override,
            mask: Some(mask_a.clone()),
            default_state: "Pose".into(),
            states: vec![AnimatorStateNode { motion: "Override".into(), ..AnimatorStateNode::empty("Pose".into(), [0.0, 0.0]) }],
            ..Default::default()
        }],
        ..AnimatorController::idle()
    };

    let mut base_clip = make_keyed_clip("Base", 6, 2);
    base_clip.duration = 1.0;
    base_clip.tracks = (0..6).map(|j| JointTrack::from_poses(j, vec![0.0, 1.0], vec![
        JointPose::default(),
        JointPose::default(),
    ])).collect();
    let mut override_clip = make_keyed_clip("Override", 6, 2);
    override_clip.duration = 1.0;
    override_clip.tracks = (0..6).map(|j| JointTrack::from_poses(j, vec![0.0, 1.0], vec![
        JointPose { translation: Vec3::new(10.0, 0.0, 0.0), ..Default::default() },
        JointPose { translation: Vec3::new(10.0, 0.0, 0.0), ..Default::default() },
    ])).collect();

    let mut sm = AnimatorStateMachine::new("Base");
    sm.add_clip(base_clip);
    sm.add_clip(override_clip);
    sm.bind_controller_with_layers(&mut ctrl, 0.0);

    let mut skin = SkinMatrices::default();
    sm.sample_skin_with_rig_and_aim(&skel_a, &mut skin, &ctrl.layers_3d, None, None, None, &[], None, None, None, 0.0);
    assert!(sm.sampled_poses[2].translation.x.abs() < 1e-4);
    assert!((sm.sampled_poses[3].translation.x - 10.0).abs() < 1e-4);

    // Invert mask -> Bone_2 now receives override, Bone_3 does not.
    ctrl.layers_3d[0].mask = Some(mask_b);
    sm.sample_skin_with_rig_and_aim(&skel_a, &mut skin, &ctrl.layers_3d, None, None, None, &[], None, None, None, 0.0);
    assert!((sm.sampled_poses[2].translation.x - 10.0).abs() < 1e-4);
    assert!(sm.sampled_poses[3].translation.x.abs() < 1e-4);

    // Skeleton change must produce a distinct fingerprint and resolve against the new skeleton.
    assert_ne!(AnimatorMask3D::skeleton_fingerprint(&skel_a), AnimatorMask3D::skeleton_fingerprint(&skel_b));
    assert_ne!(mask_a.fingerprint(), ctrl.layers_3d[0].mask.as_ref().unwrap().fingerprint());
}

#[test]
fn cursor_hint_sampling_matches_unhinted_forward_backward_and_seeks() {
    let clip = make_keyed_clip("Walk", 8, 17);
    let mut hints = Vec::new();
    let mut hinted = vec![JointPose::default(); 8];
    let mut unhinted = vec![JointPose::default(); 8];
    let times = [0.0, 0.05, 0.12, 0.37, 0.61, 0.99, 1.0, 0.85, 0.42, 0.15, 0.02, 0.77, 0.11, 0.93];
    for &t in &times {
        hinted.fill(JointPose::default());
        unhinted.fill(JointPose::default());
        clip.sample_into_with_hints(t, &mut hinted, &mut hints);
        clip.sample_into(t, &mut unhinted);
        for j in 0..8 {
            assert!(hinted[j].translation.abs_diff_eq(unhinted[j].translation, 1e-6), "t={t} j={j}");
            assert!(hinted[j].rotation.abs_diff_eq(unhinted[j].rotation, 1e-6), "t={t} j={j}");
        }
    }
}

#[test]
fn update_animators_resamples_on_clip_skeleton_or_animator_mutation_at_zero_dt() {
    let mut app = App::new();
    app.add_plugin(AnimPlugin);
    let skeleton = make_skeleton(1);
    let sm = AnimatorStateMachine::new("idle");
    let entity = app.world.spawn((skeleton, sm, SkinMatrices::default())).id();

    // Initial tick populates rest pose; second zero-dt tick settles change ticks.
    app.tick(0.0);
    app.tick(0.0);
    assert_eq!(app.world.get::<SkinMatrices>(entity).unwrap().palette.len(), 1);
    assert!((app.world.get::<SkinMatrices>(entity).unwrap().palette[0].cols[3][0]).abs() < 1e-5);

    let make_translated_clip = |x: f32| AnimationClip {
        name: "idle".into(),
        duration: 1.0,
        looping: true,
        tracks: vec![JointTrack::from_poses(
            0,
            vec![0.0, 1.0],
            vec![
                JointPose { translation: Vec3::new(x, 0.0, 0.0), ..Default::default() },
                JointPose { translation: Vec3::new(x, 0.0, 0.0), ..Default::default() },
            ],
        )],
        morph_tracks: Vec::new(),
    };

    // (1) add_clip while dt == 0.0
    app.world.get_mut::<AnimatorStateMachine>(entity).unwrap().add_clip(make_translated_clip(5.0));
    app.tick(0.0);
    assert!((app.world.get::<SkinMatrices>(entity).unwrap().palette[0].cols[3][0] - 5.0).abs() < 1e-5);

    // (2) Skeleton mutation while dt == 0.0
    app.tick(0.0);
    app.world.get_mut::<Skeleton>(entity).unwrap().joints[0].inverse_bind_matrix =
        Mat4::from_translation(Vec3::new(0.0, 7.0, 0.0));
    app.tick(0.0);
    assert!((app.world.get::<SkinMatrices>(entity).unwrap().palette[0].cols[3][1] - 7.0).abs() < 1e-5);

    // (3) Direct animator mutation while dt == 0.0 (without add_clip)
    app.tick(0.0);
    app.world.get_mut::<AnimatorStateMachine>(entity).unwrap().clips.insert("idle".into(), make_translated_clip(9.0));
    app.tick(0.0);
    assert!((app.world.get::<SkinMatrices>(entity).unwrap().palette[0].cols[3][0] - 9.0).abs() < 1e-5);
}

#[test]
fn ssm_cache_invalidates_on_nan_group_position() {
    let ctrl_ok = make_ssm_controller("NanTest", 10.0);
    let mut ctrl_nan = ctrl_ok.clone();
    ctrl_nan.sub_state_machine_3d.as_mut().unwrap().groups[0].position[0] = f32::NAN;

    let ssm_ok = ctrl_ok.sub_state_machine_3d.as_ref().unwrap();
    let ssm_nan = ctrl_nan.sub_state_machine_3d.as_ref().unwrap();
    let (key_ok, issues_ok) = ssm_ok.with_resolved_cached(&ctrl_ok.states, &ctrl_ok.parameters, |c| (c.key, c.resolved.issues.len()));
    let (key_nan, issues_nan) = ssm_nan.with_resolved_cached(&ctrl_nan.states, &ctrl_nan.parameters, |c| (c.key, c.resolved.issues.len()));
    assert_ne!(key_ok, key_nan, "NaN group position must invalidate SSM cache key");
    assert!(issues_nan > issues_ok, "NaN group position must surface validation issue in resolved cache");
}

#[test]
fn joint_channel_sample_with_hint_handles_usize_max_without_overflow() {
    let channel = JointChannel {
        mode: CurveInterpMode::Linear,
        keys: vec![(0.0, 0.0f32), (1.0, 1.0), (2.0, 2.0), (3.0, 3.0)],
    };
    let mut hint = usize::MAX;
    let sampled = channel.sample_with_hint(1.5, &mut hint, |a, b, t| a + (b - a) * t);
    assert_eq!(sampled, Some(1.5));
    assert_eq!(hint, 1);
}

#[test]
fn blend_curve_2d_weight_preserves_f64_precision() {
    assert_eq!(BlendCurve2D::Linear.weight(0.1), 0.1);
    assert_eq!(BlendCurve2D::SmoothStep.weight(0.1), 0.1 * 0.1 * (3.0 - 2.0 * 0.1));
}

#[test]
#[ignore = "Release microbenchmark"]
fn bench_m4_anim_masked_rig_and_ssm() {
    let skeleton = make_skeleton(64);
    let mut skin = SkinMatrices::default();
    let idle = make_keyed_clip("Idle", 64, 33);
    let run = make_keyed_clip("Run", 64, 33);
    let mut actors: Vec<_> = (0..4)
        .map(|i| {
            let mut ctrl = make_ssm_controller(&format!("Actor{i}"), i as f32 * 25.0);
            ctrl.layers_3d.push(AnimatorLayer3D {
                name: "Upper".into(),
                weight: 0.75,
                blend_mode: LayerBlendMode3D::Override,
                mask: Some(AnimatorMask3D { roots: vec!["Spine".into()], inverted: false }),
                default_state: "UpperIdle".into(),
                states: vec![AnimatorStateNode { motion: "Run".into(), ..AnimatorStateNode::empty("UpperIdle".into(), [0.0, 0.0]) }],
                ..Default::default()
            });
            let mut sm = AnimatorStateMachine::new("Idle");
            sm.add_clip(idle.clone());
            sm.add_clip(run.clone());
            sm.bind_controller_with_layers(&mut ctrl, 0.0);
            (ctrl, sm)
        })
        .collect();

    let start = std::time::Instant::now();
    let dt = 1.0 / 60.0;
    for step in 0..1000 {
        for (idx, (ctrl, sm)) in actors.iter_mut().enumerate() {
            let speed = if (step / 120 + idx) % 2 == 0 { 0.0 } else { 1.0 };
            ctrl.set_float("Speed", speed);
            sm.step_skin_controller(dt, ctrl, None, &skeleton, None);
            sm.sample_skin_with_rig_and_aim(&skeleton, &mut skin, &ctrl.layers_3d, None, None, None, &[], None, None, None, dt);
        }
    }
    let elapsed = start.elapsed();
    assert_eq!(skin.palette.len(), 64);
    eprintln!("bench_m4_anim_masked_rig_and_ssm: 4 actors x 1000 steps x 64 bones in {elapsed:?}");
}
