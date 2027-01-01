use crate::ik3d::{AimConstraint3D, TwoBoneIk3D};
use crate::ik3d_constraints::{
    BoneConstraint3D, FootChain3D, FootGroundHit3D, FootGroundingHits3D, FootGroundingIk3D,
    FootGroundingState3D, ParentConstraint3D, PositionConstraint3D, RotationConstraint3D,
};
use crate::{AnimationClip, AnimatorStateMachine, AuthoredRigPlayback3D, Joint, JointPose, Skeleton, SkinMatrices};
use me_base::{Mat4, Quat, Vec3};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

fn joint(name: &str, parent: Option<usize>, translation: Vec3) -> Joint {
    Joint {
        name: name.into(),
        parent,
        inverse_bind_matrix: Mat4::IDENTITY,
        rest_pose: JointPose { translation, ..Default::default() },
    }
}

fn world_pos(skeleton: &Skeleton, poses: &[JointPose], index: usize) -> Vec3 {
    let mut skin = SkinMatrices::default();
    skin.evaluate(skeleton, poses);
    skin.model_space[index].w_axis.truncate()
}

fn world_rot(skeleton: &Skeleton, poses: &[JointPose], index: usize) -> Quat {
    let mut skin = SkinMatrices::default();
    skin.evaluate(skeleton, poses);
    skin.model_space[index].to_scale_rotation_translation().1.normalize()
}

fn biped_skeleton() -> Skeleton {
    // 0: Root
    // 1: Pelvis (y=1.0)
    // 2: L_Hip (-0.15, 0, 0), 3: L_Knee (0, -0.5, 0), 4: L_Ankle (0, -0.5, 0)
    // 5: R_Hip (+0.15, 0, 0), 6: R_Knee (0, -0.5, 0), 7: R_Ankle (0, -0.5, 0)
    Skeleton {
        joints: vec![
            joint("Root", None, Vec3::ZERO),
            joint("Pelvis", Some(0), Vec3::new(0.0, 1.0, 0.0)),
            joint("L_Hip", Some(1), Vec3::new(-0.15, 0.0, 0.0)),
            joint("L_Knee", Some(2), Vec3::new(0.0, -0.5, 0.0)),
            joint("L_Ankle", Some(3), Vec3::new(0.0, -0.5, 0.0)),
            joint("R_Hip", Some(1), Vec3::new(0.15, 0.0, 0.0)),
            joint("R_Knee", Some(5), Vec3::new(0.0, -0.5, 0.0)),
            joint("R_Ankle", Some(6), Vec3::new(0.0, -0.5, 0.0)),
        ],
    }
}

fn rest_poses(skeleton: &Skeleton) -> Vec<JointPose> {
    skeleton.joints.iter().map(|j| j.rest_pose).collect()
}

#[test]
fn parent_rotation_and_position_constraints_preserve_untouched_components() {
    let skeleton = Skeleton {
        joints: vec![
            joint("Root", None, Vec3::ZERO),
            joint("Source", Some(0), Vec3::new(2.0, 1.0, 0.0)),
            joint("Parent", Some(0), Vec3::new(-1.0, 0.0, 0.0)),
            joint("Driven", Some(2), Vec3::new(0.0, 0.5, 0.0)),
        ],
    };
    let mut poses = rest_poses(&skeleton);
    poses[1].rotation = Quat::from_rotation_y(FRAC_PI_2);
    poses[2].rotation = Quat::from_rotation_z(FRAC_PI_4);
    poses[3].scale = Vec3::new(2.0, 3.0, 4.0);

    // PositionConstraint copies source model position + model offset without inheriting source rotation.
    let mut pos_poses = poses.clone();
    let pos_c = PositionConstraint3D { joint: 3, source_joint: 1, weight: 1.0, offset: Vec3::new(0.0, 1.0, 0.0) };
    let orig_rot = pos_poses[3].rotation;
    assert!(pos_c.solve(&skeleton, &mut pos_poses));
    assert!(world_pos(&skeleton, &pos_poses, 3).abs_diff_eq(Vec3::new(2.0, 2.0, 0.0), 1e-4));
    assert_eq!(pos_poses[3].rotation, orig_rot);
    assert_eq!(pos_poses[3].scale, Vec3::new(2.0, 3.0, 4.0));

    // RotationConstraint copies source model rotation * offset without touching translation or scale.
    let mut rot_poses = poses.clone();
    let offset_q = Quat::from_rotation_x(0.3);
    let rot_c = RotationConstraint3D { joint: 3, source_joint: 1, weight: 1.0, offset: offset_q };
    let orig_tr = rot_poses[3].translation;
    assert!(rot_c.solve(&skeleton, &mut rot_poses));
    let expected_rot = (poses[1].rotation * offset_q).normalize();
    let dot = world_rot(&skeleton, &rot_poses, 3).dot(expected_rot).abs();
    assert!((1.0 - dot).abs() < 1e-4);
    assert_eq!(rot_poses[3].translation, orig_tr);
    assert_eq!(rot_poses[3].scale, Vec3::new(2.0, 3.0, 4.0));

    // ParentConstraint with affect_rotation only leaves translation intact; both enabled follows rigidly.
    let mut parent_poses = poses.clone();
    let pc = ParentConstraint3D {
        joint: 3,
        source_joint: 1,
        weight: 1.0,
        affect_translation: true,
        affect_rotation: true,
        translation_offset: Vec3::X,
        rotation_offset: Quat::IDENTITY,
    };
    assert!(pc.solve(&skeleton, &mut parent_poses));
    let expected_pos = poses[1].translation + poses[1].rotation * Vec3::X;
    assert!(world_pos(&skeleton, &parent_poses, 3).abs_diff_eq(expected_pos, 1e-4));
    let dot = world_rot(&skeleton, &parent_poses, 3).dot(poses[1].rotation).abs();
    assert!((1.0 - dot).abs() < 1e-4);
    assert_eq!(parent_poses[3].scale, Vec3::new(2.0, 3.0, 4.0));

    // Guards: self-constraint, zero weight, out-of-range joint, singular parent.
    assert!(!ParentConstraint3D { joint: 1, ..pc }.solve(&skeleton, &mut parent_poses));
    assert!(!PositionConstraint3D { weight: 0.0, ..pos_c }.solve(&skeleton, &mut parent_poses));
    assert!(!RotationConstraint3D { joint: 99, ..rot_c }.solve(&skeleton, &mut parent_poses));
    let mut singular = poses;
    singular[2].scale = Vec3::ZERO;
    assert!(!pc.solve(&skeleton, &mut singular));
}

#[test]
fn ordered_bone_constraint_chain_evaluates_sequentially() {
    let skeleton = Skeleton {
        joints: vec![
            joint("Root", None, Vec3::ZERO),
            joint("Upper", Some(0), Vec3::ZERO),
            joint("Lower", Some(1), Vec3::Y),
            joint("Tip", Some(2), Vec3::Y),
            joint("Follower", Some(0), Vec3::ZERO),
        ],
    };
    let mut poses = rest_poses(&skeleton);
    let chain = vec![
        BoneConstraint3D::TwoBoneIk(TwoBoneIk3D {
            root: 1, mid: 2, tip: 3, target: Vec3::new(1.0, 1.0, 0.0), pole: Vec3::new(0.0, 1.0, 1.0), weight: 1.0,
        }),
        BoneConstraint3D::Position(PositionConstraint3D { joint: 4, source_joint: 3, weight: 1.0, offset: Vec3::ZERO }),
        BoneConstraint3D::Aim(AimConstraint3D { joint: 4, local_axis: Vec3::Y, target: Vec3::new(1.0, 2.0, 0.0), weight: 1.0 }),
    ];
    for c in &chain {
        assert!(c.solve(&skeleton, &mut poses));
    }
    let tip = world_pos(&skeleton, &poses, 3);
    let follower = world_pos(&skeleton, &poses, 4);
    assert!(tip.abs_diff_eq(Vec3::new(1.0, 1.0, 0.0), 1e-3));
    assert!(follower.abs_diff_eq(tip, 1e-3));
}

#[test]
fn foot_grounding_drops_pelvis_aligns_slope_and_clamps_tilt() {
    let skeleton = biped_skeleton();
    let mut poses = rest_poses(&skeleton);
    let fg = FootGroundingIk3D {
        enabled: true,
        pelvis: 1,
        max_pelvis_drop: 0.4,
        pelvis_smooth_speed: 0.0,
        foot_smooth_speed: 0.0,
        align_foot_rotation: true,
        max_foot_tilt_deg: 20.0,
        weight: 1.0,
        feet: vec![
            FootChain3D { hip: 2, knee: 3, ankle: 4, toe: None, pole_offset: Vec3::Z, foot_height: 0.05, foot_up_axis: Vec3::Y, weight: 1.0 },
            FootChain3D { hip: 5, knee: 6, ankle: 7, toe: None, pole_offset: Vec3::Z, foot_height: 0.05, foot_up_axis: Vec3::Y, weight: 1.0 },
        ],
    };

    // Uneven ground: left foot lower at y = -0.25, right foot higher at y = +0.10 with steep 60-degree slope.
    let steep_normal = Vec3::new(60.0_f32.to_radians().sin(), 60.0_f32.to_radians().cos(), 0.0).normalize();
    let hits = vec![
        FootGroundHit3D { grounded: true, point_model: Vec3::new(-0.15, -0.25, 0.0), normal_model: Vec3::Y },
        FootGroundHit3D { grounded: true, point_model: Vec3::new(0.15, 0.10, 0.0), normal_model: steep_normal },
    ];
    let mut state = FootGroundingState3D::default();
    assert!(fg.solve(&skeleton, &mut poses, &hits, &mut state, 0.0));
    // Desired left ankle Y = -0.20 vs animated 0.0 -> pelvis drops -0.20 (within max_pelvis_drop 0.4).
    assert!((state.last_applied_pelvis_drop - (-0.20)).abs() < 1e-4);
    assert!((world_pos(&skeleton, &poses, 4).y - (-0.20)).abs() < 1e-3);
    assert!((world_pos(&skeleton, &poses, 7).y - 0.15).abs() < 1e-3);

    // Right ankle up vector must be tilted toward steep_normal, clamped to 20 degrees.
    let right_up = world_rot(&skeleton, &poses, 7) * Vec3::Y;
    let tilt_deg = right_up.dot(Vec3::Y).clamp(-1.0, 1.0).acos().to_degrees();
    assert!((tilt_deg - 20.0).abs() < 0.5, "expected ~20 deg tilt, got {tilt_deg}");
}

#[test]
fn foot_grounding_smoothing_converges_and_ungrounded_is_noop() {
    let skeleton = biped_skeleton();
    let base_poses = rest_poses(&skeleton);
    let fg = FootGroundingIk3D {
        enabled: true,
        pelvis: 1,
        max_pelvis_drop: 0.5,
        pelvis_smooth_speed: 12.0,
        foot_smooth_speed: 12.0,
        align_foot_rotation: false,
        max_foot_tilt_deg: 30.0,
        weight: 1.0,
        feet: vec![FootChain3D {
            hip: 2, knee: 3, ankle: 4, toe: None, pole_offset: Vec3::Z, foot_height: 0.0, foot_up_axis: Vec3::Y, weight: 1.0,
        }],
    };

    // Ungrounded leaves poses unchanged and returns false.
    let mut ungrounded_poses = base_poses.clone();
    let mut ungrounded_state = FootGroundingState3D::default();
    assert!(!fg.solve(&skeleton, &mut ungrounded_poses, &[FootGroundHit3D::default()], &mut ungrounded_state, 1.0 / 60.0));
    for (got, expected) in ungrounded_poses.iter().zip(&base_poses) {
        assert_eq!(got.translation, expected.translation);
        assert_eq!(got.rotation, expected.rotation);
        assert_eq!(got.scale, expected.scale);
    }

    // Smoothing converges toward -0.25 over repeated fixed steps.
    let hits = [FootGroundHit3D { grounded: true, point_model: Vec3::new(-0.15, -0.25, 0.0), normal_model: Vec3::Y }];
    let mut state = FootGroundingState3D::default();
    let mut last = 0.0;
    for _ in 0..60 {
        let mut poses = base_poses.clone();
        assert!(fg.solve(&skeleton, &mut poses, &hits, &mut state, 1.0 / 60.0));
        assert!(state.pelvis_offset_y <= last + 1e-6);
        last = state.pelvis_offset_y;
    }
    assert!((state.pelvis_offset_y - (-0.25)).abs() < 1e-3, "got {}", state.pelvis_offset_y);

    // Integration via sample_skin_with_rig_and_aim
    let mut animator = AnimatorStateMachine::new("Idle");
    animator.add_clip(AnimationClip { name: "Idle".into(), duration: 1.0, looping: true, tracks: Vec::new(), morph_tracks: Vec::new() });
    let mut skin = SkinMatrices::default();
    let rig = AuthoredRigPlayback3D {
        foot_grounding: Some(FootGroundingIk3D { pelvis_smooth_speed: 0.0, foot_smooth_speed: 0.0, ..fg }),
        ..Default::default()
    };
    let mut hit_comp = FootGroundingHits3D { hits: hits.to_vec(), state: FootGroundingState3D::default() };
    animator.sample_skin_with_rig_and_aim(
        &skeleton, &mut skin, &[], None, None, None, &rig.constraints, rig.foot_grounding.as_ref(), Some(&mut hit_comp), None, 0.0,
    );
    assert!((hit_comp.state.last_applied_pelvis_drop - (-0.25)).abs() < 1e-4);
}

#[test]
fn parent_and_rotation_constraints_reject_singular_source_scale() {
    let skeleton = Skeleton {
        joints: vec![
            joint("Root", None, Vec3::ZERO),
            joint("Source", Some(0), Vec3::new(1.0, 2.0, 3.0)),
            joint("Parent", Some(0), Vec3::ZERO),
            joint("Driven", Some(2), Vec3::new(0.0, 0.5, 0.0)),
        ],
    };
    let mut poses = rest_poses(&skeleton);
    poses[1].scale = Vec3::ZERO;
    let orig = poses.clone();

    let pc = ParentConstraint3D {
        joint: 3,
        source_joint: 1,
        weight: 1.0,
        affect_translation: true,
        affect_rotation: true,
        translation_offset: Vec3::ZERO,
        rotation_offset: Quat::IDENTITY,
    };
    let rc = RotationConstraint3D {
        joint: 3,
        source_joint: 1,
        weight: 1.0,
        offset: Quat::IDENTITY,
    };
    assert!(!pc.solve(&skeleton, &mut poses));
    assert!(!rc.solve(&skeleton, &mut poses));
    assert_eq!(poses[3].translation, orig[3].translation);
    assert_eq!(poses[3].rotation, orig[3].rotation);
    assert_eq!(poses[3].scale, orig[3].scale);
}

#[test]
fn foot_grounding_records_pre_ik_ankles_with_and_without_hits() {
    let skeleton = biped_skeleton();
    let mut poses = rest_poses(&skeleton);
    let fg = FootGroundingIk3D {
        enabled: true,
        pelvis: 1,
        max_pelvis_drop: 0.4,
        pelvis_smooth_speed: 0.0,
        foot_smooth_speed: 0.0,
        align_foot_rotation: false,
        max_foot_tilt_deg: 20.0,
        weight: 1.0,
        feet: vec![
            FootChain3D { hip: 2, knee: 3, ankle: 4, toe: None, pole_offset: Vec3::Z, foot_height: 0.0, foot_up_axis: Vec3::Y, weight: 1.0 },
            FootChain3D { hip: 5, knee: 6, ankle: 7, toe: None, pole_offset: Vec3::Z, foot_height: 0.0, foot_up_axis: Vec3::Y, weight: 1.0 },
            FootChain3D { hip: 99, knee: 99, ankle: 99, toe: None, pole_offset: Vec3::Z, foot_height: 0.0, foot_up_axis: Vec3::Y, weight: 1.0 },
        ],
    };
    let hits = [
        FootGroundHit3D { grounded: true, point_model: Vec3::new(-0.15, -0.25, 0.0), normal_model: Vec3::Y },
        FootGroundHit3D::default(),
    ];
    let mut state = FootGroundingState3D::default();
    assert!(fg.solve(&skeleton, &mut poses, &hits, &mut state, 1.0 / 60.0));
    let left_pre = Vec3::from_array(state.pre_ik_ankle(0).expect("left pre-IK ankle recorded"));
    let right_pre = Vec3::from_array(state.pre_ik_ankle(1).expect("unhit right pre-IK ankle recorded"));
    assert!(left_pre.abs_diff_eq(Vec3::new(-0.15, 0.0, 0.0), 1e-4));
    assert!(right_pre.abs_diff_eq(Vec3::new(0.15, 0.0, 0.0), 1e-4));
    assert_eq!(state.pre_ik_ankle(2), None);
    assert_eq!(state.pre_ik_ankle(9), None);
    // Post-IK left ankle dropped, while stored pre-IK ankle remains the animated position.
    assert!((world_pos(&skeleton, &poses, 4).y - (-0.25)).abs() < 1e-3);
    assert!((state.pre_ik_ankle(0).unwrap()[1]).abs() < 1e-4);
}

#[test]
fn foot_grounding_scales_pelvis_drop_by_per_foot_weight() {
    let skeleton = biped_skeleton();
    let mut poses = rest_poses(&skeleton);
    let fg = FootGroundingIk3D {
        enabled: true,
        pelvis: 1,
        max_pelvis_drop: 0.5,
        pelvis_smooth_speed: 0.0,
        foot_smooth_speed: 0.0,
        align_foot_rotation: false,
        max_foot_tilt_deg: 20.0,
        weight: 1.0,
        feet: vec![
            FootChain3D { hip: 2, knee: 3, ankle: 4, toe: None, pole_offset: Vec3::Z, foot_height: 0.0, foot_up_axis: Vec3::Y, weight: 0.5 },
            FootChain3D { hip: 5, knee: 6, ankle: 7, toe: None, pole_offset: Vec3::Z, foot_height: 0.0, foot_up_axis: Vec3::Y, weight: 0.0 },
        ],
    };
    let hits = [
        FootGroundHit3D { grounded: true, point_model: Vec3::new(-0.15, -0.20, 0.0), normal_model: Vec3::Y },
        FootGroundHit3D { grounded: true, point_model: Vec3::new(0.15, -0.40, 0.0), normal_model: Vec3::Y },
    ];
    let mut state = FootGroundingState3D::default();
    assert!(fg.solve(&skeleton, &mut poses, &hits, &mut state, 1.0 / 60.0));
    // Foot 0 contributes -0.20 * 0.5 = -0.10; foot 1 has weight 0.0 and must not pull the pelvis down.
    assert!((state.last_applied_pelvis_drop - (-0.10)).abs() < 1e-4, "got {}", state.last_applied_pelvis_drop);
}

#[test]
fn foot_grounding_resets_state_when_disabled_or_non_positive_weight() {
    let skeleton = biped_skeleton();
    let fg = FootGroundingIk3D {
        enabled: true,
        pelvis: 1,
        max_pelvis_drop: 0.5,
        pelvis_smooth_speed: 0.0,
        foot_smooth_speed: 0.0,
        align_foot_rotation: false,
        max_foot_tilt_deg: 20.0,
        weight: 1.0,
        feet: vec![FootChain3D {
            hip: 2, knee: 3, ankle: 4, toe: None, pole_offset: Vec3::Z, foot_height: 0.0, foot_up_axis: Vec3::Y, weight: 1.0,
        }],
    };
    let hits = [FootGroundHit3D { grounded: true, point_model: Vec3::new(-0.15, -0.25, 0.0), normal_model: Vec3::Y }];

    for (enabled, weight) in [(false, 1.0), (true, 0.0), (true, -0.5), (true, f32::NAN)] {
        let mut poses = rest_poses(&skeleton);
        let mut state = FootGroundingState3D::default();
        assert!(fg.solve(&skeleton, &mut poses, &hits, &mut state, 1.0 / 60.0));
        assert!(state.pre_ik_ankle(0).is_some() && state.pelvis_offset_y < 0.0);

        let off = FootGroundingIk3D { enabled, weight, ..fg.clone() };
        assert!(!off.solve(&skeleton, &mut poses, &hits, &mut state, 1.0 / 60.0));
        assert_eq!(state, FootGroundingState3D::default());
    }
}

#[test]
fn foot_grounding_zero_dt_preserves_smoothed_state() {
    let skeleton = biped_skeleton();
    let fg = FootGroundingIk3D {
        enabled: true,
        pelvis: 1,
        max_pelvis_drop: 0.5,
        pelvis_smooth_speed: 10.0,
        foot_smooth_speed: 10.0,
        align_foot_rotation: false,
        max_foot_tilt_deg: 20.0,
        weight: 1.0,
        feet: vec![FootChain3D {
            hip: 2, knee: 3, ankle: 4, toe: None, pole_offset: Vec3::Z, foot_height: 0.0, foot_up_axis: Vec3::Y, weight: 1.0,
        }],
    };
    let mut state = FootGroundingState3D::default();
    let hit1 = [FootGroundHit3D { grounded: true, point_model: Vec3::new(-0.15, -0.20, 0.0), normal_model: Vec3::Y }];
    let mut poses = rest_poses(&skeleton);
    assert!(fg.solve(&skeleton, &mut poses, &hit1, &mut state, 1.0 / 60.0));
    let mid_pelvis = state.pelvis_offset_y;
    let mid_hit = state.smoothed_hits[0];
    assert!(mid_pelvis < 0.0 && mid_pelvis > -0.20);

    // Resampling with dt == 0.0 and a new ground sample must not snap or discard smoothing state.
    let hit2 = [FootGroundHit3D { grounded: true, point_model: Vec3::new(-0.15, -0.40, 0.0), normal_model: Vec3::Y }];
    let mut poses2 = rest_poses(&skeleton);
    assert!(fg.solve(&skeleton, &mut poses2, &hit2, &mut state, 0.0));
    assert_eq!(state.pelvis_offset_y, mid_pelvis);
    assert_eq!(state.smoothed_hits[0], mid_hit);
}
