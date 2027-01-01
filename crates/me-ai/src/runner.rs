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
    pub(super) visiting_marks: Vec<u32>,
    visit_epoch: u32,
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
            visiting_marks: Vec::new(),
            visit_epoch: 0,
            rng_state: DEFAULT_RNG_SEED,
        }
    }

    /// Create a runner state with an explicit deterministic PRNG seed.
    pub fn with_seed(seed: u64) -> Self {
        Self {
            rng_state: if seed == 0 { DEFAULT_RNG_SEED } else { seed },
            ..Self::new()
        }
    }

    /// Reset all runtime timers, repeat counters, patrol indices, cooldowns, and statuses.
    pub fn reset(&mut self) {
        self.nodes.clear();
        self.last_statuses.clear();
        self.prev_statuses.clear();
        self.visiting_marks.clear();
        self.visit_epoch = 0;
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
            self.visiting_marks.resize(len, 0);
        }
    }

    fn next_epoch(&mut self) -> u32 {
        self.visit_epoch = self.visit_epoch.wrapping_add(1);
        if self.visit_epoch == 0 {
            self.visiting_marks.fill(0);
            self.visit_epoch = 1;
        }
        self.visit_epoch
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

/// Shared mutable per-tick context passed through Behavior Tree evaluation.
pub(super) struct BtContext<'a> {
    pub(super) state: &'a mut BtRunnerState,
    pub(super) bb: &'a mut Blackboard,
    pub(super) input: &'a BtTickInput,
    pub(super) dt: f32,
    pub(super) elapsed: f32,
    pub(super) epoch: u32,
    pub(super) steps: usize,
    pub(super) commands: Vec<BtCommand>,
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
        if asset.nodes.is_empty() || (asset.root as usize) >= asset.nodes.len() {
            return BtTickOutput {
                status: NodeStatus::Failure,
                commands: Vec::new(),
            };
        }

        state.ensure_len(asset.nodes.len());
        std::mem::swap(&mut state.prev_statuses, &mut state.last_statuses);
        state.last_statuses.fill(None);
        let epoch = state.next_epoch();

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

        let mut ctx = BtContext {
            state,
            bb: blackboard,
            input,
            dt,
            elapsed,
            epoch,
            steps: 0,
            commands: Vec::new(),
        };
        let status = eval_node(asset, &mut ctx, asset.root as usize, 0);

        BtTickOutput {
            status,
            commands: ctx.commands,
        }
    }
}

pub(super) fn eval_node(
    asset: &BehaviorTreeAsset,
    ctx: &mut BtContext<'_>,
    idx: usize,
    depth: usize,
) -> NodeStatus {
    if depth > MAX_BT_DEPTH
        || idx >= asset.nodes.len()
        || ctx.state.visiting_marks[idx] == ctx.epoch
        || ctx.steps >= MAX_BT_NODES
    {
        return NodeStatus::Failure;
    }
    ctx.steps += 1;
    ctx.state.visiting_marks[idx] = ctx.epoch;
    let node = &asset.nodes[idx];

    let status = match &node.kind {
        BtNodeKind::Sequence => eval_sequence(asset, ctx, idx, &node.children, depth),
        BtNodeKind::Selector => eval_selector(asset, ctx, idx, &node.children, depth),
        BtNodeKind::Parallel {
            success_policy,
            failure_policy,
        } => eval_parallel(asset, ctx, idx, &node.children, *success_policy, *failure_policy, depth),
        BtNodeKind::RandomSelector => eval_random_selector(asset, ctx, idx, &node.children, depth),
        BtNodeKind::Inverter => match node.children.first() {
            Some(&child) => match eval_node(asset, ctx, child as usize, depth + 1) {
                NodeStatus::Success => NodeStatus::Failure,
                NodeStatus::Failure => NodeStatus::Success,
                NodeStatus::Running => NodeStatus::Running,
            },
            None => NodeStatus::Failure,
        },
        BtNodeKind::Repeater { max_repeats } => eval_repeater(asset, ctx, idx, node.children.first().copied(), *max_repeats, depth),
        BtNodeKind::Cooldown { duration_secs } => eval_cooldown(asset, ctx, idx, node.children.first().copied(), *duration_secs, depth),
        BtNodeKind::Timeout { max_secs } => eval_timeout(asset, ctx, idx, node.children.first().copied(), *max_secs, depth),
        BtNodeKind::ForceSuccess => match node.children.first() {
            Some(&child) => match eval_node(asset, ctx, child as usize, depth + 1) {
                NodeStatus::Running => NodeStatus::Running,
                NodeStatus::Success | NodeStatus::Failure => NodeStatus::Success,
            },
            None => NodeStatus::Success,
        },
        BtNodeKind::ForceFailure => match node.children.first() {
            Some(&child) => match eval_node(asset, ctx, child as usize, depth + 1) {
                NodeStatus::Running => NodeStatus::Running,
                NodeStatus::Success | NodeStatus::Failure => NodeStatus::Failure,
            },
            None => NodeStatus::Failure,
        },
        BtNodeKind::CheckBlackboard { key, op, value } => {
            if ctx.bb.get(key).is_some_and(|v| v.compare(*op, value)) {
                NodeStatus::Success
            } else {
                NodeStatus::Failure
            }
        }
        BtNodeKind::HasBlackboardKey { key } => {
            if ctx.bb.contains(key) {
                NodeStatus::Success
            } else {
                NodeStatus::Failure
            }
        }
        BtNodeKind::HasPerceivedTarget { min_awareness } => {
            let detected = if let Some(target) = &ctx.input.perceived_target {
                target.awareness >= *min_awareness
            } else {
                ctx.bb.get_bool(BB_HAS_TARGET).unwrap_or(false)
                    && ctx.bb.get_float(BB_AWARENESS).unwrap_or(0.0) >= *min_awareness
            };
            if detected {
                NodeStatus::Success
            } else {
                NodeStatus::Failure
            }
        }
        BtNodeKind::TargetInRange { key, max_distance } => {
            if let Some(target) = ctx.bb.get_vec3(key) {
                if distance_3d(ctx.input.agent_position, target) <= *max_distance {
                    NodeStatus::Success
                } else {
                    NodeStatus::Failure
                }
            } else {
                NodeStatus::Failure
            }
        }
        BtNodeKind::Wait { duration_secs } => {
            let rt = &mut ctx.state.nodes[idx];
            rt.timer += ctx.dt;
            if rt.timer >= *duration_secs {
                rt.timer = 0.0;
                NodeStatus::Success
            } else {
                NodeStatus::Running
            }
        }
        BtNodeKind::SetBlackboard { key, value } => {
            ctx.bb.set(key.clone(), value.clone());
            NodeStatus::Success
        }
        BtNodeKind::ClearBlackboard { key } => {
            ctx.bb.remove(key);
            NodeStatus::Success
        }
        BtNodeKind::MoveToTarget {
            target_key,
            stop_distance,
            speed,
        } => {
            if let Some(target) = ctx.bb.get_vec3(target_key) {
                if distance_xz(ctx.input.agent_position, target) <= *stop_distance {
                    ctx.commands.push(BtCommand::StopMove);
                    NodeStatus::Success
                } else {
                    ctx.commands.push(BtCommand::MoveTo {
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
        } => eval_patrol(ctx, idx, waypoints, *stop_distance, *speed, *loop_patrol),
        BtNodeKind::FaceTarget {
            target_key,
            turn_speed_deg,
        } => {
            if let Some(target) = ctx.bb.get_vec3(target_key) {
                let dx = target[0] - ctx.input.agent_position[0];
                let dy = target[1] - ctx.input.agent_position[1];
                let dz = target[2] - ctx.input.agent_position[2];
                let len_sq = dx * dx + dy * dy + dz * dz;
                if len_sq > 1e-8 && len_sq.is_finite() {
                    let inv = len_sq.sqrt().recip();
                    ctx.commands.push(BtCommand::FaceDirection {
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
            ctx.commands.push(BtCommand::EmitAction {
                name: action_name.clone(),
                payload: payload.clone(),
            });
            NodeStatus::Success
        }
    };

    ctx.state.visiting_marks[idx] = 0;
    ctx.state.last_statuses[idx] = Some(status);
    status
}
