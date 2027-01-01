//! Stateless Behavior Tree evaluator operating on [`BtRunnerState`] and [`Blackboard`].

mod eval;

use crate::blackboard::Blackboard;
use crate::perception::{BB_AWARENESS, BB_HAS_TARGET, PerceivedRecord};
use crate::tree::{BehaviorTreeAsset, BtNodeKind, MAX_BT_DEPTH, MAX_BT_NODES, NodeStatus};
use eval::{
    distance_3d, distance_xz, eval_cooldown, eval_parallel, eval_patrol, eval_random_selector,
    eval_repeater, eval_selector, eval_sequence, eval_timeout,
};

const DEFAULT_RNG_SEED: u64 = 0x9E37_79B9_7F4A_7C15;

/// Per-tick environmental inputs supplied to [`BtRunner::tick`].
#[derive(Clone, Debug, PartialEq)]
pub struct BtTickInput {
    pub dt: f32,
    pub elapsed_time: f32,
    pub agent_position: [f32; 3],
    pub agent_forward: [f32; 3],
    pub perceived_target: Option<PerceivedRecord>,
}

/// Side-effect command emitted by Behavior Tree action nodes.
#[derive(Clone, Debug, PartialEq)]
pub enum BtCommand {
    MoveTo {
        target: [f32; 3],
        stop_distance: f32,
        speed: f32,
    },
    StopMove,
    FaceDirection {
        direction: [f32; 3],
        turn_speed_deg: f32,
    },
    EmitAction {
        name: String,
        payload: String,
    },
}

/// Result of a single Behavior Tree tick.
#[derive(Clone, Debug, PartialEq)]
pub struct BtTickOutput {
    pub status: NodeStatus,
    pub commands: Vec<BtCommand>,
}

/// Runtime memory for a single node slot inside [`BtRunnerState`].
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct NodeRuntime {
    pub(super) running_child: Option<usize>,
    pub(super) timer: f32,
    pub(super) repeat_count: u32,
    pub(super) last_cooldown_time: Option<f32>,
    pub(super) waypoint_index: usize,
    pub(super) random_order: Vec<usize>,
    pub(super) random_cursor: usize,
    pub(super) parallel_results: Vec<Option<NodeStatus>>,
}

impl NodeRuntime {
    /// Clear active execution state while preserving persistent cooldown/patrol progress.
    pub(super) fn clear_active(&mut self) {
        self.running_child = None;
        self.timer = 0.0;
        self.repeat_count = 0;
        self.random_order.clear();
        self.random_cursor = 0;
        self.parallel_results.clear();
    }
}

/// Mutable execution state for a single agent's Behavior Tree instance.
#[derive(Clone, Debug)]
pub struct BtRunnerState {
    pub(super) nodes: Vec<NodeRuntime>,
    last_statuses: Vec<Option<NodeStatus>>,
    pub(super) prev_statuses: Vec<Option<NodeStatus>>,
    rng_state: u64,
}

impl Default for BtRunnerState {
    fn default() -> Self {
        Self::new()
    }
}

impl BtRunnerState {
    pub fn new() -> Self {
        Self {
            nodes: Vec::new(),
            last_statuses: Vec::new(),
            prev_statuses: Vec::new(),
            rng_state: DEFAULT_RNG_SEED,
        }
    }

    /// Create a runner state with an explicit deterministic PRNG seed.
    pub fn with_seed(seed: u64) -> Self {
        Self {
            nodes: Vec::new(),
            last_statuses: Vec::new(),
            prev_statuses: Vec::new(),
            rng_state: if seed == 0 { DEFAULT_RNG_SEED } else { seed },
        }
    }

    /// Reset all runtime timers, repeat counters, patrol indices, cooldowns, and statuses.
    pub fn reset(&mut self) {
        self.nodes.clear();
        self.last_statuses.clear();
        self.prev_statuses.clear();
    }

    /// Return the last tick status recorded for node index `idx` (for Editor debugging).
    pub fn node_status(&self, idx: usize) -> Option<NodeStatus> {
        self.last_statuses.get(idx).copied().flatten()
    }

    /// Snapshot of all per-node statuses from the most recent tick.
    pub fn last_statuses(&self) -> &[Option<NodeStatus>] {
        &self.last_statuses
    }

    fn ensure_len(&mut self, len: usize) {
        if self.nodes.len() != len {
            self.nodes.resize_with(len, NodeRuntime::default);
            self.last_statuses.resize(len, None);
            self.prev_statuses.resize(len, None);
        }
    }

    pub(super) fn next_u64(&mut self) -> u64 {
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub(super) fn clear_subtree(&mut self, asset: &BehaviorTreeAsset, idx: usize, depth: usize) {
        if depth > MAX_BT_DEPTH || idx >= asset.nodes.len() {
            return;
        }
        self.nodes[idx].clear_active();
        if let Some(prev) = self.prev_statuses.get_mut(idx) {
            *prev = None;
        }
        for &child in &asset.nodes[idx].children {
            self.clear_subtree(asset, child as usize, depth + 1);
        }
    }

    pub(super) fn set_node_status(&mut self, idx: usize, status: NodeStatus) {
        if let Some(slot) = self.last_statuses.get_mut(idx) {
            *slot = Some(status);
        }
    }
}

/// Stateless Behavior Tree tick evaluator.
pub struct BtRunner;

impl BtRunner {
    /// Tick `asset` once from its root node, updating `state` and `blackboard`.
    ///
    /// Invalid node indices, cycles, or depth overflow safely return [`NodeStatus::Failure`].
    pub fn tick(
        asset: &BehaviorTreeAsset,
        state: &mut BtRunnerState,
        blackboard: &mut Blackboard,
        input: &BtTickInput,
    ) -> BtTickOutput {
        let mut commands = Vec::new();
        if asset.nodes.is_empty() || (asset.root as usize) >= asset.nodes.len() {
            return BtTickOutput {
                status: NodeStatus::Failure,
                commands,
            };
        }

        state.ensure_len(asset.nodes.len());
        std::mem::swap(&mut state.prev_statuses, &mut state.last_statuses);
        state.last_statuses.fill(None);

        let dt = if input.dt.is_finite() && input.dt > 0.0 {
            input.dt
        } else {
            0.0
        };
        let elapsed = if input.elapsed_time.is_finite() {
            input.elapsed_time
        } else {
            0.0
        };

        let mut visiting = vec![false; asset.nodes.len()];
        let mut steps = 0usize;
        let status = eval_node(
            asset,
            asset.root as usize,
            state,
            blackboard,
            input,
            dt,
            elapsed,
            0,
            &mut visiting,
            &mut steps,
            &mut commands,
        );

        BtTickOutput { status, commands }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn eval_node(
    asset: &BehaviorTreeAsset,
    idx: usize,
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
    if depth > MAX_BT_DEPTH || idx >= asset.nodes.len() || visiting[idx] || *steps >= MAX_BT_NODES {
        return NodeStatus::Failure;
    }
    *steps += 1;

    visiting[idx] = true;
    let node = &asset.nodes[idx];

    let status = match &node.kind {
        BtNodeKind::Sequence => eval_sequence(asset, idx, &node.children, state, bb, input, dt, elapsed, depth, visiting, steps, commands),
        BtNodeKind::Selector => eval_selector(asset, idx, &node.children, state, bb, input, dt, elapsed, depth, visiting, steps, commands),
        BtNodeKind::Parallel {
            success_policy,
            failure_policy,
        } => eval_parallel(
            asset,
            idx,
            &node.children,
            *success_policy,
            *failure_policy,
            state,
            bb,
            input,
            dt,
            elapsed,
            depth,
            visiting,
            steps,
            commands,
        ),
        BtNodeKind::RandomSelector => eval_random_selector(asset, idx, &node.children, state, bb, input, dt, elapsed, depth, visiting, steps, commands),
        BtNodeKind::Inverter => match node.children.first() {
            Some(&child) => match eval_node(asset, child as usize, state, bb, input, dt, elapsed, depth + 1, visiting, steps, commands) {
                NodeStatus::Success => NodeStatus::Failure,
                NodeStatus::Failure => NodeStatus::Success,
                NodeStatus::Running => NodeStatus::Running,
            },
            None => NodeStatus::Failure,
        },
        BtNodeKind::Repeater { max_repeats } => eval_repeater(asset, idx, node.children.first().copied(), *max_repeats, state, bb, input, dt, elapsed, depth, visiting, steps, commands),
        BtNodeKind::Cooldown { duration_secs } => eval_cooldown(asset, idx, node.children.first().copied(), *duration_secs, state, bb, input, dt, elapsed, depth, visiting, steps, commands),
        BtNodeKind::Timeout { max_secs } => eval_timeout(asset, idx, node.children.first().copied(), *max_secs, state, bb, input, dt, elapsed, depth, visiting, steps, commands),
        BtNodeKind::ForceSuccess => match node.children.first() {
            Some(&child) => match eval_node(asset, child as usize, state, bb, input, dt, elapsed, depth + 1, visiting, steps, commands) {
                NodeStatus::Running => NodeStatus::Running,
                NodeStatus::Success | NodeStatus::Failure => NodeStatus::Success,
            },
            None => NodeStatus::Success,
        },
        BtNodeKind::ForceFailure => match node.children.first() {
            Some(&child) => match eval_node(asset, child as usize, state, bb, input, dt, elapsed, depth + 1, visiting, steps, commands) {
                NodeStatus::Running => NodeStatus::Running,
                NodeStatus::Success | NodeStatus::Failure => NodeStatus::Failure,
            },
            None => NodeStatus::Failure,
        },
        BtNodeKind::CheckBlackboard { key, op, value } => {
            if bb.get(key).is_some_and(|v| v.compare(*op, value)) {
                NodeStatus::Success
            } else {
                NodeStatus::Failure
            }
        }
        BtNodeKind::HasBlackboardKey { key } => {
            if bb.contains(key) {
                NodeStatus::Success
            } else {
                NodeStatus::Failure
            }
        }
        BtNodeKind::HasPerceivedTarget { min_awareness } => {
            let detected = if let Some(target) = &input.perceived_target {
                target.awareness >= *min_awareness
            } else {
                bb.get_bool(BB_HAS_TARGET).unwrap_or(false)
                    && bb.get_float(BB_AWARENESS).unwrap_or(0.0) >= *min_awareness
            };
            if detected {
                NodeStatus::Success
            } else {
                NodeStatus::Failure
            }
        }
        BtNodeKind::TargetInRange { key, max_distance } => {
            if let Some(target) = bb.get_vec3(key) {
                if distance_3d(input.agent_position, target) <= *max_distance {
                    NodeStatus::Success
                } else {
                    NodeStatus::Failure
                }
            } else {
                NodeStatus::Failure
            }
        }
        BtNodeKind::Wait { duration_secs } => {
            let rt = &mut state.nodes[idx];
            rt.timer += dt;
            if rt.timer >= *duration_secs {
                rt.timer = 0.0;
                NodeStatus::Success
            } else {
                NodeStatus::Running
            }
        }
        BtNodeKind::SetBlackboard { key, value } => {
            bb.set(key.clone(), value.clone());
            NodeStatus::Success
        }
        BtNodeKind::ClearBlackboard { key } => {
            bb.remove(key);
            NodeStatus::Success
        }
        BtNodeKind::MoveToTarget {
            target_key,
            stop_distance,
            speed,
        } => {
            if let Some(target) = bb.get_vec3(target_key) {
                if distance_xz(input.agent_position, target) <= *stop_distance {
                    commands.push(BtCommand::StopMove);
                    NodeStatus::Success
                } else {
                    commands.push(BtCommand::MoveTo {
                        target,
                        stop_distance: *stop_distance,
                        speed: *speed,
                    });
                    NodeStatus::Running
                }
            } else {
                NodeStatus::Failure
            }
        }
        BtNodeKind::PatrolWaypoints {
            waypoints,
            stop_distance,
            speed,
            loop_patrol,
        } => eval_patrol(idx, waypoints, *stop_distance, *speed, *loop_patrol, state, input, commands),
        BtNodeKind::FaceTarget {
            target_key,
            turn_speed_deg,
        } => {
            if let Some(target) = bb.get_vec3(target_key) {
                let dx = target[0] - input.agent_position[0];
                let dy = target[1] - input.agent_position[1];
                let dz = target[2] - input.agent_position[2];
                let len_sq = dx * dx + dy * dy + dz * dz;
                if len_sq > 1e-8 && len_sq.is_finite() {
                    let inv = len_sq.sqrt().recip();
                    commands.push(BtCommand::FaceDirection {
                        direction: [dx * inv, dy * inv, dz * inv],
                        turn_speed_deg: *turn_speed_deg,
                    });
                    NodeStatus::Success
                } else {
                    NodeStatus::Failure
                }
            } else {
                NodeStatus::Failure
            }
        }
        BtNodeKind::EmitAction {
            action_name,
            payload,
        } => {
            commands.push(BtCommand::EmitAction {
                name: action_name.clone(),
                payload: payload.clone(),
            });
            NodeStatus::Success
        }
    };

    visiting[idx] = false;
    state.last_statuses[idx] = Some(status);
    status
}
