//! Stable row keys and slot reconciliation without drawing or lifecycle side effects.

use crate::virtual_list_math::{MAX_POOL_EXTRA_LIMIT, MAX_VIRTUAL_LIST_ITEMS};
use std::collections::{HashMap, HashSet};

pub const MAX_VIRTUAL_ROW_KEY_BYTES: usize = 256;

/// The original UTF-8 bytes determine equality, including leading and trailing whitespace.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct VirtualRowKey(pub String);

impl VirtualRowKey {
    pub fn is_valid(&self) -> bool {
        let bytes = self.0.as_bytes();
        !bytes.is_empty() && bytes.len() <= MAX_VIRTUAL_ROW_KEY_BYTES && !bytes.contains(&0)
    }

    pub fn for_index(index: usize) -> Self {
        Self(format!("row_{index:04}"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VirtualRowKeyError {
    TooManyItems,
    InvalidKey { index: usize },
    DuplicateKey { index: usize },
}

/// Validate a complete proposed key sequence before publishing any changes. Insertions
/// can validate the existing and incoming keys together with a chained iterator.
pub fn validate_virtual_row_keys<'a>(keys: impl IntoIterator<Item = &'a VirtualRowKey>) -> Result<(), VirtualRowKeyError> {
    let mut seen = HashSet::new();
    for (index, key) in keys.into_iter().enumerate() {
        if index == MAX_VIRTUAL_LIST_ITEMS { return Err(VirtualRowKeyError::TooManyItems); }
        if !key.is_valid() { return Err(VirtualRowKeyError::InvalidKey { index }); }
        if !seen.insert(key) { return Err(VirtualRowKeyError::DuplicateKey { index }); }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActiveVirtualRow<'a, S> {
    pub index: usize,
    pub key: &'a VirtualRowKey,
    pub slot: S,
}

/// Execute releases before binding. Kept slots preserve their generation. Each binding
/// (including a new slot) increments generation with wrapping addition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VirtualListReconciliation<S> {
    /// Slots in descending old index order.
    pub released: Vec<S>,
    /// (Target index, existing slot) in ascending target index order.
    pub retained: Vec<(usize, S)>,
    /// (Target index, hot slot) in ascending target index order. `None` requests a new slot.
    pub bindings: Vec<(usize, Option<S>)>,
    /// Cold slots removed from the bottom of the stack after binding.
    pub trimmed: Vec<S>,
    /// Frame-end free stack, oldest slot first and next available slot last.
    pub free_pool: Vec<S>,
}

/// Plan reconciliation for an ascending target window with validated, unique keys.
/// Active keys and slot handles must be unique, and the free stack must contain
/// disjoint slots in bottom-to-top order. Active input may be in any order.
pub fn reconcile_virtual_rows<'a, S: Copy>(
    active: &[ActiveVirtualRow<'_, S>],
    free_pool: &[S],
    target: impl IntoIterator<Item = (usize, &'a VirtualRowKey)>,
    max_pool_extra: usize,
) -> VirtualListReconciliation<S> {
    let targets: Vec<_> = target.into_iter().collect();
    let positions: HashMap<_, _> = targets.iter().enumerate().map(|(position, &(_, key))| (key, position)).collect();
    let mut kept = vec![None; targets.len()];
    let mut released = Vec::new();
    for row in active {
        if let Some(&position) = positions.get(row.key) {
            kept[position] = Some(row.slot);
        } else {
            released.push((row.index, row.slot));
        }
    }
    released.sort_unstable_by(|left, right| right.0.cmp(&left.0));
    let released: Vec<_> = released.into_iter().map(|(_, slot)| slot).collect();
    let mut free_pool = free_pool.to_vec();
    free_pool.extend(released.iter().copied());

    let mut retained = Vec::new();
    let mut bindings = Vec::new();
    for ((index, _), slot) in targets.into_iter().zip(kept) {
        if let Some(slot) = slot {
            retained.push((index, slot));
        } else {
            bindings.push((index, free_pool.pop()));
        }
    }
    let excess = free_pool.len().saturating_sub(max_pool_extra.min(MAX_POOL_EXTRA_LIMIT as usize));
    let trimmed = free_pool.drain(..excess).collect();
    VirtualListReconciliation { released, retained, bindings, trimmed, free_pool }
}
