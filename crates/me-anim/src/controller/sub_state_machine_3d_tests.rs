use super::*;
use crate::{
    AnimationClip, AnimatorStateMachine, ConditionOp, Joint, JointPose, Skeleton, SkinMatrices,
};
use me_base::Mat4;
use me_ecs::Entity;

fn empty_state(name: &str, motion: &str, duration: f32) -> AnimatorStateNode {
    AnimatorStateNode {
        name: name.into(),
        motion: motion.into(),
        duration,
        ..AnimatorStateNode::empty(String::new(), [0.0; 2])
    }
}

fn empty_clip(name: &str, duration: f32) -> AnimationClip {
    AnimationClip { name: name.into(), duration, looping: true, tracks: Vec::new(), morph_tracks: Vec::new() }
}

fn simple_skeleton() -> Skeleton {
    Skeleton {
        joints: vec![Joint {
            name: "Root".into(),
            parent: None,
            inverse_bind_matrix: Mat4::IDENTITY,
            rest_pose: JointPose::default(),
        }],
    }
}

fn build_nested_controller() -> (AnimatorController, GraphId3D, GraphId3D, GraphId3D, GraphId3D, GraphId3D, GraphId3D) {
    let mut ctrl = AnimatorController {
        controller_name: "Nested3D".into(),
        entry_pos: [0.0; 2],
        any_state_pos: [0.0; 2],
        exit_pos: [0.0; 2],
        default_state: "Idle".into(),
        states: vec![empty_state("Idle", "Idle", 1.0)],
        transitions: Vec::new(),
        parameters: vec![
            AnimatorParam { name: "EnterA".into(), value: AnimatorParamValue::Bool(false) },
            AnimatorParam { name: "EnterB".into(), value: AnimatorParamValue::Bool(false) },
            AnimatorParam { name: "ExitToIdle".into(), value: AnimatorParamValue::Bool(false) },
            AnimatorParam { name: "Hit".into(), value: AnimatorParamValue::Trigger(false) },
            AnimatorParam { name: "Cancel".into(), value: AnimatorParamValue::Trigger(false) },
        ],
        sub_state_machine_2d: None,
        override_layer_2d: None,
        sub_state_machine_3d: None,
        layers_3d: Vec::new(),
        current_state: "Idle".into(),
        state_time: 0.0,
        normalized_time: 0.0,
        active_transition: None,
        base_y: None,
        last_bob_y: 0.0,
        precise_state_time: 0.0,
    };
    let ssm = ctrl.ensure_sub_state_machine_3d(1).unwrap();
    let idle_leaf = ssm.leaves[0].id;
    let group_a = ctrl.add_graph_group_3d("GroupA".into(), GraphScope3D::Root, [100.0, 0.0], 1).unwrap();
    let group_b = ctrl.add_graph_group_3d("GroupB".into(), GraphScope3D::Group(group_a), [200.0, 0.0], 1).unwrap();
    let a1 = ctrl.add_graph_leaf_3d(empty_state("A1", "A1", 1.0), GraphScope3D::Group(group_a)).unwrap();
    let b1 = ctrl.add_graph_leaf_3d(empty_state("B1", "B1", 1.0), GraphScope3D::Group(group_b)).unwrap();
    let hit = ctrl.add_graph_leaf_3d(empty_state("Hit", "Hit", 1.0), GraphScope3D::Group(group_a)).unwrap();
    // Root Idle -> GroupA entry (0.25s crossfade)
    ctrl.add_graph_edge_3d(
        GraphSource3D::Leaf(idle_leaf),
        GraphTarget3D::GroupEntry(group_a),
        0.25,
        false,
        0.0,
        Some(ParamCondition { param: "EnterA".into(), op: ConditionOp::IfTrue, threshold: 1.0 }),
    ).unwrap();
    // GroupA A1 -> GroupB entry (0.15s crossfade)
    ctrl.add_graph_edge_3d(
        GraphSource3D::Leaf(a1),
        GraphTarget3D::GroupEntry(group_b),
        0.15,
        false,
        0.0,
        Some(ParamCondition { param: "EnterB".into(), op: ConditionOp::IfTrue, threshold: 1.0 }),
    ).unwrap();
    // Ancestor-scoped AnyState(GroupA) -> Hit (fires from both A1 and nested B1!)
    ctrl.add_graph_edge_3d(
        GraphSource3D::AnyState(GraphScope3D::Group(group_a)),
        GraphTarget3D::Leaf(hit),
        0.10,
        false,
        0.0,
        Some(ParamCondition { param: "Hit".into(), op: ConditionOp::IfTrue, threshold: 1.0 }),
    ).unwrap();
    // ViaExit from GroupA leaf back to Root Idle (0.20s crossfade)
    ctrl.add_graph_edge_3d(
        GraphSource3D::Leaf(hit),
        GraphTarget3D::ViaExit(GraphEntry3D::Leaf(idle_leaf)),
        0.20,
        false,
        0.0,
        Some(ParamCondition { param: "ExitToIdle".into(), op: ConditionOp::IfTrue, threshold: 1.0 }),
    ).unwrap();
    // Root AnyState -> Idle on Cancel trigger (demonstrates shared deferred trigger)
    ctrl.add_graph_edge_3d(
        GraphSource3D::AnyState(GraphScope3D::Root),
        GraphTarget3D::Leaf(idle_leaf),
        0.0,
        false,
        0.0,
        Some(ParamCondition { param: "Cancel".into(), op: ConditionOp::IfTrue, threshold: 1.0 }),
    ).unwrap();
    (ctrl, group_a, group_b, idle_leaf, a1, b1, hit)
}

#[test]
fn nested_ssm_3d_group_entry_via_exit_and_ancestor_any_state() {
    let (mut ctrl, group_a, group_b, _idle, _a1, _b1, _hit) = build_nested_controller();
    ctrl.validate_asset().unwrap();
    let ssm = ctrl.sub_state_machine_3d.as_ref().unwrap();
    let resolved = ssm.resolve(&ctrl.states, &ctrl.parameters);
    assert!(resolved.issues.is_empty());
    assert!(resolved.scope_is_in(GraphScope3D::Group(group_b), GraphScope3D::Group(group_a)));
    assert!(!resolved.scope_is_in(GraphScope3D::Group(group_a), GraphScope3D::Group(group_b)));
    assert_eq!(ctrl.active_sub_state_path_3d(), Vec::<String>::new());

    // Root -> GroupEntry(GroupA) enters A1 with 0.25s crossfade
    ctrl.set_bool("EnterA", true);
    let tr = ctrl.advance(0.05, None);
    assert_eq!(tr, Some(("A1".into(), 0.25)));
    assert_eq!(ctrl.active_sub_state_path_3d(), vec!["GroupA"]);
    assert!(ctrl.active_transition.is_some());

    // GroupA::A1 -> GroupEntry(GroupB) enters B1 with 0.15s crossfade
    ctrl.set_bool("EnterB", true);
    let tr = ctrl.advance(0.05, None);
    assert_eq!(tr, Some(("B1".into(), 0.15)));
    assert_eq!(ctrl.active_sub_state_path_3d(), vec!["GroupA", "GroupB"]);

    // AnyState(GroupA) matches B1 because GroupB is nested inside GroupA
    ctrl.fire_trigger("Hit");
    let tr = ctrl.advance(0.05, None);
    assert_eq!(tr, Some(("Hit".into(), 0.10)));
    assert_eq!(ctrl.active_sub_state_path_3d(), vec!["GroupA"]);
    assert_eq!(ctrl.parameters[3].value, AnimatorParamValue::Trigger(false));

    // ViaExit leaves GroupA back to Root Idle with 0.20s crossfade
    ctrl.set_bool("ExitToIdle", true);
    let tr = ctrl.advance(0.05, None);
    assert_eq!(tr, Some(("Idle".into(), 0.20)));
    assert_eq!(ctrl.active_sub_state_path_3d(), Vec::<String>::new());
}

#[test]
fn ssm_3d_rejects_cycles_name_collisions_and_invalid_ids() {
    let states = vec![empty_state("Idle", "Idle", 1.0), empty_state("Move", "Move", 1.0)];
    let params = Vec::new();

    // Cycle in group parent hierarchy
    let cyclic = SubStateMachine3D {
        next_id: 5,
        root_entry: Some(GraphEntry3D::Leaf(3)),
        groups: vec![
            GraphGroup3D {
                id: 1, name: "G1".into(), parent: GraphScope3D::Group(2),
                position: [0.0; 2], entry_pos: [0.0; 2], exit_pos: [0.0; 2], any_state_pos: [0.0; 2],
                default_entry: None,
            },
            GraphGroup3D {
                id: 2, name: "G2".into(), parent: GraphScope3D::Group(1),
                position: [0.0; 2], entry_pos: [0.0; 2], exit_pos: [0.0; 2], any_state_pos: [0.0; 2],
                default_entry: None,
            },
        ],
        leaves: vec![
            GraphLeaf3D { id: 3, state: "Idle".into(), scope: GraphScope3D::Root },
            GraphLeaf3D { id: 4, state: "Move".into(), scope: GraphScope3D::Root },
        ],
        edges: Vec::new(),
    };
    assert!(cyclic.validate(&states, &params).unwrap_err().contains("cycle"));

    // Sibling group name collision and reserved name
    let dup_name = SubStateMachine3D {
        next_id: 5,
        root_entry: Some(GraphEntry3D::Leaf(3)),
        groups: vec![
            GraphGroup3D {
                id: 1, name: "Idle".into(), parent: GraphScope3D::Root,
                position: [0.0; 2], entry_pos: [0.0; 2], exit_pos: [0.0; 2], any_state_pos: [0.0; 2],
                default_entry: None,
            },
            GraphGroup3D {
                id: 2, name: "Entry".into(), parent: GraphScope3D::Root,
                position: [0.0; 2], entry_pos: [0.0; 2], exit_pos: [0.0; 2], any_state_pos: [0.0; 2],
                default_entry: None,
            },
        ],
        leaves: vec![
            GraphLeaf3D { id: 3, state: "Idle".into(), scope: GraphScope3D::Root },
            GraphLeaf3D { id: 4, state: "Move".into(), scope: GraphScope3D::Root },
        ],
        edges: Vec::new(),
    };
    let err = dup_name.validate(&states, &params).unwrap_err();
    assert!(err.contains("conflicting group name"));

    // Duplicate/out-of-range ID and zero watermark
    let bad_id = SubStateMachine3D {
        next_id: 3,
        root_entry: Some(GraphEntry3D::Leaf(1)),
        groups: Vec::new(),
        leaves: vec![
            GraphLeaf3D { id: 1, state: "Idle".into(), scope: GraphScope3D::Root },
            GraphLeaf3D { id: 1, state: "Move".into(), scope: GraphScope3D::Root },
        ],
        edges: Vec::new(),
    };
    assert!(bad_id.validate(&states, &params).unwrap_err().contains("invalid ID"));
    assert!(SubStateMachine3D { next_id: 0, ..bad_id }.validate(&states, &params).unwrap_err().contains("watermark"));

    // Round-trip 3D sub-state machine controller via MEBIN02
    let (ctrl, ..) = build_nested_controller();
    let encoded = binary::encode_controller_bin(&ctrl).unwrap();
    assert_eq!(binary::decode_controller_bin(&encoded).unwrap(), ctrl);
}

#[test]
fn ssm_3d_runtime_playback_layers_and_deferred_triggers() {
    let skeleton = simple_skeleton();
    let (mut ctrl, ..) = build_nested_controller();

    // Build an upper-body layer with its own SubStateMachine3D sharing `Cancel` trigger.
    let mut layer = AnimatorLayer3D {
        name: "Upper".into(),
        default_state: "Ready".into(),
        states: vec![empty_state("Ready", "Ready", 1.0)],
        ..Default::default()
    };
    layer.ensure_sub_state_machine_3d(&ctrl.parameters, 1).unwrap();
    let g_combat = layer.add_graph_group_3d("Combat".into(), GraphScope3D::Root, [50.0, 0.0], &ctrl.parameters, 1).unwrap();
    let l_attack = layer.add_graph_leaf_3d(empty_state("Attack", "Attack", 1.0), GraphScope3D::Group(g_combat), &ctrl.parameters).unwrap();
    let l_ready = layer.sub_state_machine_3d.as_ref().unwrap().leaves[0].id;
    layer.add_graph_edge_3d(
        GraphSource3D::Leaf(l_ready),
        GraphTarget3D::GroupEntry(g_combat),
        0.1,
        false,
        0.0,
        Some(ParamCondition { param: "Cancel".into(), op: ConditionOp::IfTrue, threshold: 1.0 }),
        &ctrl.parameters,
    ).unwrap();
    layer.add_graph_edge_3d(
        GraphSource3D::Leaf(l_attack),
        GraphTarget3D::ViaExit(GraphEntry3D::Leaf(l_ready)),
        0.1,
        false,
        0.0,
        Some(ParamCondition { param: "ExitToIdle".into(), op: ConditionOp::IfTrue, threshold: 1.0 }),
        &ctrl.parameters,
    ).unwrap();
    ctrl.layers_3d = vec![layer];
    ctrl.validate_asset().unwrap();

    let mut player = AnimatorStateMachine::new("Idle");
    for name in ["Idle", "A1", "B1", "Hit", "Ready", "Attack"] {
        player.add_clip(empty_clip(name, 1.0));
    }
    player.speed = 1.0;
    let mut skin = SkinMatrices::default();
    let owner = Entity::from_bits(1);
    let mut events = crate::SkinAnimationEvents3D::default();

    // Force base controller to re-initialize from SSM entry when current_state is empty.
    ctrl.current_state.clear();
    player.bind_controller_with_layers(&mut ctrl, 0.0);
    assert_eq!(ctrl.current_state, "Idle");
    assert_eq!(player.animator_layer_state(1).map(|s| s.0), Some("Ready"));

    // Move base into GroupA::A1 first.
    ctrl.set_bool("EnterA", true);
    player.step_skin_controller(0.05, &mut ctrl, None, &skeleton, Some((&mut events, owner)));
    assert_eq!(ctrl.current_state, "A1");
    assert!(player.is_blending());

    // Firing shared trigger `Cancel` must transition BOTH base (AnyState -> Idle) and layer 1 (Ready -> Attack) in the same step!
    ctrl.fire_trigger("Cancel");
    player.step_skin_controller(0.05, &mut ctrl, None, &skeleton, Some((&mut events, owner)));
    assert_eq!(ctrl.current_state, "Idle");
    assert_eq!(player.animator_layer_state(1).map(|s| s.0), Some("Attack"));
    assert_eq!(ctrl.parameters[4].value, AnimatorParamValue::Trigger(false));

    // Layer 1 ViaExit returns to Ready.
    ctrl.set_bool("ExitToIdle", true);
    player.step_skin_controller(0.05, &mut ctrl, None, &skeleton, Some((&mut events, owner)));
    assert_eq!(player.animator_layer_state(1).map(|s| s.0), Some("Ready"));

    let anim_layers = ctrl.layers_3d.clone();
    player.sample_skin_with_rig_and_aim(&skeleton, &mut skin, &anim_layers, None, None, None, &[], None, None, None, 0.05);
    assert_eq!(skin.palette.len(), 1);
}

#[test]
fn base_state_rebind_preserves_layer_state_clock_and_weight_override() {
    let skeleton = simple_skeleton();
    let (mut ctrl, ..) = build_nested_controller();
    let layer = AnimatorLayer3D {
        name: "Upper".into(),
        default_state: "Ready".into(),
        weight: 0.4,
        states: vec![empty_state("Ready", "Ready", 1.0), empty_state("Attack", "Attack", 1.0)],
        transitions: vec![AnimatorTransition {
            from_state: "Ready".into(),
            to_state: "Attack".into(),
            duration: 0.0,
            blend_2d: Default::default(),
            has_exit_time: false,
            exit_time: 0.0,
            condition: Some(ParamCondition { param: "Cancel".into(), op: ConditionOp::IfTrue, threshold: 1.0 }),
        }],
        ..Default::default()
    };
    ctrl.layers_3d = vec![layer];

    let mut player = AnimatorStateMachine::new("Idle");
    for name in ["Idle", "A1", "B1", "Hit", "Ready"] {
        player.add_clip(empty_clip(name, 1.0));
    }
    player.add_clip(AnimationClip {
        name: "Attack".into(),
        duration: 1.0,
        looping: true,
        tracks: vec![crate::JointTrack::from_trs_channels(
            0,
            Some(crate::JointChannel {
                mode: crate::CurveInterpMode::Linear,
                keys: vec![(0.0, me_base::Vec3::X), (1.0, me_base::Vec3::X)],
            }),
            None,
            None,
        )],
        morph_tracks: Vec::new(),
    });
    player.speed = 1.0;
    let owner = Entity::from_bits(1);
    let mut events = crate::SkinAnimationEvents3D::default();
    let mut skin = SkinMatrices::default();

    player.bind_controller_with_layers(&mut ctrl, 0.0);
    // Advance layer 1 into Attack and give it a script weight override and non-zero clock.
    ctrl.fire_trigger("Cancel");
    player.step_skin_controller(0.25, &mut ctrl, None, &skeleton, Some((&mut events, owner)));
    assert!(player.set_animator_layer_weight(1, 0.85));
    player.step_skin_controller(0.15, &mut ctrl, None, &skeleton, Some((&mut events, owner)));
    let (before_state, before_clock) = {
        let s = player.animator_layer_state(1).unwrap();
        (s.0.to_owned(), s.1)
    };
    assert_eq!(before_state, "Attack");
    assert!(before_clock > 0.1);

    // Mutating base current_state externally must only rebind layer 0, leaving layer 1 intact.
    ctrl.current_state = "A1".into();
    player.step_skin_controller(0.05, &mut ctrl, None, &skeleton, Some((&mut events, owner)));
    let after = player.animator_layer_state(1).unwrap();
    assert_eq!(after.0, "Attack");
    assert!(after.1 > before_clock);
    player.sample_skin_with_animator_layers(&skeleton, &mut skin, &ctrl.layers_3d, None, None, None, 0.05);
    assert!(
        (skin.model_space[0].w_axis.x - 0.85).abs() < 1e-4,
        "expected layer 1 weight override 0.85 to survive base rebind, got {}",
        skin.model_space[0].w_axis.x
    );
}

#[test]
fn ssm_3d_ops_reject_incompatible_2d_extensions() {
    let (mut with_ssm2d, ..) = build_nested_controller();
    with_ssm2d.sub_state_machine_3d = None;
    with_ssm2d.sub_state_machine_2d = Some(crate::controller::SubStateMachine2D {
        next_id: 1,
        root_entry: None,
        groups: Vec::new(),
        leaves: Vec::new(),
        edges: Vec::new(),
    });
    assert!(with_ssm2d.ensure_sub_state_machine_3d(1).unwrap_err().contains("sub_state_machine_2d"));
    assert!(with_ssm2d.add_graph_group_3d("G".into(), GraphScope3D::Root, [0.0; 2], 1).unwrap_err().contains("sub_state_machine_2d"));

    let (mut with_override2d, ..) = build_nested_controller();
    with_override2d.sub_state_machine_3d = None;
    with_override2d.override_layer_2d = Some(crate::controller::OverrideLayer2D::default());
    assert!(with_override2d.ensure_sub_state_machine_3d(1).unwrap_err().contains("override_layer_2d"));
    assert!(with_override2d.add_graph_group_3d("G".into(), GraphScope3D::Root, [0.0; 2], 1).unwrap_err().contains("override_layer_2d"));
}

#[test]
fn ssm_3d_remaps_or_clears_active_transition_on_edge_node_and_move_ops() {
    let (mut ctrl, _group_a, _group_b, _idle, a1, _b1, _hit) = build_nested_controller();
    let edge_ids: Vec<GraphId3D> = ctrl.sub_state_machine_3d.as_ref().unwrap().edges.iter().map(|e| e.id).collect();
    let cancel_edge_id = edge_ids[4];

    // Removing an earlier edge shifts the surviving active edge index.
    ctrl.active_transition = Some((4, 0.4));
    ctrl.remove_graph_edge_3d(edge_ids[0]).unwrap();
    let new_idx = ctrl.sub_state_machine_3d.as_ref().unwrap().edges.iter().position(|e| e.id == cancel_edge_id).unwrap();
    assert_eq!(ctrl.active_transition, Some((new_idx, 0.4)));
    ctrl.validate_asset().unwrap();

    // Removing the active edge clears active_transition.
    ctrl.remove_graph_edge_3d(cancel_edge_id).unwrap();
    assert_eq!(ctrl.active_transition, None);
    ctrl.validate_asset().unwrap();

    // Moving a leaf clears an invalidated active edge and remaps a surviving edge.
    let survive_id = ctrl.sub_state_machine_3d.as_ref().unwrap().edges[1].id;
    ctrl.active_transition = Some((1, 0.6));
    ctrl.move_graph_leaf_3d(a1, GraphScope3D::Root, [10.0, 10.0]).unwrap();
    let survive_idx = ctrl.sub_state_machine_3d.as_ref().unwrap().edges.iter().position(|e| e.id == survive_id).unwrap();
    assert_eq!(ctrl.active_transition, Some((survive_idx, 0.6)));
    ctrl.validate_asset().unwrap();

    let (mut ctrl4, _, _, _, a1_4, _, _) = build_nested_controller();
    ctrl4.active_transition = Some((1, 0.25));
    ctrl4.move_graph_leaf_3d(a1_4, GraphScope3D::Root, [20.0, 20.0]).unwrap();
    assert_eq!(ctrl4.active_transition, None);
    ctrl4.validate_asset().unwrap();

    // Removing a nested group clears an active transition targeting it.
    let (mut ctrl2, _, group_b2, ..) = build_nested_controller();
    ctrl2.active_transition = Some((1, 0.3));
    ctrl2.remove_graph_node_3d(GraphEntry3D::GroupEntry(group_b2)).unwrap();
    assert_eq!(ctrl2.active_transition, None);
    ctrl2.validate_asset().unwrap();

    // Removing an unrelated group remaps a surviving active transition.
    let (mut ctrl3, _, group_b3, ..) = build_nested_controller();
    let cancel_id3 = ctrl3.sub_state_machine_3d.as_ref().unwrap().edges[4].id;
    ctrl3.active_transition = Some((4, 0.5));
    ctrl3.remove_graph_node_3d(GraphEntry3D::GroupEntry(group_b3)).unwrap();
    let idx3 = ctrl3.sub_state_machine_3d.as_ref().unwrap().edges.iter().position(|e| e.id == cancel_id3).unwrap();
    assert_eq!(ctrl3.active_transition, Some((idx3, 0.5)));
    ctrl3.validate_asset().unwrap();
}

#[test]
fn ssm_3d_rejects_non_finite_group_positions_and_2d_clips() {
    let (base, ..) = build_nested_controller();
    for field in 0..4 {
        let mut ctrl = base.clone();
        let g = &mut ctrl.sub_state_machine_3d.as_mut().unwrap().groups[0];
        match field {
            0 => g.position[0] = f32::NAN,
            1 => g.entry_pos[1] = f32::INFINITY,
            2 => g.exit_pos[0] = f32::NEG_INFINITY,
            _ => g.any_state_pos[1] = f32::NAN,
        }
        assert!(ctrl.validate_asset().unwrap_err().contains("non-finite group node position"));
    }

    let mut with_2d = base.clone();
    with_2d.states[0].motion_2d = Some(crate::ClipRef { guid: Default::default(), path: "idle.anim2d.ron".into() });
    assert!(with_2d.validate_asset().unwrap_err().contains("2D clips"));
    with_2d.sub_state_machine_3d = None;
    assert!(with_2d.ensure_sub_state_machine_3d(1).unwrap_err().contains("2D clips"));
    assert!(with_2d.add_graph_group_3d("G".into(), GraphScope3D::Root, [0.0; 2], 1).unwrap_err().contains("2D clips"));
}
