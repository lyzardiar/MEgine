//! Regression tests for P0/P1/P2 `me-ai` review fixes.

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
        name: "review_test".into(),
        root: 0,
        nodes,
        default_blackboard: vec![],
    }
}

#[test]
fn validation_rejects_diamond_dag_and_runner_caps_steps() {
    // Small diamond: 0 -> [1, 2], 1 -> [3], 2 -> [3]
    let diamond = single_tree(vec![
        make_node(0, BtNodeKind::Parallel {
            success_policy: ParallelPolicy::RequireAll,
            failure_policy: ParallelPolicy::RequireAll,
        }, vec![1, 2]),
        make_node(1, BtNodeKind::ForceSuccess, vec![3]),
        make_node(2, BtNodeKind::ForceSuccess, vec![3]),
        make_node(3, BtNodeKind::Wait { duration_secs: 0.0 }, vec![]),
    ]);
    assert!(matches!(diamond.validate(), Err(BehaviorTreeError::SharedChild(3))));

    // Deep exponential diamond DAG (2^30 paths if unguarded).
    let depth = 30usize;
    let mut nodes = Vec::with_capacity(depth + 1);
    for i in 0..depth {
        nodes.push(make_node(
            i as u32,
            BtNodeKind::Sequence,
            vec![(i + 1) as u32, (i + 1) as u32],
        ));
    }
    nodes.push(make_node(
        depth as u32,
        BtNodeKind::EmitAction {
            action_name: "noop".into(),
            payload: String::new(),
        },
        vec![],
    ));
    let bomb = single_tree(nodes);
    assert!(matches!(bomb.validate(), Err(BehaviorTreeError::SharedChild(_))));

    // Unvalidated diamond DAG must finish instantaneously due to per-tick step budget.
    let mut state = BtRunnerState::new();
    let mut bb = Blackboard::new();
    let out = BtRunner::tick(&bomb, &mut state, &mut bb, &base_input(0.016, 0.016));
    assert_eq!(out.status, NodeStatus::Failure);
}

#[test]
fn perception_skips_self_candidate_and_self_noise() {
    let mut cfg = AiSenseConfig::default();
    cfg.detect_teams_mask = u32::MAX; // Detect all teams including own team.
    let mut state = AiPerceptionState::default();

    let self_id = 77u64;
    let self_candidate = StimulusCandidate {
        entity_id: self_id,
        position: [0.0, 0.0, 2.0],
        team_id: cfg.team_id,
        visible: true,
        visibility_multiplier: 1.0,
        ambient_noise_radius: 10.0,
        ambient_noise_loudness: 1.0,
    };
    let self_noise = NoiseEvent {
        source_entity_id: self_id,
        position: [1.0, 0.0, 0.0],
        radius: 10.0,
        loudness: 1.0,
        team_id: cfg.team_id,
    };
    let other_candidate = StimulusCandidate {
        entity_id: 88,
        position: [0.0, 0.0, 4.0],
        team_id: 0,
        visible: true,
        visibility_multiplier: 1.0,
        ambient_noise_radius: 0.0,
        ambient_noise_loudness: 0.0,
    };

    step_perception(
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        self_id,
        &cfg,
        &[self_candidate, other_candidate],
        &[self_noise],
        |_, _, _| true,
        0.5,
        0.5,
        &mut state,
    );
    assert!(state.last_noise_pos.is_none(), "self noise must be ignored");
    assert_eq!(state.records.len(), 1);
    assert_eq!(state.records[0].target_id, 88);
}

#[test]
fn parallel_caches_terminal_children_and_never_deadlocks() {
    // RequireAll/RequireAll with one Success and one Failure must return Failure (no deadlock).
    let deadlock_tree = single_tree(vec![
        make_node(
            0,
            BtNodeKind::Parallel {
                success_policy: ParallelPolicy::RequireAll,
                failure_policy: ParallelPolicy::RequireAll,
            },
            vec![1, 2],
        ),
        make_node(1, BtNodeKind::ForceSuccess, vec![3]),
        make_node(2, BtNodeKind::HasBlackboardKey { key: "missing".into() }, vec![]),
        make_node(3, BtNodeKind::Wait { duration_secs: 0.0 }, vec![]),
    ]);
    deadlock_tree.validate().unwrap();
    let mut state = BtRunnerState::new();
    let mut bb = Blackboard::new();
    let out = BtRunner::tick(&deadlock_tree, &mut state, &mut bb, &base_input(0.1, 0.1));
    assert_eq!(out.status, NodeStatus::Failure);

    // Completed child must NOT re-emit its action while sibling Wait is still Running.
    let no_refire_tree = single_tree(vec![
        make_node(
            0,
            BtNodeKind::Parallel {
                success_policy: ParallelPolicy::RequireAll,
                failure_policy: ParallelPolicy::RequireOne,
            },
            vec![1, 2],
        ),
        make_node(1, BtNodeKind::EmitAction { action_name: "once".into(), payload: "".into() }, vec![]),
        make_node(2, BtNodeKind::Wait { duration_secs: 1.0 }, vec![]),
    ]);
    no_refire_tree.validate().unwrap();
    state.reset();

    let t1 = BtRunner::tick(&no_refire_tree, &mut state, &mut bb, &base_input(0.4, 0.4));
    assert_eq!(t1.status, NodeStatus::Running);
    assert_eq!(t1.commands.len(), 1);

    let t2 = BtRunner::tick(&no_refire_tree, &mut state, &mut bb, &base_input(0.4, 0.8));
    assert_eq!(t2.status, NodeStatus::Running);
    assert!(t2.commands.is_empty(), "finished parallel child must not re-fire on tick 2");

    let t3 = BtRunner::tick(&no_refire_tree, &mut state, &mut bb, &base_input(0.4, 1.2));
    assert_eq!(t3.status, NodeStatus::Success);
    assert!(t3.commands.is_empty(), "finished parallel child must not re-fire on completion tick");
}

#[test]
fn timeout_emits_zero_commands_on_expiry() {
    let tree = single_tree(vec![
        make_node(0, BtNodeKind::Timeout { max_secs: 1.0 }, vec![1]),
        make_node(1, BtNodeKind::MoveToTarget { target_key: "goal".into(), stop_distance: 0.5, speed: 3.0 }, vec![]),
    ]);
    tree.validate().unwrap();
    let mut state = BtRunnerState::new();
    let mut bb = Blackboard::new();
    bb.set_vec3("goal", [10.0, 0.0, 0.0]);

    let t1 = BtRunner::tick(&tree, &mut state, &mut bb, &base_input(0.5, 0.5));
    assert_eq!(t1.status, NodeStatus::Running);
    assert_eq!(t1.commands.len(), 1);

    let t2 = BtRunner::tick(&tree, &mut state, &mut bb, &base_input(0.6, 1.1));
    assert_eq!(t2.status, NodeStatus::Failure);
    assert!(t2.commands.is_empty(), "timeout must emit zero commands on expiry tick");

    // Zero timeout also expires immediately without ticking child.
    let zero_to = single_tree(vec![
        make_node(0, BtNodeKind::Timeout { max_secs: 0.0 }, vec![1]),
        make_node(1, BtNodeKind::EmitAction { action_name: "boom".into(), payload: "".into() }, vec![]),
    ]);
    state.reset();
    let tz = BtRunner::tick(&zero_to, &mut state, &mut bb, &base_input(0.0, 0.0));
    assert_eq!(tz.status, NodeStatus::Failure);
    assert!(tz.commands.is_empty());
}

#[test]
fn sequence_guard_drop_and_selector_preemption_emit_stop_move() {
    let tree = single_tree(vec![
        make_node(0, BtNodeKind::Sequence, vec![1, 2]),
        make_node(1, BtNodeKind::HasPerceivedTarget { min_awareness: 0.5 }, vec![]),
        make_node(2, BtNodeKind::MoveToTarget { target_key: BB_TARGET_POS.into(), stop_distance: 1.0, speed: 4.0 }, vec![]),
    ]);
    tree.validate().unwrap();
    let mut state = BtRunnerState::new();
    let mut bb = Blackboard::new();
    bb.set_vec3(BB_TARGET_POS, [10.0, 0.0, 0.0]);

    let mut input = base_input(0.1, 0.1);
    input.perceived_target = Some(PerceivedRecord {
        target_id: 5,
        last_known_pos: [10.0, 0.0, 0.0],
        last_seen_time: 0.1,
        awareness: 0.8,
        currently_visible: true,
        currently_heard: false,
        stimulus_kind: StimulusKind::Visual,
    });

    let t1 = BtRunner::tick(&tree, &mut state, &mut bb, &input);
    assert_eq!(t1.status, NodeStatus::Running);
    assert!(matches!(t1.commands.as_slice(), [BtCommand::MoveTo { .. }]));

    // Target awareness drops below threshold -> Sequence aborts MoveToTarget and emits StopMove.
    input.perceived_target.as_mut().unwrap().awareness = 0.2;
    let t2 = BtRunner::tick(&tree, &mut state, &mut bb, &input);
    assert_eq!(t2.status, NodeStatus::Failure);
    assert_eq!(t2.commands, vec![BtCommand::StopMove]);

    // Selector preemption of a running MoveToTarget emits StopMove before preempting action.
    let sel = single_tree(vec![
        make_node(0, BtNodeKind::Selector, vec![1, 2]),
        make_node(1, BtNodeKind::Sequence, vec![3, 4]),
        make_node(2, BtNodeKind::MoveToTarget { target_key: "patrol".into(), stop_distance: 0.5, speed: 2.0 }, vec![]),
        make_node(3, BtNodeKind::HasBlackboardKey { key: "attack".into() }, vec![]),
        make_node(4, BtNodeKind::EmitAction { action_name: "slash".into(), payload: "".into() }, vec![]),
    ]);
    sel.validate().unwrap();
    state.reset();
    bb.set_vec3("patrol", [8.0, 0.0, 0.0]);

    let s1 = BtRunner::tick(&sel, &mut state, &mut bb, &base_input(0.1, 0.1));
    assert_eq!(s1.status, NodeStatus::Running);
    assert!(matches!(s1.commands.as_slice(), [BtCommand::MoveTo { .. }]));

    bb.set_bool("attack", true);
    let s2 = BtRunner::tick(&sel, &mut state, &mut bb, &base_input(0.1, 0.2));
    assert_eq!(s2.status, NodeStatus::Success);
    assert_eq!(
        s2.commands,
        vec![
            BtCommand::StopMove,
            BtCommand::EmitAction { name: "slash".into(), payload: "".into() },
        ]
    );
}
