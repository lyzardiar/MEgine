//! Composite, decorator, and patrol node evaluation helpers for [`super::BtRunner`].

use super::{BtCommand, BtContext, BtRunnerState, eval_node};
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
    asset.nodes[idx]
        .children
        .iter()
        .any(|&child| subtree_has_active_move(asset, state, child as usize, depth + 1))
}

pub(super) fn eval_sequence(
    asset: &BehaviorTreeAsset,
    ctx: &mut BtContext<'_>,
    idx: usize,
    children: &[u32],
    depth: usize,
) -> NodeStatus {
    let start = ctx.state.nodes[idx].running_child.unwrap_or(0);
    if start > 0 {
        for &cond in &children[..start] {
            if let Some(node) = asset.nodes.get(cond as usize)
                && is_pure_condition(&node.kind)
                && eval_node(asset, ctx, cond as usize, depth + 1) == NodeStatus::Failure
            {
                if let Some(&active_child) = children.get(start) {
                    if subtree_has_active_move(asset, ctx.state, active_child as usize, depth + 1) {
                        ctx.commands.push(BtCommand::StopMove);
                    }
                    ctx.state.clear_subtree(asset, active_child as usize, depth + 1);
                }
                ctx.state.nodes[idx].running_child = None;
                return NodeStatus::Failure;
            }
        }
    }
    for (pos, &child) in children.iter().enumerate().skip(start) {
        match eval_node(asset, ctx, child as usize, depth + 1) {
            NodeStatus::Success => continue,
            NodeStatus::Running => {
                ctx.state.nodes[idx].running_child = Some(pos);
                return NodeStatus::Running;
            }
            NodeStatus::Failure => {
                ctx.state.nodes[idx].running_child = None;
                return NodeStatus::Failure;
            }
        }
    }
    ctx.state.nodes[idx].running_child = None;
    NodeStatus::Success
}

pub(super) fn eval_selector(
    asset: &BehaviorTreeAsset,
    ctx: &mut BtContext<'_>,
    idx: usize,
    children: &[u32],
    depth: usize,
) -> NodeStatus {
    let prev_running = ctx.state.nodes[idx].running_child;
    for (pos, &child) in children.iter().enumerate() {
        let cmd_start = ctx.commands.len();
        let status = eval_node(asset, ctx, child as usize, depth + 1);
        match status {
            NodeStatus::Failure => continue,
            NodeStatus::Success | NodeStatus::Running => {
                if let Some(prev) = prev_running
                    && prev != pos
                    && let Some(&prev_child) = children.get(prev)
                {
                    if subtree_has_active_move(asset, ctx.state, prev_child as usize, depth + 1) {
                        ctx.commands.insert(cmd_start, BtCommand::StopMove);
                    }
                    ctx.state.clear_subtree(asset, prev_child as usize, depth + 1);
                }
                ctx.state.nodes[idx].running_child = (status == NodeStatus::Running).then_some(pos);
                return status;
            }
        }
    }
    if let Some(prev) = prev_running
        && let Some(&prev_child) = children.get(prev)
    {
        if subtree_has_active_move(asset, ctx.state, prev_child as usize, depth + 1) {
            ctx.commands.push(BtCommand::StopMove);
        }
        ctx.state.clear_subtree(asset, prev_child as usize, depth + 1);
    }
    ctx.state.nodes[idx].running_child = None;
    NodeStatus::Failure
}

pub(super) fn eval_parallel(
    asset: &BehaviorTreeAsset,
    ctx: &mut BtContext<'_>,
    idx: usize,
    children: &[u32],
    success_policy: ParallelPolicy,
    failure_policy: ParallelPolicy,
    depth: usize,
) -> NodeStatus {
    if children.is_empty() {
        return NodeStatus::Success;
    }
    if ctx.state.nodes[idx].parallel_results.len() != children.len() {
        ctx.state.nodes[idx].parallel_results.clear();
        ctx.state.nodes[idx].parallel_results.resize(children.len(), None);
    }
    let (mut successes, mut failures, mut running) = (0usize, 0usize, 0usize);
    for (pos, &child) in children.iter().enumerate() {
        let status = match ctx.state.nodes[idx].parallel_results[pos] {
            Some(s @ (NodeStatus::Success | NodeStatus::Failure)) => {
                ctx.state.set_node_status(child as usize, s);
                s
            }
            None | Some(NodeStatus::Running) => {
                if ctx.steps >= MAX_BT_NODES {
                    return NodeStatus::Failure;
                }
                let s = eval_node(asset, ctx, child as usize, depth + 1);
                ctx.state.nodes[idx].parallel_results[pos] = Some(s);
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
    let result = if policy_met(failure_policy, failures, total) {
        Some(NodeStatus::Failure)
    } else if policy_met(success_policy, successes, total) {
        Some(NodeStatus::Success)
    } else if running == 0 {
        Some(NodeStatus::Failure)
    } else {
        None
    };
    if let Some(status) = result {
        for &child in children {
            ctx.state.clear_subtree(asset, child as usize, depth + 1);
        }
        ctx.state.nodes[idx].parallel_results.clear();
        status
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

pub(super) fn eval_random_selector(
    asset: &BehaviorTreeAsset,
    ctx: &mut BtContext<'_>,
    idx: usize,
    children: &[u32],
    depth: usize,
) -> NodeStatus {
    if children.is_empty() {
        return NodeStatus::Failure;
    }
    if ctx.state.nodes[idx].random_order.len() != children.len() {
        let len = children.len();
        ctx.state.nodes[idx].random_order.clear();
        ctx.state.nodes[idx].random_order.extend(0..len);
        for i in (1..len).rev() {
            let j = (ctx.state.next_u64() as usize) % (i + 1);
            ctx.state.nodes[idx].random_order.swap(i, j);
        }
        ctx.state.nodes[idx].random_cursor = 0;
    }

    let start = ctx.state.nodes[idx].random_cursor;
    for cursor in start..children.len() {
        let child_pos = ctx.state.nodes[idx].random_order[cursor];
        let child_idx = children[child_pos] as usize;
        match eval_node(asset, ctx, child_idx, depth + 1) {
            NodeStatus::Failure => continue,
            NodeStatus::Running => {
                ctx.state.nodes[idx].random_cursor = cursor;
                ctx.state.nodes[idx].running_child = Some(child_pos);
                return NodeStatus::Running;
            }
            NodeStatus::Success => {
                ctx.state.nodes[idx].random_order.clear();
                ctx.state.nodes[idx].random_cursor = 0;
                ctx.state.nodes[idx].running_child = None;
                return NodeStatus::Success;
            }
        }
    }
    ctx.state.nodes[idx].random_order.clear();
    ctx.state.nodes[idx].random_cursor = 0;
    ctx.state.nodes[idx].running_child = None;
    NodeStatus::Failure
}

pub(super) fn eval_repeater(
    asset: &BehaviorTreeAsset,
    ctx: &mut BtContext<'_>,
    idx: usize,
    child: Option<u32>,
    max_repeats: u32,
    depth: usize,
) -> NodeStatus {
    let Some(child) = child else {
        return NodeStatus::Success;
    };
    let status = eval_node(asset, ctx, child as usize, depth + 1);
    if status == NodeStatus::Running || max_repeats == 0 {
        return NodeStatus::Running;
    }
    let rt = &mut ctx.state.nodes[idx];
    rt.repeat_count += 1;
    if rt.repeat_count >= max_repeats {
        rt.repeat_count = 0;
        NodeStatus::Success
    } else {
        NodeStatus::Running
    }
}

pub(super) fn eval_cooldown(
    asset: &BehaviorTreeAsset,
    ctx: &mut BtContext<'_>,
    idx: usize,
    child: Option<u32>,
    duration_secs: f32,
    depth: usize,
) -> NodeStatus {
    let Some(child) = child else {
        return NodeStatus::Failure;
    };
    if !duration_secs.is_finite() || duration_secs < 0.0 {
        return NodeStatus::Failure;
    }
    if let Some(last) = ctx.state.nodes[idx].last_cooldown_time
        && ctx.elapsed >= last
        && ctx.elapsed - last < duration_secs
    {
        return NodeStatus::Failure;
    }
    let status = eval_node(asset, ctx, child as usize, depth + 1);
    if status != NodeStatus::Running {
        ctx.state.nodes[idx].last_cooldown_time = Some(ctx.elapsed);
    }
    status
}

pub(super) fn eval_timeout(
    asset: &BehaviorTreeAsset,
    ctx: &mut BtContext<'_>,
    idx: usize,
    child: Option<u32>,
    max_secs: f32,
    depth: usize,
) -> NodeStatus {
    let Some(child) = child else {
        return NodeStatus::Failure;
    };
    ctx.state.nodes[idx].timer += ctx.dt.max(0.0);
    if !max_secs.is_finite() || max_secs <= 0.0 || ctx.state.nodes[idx].timer >= max_secs {
        ctx.state.clear_subtree(asset, child as usize, depth + 1);
        ctx.state.nodes[idx].timer = 0.0;
        return NodeStatus::Failure;
    }
    let status = eval_node(asset, ctx, child as usize, depth + 1);
    if status != NodeStatus::Running {
        ctx.state.nodes[idx].timer = 0.0;
    }
    status
}

pub(super) fn eval_patrol(
    ctx: &mut BtContext<'_>,
    idx: usize,
    waypoints: &[[f32; 3]],
    stop_distance: f32,
    speed: f32,
    loop_patrol: bool,
) -> NodeStatus {
    if waypoints.is_empty() {
        return NodeStatus::Failure;
    }
    let rt = &mut ctx.state.nodes[idx];
    if rt.waypoint_index >= waypoints.len() {
        if loop_patrol {
            rt.waypoint_index = 0;
        } else {
            ctx.commands.push(BtCommand::StopMove);
            return NodeStatus::Success;
        }
    }
    let target = waypoints[rt.waypoint_index];
    if !target.iter().all(|c| c.is_finite()) {
        return NodeStatus::Failure;
    }
    if distance_xz(ctx.input.agent_position, target) <= stop_distance {
        rt.waypoint_index += 1;
        if rt.waypoint_index >= waypoints.len() {
            if loop_patrol {
                rt.waypoint_index = 0;
            }
            ctx.commands.push(BtCommand::StopMove);
            return NodeStatus::Success;
        }
        let next = waypoints[rt.waypoint_index];
        if !next.iter().all(|c| c.is_finite()) {
            return NodeStatus::Failure;
        }
        ctx.commands.push(BtCommand::MoveTo {
            target: next,
            stop_distance,
            speed,
        });
    } else {
        ctx.commands.push(BtCommand::MoveTo {
            target,
            stop_distance,
            speed,
        });
    }
    NodeStatus::Running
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
