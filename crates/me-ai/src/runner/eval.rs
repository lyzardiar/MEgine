//! Composite, decorator, and patrol node evaluation helpers for [`super::BtRunner`].

use super::{BtCommand, BtRunnerState, BtTickInput, eval_node};
use crate::blackboard::Blackboard;
use crate::tree::{BehaviorTreeAsset, BtNodeKind, MAX_BT_DEPTH, MAX_BT_NODES, NodeStatus, ParallelPolicy};

fn is_pure_condition(kind: &BtNodeKind) -> bool {
    matches!(
        kind,
        BtNodeKind::CheckBlackboard { .. }
            | BtNodeKind::HasBlackboardKey { .. }
            | BtNodeKind::HasPerceivedTarget { .. }
            | BtNodeKind::TargetInRange { .. }
    )
}

fn subtree_has_active_move(
    asset: &BehaviorTreeAsset,
    state: &BtRunnerState,
    idx: usize,
    depth: usize,
) -> bool {
    if depth > MAX_BT_DEPTH || idx >= asset.nodes.len() {
        return false;
    }
    let was_running = state.prev_statuses.get(idx).copied().flatten() == Some(NodeStatus::Running);
    if was_running
        && matches!(
            asset.nodes[idx].kind,
            BtNodeKind::MoveToTarget { .. } | BtNodeKind::PatrolWaypoints { .. }
        )
    {
        return true;
    }
    for &child in &asset.nodes[idx].children {
        if subtree_has_active_move(asset, state, child as usize, depth + 1) {
            return true;
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
pub(super) fn eval_sequence(
    asset: &BehaviorTreeAsset,
    idx: usize,
    children: &[u32],
    state: &mut BtRunnerState,
    bb: &mut Blackboard,
    input: &BtTickInput,
    dt: f32,
    elapsed: f32,
    depth: usize,
    visiting: &mut [bool],
    steps: &mut usize,
    commands: &mut Vec<BtCommand>,
) -> NodeStatus {
    let start = state.nodes[idx].running_child.unwrap_or(0);
    if start > 0 {
        for &cond in &children[..start] {
            if let Some(node) = asset.nodes.get(cond as usize)
                && is_pure_condition(&node.kind)
            {
                let status = eval_node(asset, cond as usize, state, bb, input, dt, elapsed, depth + 1, visiting, steps, commands);
                if status == NodeStatus::Failure {
                    if let Some(&active_child) = children.get(start) {
                        if subtree_has_active_move(asset, state, active_child as usize, depth + 1) {
                            commands.push(BtCommand::StopMove);
                        }
                        state.clear_subtree(asset, active_child as usize, depth + 1);
                    }
                    state.nodes[idx].running_child = None;
                    return NodeStatus::Failure;
                }
            }
        }
    }
    for (pos, &child) in children.iter().enumerate().skip(start) {
        let status = eval_node(asset, child as usize, state, bb, input, dt, elapsed, depth + 1, visiting, steps, commands);
        match status {
            NodeStatus::Success => continue,
            NodeStatus::Running => {
                state.nodes[idx].running_child = Some(pos);
                return NodeStatus::Running;
            }
            NodeStatus::Failure => {
                state.nodes[idx].running_child = None;
                return NodeStatus::Failure;
            }
        }
    }
    state.nodes[idx].running_child = None;
    NodeStatus::Success
}

#[allow(clippy::too_many_arguments)]
pub(super) fn eval_selector(
    asset: &BehaviorTreeAsset,
    idx: usize,
    children: &[u32],
    state: &mut BtRunnerState,
    bb: &mut Blackboard,
    input: &BtTickInput,
    dt: f32,
    elapsed: f32,
    depth: usize,
    visiting: &mut [bool],
    steps: &mut usize,
    commands: &mut Vec<BtCommand>,
) -> NodeStatus {
    let prev_running = state.nodes[idx].running_child;
    for (pos, &child) in children.iter().enumerate() {
        let cmd_start = commands.len();
        let status = eval_node(asset, child as usize, state, bb, input, dt, elapsed, depth + 1, visiting, steps, commands);
        match status {
            NodeStatus::Failure => continue,
            NodeStatus::Success | NodeStatus::Running => {
                if let Some(prev) = prev_running
                    && prev != pos
                    && let Some(&prev_child) = children.get(prev)
                {
                    if subtree_has_active_move(asset, state, prev_child as usize, depth + 1) {
                        commands.insert(cmd_start, BtCommand::StopMove);
                    }
                    state.clear_subtree(asset, prev_child as usize, depth + 1);
                }
                state.nodes[idx].running_child = (status == NodeStatus::Running).then_some(pos);
                return status;
            }
        }
    }
    if let Some(prev) = prev_running
        && let Some(&prev_child) = children.get(prev)
    {
        if subtree_has_active_move(asset, state, prev_child as usize, depth + 1) {
            commands.push(BtCommand::StopMove);
        }
        state.clear_subtree(asset, prev_child as usize, depth + 1);
    }
    state.nodes[idx].running_child = None;
    NodeStatus::Failure
}

#[allow(clippy::too_many_arguments)]
pub(super) fn eval_parallel(
    asset: &BehaviorTreeAsset,
    idx: usize,
    children: &[u32],
    success_policy: ParallelPolicy,
    failure_policy: ParallelPolicy,
    state: &mut BtRunnerState,
    bb: &mut Blackboard,
    input: &BtTickInput,
    dt: f32,
    elapsed: f32,
    depth: usize,
    visiting: &mut [bool],
    steps: &mut usize,
    commands: &mut Vec<BtCommand>,
) -> NodeStatus {
    if children.is_empty() {
        return NodeStatus::Success;
    }
    if state.nodes[idx].parallel_results.len() != children.len() {
        state.nodes[idx].parallel_results.clear();
        state.nodes[idx].parallel_results.resize(children.len(), None);
    }
    let mut successes = 0usize;
    let mut failures = 0usize;
    let mut running = 0usize;
    for (pos, &child) in children.iter().enumerate() {
        let cached = state.nodes[idx].parallel_results[pos];
        let status = match cached {
            Some(s @ (NodeStatus::Success | NodeStatus::Failure)) => {
                state.set_node_status(child as usize, s);
                s
            }
            None | Some(NodeStatus::Running) => {
                if *steps >= MAX_BT_NODES {
                    return NodeStatus::Failure;
                }
                let s = eval_node(asset, child as usize, state, bb, input, dt, elapsed, depth + 1, visiting, steps, commands);
                state.nodes[idx].parallel_results[pos] = Some(s);
                s
            }
        };
        match status {
            NodeStatus::Success => successes += 1,
            NodeStatus::Failure => failures += 1,
            NodeStatus::Running => running += 1,
        }
    }
    let total = children.len();
    let fail_hit = policy_met(failure_policy, failures, total);
    let ok_hit = policy_met(success_policy, successes, total);
    let all_finished = running == 0;
    if fail_hit {
        for &child in children {
            state.clear_subtree(asset, child as usize, depth + 1);
        }
        state.nodes[idx].parallel_results.clear();
        NodeStatus::Failure
    } else if ok_hit {
        for &child in children {
            state.clear_subtree(asset, child as usize, depth + 1);
        }
        state.nodes[idx].parallel_results.clear();
        NodeStatus::Success
    } else if all_finished {
        for &child in children {
            state.clear_subtree(asset, child as usize, depth + 1);
        }
        state.nodes[idx].parallel_results.clear();
        NodeStatus::Failure
    } else {
        NodeStatus::Running
    }
}

fn policy_met(policy: ParallelPolicy, count: usize, total: usize) -> bool {
    match policy {
        ParallelPolicy::RequireOne => count >= 1,
        ParallelPolicy::RequireAll => count == total,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn eval_random_selector(
    asset: &BehaviorTreeAsset,
    idx: usize,
    children: &[u32],
    state: &mut BtRunnerState,
    bb: &mut Blackboard,
    input: &BtTickInput,
    dt: f32,
    elapsed: f32,
    depth: usize,
    visiting: &mut [bool],
    steps: &mut usize,
    commands: &mut Vec<BtCommand>,
) -> NodeStatus {
    if children.is_empty() {
        return NodeStatus::Failure;
    }
    if state.nodes[idx].random_order.len() != children.len() {
        let mut order: Vec<usize> = (0..children.len()).collect();
        for i in (1..order.len()).rev() {
            let j = (state.next_u64() as usize) % (i + 1);
            order.swap(i, j);
        }
        state.nodes[idx].random_order = order;
        state.nodes[idx].random_cursor = 0;
    }

    let start = state.nodes[idx].random_cursor;
    for cursor in start..children.len() {
        let child_pos = state.nodes[idx].random_order[cursor];
        let child_idx = children[child_pos] as usize;
        let status = eval_node(asset, child_idx, state, bb, input, dt, elapsed, depth + 1, visiting, steps, commands);
        match status {
            NodeStatus::Failure => continue,
            NodeStatus::Running => {
                state.nodes[idx].random_cursor = cursor;
                state.nodes[idx].running_child = Some(child_pos);
                return NodeStatus::Running;
            }
            NodeStatus::Success => {
                state.nodes[idx].random_order.clear();
                state.nodes[idx].random_cursor = 0;
                state.nodes[idx].running_child = None;
                return NodeStatus::Success;
            }
        }
    }
    state.nodes[idx].random_order.clear();
    state.nodes[idx].random_cursor = 0;
    state.nodes[idx].running_child = None;
    NodeStatus::Failure
}

#[allow(clippy::too_many_arguments)]
pub(super) fn eval_repeater(
    asset: &BehaviorTreeAsset,
    idx: usize,
    child: Option<u32>,
    max_repeats: u32,
    state: &mut BtRunnerState,
    bb: &mut Blackboard,
    input: &BtTickInput,
    dt: f32,
    elapsed: f32,
    depth: usize,
    visiting: &mut [bool],
    steps: &mut usize,
    commands: &mut Vec<BtCommand>,
) -> NodeStatus {
    let Some(child) = child else {
        return NodeStatus::Success;
    };
    let status = eval_node(asset, child as usize, state, bb, input, dt, elapsed, depth + 1, visiting, steps, commands);
    if status == NodeStatus::Running || max_repeats == 0 {
        return NodeStatus::Running;
    }
    let rt = &mut state.nodes[idx];
    rt.repeat_count += 1;
    if rt.repeat_count >= max_repeats {
        rt.repeat_count = 0;
        NodeStatus::Success
    } else {
        NodeStatus::Running
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn eval_cooldown(
    asset: &BehaviorTreeAsset,
    idx: usize,
    child: Option<u32>,
    duration_secs: f32,
    state: &mut BtRunnerState,
    bb: &mut Blackboard,
    input: &BtTickInput,
    dt: f32,
    elapsed: f32,
    depth: usize,
    visiting: &mut [bool],
    steps: &mut usize,
    commands: &mut Vec<BtCommand>,
) -> NodeStatus {
    let Some(child) = child else {
        return NodeStatus::Failure;
    };
    if let Some(last) = state.nodes[idx].last_cooldown_time
        && elapsed - last < duration_secs
    {
        return NodeStatus::Failure;
    }
    let status = eval_node(asset, child as usize, state, bb, input, dt, elapsed, depth + 1, visiting, steps, commands);
    if status != NodeStatus::Running {
        state.nodes[idx].last_cooldown_time = Some(elapsed);
    }
    status
}

#[allow(clippy::too_many_arguments)]
pub(super) fn eval_timeout(
    asset: &BehaviorTreeAsset,
    idx: usize,
    child: Option<u32>,
    max_secs: f32,
    state: &mut BtRunnerState,
    bb: &mut Blackboard,
    input: &BtTickInput,
    dt: f32,
    elapsed: f32,
    depth: usize,
    visiting: &mut [bool],
    steps: &mut usize,
    commands: &mut Vec<BtCommand>,
) -> NodeStatus {
    let Some(child) = child else {
        return NodeStatus::Failure;
    };
    state.nodes[idx].timer += dt.max(0.0);
    if max_secs <= 0.0 || state.nodes[idx].timer >= max_secs {
        state.clear_subtree(asset, child as usize, depth + 1);
        state.nodes[idx].timer = 0.0;
        return NodeStatus::Failure;
    }
    let status = eval_node(asset, child as usize, state, bb, input, dt, elapsed, depth + 1, visiting, steps, commands);
    if status != NodeStatus::Running {
        state.nodes[idx].timer = 0.0;
    }
    status
}

#[allow(clippy::too_many_arguments)]
pub(super) fn eval_patrol(
    idx: usize,
    waypoints: &[[f32; 3]],
    stop_distance: f32,
    speed: f32,
    loop_patrol: bool,
    state: &mut BtRunnerState,
    input: &BtTickInput,
    commands: &mut Vec<BtCommand>,
) -> NodeStatus {
    if waypoints.is_empty() {
        return NodeStatus::Failure;
    }
    let rt = &mut state.nodes[idx];
    if rt.waypoint_index >= waypoints.len() {
        if loop_patrol {
            rt.waypoint_index = 0;
        } else {
            commands.push(BtCommand::StopMove);
            return NodeStatus::Success;
        }
    }
    let target = waypoints[rt.waypoint_index];
    if distance_xz(input.agent_position, target) <= stop_distance {
        rt.waypoint_index += 1;
        if rt.waypoint_index >= waypoints.len() {
            if loop_patrol {
                rt.waypoint_index = 0;
            }
            commands.push(BtCommand::StopMove);
            return NodeStatus::Success;
        }
        let next = waypoints[rt.waypoint_index];
        commands.push(BtCommand::MoveTo {
            target: next,
            stop_distance,
            speed,
        });
        NodeStatus::Running
    } else {
        commands.push(BtCommand::MoveTo {
            target,
            stop_distance,
            speed,
        });
        NodeStatus::Running
    }
}

pub(super) fn distance_xz(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dz = a[2] - b[2];
    (dx * dx + dz * dz).sqrt()
}

pub(super) fn distance_3d(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}
