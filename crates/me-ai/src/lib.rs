//! Pure-Rust Behavior Tree, Blackboard, and AI Perception engine.

pub mod blackboard;
pub mod perception;
pub mod runner;
pub mod tree;

pub use blackboard::{BLACKBOARD_EPSILON, Blackboard, BlackboardEntry, BlackboardValue, BtCompareOp};
pub use perception::{
    AiPerceptionState, AiSenseConfig, BB_AWARENESS, BB_HAS_TARGET, BB_LAST_NOISE_POS,
    BB_TARGET_ENTITY, BB_TARGET_POS, BB_TARGET_VISIBLE, MAX_PERCEIVED_RECORDS, NoiseEvent,
    PerceivedRecord, StimulusCandidate, StimulusKind, step_perception,
    sync_perception_to_blackboard,
};
pub use runner::{BtCommand, BtRunner, BtRunnerState, BtTickInput, BtTickOutput};
pub use tree::{
    BEHAVIOR_TREE_SCHEMA_VERSION, BehaviorTreeAsset, BehaviorTreeError, BtNode, BtNodeKind,
    MAX_BT_DEPTH, MAX_BT_NODES, NodeStatus, ParallelPolicy,
};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_review;
