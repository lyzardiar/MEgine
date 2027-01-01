//! Comprehensive unit tests for `me-ai` (blackboard, tree, runner, perception, serialization).

use crate::*;

fn base_input(dt: f32, elapsed_time: f32) -> BtTickInput {
    BtTickInput {
        dt,
        elapsed_time,
        agent_position: [0.0, 0.0, 0.0],
        agent_forward: [0.0, 0.0, 1.0],
        perceived_target: None,
    }
}

fn make_node(id: u32, kind: BtNodeKind, children: Vec<u32>) -> BtNode {
    BtNode {
        id,
        name: format!("n{id}"),
        kind,
        children,
    }
}

fn single_tree(nodes: Vec<BtNode>) -> BehaviorTreeAsset {
    BehaviorTreeAsset {
        schema_version: BEHAVIOR_TREE_SCHEMA_VERSION,
        name: "test".into(),
        root: 0,
        nodes,
        default_blackboard: vec![],
    }
}

#[test]
fn blackboard_typed_access_and_cross_comparisons() {
    let mut bb = Blackboard::new();
    bb.set_bool("flag", true);
    bb.set_int("hp", 50);
    bb.set_float("ratio", 0.5);
    bb.set_vec3("pos", [1.0, 2.0, 3.0]);
    bb.set_string("state", "alert");
    bb.set_entity_id("target", 42);

    assert_eq!(bb.get_bool("flag"), Some(true));
    assert_eq!(bb.get_int("hp"), Some(50));
    assert_eq!(bb.get_float("ratio"), Some(0.5));
    assert_eq!(bb.get_vec3("pos"), Some([1.0, 2.0, 3.0]));
    assert_eq!(bb.get_string("state"), Some("alert"));
    assert_eq!(bb.get_entity_id("target"), Some(42));
    assert_eq!(bb.get_int("flag"), None);
    assert!(bb.contains("hp"));

    // Snapshot is deterministically sorted by key (BTreeMap).
    let snap = bb.snapshot_entries();
    let keys: Vec<&str> = snap.iter().map(|e| e.key.as_str()).collect();
    assert_eq!(keys, vec!["flag", "hp", "pos", "ratio", "state", "target"]);

    // Numeric cross-compare Int/Float + epsilon + NaN safety.
    assert!(BlackboardValue::Int(5).compare(BtCompareOp::Equal, &BlackboardValue::Float(5.00005)));
    assert!(BlackboardValue::Float(5.0).compare(BtCompareOp::Less, &BlackboardValue::Int(6)));
    assert!(BlackboardValue::Int(10).compare(BtCompareOp::GreaterOrEqual, &BlackboardValue::Float(10.0)));
    assert!(!BlackboardValue::Float(f32::NAN).compare(BtCompareOp::Equal, &BlackboardValue::Float(0.0)));
    assert!(!BlackboardValue::Float(f32::INFINITY).compare(BtCompareOp::Greater, &BlackboardValue::Int(0)));

    // Exact types and Vec3 epsilon.
    assert!(BlackboardValue::Vec3([1.0, 2.0, 3.0]).compare(BtCompareOp::Equal, &BlackboardValue::Vec3([1.00005, 2.0, 3.0])));
    assert!(!BlackboardValue::Vec3([1.0, 2.0, 3.0]).compare(BtCompareOp::Less, &BlackboardValue::Vec3([2.0, 2.0, 3.0])));
    assert!(BlackboardValue::String("a".into()).compare(BtCompareOp::NotEqual, &BlackboardValue::String("b".into())));
    assert!(BlackboardValue::EntityId(7).compare(BtCompareOp::Equal, &BlackboardValue::EntityId(7)));
    assert!(!BlackboardValue::Bool(true).compare(BtCompareOp::Equal, &BlackboardValue::Int(1)));

    // Remove and apply_entries.
    assert!(bb.remove("hp").is_some());
    assert!(!bb.contains("hp"));
    bb.apply_entries(&[BlackboardEntry { key: "hp".into(), value: BlackboardValue::Int(100) }]);
    assert_eq!(bb.get_int("hp"), Some(100));
    bb.clear();
    assert!(bb.is_empty());
}

#[test]
fn presets_validate_and_roundtrip_rkyv_and_ron() {
    for preset in [
        BehaviorTreeAsset::patrol_and_chase_preset(),
        BehaviorTreeAsset::guard_alert_preset(),
    ] {
        preset.validate().expect("preset must be valid");

        // rkyv round-trip.
        let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&preset).expect("rkyv encode");
        let decoded: BehaviorTreeAsset =
            rkyv::from_bytes::<BehaviorTreeAsset, rkyv::rancor::Error>(&bytes).expect("rkyv decode");
        assert_eq!(decoded, preset);

        // RON round-trip.
        #[cfg(feature = "ron-format")]
        {
            let ron_text = preset.to_ron_string().expect("ron encode");
            let from_ron = BehaviorTreeAsset::from_ron_bytes(ron_text.as_bytes()).expect("ron decode");
            assert_eq!(from_ron, preset);
        }
    }
}

#[test]
fn validation_rejects_bad_trees() {
    // Empty.
    assert!(matches!(single_tree(vec![]).validate(), Err(BehaviorTreeError::EmptyTree)));

    // Bad schema version.
    let mut bad_ver = single_tree(vec![make_node(0, BtNodeKind::Wait { duration_secs: 1.0 }, vec![])]);
    bad_ver.schema_version = 99;
    assert!(matches!(bad_ver.validate(), Err(BehaviorTreeError::UnsupportedSchemaVersion(99))));

    // Invalid root.
    let mut bad_root = single_tree(vec![make_node(0, BtNodeKind::Wait { duration_secs: 1.0 }, vec![])]);
    bad_root.root = 5;
    assert!(matches!(bad_root.validate(), Err(BehaviorTreeError::InvalidRoot { .. })));

    // Invalid child.
    let bad_child = single_tree(vec![make_node(0, BtNodeKind::Sequence, vec![9])]);
    assert!(matches!(bad_child.validate(), Err(BehaviorTreeError::InvalidChild { .. })));

    // Cycle.
    let cycle = single_tree(vec![
        make_node(0, BtNodeKind::Selector, vec![1]),
        make_node(1, BtNodeKind::Sequence, vec![0]),
    ]);
    assert!(matches!(cycle.validate(), Err(BehaviorTreeError::CycleDetected(_))));

    // Depth exceeded.
    let deep: Vec<BtNode> = (0..=(MAX_BT_DEPTH + 1))
        .map(|i| {
            if i <= MAX_BT_DEPTH {
                make_node(i as u32, BtNodeKind::ForceSuccess, vec![(i + 1) as u32])
            } else {
                make_node(i as u32, BtNodeKind::Wait { duration_secs: 0.0 }, vec![])
            }
        })
        .collect();
    assert!(matches!(single_tree(deep).validate(), Err(BehaviorTreeError::DepthExceeded { .. })));

    // Too many nodes.
    let too_many: Vec<BtNode> = (0..=MAX_BT_NODES)
        .map(|i| make_node(i as u32, BtNodeKind::Wait { duration_secs: 0.0 }, vec![]))
        .collect();
    assert!(matches!(single_tree(too_many).validate(), Err(BehaviorTreeError::TooManyNodes { .. })));

    // Non-finite parameter.
    let nan_node = single_tree(vec![make_node(0, BtNodeKind::Wait { duration_secs: f32::NAN }, vec![])]);
    assert!(matches!(nan_node.validate(), Err(BehaviorTreeError::InvalidParameter { .. })));

    // Runner safety against unvalidated cyclic tree.
    let mut state = BtRunnerState::new();
    let mut bb = Blackboard::new();
    let out = BtRunner::tick(&cycle, &mut state, &mut bb, &base_input(0.1, 0.1));
    assert_eq!(out.status, NodeStatus::Failure);
}

#[test]
fn sequence_selector_preemption_and_random_selector() {
    // Root Selector: branch 1 (Condition + EmitAction), branch 2 (Wait 2.0s).
    let tree = single_tree(vec![
        make_node(0, BtNodeKind::Selector, vec![1, 4]),
        make_node(1, BtNodeKind::Sequence, vec![2, 3]),
        make_node(2, BtNodeKind::HasBlackboardKey { key: "alert".into() }, vec![]),
        make_node(3, BtNodeKind::EmitAction { action_name: "shoot".into(), payload: "p".into() }, vec![]),
        make_node(4, BtNodeKind::Wait { duration_secs: 2.0 }, vec![]),
    ]);
    let mut state = BtRunnerState::new();
    let mut bb = Blackboard::new();

    // Tick 1: lower branch runs (Wait accumulates 1.0s).
    let out1 = BtRunner::tick(&tree, &mut state, &mut bb, &base_input(1.0, 1.0));
    assert_eq!(out1.status, NodeStatus::Running);
    assert_eq!(state.node_status(4), Some(NodeStatus::Running));
    assert_eq!(state.node_status(3), None);

    // Tick 2: higher-priority branch preempts Wait and clears its timer!
    bb.set_bool("alert", true);
    let out2 = BtRunner::tick(&tree, &mut state, &mut bb, &base_input(0.5, 1.5));
    assert_eq!(out2.status, NodeStatus::Success);
    assert_eq!(out2.commands, vec![BtCommand::EmitAction { name: "shoot".into(), payload: "p".into() }]);

    // Tick 3: alert cleared -> Wait must restart from 0.0 (needs full 2.0s, so 1.1s stays Running).
    bb.remove("alert");
    let out3 = BtRunner::tick(&tree, &mut state, &mut bb, &base_input(1.1, 2.6));
    assert_eq!(out3.status, NodeStatus::Running);
    let out4 = BtRunner::tick(&tree, &mut state, &mut bb, &base_input(1.0, 3.6));
    assert_eq!(out4.status, NodeStatus::Success);

    // RandomSelector is deterministic with same seed and falls back past Failure.
    let rand_tree = single_tree(vec![
        make_node(0, BtNodeKind::RandomSelector, vec![1, 2, 3]),
        make_node(1, BtNodeKind::ForceFailure, vec![2]),
        make_node(2, BtNodeKind::EmitAction { action_name: "a".into(), payload: "".into() }, vec![]),
        make_node(3, BtNodeKind::EmitAction { action_name: "b".into(), payload: "".into() }, vec![]),
    ]);
    let mut s1 = BtRunnerState::with_seed(12345);
    let mut s2 = BtRunnerState::with_seed(12345);
    let mut b1 = Blackboard::new();
    let mut b2 = Blackboard::new();
    let r1 = BtRunner::tick(&rand_tree, &mut s1, &mut b1, &base_input(0.1, 0.1));
    let r2 = BtRunner::tick(&rand_tree, &mut s2, &mut b2, &base_input(0.1, 0.1));
    assert_eq!(r1, r2);
    assert_eq!(r1.status, NodeStatus::Success);
}

#[test]
fn parallel_and_decorators() {
    // Parallel RequireAll success, RequireOne failure.
    let par_tree = single_tree(vec![
        make_node(
            0,
            BtNodeKind::Parallel {
                success_policy: ParallelPolicy::RequireAll,
                failure_policy: ParallelPolicy::RequireOne,
            },
            vec![1, 2],
        ),
        make_node(1, BtNodeKind::Wait { duration_secs: 0.5 }, vec![]),
        make_node(2, BtNodeKind::Wait { duration_secs: 1.0 }, vec![]),
    ]);
    let mut state = BtRunnerState::new();
    let mut bb = Blackboard::new();
    assert_eq!(BtRunner::tick(&par_tree, &mut state, &mut bb, &base_input(0.6, 0.6)).status, NodeStatus::Running);
    assert_eq!(BtRunner::tick(&par_tree, &mut state, &mut bb, &base_input(0.5, 1.1)).status, NodeStatus::Success);

    // Inverter + ForceSuccess + ForceFailure.
    let inv_tree = single_tree(vec![
        make_node(0, BtNodeKind::Inverter, vec![1]),
        make_node(1, BtNodeKind::ForceFailure, vec![2]),
        make_node(2, BtNodeKind::ForceSuccess, vec![3]),
        make_node(3, BtNodeKind::HasBlackboardKey { key: "missing".into() }, vec![]),
    ]);
    assert_eq!(BtRunner::tick(&inv_tree, &mut state, &mut bb, &base_input(0.1, 0.1)).status, NodeStatus::Success);

    // Repeater (3 repeats).
    let rep_tree = single_tree(vec![
        make_node(0, BtNodeKind::Repeater { max_repeats: 3 }, vec![1]),
        make_node(1, BtNodeKind::EmitAction { action_name: "ping".into(), payload: "".into() }, vec![]),
    ]);
    state.reset();
    assert_eq!(BtRunner::tick(&rep_tree, &mut state, &mut bb, &base_input(0.1, 0.1)).status, NodeStatus::Running);
    assert_eq!(BtRunner::tick(&rep_tree, &mut state, &mut bb, &base_input(0.1, 0.2)).status, NodeStatus::Running);
    assert_eq!(BtRunner::tick(&rep_tree, &mut state, &mut bb, &base_input(0.1, 0.3)).status, NodeStatus::Success);

    // Cooldown (5.0s).
    let cd_tree = single_tree(vec![
        make_node(0, BtNodeKind::Cooldown { duration_secs: 5.0 }, vec![1]),
        make_node(1, BtNodeKind::EmitAction { action_name: "fire".into(), payload: "".into() }, vec![]),
    ]);
    state.reset();
    assert_eq!(BtRunner::tick(&cd_tree, &mut state, &mut bb, &base_input(0.1, 1.0)).status, NodeStatus::Success);
    assert_eq!(BtRunner::tick(&cd_tree, &mut state, &mut bb, &base_input(0.1, 3.0)).status, NodeStatus::Failure);
    assert_eq!(BtRunner::tick(&cd_tree, &mut state, &mut bb, &base_input(0.1, 6.0)).status, NodeStatus::Success);

    // Timeout (1.0s) aborts slow Wait (5.0s).
    let to_tree = single_tree(vec![
        make_node(0, BtNodeKind::Timeout { max_secs: 1.0 }, vec![1]),
        make_node(1, BtNodeKind::Wait { duration_secs: 5.0 }, vec![]),
    ]);
    state.reset();
    assert_eq!(BtRunner::tick(&to_tree, &mut state, &mut bb, &base_input(0.6, 0.6)).status, NodeStatus::Running);
    assert_eq!(BtRunner::tick(&to_tree, &mut state, &mut bb, &base_input(0.5, 1.1)).status, NodeStatus::Failure);
}

#[test]
fn actions_and_conditions_move_patrol_face_blackboard() {
    let mut bb = Blackboard::new();
    let mut state = BtRunnerState::new();

    // SetBlackboard + CheckBlackboard + TargetInRange + MoveToTarget + FaceTarget + ClearBlackboard.
    let tree = single_tree(vec![
        make_node(0, BtNodeKind::Sequence, vec![1, 2, 3, 4, 5, 6]),
        make_node(1, BtNodeKind::SetBlackboard { key: "goal".into(), value: BlackboardValue::Vec3([10.0, 0.0, 0.0]) }, vec![]),
        make_node(2, BtNodeKind::CheckBlackboard { key: "goal".into(), op: BtCompareOp::Equal, value: BlackboardValue::Vec3([10.0, 0.0, 0.0]) }, vec![]),
        make_node(3, BtNodeKind::TargetInRange { key: "goal".into(), max_distance: 15.0 }, vec![]),
        make_node(4, BtNodeKind::MoveToTarget { target_key: "goal".into(), stop_distance: 1.5, speed: 4.0 }, vec![]),
        make_node(5, BtNodeKind::FaceTarget { target_key: "goal".into(), turn_speed_deg: 180.0 }, vec![]),
        make_node(6, BtNodeKind::ClearBlackboard { key: "goal".into() }, vec![]),
    ]);

    let out = BtRunner::tick(&tree, &mut state, &mut bb, &base_input(0.1, 0.1));
    assert_eq!(out.status, NodeStatus::Running);
    assert_eq!(out.commands, vec![BtCommand::MoveTo { target: [10.0, 0.0, 0.0], stop_distance: 1.5, speed: 4.0 }]);

    let mut arrived = base_input(0.1, 0.2);
    arrived.agent_position = [9.0, 0.0, 0.0];
    let out2 = BtRunner::tick(&tree, &mut state, &mut bb, &arrived);
    assert_eq!(out2.status, NodeStatus::Success);
    assert!(out2.commands.contains(&BtCommand::StopMove));
    assert!(out2.commands.iter().any(|c| matches!(c, BtCommand::FaceDirection { direction, .. } if (direction[0] - 1.0).abs() < 1e-4)));
    assert!(!bb.contains("goal"));

    // PatrolWaypoints loops cleanly.
    let patrol = single_tree(vec![make_node(
        0,
        BtNodeKind::PatrolWaypoints {
            waypoints: vec![[0.0, 0.0, 0.0], [5.0, 0.0, 0.0]],
            stop_distance: 0.5,
            speed: 2.0,
            loop_patrol: true,
        },
        vec![],
    )]);
    state.reset();
    let p1 = BtRunner::tick(&patrol, &mut state, &mut bb, &base_input(0.1, 0.1));
    assert_eq!(p1.status, NodeStatus::Running);
    assert_eq!(p1.commands, vec![BtCommand::MoveTo { target: [5.0, 0.0, 0.0], stop_distance: 0.5, speed: 2.0 }]);

    let mut at_end = base_input(0.1, 0.2);
    at_end.agent_position = [5.0, 0.0, 0.0];
    let p2 = BtRunner::tick(&patrol, &mut state, &mut bb, &at_end);
    assert_eq!(p2.status, NodeStatus::Success);
    assert_eq!(p2.commands, vec![BtCommand::StopMove]);
}

#[test]
fn perception_vision_cone_peripheral_los_hearing_and_memory_decay() {
    let cfg = AiSenseConfig::default();
    let mut state = AiPerceptionState::default();
    let mut bb = Blackboard::new();

    // Candidate behind observer outside peripheral range -> NOT detected.
    let behind = StimulusCandidate {
        entity_id: 1,
        position: [0.0, 0.0, -8.0],
        team_id: 0,
        visible: true,
        visibility_multiplier: 1.0,
        ambient_noise_radius: 0.0,
        ambient_noise_loudness: 0.0,
    };
    let mut los_calls = 0usize;
    step_perception([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 42, &cfg, &[behind], &[], |_, _, _| {
        los_calls += 1;
        true
    }, 0.5, 0.5, &mut state);
    assert!(state.primary_target.is_none());
    assert_eq!(los_calls, 0, "LOS must be skipped when outside cone and peripheral range");

    // Candidate behind observer INSIDE peripheral range (2.0 <= 3.5) -> detected if LOS clear.
    let peripheral = StimulusCandidate {
        entity_id: 2,
        position: [0.0, 0.0, -2.0],
        team_id: 0,
        visible: true,
        visibility_multiplier: 1.0,
        ambient_noise_radius: 0.0,
        ambient_noise_loudness: 0.0,
    };
    // Blocked LOS -> not detected.
    step_perception([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 42, &cfg, &[peripheral.clone()], &[], |_, _, _| false, 0.5, 1.0, &mut state);
    assert!(state.primary_target.is_none());

    // Clear LOS -> detected and awareness increases.
    step_perception([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 42, &cfg, &[peripheral], &[], |_, _, _| true, 0.5, 1.5, &mut state);
    let target = state.primary_target.as_ref().expect("target perceived");
    assert_eq!(target.target_id, 2);
    assert!(target.currently_visible);
    assert!((target.awareness - 0.75).abs() < 1e-4);

    sync_perception_to_blackboard(&state, &mut bb);
    assert_eq!(bb.get_bool(BB_HAS_TARGET), Some(true));
    assert_eq!(bb.get_entity_id(BB_TARGET_ENTITY), Some(2));
    assert_eq!(bb.get_bool(BB_TARGET_VISIBLE), Some(true));

    // Target disappears -> memory decays over time until awareness hits 0.
    step_perception([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 42, &cfg, &[], &[], |_, _, _| true, 1.0, 2.5, &mut state);
    let mem = state.primary_target.as_ref().expect("remembered target");
    assert!(!mem.currently_visible);
    assert!((mem.awareness - 0.40).abs() < 1e-4);

    // Exhaust memory duration / awareness -> forgotten.
    step_perception([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 42, &cfg, &[], &[], |_, _, _| true, 2.0, 4.5, &mut state);
    assert!(state.primary_target.is_none());
    sync_perception_to_blackboard(&state, &mut bb);
    assert_eq!(bb.get_bool(BB_HAS_TARGET), Some(false));
    assert_eq!(bb.get_entity_id(BB_TARGET_ENTITY), None);

    // Hearing event on enemy team -> recorded in last_noise_pos and records.
    let noise = NoiseEvent {
        source_entity_id: 9,
        position: [5.0, 0.0, 0.0],
        radius: 12.0,
        loudness: 0.9,
        team_id: 0,
    };
    step_perception([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 42, &cfg, &[], &[noise], |_, _, _| false, 0.1, 5.0, &mut state);
    assert_eq!(state.last_noise_pos, Some([5.0, 0.0, 0.0]));
    let heard = state.primary_target.as_ref().expect("heard target");
    assert_eq!(heard.target_id, 9);
    assert!(heard.currently_heard);
    assert_eq!(heard.stimulus_kind, StimulusKind::Auditory);

    sync_perception_to_blackboard(&state, &mut bb);
    assert_eq!(bb.get_vec3(BB_LAST_NOISE_POS), Some([5.0, 0.0, 0.0]));

    // Ally team (team_id 1) is ignored by default detect_teams_mask (1).
    let ally = StimulusCandidate {
        entity_id: 99,
        position: [0.0, 0.0, 5.0],
        team_id: 1,
        visible: true,
        visibility_multiplier: 1.0,
        ambient_noise_radius: 0.0,
        ambient_noise_loudness: 0.0,
    };
    step_perception([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 42, &cfg, &[ally], &[], |_, _, _| true, 1.0, 6.0, &mut state);
    assert!(state.records.iter().all(|r| r.target_id != 99));

    // Records are capped at MAX_PERCEIVED_RECORDS (32).
    let many: Vec<StimulusCandidate> = (100..150)
        .map(|id| StimulusCandidate {
            entity_id: id,
            position: [0.0, 0.0, 5.0],
            team_id: 0,
            visible: true,
            visibility_multiplier: 1.0,
            ambient_noise_radius: 0.0,
            ambient_noise_loudness: 0.0,
        })
        .collect();
    step_perception([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 42, &cfg, &many, &[], |_, _, _| true, 0.5, 7.0, &mut state);
    assert_eq!(state.records.len(), MAX_PERCEIVED_RECORDS);
}

#[test]
fn guard_alert_preset_executes_chase_investigate_return() {
    let tree = BehaviorTreeAsset::guard_alert_preset();
    let mut state = BtRunnerState::new();
    let mut bb = Blackboard::new();
    bb.apply_entries(&tree.default_blackboard);

    // Away from post with no target or noise -> returns to post.
    let mut input = base_input(0.1, 0.1);
    input.agent_position = [4.0, 0.0, 0.0];
    let out1 = BtRunner::tick(&tree, &mut state, &mut bb, &input);
    assert_eq!(out1.status, NodeStatus::Running);
    assert!(out1.commands.iter().any(|c| matches!(c, BtCommand::MoveTo { target, .. } if *target == [0.0, 0.0, 0.0])));

    // Noise heard -> investigates noise position (preempts return to post).
    bb.set_vec3(BB_LAST_NOISE_POS, [8.0, 0.0, 0.0]);
    let out2 = BtRunner::tick(&tree, &mut state, &mut bb, &input);
    assert_eq!(out2.status, NodeStatus::Running);
    assert!(out2.commands.iter().any(|c| matches!(c, BtCommand::MoveTo { target, .. } if *target == [8.0, 0.0, 0.0])));

    // Target spotted -> chases target (preempts noise investigation).
    input.perceived_target = Some(PerceivedRecord {
        target_id: 7,
        last_known_pos: [2.0, 0.0, 0.0],
        last_seen_time: 0.3,
        awareness: 0.8,
        currently_visible: true,
        currently_heard: false,
        stimulus_kind: StimulusKind::Visual,
    });
    bb.set_vec3(BB_TARGET_POS, [2.0, 0.0, 0.0]);
    let out3 = BtRunner::tick(&tree, &mut state, &mut bb, &input);
    assert_eq!(out3.status, NodeStatus::Running);
    assert!(out3.commands.iter().any(|c| matches!(c, BtCommand::MoveTo { target, .. } if *target == [2.0, 0.0, 0.0])));
}
