//! Typed Blackboard storage and comparison primitives for Behavior Trees.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Default tolerance used for floating-point and vector blackboard comparisons.
pub const BLACKBOARD_EPSILON: f32 = 1e-4;

/// Strongly typed value stored inside a [`Blackboard`].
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
pub enum BlackboardValue {
    Bool(bool),
    Int(i64),
    Float(f32),
    Vec3([f32; 3]),
    String(String),
    EntityId(u64),
}

/// Serializable key/value entry for default blackboards and snapshots.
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
pub struct BlackboardEntry {
    pub key: String,
    pub value: BlackboardValue,
}

/// Comparison operator used by [`crate::BtNodeKind::CheckBlackboard`].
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
pub enum BtCompareOp {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

impl BlackboardValue {
    /// Returns `true` if all floating-point components in this value are finite.
    pub fn is_finite(&self) -> bool {
        match self {
            Self::Float(v) => v.is_finite(),
            Self::Vec3(v) => v.iter().all(|c| c.is_finite()),
            Self::Bool(_) | Self::Int(_) | Self::String(_) | Self::EntityId(_) => true,
        }
    }

    /// Compare two blackboard values using `op`.
    ///
    /// - `Int` and `Float` cross-compare cleanly as `f64` with finite checks.
    /// - `Int` vs `Int` uses exact integer comparison.
    /// - `Float` and `Vec3` use [`BLACKBOARD_EPSILON`] for equality checks.
    /// - `Bool`, `String`, and `EntityId` support exact `Equal` / `NotEqual`.
    /// - Mismatched or unsupported comparisons return `false`.
    pub fn compare(&self, op: BtCompareOp, rhs: &BlackboardValue) -> bool {
        match (self, rhs) {
            (Self::Int(a), Self::Int(b)) => match op {
                BtCompareOp::Equal => a == b,
                BtCompareOp::NotEqual => a != b,
                BtCompareOp::Less => a < b,
                BtCompareOp::LessOrEqual => a <= b,
                BtCompareOp::Greater => a > b,
                BtCompareOp::GreaterOrEqual => a >= b,
            },
            (Self::Float(a), Self::Float(b)) => compare_f64(*a as f64, *b as f64, op),
            (Self::Int(a), Self::Float(b)) => compare_f64(*a as f64, *b as f64, op),
            (Self::Float(a), Self::Int(b)) => compare_f64(*a as f64, *b as f64, op),
            (Self::Vec3(a), Self::Vec3(b)) => {
                if !self.is_finite() || !rhs.is_finite() {
                    return false;
                }
                let eq = (0..3).all(|i| (a[i] - b[i]).abs() <= BLACKBOARD_EPSILON);
                match op {
                    BtCompareOp::Equal => eq,
                    BtCompareOp::NotEqual => !eq,
                    _ => false,
                }
            }
            (Self::Bool(a), Self::Bool(b)) => match op {
                BtCompareOp::Equal => a == b,
                BtCompareOp::NotEqual => a != b,
                _ => false,
            },
            (Self::String(a), Self::String(b)) => match op {
                BtCompareOp::Equal => a == b,
                BtCompareOp::NotEqual => a != b,
                _ => false,
            },
            (Self::EntityId(a), Self::EntityId(b)) => match op {
                BtCompareOp::Equal => a == b,
                BtCompareOp::NotEqual => a != b,
                _ => false,
            },
            _ => false,
        }
    }
}

fn compare_f64(a: f64, b: f64, op: BtCompareOp) -> bool {
    if !a.is_finite() || !b.is_finite() {
        return false;
    }
    let eps = BLACKBOARD_EPSILON as f64;
    let eq = (a - b).abs() <= eps;
    match op {
        BtCompareOp::Equal => eq,
        BtCompareOp::NotEqual => !eq,
        BtCompareOp::Less => a < b - eps,
        BtCompareOp::LessOrEqual => a <= b + eps,
        BtCompareOp::Greater => a > b + eps,
        BtCompareOp::GreaterOrEqual => a >= b - eps,
    }
}

/// Deterministic key/value memory store shared across a Behavior Tree and perception.
///
/// Backed by [`BTreeMap`] so snapshot ordering is always deterministic across runs.
#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub struct Blackboard {
    entries: BTreeMap<String, BlackboardValue>,
}

macro_rules! bb_copy_accessors {
    ($($get:ident, $set:ident, $variant:ident, $ty:ty);+ $(;)?) => {
        $(
            pub fn $get(&self, key: &str) -> Option<$ty> {
                match self.entries.get(key) {
                    Some(BlackboardValue::$variant(v)) => Some(*v),
                    _ => None,
                }
            }
            pub fn $set(&mut self, key: impl Into<String>, value: $ty) {
                self.set(key, BlackboardValue::$variant(value));
            }
        )+
    };
}

impl Blackboard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, key: &str) -> Option<&BlackboardValue> {
        self.entries.get(key)
    }

    pub fn set(&mut self, key: impl Into<String>, value: BlackboardValue) {
        self.entries.insert(key.into(), value);
    }

    pub fn remove(&mut self, key: &str) -> Option<BlackboardValue> {
        self.entries.remove(key)
    }

    pub fn contains(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    bb_copy_accessors! {
        get_bool, set_bool, Bool, bool;
        get_int, set_int, Int, i64;
        get_float, set_float, Float, f32;
        get_vec3, set_vec3, Vec3, [f32; 3];
        get_entity_id, set_entity_id, EntityId, u64;
    }

    pub fn get_string(&self, key: &str) -> Option<&str> {
        match self.entries.get(key) {
            Some(BlackboardValue::String(v)) => Some(v.as_str()),
            _ => None,
        }
    }

    pub fn set_string(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.set(key, BlackboardValue::String(value.into()));
    }

    pub fn apply_entries(&mut self, entries: &[BlackboardEntry]) {
        for entry in entries {
            self.entries.insert(entry.key.clone(), entry.value.clone());
        }
    }

    pub fn snapshot_entries(&self) -> Vec<BlackboardEntry> {
        self.entries
            .iter()
            .map(|(k, v)| BlackboardEntry {
                key: k.clone(),
                value: v.clone(),
            })
            .collect()
    }
}
