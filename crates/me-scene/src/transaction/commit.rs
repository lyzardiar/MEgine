//! `TransactionLog` construction, queries, batch apply/rollback, and record helpers.

use super::{
    CommittedTransaction, InverseOp, PatchEffects, SceneOp, SceneSubtree, TransactionBatch,
    TransactionLog, TxError, camera_follow_transaction, camera_stack_transaction,
    composite_2d_transaction, joint_3d_transaction, joint_bindings, lod_group_transaction,
    nav_3d, prefab_transaction, preflight_mixed_patches, restored_stable_ids, reverse_ops,
    sorting_group_transaction, sprite_shape_transaction, transient, NOOP_TRANSACTION_ID,
};
use bevy_ecs::prelude::*;

impl TransactionLog {
    pub fn new(max_history: usize) -> Self {
        Self {
            next_id: 1,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_history: max_history.max(16),
            retired_scene_id: None,
            pending_prefab_source_edits: Vec::new(),
        }
    }

    pub fn undo_len(&self) -> usize { self.undo_stack.len() }

    pub fn redo_len(&self) -> usize { self.redo_stack.len() }

    /// Compare checkpoints without cloning labels, even when the undo buffer is full.
    pub fn last_undo_id(&self) -> Option<u64> { self.undo_stack.last().map(|tx| tx.id) }

    pub fn last_undo_label(&self) -> Option<&str> {
        self.undo_stack.last().map(|t| t.label.as_str())
    }

    pub fn last_redo_label(&self) -> Option<&str> {
        self.redo_stack.last().map(|t| t.label.as_str())
    }

    pub fn undo_labels(&self) -> Vec<(u64, String)> {
        self.undo_stack.iter().map(|t| (t.id, t.label.clone())).collect()
    }

    pub fn redo_labels(&self) -> Vec<(u64, String)> {
        self.redo_stack.iter().map(|t| (t.id, t.label.clone())).collect()
    }

    /// Atomically apply `batch` onto `world`. Rolls back all prior ops in the batch on any error.
    pub fn apply(&mut self, world: &mut World, batch: TransactionBatch) -> Result<(u64, Vec<Entity>), TxError> {
        self.apply_with_follow_up(world, batch, |_| Vec::new())
    }

    /// Include edits derived from the applied world in the same history entry.
    /// The callback returns operations and may refresh derived transforms.
    pub fn apply_with_follow_up(&mut self, world: &mut World, mut batch: TransactionBatch, follow_up: impl FnOnce(&mut World) -> Vec<SceneOp>) -> Result<(u64, Vec<Entity>), TxError> {
        sprite_shape_transaction::preflight(&batch.ops)?;
        for op in &batch.ops { transient::validate(world, op)?; }
        prefab_transaction::preflight_topology(world, &batch.ops)?;
        preflight_mixed_patches(world, &batch.ops, false)?;
        camera_follow_transaction::preflight(world, &batch.ops)?;
        let mut inverse_ops = Vec::with_capacity(batch.ops.len());
        let mut spawned_entities = Vec::new();
        let hierarchy_changed = sorting_group_transaction::changes_hierarchy(&batch.ops);
        let mut effects = PatchEffects::new(batch.ops.len(), false);

        let mut prefab_replay = Vec::with_capacity(batch.ops.len());
        let result = (|| {
            for op in &mut batch.ops {
                if let SceneOp::PasteSubtree { subtree, parent, .. } = op { subtree.prepare_paste(world, *parent, spawned_entities.len())?; }
                prefab_replay.push(prefab_transaction::apply_tracked(world, op, &mut spawned_entities, &mut effects, &mut inverse_ops)?);
            }
            let mut derived = follow_up(world);
            sprite_shape_transaction::preflight(&derived)?;
            for op in &derived { transient::validate(world, op)?; }
            prefab_transaction::preflight_topology(world, &derived)?;
            preflight_mixed_patches(world, &derived, false)?;
            camera_follow_transaction::preflight(world, &derived)?;
            for op in &mut derived {
                if let SceneOp::PasteSubtree { subtree, parent, .. } = op { subtree.prepare_paste(world, *parent, spawned_entities.len())?; }
                prefab_replay.push(prefab_transaction::apply_tracked(world, op, &mut spawned_entities, &mut effects, &mut inverse_ops)?);
            }
            batch.ops.extend(derived);
            Ok(())
        })();
        if let Err(err) = result {
            let remapped = reverse_ops(world, inverse_ops, None);
            effects.rollback(world, &remapped);
            crate::hierarchy::refresh_group_order(world, hierarchy_changed);
            self.rebind_history(&remapped, &restored_stable_ids(world, &remapped));
            return Err(err);
        }
        if inverse_ops.iter().all(|op| matches!(op, InverseOp::Noop)) { return Ok((NOOP_TRANSACTION_ID, spawned_entities)); }
        for op in &mut batch.ops {
            if let SceneOp::PatchTileCells { edits, .. } = op { edits.retain(|edit| edit.before != edit.after); }
        }
        camera_stack_transaction::prepare_ids(world, &mut batch.ops, &mut inverse_ops, &spawned_entities);
        lod_group_transaction::prepare_ids(world, &mut batch.ops, &mut inverse_ops);
        if camera_follow_transaction::needs_document_ids(&batch.ops, world, &spawned_entities)
            || batch.ops.iter().any(|op| matches!(op, SceneOp::SetVirtualCamera2D { camera: Some(_), .. } | SceneOp::SetVirtualCamera2D { rig: Some(_), .. }))
        { crate::record_keys::assign_document_ids(world); }
        joint_3d_transaction::assign_target_ids(world, &batch.ops);
        composite_2d_transaction::prepare_ids(world, &mut inverse_ops);
        joint_bindings::assign_joint_target_ids(world, &spawned_entities);
        nav_3d::assign_link_ids(world, &inverse_ops);
        SceneSubtree::connect_cut_slots(world, &mut batch.ops, &spawned_entities);
        let (forward_ops, prefab_replay) = batch.ops.into_iter().zip(prefab_replay).filter(|(op, replay)| {
            !matches!(replay, Some(prefab_transaction::PrefabReplay::Skip)) && !matches!(op, SceneOp::PatchTileCells { edits, .. } if edits.is_empty())
        }).unzip();
        let id = self.record(CommittedTransaction {
            id: 0,
            label: batch.label,
            spawned_entities: spawned_entities.clone(),
            spawned_record_ids: Vec::new(),
            forward_ops,
            prefab_replay,
            inverse_ops,
            prefab_source_edit: None,
            editor_history: None,
        });
        effects.publish(world);
        crate::hierarchy::refresh_group_order(world, hierarchy_changed);
        Ok((id, spawned_entities))
    }

    pub(super) fn record_prefab_source_edit(&mut self, label: String, edit: prefab_transaction::apply::PrefabSourceEdit) -> u64 {
        self.record(CommittedTransaction {
            id: 0,
            label,
            spawned_entities: Vec::new(),
            spawned_record_ids: Vec::new(),
            forward_ops: Vec::new(),
            prefab_replay: Vec::new(),
            inverse_ops: Vec::new(),
            prefab_source_edit: Some(Box::new(edit)),
            editor_history: None,
        })
    }

    pub(super) fn record(&mut self, mut transaction: CommittedTransaction) -> u64 {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        transaction.id = id;
        let max_hist = if self.max_history == 0 { 128 } else { self.max_history };
        if self.undo_stack.len() >= max_hist {
            let retired = self.undo_stack.remove(0);
            if retired.affects_scene() { self.retired_scene_id = Some(retired.id); }
        }
        self.undo_stack.push(transaction);
        self.redo_stack.clear();
        id
    }
}
