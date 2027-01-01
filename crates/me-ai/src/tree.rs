//! Flat, `rkyv`-friendly Behavior Tree asset schema, validation, RON I/O, and presets.

use crate::blackboard::{BlackboardEntry, BtCompareOp, BlackboardValue};
use crate::perception::{BB_LAST_NOISE_POS, BB_TARGET_POS};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const BEHAVIOR_TREE_SCHEMA_VERSION: u32 = 1;
pub const MAX_BT_NODES: usize = 512;
pub const MAX_BT_DEPTH: usize = 32;

/// Execution result returned by a Behavior Tree node tick.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub enum NodeStatus {
    Success,
    Failure,
    Running,
}

/// Completion policy for [`BtNodeKind::Parallel`].
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub enum ParallelPolicy {
    RequireOne,
    RequireAll,
}

/// Behavior Tree node semantics (flat array indexed, zero recursion for `rkyv`).
#[derive(
    Clone,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub enum BtNodeKind {
    // Composites
    Sequence,
    Selector,
    Parallel {
        success_policy: ParallelPolicy,
        failure_policy: ParallelPolicy,
    },
    RandomSelector,

    // Decorators
    Inverter,
    Repeater {
        max_repeats: u32,
    },
    Cooldown {
        duration_secs: f32,
    },
    Timeout {
        max_secs: f32,
    },
    ForceSuccess,
    ForceFailure,

    // Conditions
    CheckBlackboard {
        key: String,
        op: BtCompareOp,
        value: BlackboardValue,
    },
    HasBlackboardKey {
        key: String,
    },
    HasPerceivedTarget {
        min_awareness: f32,
    },
    TargetInRange {
        key: String,
        max_distance: f32,
    },

    // Actions
    Wait {
        duration_secs: f32,
    },
    SetBlackboard {
        key: String,
        value: BlackboardValue,
    },
    ClearBlackboard {
        key: String,
    },
    MoveToTarget {
        target_key: String,
        stop_distance: f32,
        speed: f32,
    },
    PatrolWaypoints {
        waypoints: Vec<[f32; 3]>,
        stop_distance: f32,
        speed: f32,
        loop_patrol: bool,
    },
    FaceTarget {
        target_key: String,
        turn_speed_deg: f32,
    },
    EmitAction {
        action_name: String,
        payload: String,
    },
}

/// Single node entry in a flat [`BehaviorTreeAsset`].
#[derive(
    Clone,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub struct BtNode {
    pub id: u32,
    pub name: String,
    pub kind: BtNodeKind,
    #[serde(default)]
    pub children: Vec<u32>,
}

/// Complete serializable Behavior Tree asset (`.mbt.ron`).
#[derive(
    Clone,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub struct BehaviorTreeAsset {
    pub schema_version: u32,
    pub name: String,
    pub root: u32,
    pub nodes: Vec<BtNode>,
    #[serde(default)]
    pub default_blackboard: Vec<BlackboardEntry>,
}

/// Validation and serialization errors for [`BehaviorTreeAsset`].
#[derive(Debug, Error)]
pub enum BehaviorTreeError {
    #[error("unsupported behavior tree schema version {0} (expected {BEHAVIOR_TREE_SCHEMA_VERSION})")]
    UnsupportedSchemaVersion(u32),
    #[error("behavior tree has no nodes")]
    EmptyTree,
    #[error("behavior tree has {count} nodes, exceeding maximum {max}")]
    TooManyNodes { count: usize, max: usize },
    #[error("invalid root node index {root} (node count: {node_count})")]
    InvalidRoot { root: u32, node_count: usize },
    #[error("node {parent} references invalid child index {child} (node count: {node_count})")]
    InvalidChild {
        parent: usize,
        child: u32,
        node_count: usize,
    },
    #[error("node {0} is shared by multiple parents (behavior tree must be a strict tree)")]
    SharedChild(usize),
    #[error("cycle detected involving node {0}")]
    CycleDetected(usize),
    #[error("behavior tree depth exceeded {max} at node {node}")]
    DepthExceeded { node: usize, max: usize },
    #[error("node {node} has invalid numeric parameter '{param}': {value}")]
    InvalidParameter {
        node: usize,
        param: &'static str,
        value: f32,
    },
    #[error("default blackboard entry '{key}' has non-finite numeric value")]
    InvalidBlackboardValue { key: String },
    #[cfg(feature = "ron-format")]
    #[error("RON parse error: {0}")]
    RonParse(String),
    #[cfg(feature = "ron-format")]
    #[error("RON serialize error: {0}")]
    RonSerialize(String),
}

impl BehaviorTreeAsset {
    /// Validate schema version, bounds, node references, acyclicity, depth, and numeric params.
    pub fn validate(&self) -> Result<(), BehaviorTreeError> {
        if self.schema_version != BEHAVIOR_TREE_SCHEMA_VERSION {
            return Err(BehaviorTreeError::UnsupportedSchemaVersion(self.schema_version));
        }
        if self.nodes.is_empty() {
            return Err(BehaviorTreeError::EmptyTree);
        }
        if self.nodes.len() > MAX_BT_NODES {
            return Err(BehaviorTreeError::TooManyNodes {
                count: self.nodes.len(),
                max: MAX_BT_NODES,
            });
        }
        let node_count = self.nodes.len();
        let root_idx = self.root as usize;
        if root_idx >= node_count {
            return Err(BehaviorTreeError::InvalidRoot {
                root: self.root,
                node_count,
            });
        }

        for (idx, node) in self.nodes.iter().enumerate() {
            for &child in &node.children {
                if (child as usize) >= node_count {
                    return Err(BehaviorTreeError::InvalidChild {
                        parent: idx,
                        child,
                        node_count,
                    });
                }
            }
            validate_node_params(idx, &node.kind)?;
        }

        for entry in &self.default_blackboard {
            if !entry.value.is_finite() {
                return Err(BehaviorTreeError::InvalidBlackboardValue {
                    key: entry.key.clone(),
                });
            }
        }

        // Acyclic DFS checking active stack for cycles and bounding depth.
        let mut color = vec![0u8; node_count]; // 0 = unvisited, 1 = visiting, 2 = done
        validate_dfs(&self.nodes, root_idx, 0, &mut color)?;
        Ok(())
    }

    #[cfg(feature = "ron-format")]
    pub fn from_ron_bytes(bytes: &[u8]) -> Result<Self, BehaviorTreeError> {
        let text = std::str::from_utf8(bytes)
            .map_err(|e| BehaviorTreeError::RonParse(e.to_string()))?;
        let text = text.trim_start_matches('\u{feff}');
        let asset: Self = ron::from_str(text)
            .map_err(|e| BehaviorTreeError::RonParse(e.to_string()))?;
        asset.validate()?;
        Ok(asset)
    }

    #[cfg(feature = "ron-format")]
    pub fn to_ron_string(&self) -> Result<String, BehaviorTreeError> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(|e| BehaviorTreeError::RonSerialize(e.to_string()))
    }

    /// Preset: Patrol a 4-point square, or chase and engage any perceived target.
    pub fn patrol_and_chase_preset() -> Self {
        Self {
            schema_version: BEHAVIOR_TREE_SCHEMA_VERSION,
            name: "Patrol and Chase".into(),
            root: 0,
            nodes: vec![
                node(0, "Root Selector", BtNodeKind::Selector, vec![1, 6]),
                node(1, "Chase Sequence", BtNodeKind::Sequence, vec![2, 3, 4, 5]),
                node(2, "Has Perceived Target", BtNodeKind::HasPerceivedTarget { min_awareness: 0.25 }, vec![]),
                node(
                    3,
                    "Move To Target",
                    BtNodeKind::MoveToTarget {
                        target_key: BB_TARGET_POS.into(),
                        stop_distance: 1.5,
                        speed: 4.5,
                    },
                    vec![],
                ),
                node(
                    4,
                    "Face Target",
                    BtNodeKind::FaceTarget {
                        target_key: BB_TARGET_POS.into(),
                        turn_speed_deg: 360.0,
                    },
                    vec![],
                ),
                node(
                    5,
                    "Engage Target",
                    BtNodeKind::EmitAction {
                        action_name: "engage".into(),
                        payload: "target".into(),
                    },
                    vec![],
                ),
                node(6, "Patrol Loop", BtNodeKind::Sequence, vec![7, 8]),
                node(
                    7,
                    "Patrol Square",
                    BtNodeKind::PatrolWaypoints {
                        waypoints: vec![
                            [0.0, 0.0, 0.0],
                            [6.0, 0.0, 0.0],
                            [6.0, 0.0, 6.0],
                            [0.0, 0.0, 6.0],
                        ],
                        stop_distance: 0.5,
                        speed: 2.2,
                        loop_patrol: true,
                    },
                    vec![],
                ),
                node(8, "Pause At Waypoint", BtNodeKind::Wait { duration_secs: 1.0 }, vec![]),
            ],
            default_blackboard: vec![],
        }
    }

    /// Preset: Chase visible target, investigate last heard noise, or return to guard post.
    pub fn guard_alert_preset() -> Self {
        Self {
            schema_version: BEHAVIOR_TREE_SCHEMA_VERSION,
            name: "Guard Alert".into(),
            root: 0,
            nodes: vec![
                node(0, "Root Selector", BtNodeKind::Selector, vec![1, 6, 10]),
                node(1, "Chase Target", BtNodeKind::Sequence, vec![2, 3, 4, 5]),
                node(2, "Target Spotted", BtNodeKind::HasPerceivedTarget { min_awareness: 0.25 }, vec![]),
                node(
                    3,
                    "Sprint To Target",
                    BtNodeKind::MoveToTarget {
                        target_key: BB_TARGET_POS.into(),
                        stop_distance: 1.5,
                        speed: 5.0,
                    },
                    vec![],
                ),
                node(
                    4,
                    "Face Target",
                    BtNodeKind::FaceTarget {
                        target_key: BB_TARGET_POS.into(),
                        turn_speed_deg: 360.0,
                    },
                    vec![],
                ),
                node(
                    5,
                    "Attack Target",
                    BtNodeKind::EmitAction {
                        action_name: "engage".into(),
                        payload: "target".into(),
                    },
                    vec![],
                ),
                node(6, "Investigate Noise", BtNodeKind::Sequence, vec![7, 8, 9]),
                node(7, "Has Noise Pos", BtNodeKind::HasBlackboardKey { key: BB_LAST_NOISE_POS.into() }, vec![]),
                node(
                    8,
                    "Move To Noise",
                    BtNodeKind::MoveToTarget {
                        target_key: BB_LAST_NOISE_POS.into(),
                        stop_distance: 1.0,
                        speed: 3.0,
                    },
                    vec![],
                ),
                node(9, "Clear Noise Pos", BtNodeKind::ClearBlackboard { key: BB_LAST_NOISE_POS.into() }, vec![]),
                node(10, "Return And Watch", BtNodeKind::Sequence, vec![11, 12]),
                node(
                    11,
                    "Return To Post",
                    BtNodeKind::MoveToTarget {
                        target_key: "ai.post_pos".into(),
                        stop_distance: 0.5,
                        speed: 2.0,
                    },
                    vec![],
                ),
                node(12, "Stand Guard", BtNodeKind::Wait { duration_secs: 2.0 }, vec![]),
            ],
            default_blackboard: vec![BlackboardEntry {
                key: "ai.post_pos".into(),
                value: BlackboardValue::Vec3([0.0, 0.0, 0.0]),
            }],
        }
    }
}

fn node(id: u32, name: &str, kind: BtNodeKind, children: Vec<u32>) -> BtNode {
    BtNode {
        id,
        name: name.into(),
        kind,
        children,
    }
}

fn check_finite_non_neg(
    node: usize,
    param: &'static str,
    value: f32,
) -> Result<(), BehaviorTreeError> {
    if !value.is_finite() || value < 0.0 {
        return Err(BehaviorTreeError::InvalidParameter { node, param, value });
    }
    Ok(())
}

fn validate_node_params(idx: usize, kind: &BtNodeKind) -> Result<(), BehaviorTreeError> {
    match kind {
        BtNodeKind::Cooldown { duration_secs } | BtNodeKind::Wait { duration_secs } => {
            check_finite_non_neg(idx, "duration_secs", *duration_secs)
        }
        BtNodeKind::Timeout { max_secs } => check_finite_non_neg(idx, "max_secs", *max_secs),
        BtNodeKind::HasPerceivedTarget { min_awareness } => {
            check_finite_non_neg(idx, "min_awareness", *min_awareness)
        }
        BtNodeKind::TargetInRange { max_distance, .. } => {
            check_finite_non_neg(idx, "max_distance", *max_distance)
        }
        BtNodeKind::MoveToTarget {
            stop_distance,
            speed,
            ..
        } => {
            check_finite_non_neg(idx, "stop_distance", *stop_distance)?;
            check_finite_non_neg(idx, "speed", *speed)
        }
        BtNodeKind::PatrolWaypoints {
            waypoints,
            stop_distance,
            speed,
            ..
        } => {
            check_finite_non_neg(idx, "stop_distance", *stop_distance)?;
            check_finite_non_neg(idx, "speed", *speed)?;
            for wp in waypoints {
                for &c in wp {
                    if !c.is_finite() {
                        return Err(BehaviorTreeError::InvalidParameter {
                            node: idx,
                            param: "waypoints",
                            value: c,
                        });
                    }
                }
            }
            Ok(())
        }
        BtNodeKind::FaceTarget { turn_speed_deg, .. } => {
            check_finite_non_neg(idx, "turn_speed_deg", *turn_speed_deg)
        }
        BtNodeKind::CheckBlackboard { value, .. } | BtNodeKind::SetBlackboard { value, .. } => {
            if !value.is_finite() {
                return Err(BehaviorTreeError::InvalidParameter {
                    node: idx,
                    param: "value",
                    value: f32::NAN,
                });
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn validate_dfs(
    nodes: &[BtNode],
    idx: usize,
    depth: usize,
    color: &mut [u8],
) -> Result<(), BehaviorTreeError> {
    if depth > MAX_BT_DEPTH {
        return Err(BehaviorTreeError::DepthExceeded {
            node: idx,
            max: MAX_BT_DEPTH,
        });
    }
    if color[idx] == 1 {
        return Err(BehaviorTreeError::CycleDetected(idx));
    }
    if color[idx] == 2 {
        return Err(BehaviorTreeError::SharedChild(idx));
    }
    color[idx] = 1;
    for &child in &nodes[idx].children {
        validate_dfs(nodes, child as usize, depth + 1, color)?;
    }
    color[idx] = 2;
    Ok(())
}
