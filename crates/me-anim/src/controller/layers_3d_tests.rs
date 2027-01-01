use super::*;
use crate::{
    AnimationClip, AnimationEvent3D, AnimatorParamValue, AnimatorStateMachine, ConditionOp, CurveInterpMode,
    Joint, JointChannel, JointPose, JointTrack, ParamCondition, Skeleton, SkinAnimationEvents3D, SkinMatrices,
    anim2d::MAX_EVENTS_PER_STEP_PER_PLAYER,
};
use me_base::{Mat4, Quat, Vec3};
use me_ecs::Entity;

fn test_skeleton() -> Skeleton {
    Skeleton {
        joints: vec![
            Joint { name: "Root".into(), parent: None, inverse_bind_matrix: Mat4::IDENTITY, rest_pose: JointPose::default() },
            Joint {
                name: "Spine".into(),
                parent: Some(0),
                inverse_bind_matrix: Mat4::IDENTITY,
                rest_pose: JointPose { translation: Vec3::Y, ..Default::default() },
            },
            Joint {
                name: "LeftArm".into(),
                parent: Some(1),
                inverse_bind_matrix: Mat4::IDENTITY,
                rest_pose: JointPose { translation: Vec3::X * -1.0, rotation: Quat::from_rotation_z(0.25), ..Default::default() },
            },
            Joint {
                name: "LeftHand".into(),
                parent: Some(2),
                inverse_bind_matrix: Mat4::IDENTITY,
                rest_pose: JointPose { translation: Vec3::X * -0.5, ..Default::default() },
            },
            Joint {
                name: "RightLeg".into(),
                parent: Some(0),
                inverse_bind_matrix: Mat4::IDENTITY,
                rest_pose: JointPose { translation: Vec3::Y * -1.0, ..Default::default() },
            },
        ],
    }
}

fn pose_clip(name: &str, duration: f32, looping: bool, tracks: Vec<(usize, JointPose)>) -> AnimationClip {
    AnimationClip {
        name: name.into(),
        duration,
        looping,
        tracks: tracks
            .into_iter()
            .map(|(joint, pose)| JointTrack::from_poses(joint, vec![0.0, duration], vec![pose, pose]))
            .collect(),
        morph_tracks: Vec::new(),
    }
}

fn marker(tick: u32, function: &str) -> AnimationEvent3D {
    AnimationEvent3D { tick, slot: 0, function: function.into(), param: Default::default() }
}

fn assert_vec3(actual: Vec3, expected: Vec3) {
    assert!(actual.abs_diff_eq(expected, 1e-5), "actual {actual:?} != expected {expected:?}");
}

fn assert_quat(actual: Quat, expected: Quat) {
    let dot = actual.normalize().dot(expected.normalize()).abs();
    assert!((1.0 - dot).abs() < 1e-5, "actual {actual:?} != expected {expected:?} (dot {dot})");
}

#[test]
fn mask_resolves_paths_bare_names_descendants_and_inversion() {
    let skeleton = test_skeleton();
    assert_eq!(AnimatorMask3D::joint_path(&skeleton, 3).as_deref(), Some("Root/Spine/LeftArm/LeftHand"));

    let by_path = AnimatorMask3D { roots: vec!["Root/Spine/LeftArm".into()], inverted: false };
    assert_eq!(by_path.resolve(&skeleton).weights, vec![0.0, 0.0, 1.0, 1.0, 0.0]);

    let by_name = AnimatorMask3D { roots: vec!["LeftArm".into()], inverted: false };
    assert_eq!(by_name.resolve(&skeleton).weights, vec![0.0, 0.0, 1.0, 1.0, 0.0]);

    let inverted = AnimatorMask3D { roots: vec!["Root/Spine/LeftArm".into()], inverted: true };
    assert_eq!(inverted.resolve(&skeleton).weights, vec![1.0, 1.0, 0.0, 0.0, 1.0]);

    let empty = AnimatorMask3D::default();
    assert_eq!(empty.resolve(&skeleton).weights, vec![0.0; 5]);

    let all_inverted = AnimatorMask3D { roots: Vec::new(), inverted: true };
    assert_eq!(all_inverted.resolve(&skeleton).weights, vec![1.0; 5]);

    assert!(AnimatorMask3D { roots: vec!["Root//LeftArm".into()], inverted: false }.validate().is_err());
    assert!(AnimatorMask3D { roots: vec![" ".into()], inverted: false }.validate().is_err());
}

#[test]
fn override_mask_and_weights_zero_half_one_blend_only_selected_subtrees() {
    let skeleton = test_skeleton();
    let mut base = AnimatorController::idle();
    base.states[0].motion = "Base".into();
    let mut upper = AnimatorStateNode::empty("Wave".into(), [0.0; 2]);
    upper.motion = "Wave".into();
    let mut layers = vec![AnimatorLayer3D {
        name: "UpperBody".into(),
        weight: 0.0,
        blend_mode: LayerBlendMode3D::Override,
        mask: Some(AnimatorMask3D { roots: vec!["Root/Spine/LeftArm".into()], inverted: false }),
        default_state: "Wave".into(),
        states: vec![upper],
        transitions: Vec::new(),
        sub_state_machine_3d: None,
    }];

    let base_leg = JointPose { translation: Vec3::new(0.0, -1.0, 2.0), ..Default::default() };
    let base_arm = JointPose { translation: Vec3::new(1.0, 0.0, 0.0), rotation: Quat::from_rotation_z(0.25), scale: Vec3::ONE };
    let wave_arm = JointPose { translation: Vec3::new(3.0, 0.0, 0.0), rotation: Quat::from_rotation_z(0.75), scale: Vec3::splat(2.0) };
    let wave_leg = JointPose { translation: Vec3::new(9.0, 9.0, 9.0), ..Default::default() };
    let mut player = AnimatorStateMachine::new("Base");
    player.add_clip(pose_clip("Base", 1.0, true, vec![(2, base_arm), (4, base_leg)]));
    player.add_clip(pose_clip("Wave", 1.0, true, vec![(2, wave_arm), (4, wave_leg)]));
    player.bind_controller_layers(&mut base, &layers, 0.0);

    let mut skin = SkinMatrices::default();
    // Weight 0 leaves base untouched on every joint.
    player.sample_skin_with_animator_layers(&skeleton, &mut skin, &layers, None, None, None, 0.0);
    assert_vec3(player.sampled_poses[2].translation, base_arm.translation);
    assert_vec3(player.sampled_poses[4].translation, base_leg.translation);

    // Weight 0.5 blends only the masked LeftArm subtree; RightLeg keeps Base.
    layers[0].weight = 0.5;
    player.sample_skin_with_animator_layers(&skeleton, &mut skin, &layers, None, None, None, 0.0);
    assert_vec3(player.sampled_poses[2].translation, Vec3::new(2.0, 0.0, 0.0));
    assert_quat(player.sampled_poses[2].rotation, Quat::from_rotation_z(0.5));
    assert_vec3(player.sampled_poses[2].scale, Vec3::splat(1.5));
    assert_vec3(player.sampled_poses[4].translation, base_leg.translation);

    // Weight 1 replaces LeftArm fully; unkeyed LeftHand keeps base/rest pose; RightLeg stays untouched.
    layers[0].weight = 1.0;
    player.sample_skin_with_animator_layers(&skeleton, &mut skin, &layers, None, None, None, 0.0);
    assert_vec3(player.sampled_poses[2].translation, wave_arm.translation);
    assert_quat(player.sampled_poses[2].rotation, wave_arm.rotation);
    assert_vec3(player.sampled_poses[3].translation, skeleton.joints[3].rest_pose.translation);
    assert_vec3(player.sampled_poses[4].translation, base_leg.translation);

    // Runtime weight override clamps finite inputs, rejects NaN/base layer 0, and resets cleanly.
    assert!(!player.set_animator_layer_weight(0, 0.25));
    assert!(!player.set_animator_layer_weight(1, f32::NAN));
    assert!(player.set_animator_layer_weight(1, -2.0));
    player.sample_skin_with_animator_layers(&skeleton, &mut skin, &layers, None, None, None, 0.0);
    assert_vec3(player.sampled_poses[2].translation, base_arm.translation);
    assert!(player.set_animator_layer_weight(1, 5.0));
    player.sample_skin_with_animator_layers(&skeleton, &mut skin, &layers, None, None, None, 0.0);
    assert_vec3(player.sampled_poses[2].translation, wave_arm.translation);
    player.clear_animator_layer_weights();
    assert_eq!(layers[0].weight, 1.0);
}

#[test]
fn additive_layer_applies_deltas_from_rest_and_ignores_unkeyed_joints() {
    let skeleton = test_skeleton();
    let rest_arm = skeleton.joints[2].rest_pose;
    let base_spine = JointPose { translation: Vec3::new(0.0, 2.0, 0.0), rotation: Quat::from_rotation_y(0.5), scale: Vec3::ONE };
    let base_arm = JointPose { translation: rest_arm.translation + Vec3::X * 0.5, rotation: Quat::from_rotation_z(0.5), scale: Vec3::new(1.0, 2.0, 1.0) };
    let add_arm = JointPose {
        translation: rest_arm.translation + Vec3::new(0.0, 1.0, 0.0),
        rotation: Quat::from_rotation_z(0.2) * rest_arm.rotation,
        scale: rest_arm.scale + Vec3::new(0.5, 0.0, 0.0),
    };

    let mut base = AnimatorController::idle();
    base.states[0].motion = "Base".into();
    let mut breathe = AnimatorStateNode::empty("Breathe".into(), [0.0; 2]);
    breathe.motion = "Add".into();
    let mut layers = vec![AnimatorLayer3D {
        name: "Additive".into(),
        weight: 0.5,
        blend_mode: LayerBlendMode3D::Additive,
        mask: None,
        default_state: "Breathe".into(),
        states: vec![breathe],
        transitions: Vec::new(),
        sub_state_machine_3d: None,
    }];

    let mut player = AnimatorStateMachine::new("Base");
    player.add_clip(pose_clip("Base", 1.0, true, vec![(1, base_spine), (2, base_arm)]));
    // Spine is intentionally unkeyed on the additive clip so it must keep base_spine unchanged.
    player.add_clip(pose_clip("Add", 1.0, true, vec![(2, add_arm)]));
    player.bind_controller_layers(&mut base, &layers, 0.0);

    let mut skin = SkinMatrices::default();
    player.sample_skin_with_animator_layers(&skeleton, &mut skin, &layers, None, None, None, 0.0);
    assert_vec3(player.sampled_poses[1].translation, base_spine.translation);
    assert_quat(player.sampled_poses[1].rotation, base_spine.rotation);
    assert_vec3(player.sampled_poses[2].translation, base_arm.translation + Vec3::new(0.0, 0.5, 0.0));
    assert_quat(player.sampled_poses[2].rotation, Quat::from_rotation_z(0.1) * base_arm.rotation);
    assert_vec3(player.sampled_poses[2].scale, Vec3::new(1.25, 2.0, 1.0));

    layers[0].weight = 1.0;
    player.sample_skin_with_animator_layers(&skeleton, &mut skin, &layers, None, None, None, 0.0);
    assert_vec3(player.sampled_poses[2].translation, base_arm.translation + Vec3::new(0.0, 1.0, 0.0));
    assert_quat(player.sampled_poses[2].rotation, Quat::from_rotation_z(0.2) * base_arm.rotation);
    assert_vec3(player.sampled_poses[2].scale, Vec3::new(1.5, 2.0, 1.0));

    layers[0].weight = 0.0;
    player.sample_skin_with_animator_layers(&skeleton, &mut skin, &layers, None, None, None, 0.0);
    assert_vec3(player.sampled_poses[2].translation, base_arm.translation);
    assert_quat(player.sampled_poses[2].rotation, base_arm.rotation);
    assert_vec3(player.sampled_poses[2].scale, base_arm.scale);
}

#[test]
fn events_fire_in_layer_order_share_triggers_and_obey_player_cap() {
    let skeleton = test_skeleton();
    let owner = Entity::from_bits(7);
    let mut base = AnimatorController::idle();
    base.parameters.push(AnimatorParam { name: "Fire".into(), value: AnimatorParamValue::Trigger(false) });
    base.states[0].motion = "BaseIdle".into();
    base.states[0].events_3d = vec![marker(0, "base_start"), marker(500, "base_mid")];
    let mut base_fire = AnimatorStateNode::empty("BaseFire".into(), [0.0; 2]);
    base_fire.motion = "BaseFire".into();
    base_fire.events_3d = vec![marker(0, "base_enter")];
    base.states.push(base_fire);
    base.transitions.push(AnimatorTransition {
        from_state: "Idle".into(),
        to_state: "BaseFire".into(),
        duration: 0.0,
        blend_2d: Default::default(),
        has_exit_time: false,
        exit_time: 0.0,
        condition: Some(ParamCondition { param: "Fire".into(), op: ConditionOp::IfTrue, threshold: 1.0 }),
    });

    let mut upper_idle = AnimatorStateNode::empty("Ready".into(), [0.0; 2]);
    upper_idle.motion = "UpperReady".into();
    upper_idle.events_3d = vec![marker(0, "l1_start"), marker(500, "l1_mid")];
    let mut upper_fire = AnimatorStateNode::empty("Shoot".into(), [0.0; 2]);
    upper_fire.motion = "UpperShoot".into();
    upper_fire.events_3d = vec![marker(0, "l1_enter")];
    let mut layer2_state = AnimatorStateNode::empty("Face".into(), [0.0; 2]);
    layer2_state.motion = "FaceClip".into();
    layer2_state.events_3d = vec![marker(500, "l2_mid")];

    let layers = vec![
        AnimatorLayer3D {
            name: "Upper".into(),
            weight: 1.0,
            blend_mode: LayerBlendMode3D::Override,
            mask: None,
            default_state: "Ready".into(),
            states: vec![upper_idle, upper_fire],
            transitions: vec![AnimatorTransition {
                from_state: "Ready".into(),
                to_state: "Shoot".into(),
                duration: 0.0,
                blend_2d: Default::default(),
                has_exit_time: false,
                exit_time: 0.0,
                condition: Some(ParamCondition { param: "Fire".into(), op: ConditionOp::IfTrue, threshold: 1.0 }),
            }],
            sub_state_machine_3d: None,
        },
        AnimatorLayer3D {
            name: "Face".into(),
            weight: 0.0,
            blend_mode: LayerBlendMode3D::Additive,
            mask: None,
            default_state: "Face".into(),
            states: vec![layer2_state],
            transitions: Vec::new(),
            sub_state_machine_3d: None,
        },
    ];

    let mut player = AnimatorStateMachine::new("BaseIdle");
    for name in ["BaseIdle", "BaseFire", "UpperReady", "UpperShoot", "FaceClip"] {
        player.add_clip(AnimationClip { name: name.into(), duration: 1.0, looping: true, tracks: Vec::new(), morph_tracks: Vec::new() });
    }
    player.speed = 1.0;
    player.bind_controller_layers(&mut base, &layers, 0.0);
    let mut events = SkinAnimationEvents3D::default();

    player.step_skin_with_layers(0.5, &mut base, &layers, None, &skeleton, Some((&mut events, owner)));
    let emitted: Vec<(usize, &str)> = events.0.iter().map(|e| (e.layer_index, e.marker.function.as_str())).collect();
    assert_eq!(emitted, vec![(0, "base_start"), (0, "base_mid"), (1, "l1_start"), (1, "l1_mid"), (2, "l2_mid")]);

    // Shared trigger transitions both layer 0 and layer 1 in the same step and resets once.
    events.0.clear();
    base.fire_trigger("Fire");
    player.step_skin_with_layers(0.25, &mut base, &layers, None, &skeleton, Some((&mut events, owner)));
    assert_eq!(base.current_state, "BaseFire");
    assert_eq!(player.animator_layer_state(1).map(|s| s.0), Some("Shoot"));
    assert_eq!(base.parameters[0].value, AnimatorParamValue::Trigger(false));
    let emitted: Vec<(usize, &str)> = events.0.iter().map(|e| (e.layer_index, e.marker.function.as_str())).collect();
    assert_eq!(emitted, vec![(0, "base_enter"), (1, "l1_enter")]);

    // Player cap (64) spans all layers combined.
    let mut capped_base = AnimatorController::idle();
    capped_base.states[0].motion = "BaseIdle".into();
    capped_base.states[0].events_3d = vec![marker(500, "b"); MAX_EVENTS_PER_STEP_PER_PLAYER - 2];
    let mut capped_layer_state = AnimatorStateNode::empty("Extra".into(), [0.0; 2]);
    capped_layer_state.motion = "UpperReady".into();
    capped_layer_state.events_3d = vec![marker(500, "l1"); 5];
    let capped_layers = vec![AnimatorLayer3D {
        name: "Upper".into(),
        weight: 1.0,
        blend_mode: LayerBlendMode3D::Override,
        mask: None,
        default_state: "Extra".into(),
        states: vec![capped_layer_state],
        transitions: Vec::new(),
        sub_state_machine_3d: None,
    }];
    events.0.clear();
    player.bind_controller_layers(&mut capped_base, &capped_layers, 0.0);
    player.step_skin_with_layers(0.75, &mut capped_base, &capped_layers, None, &skeleton, Some((&mut events, owner)));
    assert_eq!(events.0.len(), MAX_EVENTS_PER_STEP_PER_PLAYER);
    assert_eq!(events.0.iter().filter(|e| e.layer_index == 0).count(), MAX_EVENTS_PER_STEP_PER_PLAYER - 2);
    assert_eq!(events.0.iter().filter(|e| e.layer_index == 1).count(), 2);
}

#[test]
fn override_layer_crossfade_interpolates_keyed_joint_over_base() {
    let skeleton = test_skeleton();
    let mut base = AnimatorController::idle();
    base.states[0].motion = "Base".into();
    base.parameters.push(AnimatorParam { name: "Active".into(), value: AnimatorParamValue::Bool(false) });

    let mut s0 = AnimatorStateNode::empty("A".into(), [0.0; 2]);
    s0.motion = "ClipA".into();
    let mut s1 = AnimatorStateNode::empty("B".into(), [0.0; 2]);
    s1.motion = "ClipB".into();
    let layers = vec![AnimatorLayer3D {
        name: "Overlay".into(),
        weight: 1.0,
        blend_mode: LayerBlendMode3D::Override,
        mask: Some(AnimatorMask3D { roots: vec!["LeftArm".into()], inverted: false }),
        default_state: "A".into(),
        states: vec![s0, s1],
        transitions: vec![AnimatorTransition {
            from_state: "A".into(),
            to_state: "B".into(),
            duration: 1.0,
            blend_2d: Default::default(),
            has_exit_time: false,
            exit_time: 0.0,
            condition: Some(ParamCondition { param: "Active".into(), op: ConditionOp::IfTrue, threshold: 1.0 }),
        }],
        sub_state_machine_3d: None,
    }];
    let mut player = AnimatorStateMachine::new("Base");
    player.add_clip(pose_clip("Base", 1.0, true, vec![(2, JointPose::default())]));
    player.add_clip(pose_clip("ClipA", 1.0, true, vec![(2, JointPose { translation: Vec3::ZERO, ..Default::default() })]));
    player.add_clip(AnimationClip {
        name: "ClipB".into(),
        duration: 1.0,
        looping: true,
        tracks: vec![JointTrack::from_trs_channels(
            2,
            Some(JointChannel { mode: CurveInterpMode::Linear, keys: vec![(0.0, Vec3::X * 4.0), (1.0, Vec3::X * 4.0)] }),
            None,
            None,
        )],
        morph_tracks: Vec::new(),
    });
    player.speed = 1.0;
    player.bind_controller_layers(&mut base, &layers, 0.0);
    base.set_bool("Active", true);
    player.step_skin_with_layers(0.1, &mut base, &layers, None, &skeleton, None);
    assert_eq!(player.animator_layer_state(1).map(|s| s.0), Some("B"));
    player.step_skin_with_layers(0.5, &mut base, &layers, None, &skeleton, None);
    let mut skin = SkinMatrices::default();
    player.sample_skin_with_animator_layers(&skeleton, &mut skin, &layers, None, None, None, 0.0);
    assert_vec3(player.sampled_poses[2].translation, Vec3::X * 2.0);
}

#[cfg(feature = "ron-format")]
#[test]
fn old_asset_and_layer_ron_round_trip_and_validation() {
    const LEGACY: &str = include_str!("../../../../assets/sprite-canvas-animation/Legacy/HeroLocomotion.controller.ron");
    let legacy: AnimatorController = ron::from_str(LEGACY).unwrap();
    legacy.validate_asset().unwrap();
    let encoded = ron::to_string(&legacy).unwrap();
    assert!(!encoded.contains("override_layer_2d") && !encoded.contains("sub_state_machine_2d"));
    let decoded: AnimatorController = ron::from_str(&encoded).unwrap();
    assert_eq!(decoded, legacy);

    // Optional fields default cleanly when omitted from RON.
    let minimal: AnimatorLayer3D = ron::from_str(r#"(name:"Upper",default_state:"",states:[])"#).unwrap();
    assert_eq!(minimal.weight, 1.0);
    assert_eq!(minimal.blend_mode, LayerBlendMode3D::Override);
    assert!(minimal.mask.is_none());
    assert!(minimal.transitions.is_empty());
    let serialized = ron::to_string(&minimal).unwrap();
    assert!(!serialized.contains("mask:"));

    let full = AnimatorLayer3D {
        name: "AdditiveFace".into(),
        weight: 0.35,
        blend_mode: LayerBlendMode3D::Additive,
        mask: Some(AnimatorMask3D { roots: vec!["Root/Spine".into()], inverted: true }),
        default_state: "Smile".into(),
        states: vec![AnimatorStateNode::empty("Smile".into(), [10.0, 20.0])],
        transitions: Vec::new(),
        sub_state_machine_3d: None,
    };
    let round_trip: AnimatorLayer3D = ron::from_str(&ron::to_string(&full).unwrap()).unwrap();
    assert_eq!(round_trip, full);
    assert!(validate_layers_3d(&legacy, &[full.clone()]).is_ok());

    // Old single-layer AnimatorController RON loads with empty layers_3d and omits it when re-saved.
    assert!(legacy.layers_3d.is_empty());
    assert!(!encoded.contains("layers_3d"));
    let mut multi = legacy.clone();
    multi.layers_3d = vec![full.clone()];
    multi.validate_asset().unwrap();
    let multi_ron = ron::to_string(&multi).unwrap();
    assert!(multi_ron.contains("layers_3d"));
    let multi_decoded: AnimatorController = ron::from_str(&multi_ron).unwrap();
    assert_eq!(multi_decoded, multi);
    let encoded_bin = binary::encode_controller_bin(&multi).unwrap();
    assert_eq!(binary::decode_controller_bin(&encoded_bin).unwrap(), multi);

    // Reject duplicate layer names, bad weights, missing states, and mixing 2D extensions with 3D layers.
    assert!(validate_layers_3d(&legacy, &[full.clone(), full.clone()]).unwrap_err().contains("duplicate layer name"));
    let mut bad_weight = full.clone();
    bad_weight.weight = 1.5;
    assert!(validate_layers_3d(&legacy, &[bad_weight]).unwrap_err().contains("weight"));
    let mut bad_default = full.clone();
    bad_default.default_state = "Missing".into();
    assert!(validate_layers_3d(&legacy, &[bad_default]).unwrap_err().contains("default_state"));
    let mut mixed = legacy.clone();
    mixed.override_layer_2d = Some(OverrideLayer2D::default());
    assert!(validate_layers_3d(&mixed, &[full]).unwrap_err().contains("override_layer_2d"));
}
