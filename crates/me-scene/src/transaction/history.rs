use super::{
    CommittedTransaction, HistoryChange, InverseOp, PatchEffects, PatchPreview, PrefabApplyError,
    SceneSubtree, TransactionBatch, TransactionLog, TxError, camera_follow,
    camera_follow_transaction, camera_stack, camera_stack_transaction, composite_2d_transaction,
    joint_3d_transaction, lod_group_transaction, nav_3d, prefab_transaction,
    preflight_mixed_patches, restored_stable_ids, reverse_ops, sorting_group_transaction,
    sprite_ik_transaction, sprite_shape_transaction, transient,
};
use crate::joint_bindings;
use crate::record_keys::{SceneRecordId, restore_spawned_document_ids};
use bevy_ecs::prelude::*;
use std::collections::HashMap;

impl TransactionLog {
    pub(crate) fn clear_scene_history(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.retired_scene_id = None;
        self.pending_prefab_source_edits.clear();
    }

    pub fn undo(&mut self, world: &mut World) -> Result<String, TxError> {
        self.undo_with_remap(world).map(|change| change.label)
    }

    pub fn undo_with_remap(&mut self, world: &mut World) -> Result<HistoryChange, TxError> {
        self.undo_inner(world, None)
    }

    /// Returns the freshly allocated handles for entities restored by Undo.
    pub fn undo_with_restored(&mut self, world: &mut World) -> Result<(String, Vec<Entity>), TxError> {
        self.undo_with_clipboard(world, None)
    }

    /// Keep an external clipboard aligned with history and return the remap table.
    pub fn undo_with_clipboard_and_remap(
        &mut self,
        world: &mut World,
        clipboard: Option<&mut SceneSubtree>,
    ) -> Result<HistoryChange, TxError> {
        self.undo_inner(world, clipboard)
    }

    /// Keep an external clipboard aligned with history using exact old handles.
    /// Names and document IDs alone do not identify targets across documents.
    pub fn undo_with_clipboard(
        &mut self,
        world: &mut World,
        clipboard: Option<&mut SceneSubtree>,
    ) -> Result<(String, Vec<Entity>), TxError> {
        let change = self.undo_inner(world, clipboard)?;
        let mut restored: Vec<_> = change.remapped.into_iter().collect();
        me_base::sort::sort_unstable_by_key(&mut restored, |(old, _)| *old);
        Ok((change.label, restored.into_iter().map(|(_, entity)| entity).collect()))
    }

    fn undo_inner(
        &mut self,
        world: &mut World,
        clipboard: Option<&mut SceneSubtree>,
    ) -> Result<HistoryChange, TxError> {
        let tx = self.undo_stack.last().ok_or(TxError::NothingToUndo)?;
        if tx.editor_history.is_some() { return Err(TxError::EditorHistory); }
        let id = tx.id;
        if let Some(edit) = &tx.prefab_source_edit {
            if self.pending_prefab_source_edits.iter().any(|pending| pending.conflicts_with(edit)) { return Err(PrefabApplyError::PendingRefresh.into()); }
            edit.replay(world, false)?;
            crate::hierarchy::refresh_group_order(world, false);
            let label = tx.label.clone();
            self.redo_stack.push(self.undo_stack.pop().expect("checked transaction"));
            return Ok(HistoryChange { id, label, remapped: HashMap::new() });
        }
        if tx.inverse_ops.iter().any(|op| matches!(op, InverseOp::PatchTileCells(..))) {
            PatchPreview::reverse(world, &tx.inverse_ops)?;
        }
        let mut tx = self.undo_stack.pop().ok_or(TxError::NothingToUndo)?;
        let label = tx.label.clone();
        joint_bindings::assign_joint_target_ids(world, &tx.spawned_entities);
        tx.spawned_record_ids = tx.spawned_entities.iter().map(|&entity| world.get::<SceneRecordId>(entity).copied()).collect();
        let mut effects = PatchEffects::default();
        SceneSubtree::disconnect_cut_slots(world, &tx.forward_ops, &tx.spawned_entities);
        let remapped = reverse_ops(world, tx.inverse_ops.iter().cloned(), Some(&mut effects));
        let stable_ids = restored_stable_ids(world, &remapped);
        self.rebind_history(&remapped, &stable_ids);
        tx.rebind(&remapped, &stable_ids);
        if let Some(clipboard) = clipboard {
            clipboard.rebind_scene_entities(&remapped);
            clipboard.set_cut_active(tx.id, false);
        }
        let hierarchy_changed = sorting_group_transaction::changes_hierarchy(&tx.forward_ops);
        self.redo_stack.push(tx);
        effects.publish(world);
        crate::hierarchy::refresh_group_order(world, hierarchy_changed);
        Ok(HistoryChange { id, label, remapped })
    }

    pub fn redo(&mut self, world: &mut World) -> Result<String, TxError> {
        self.redo_with_remap(world).map(|change| change.label)
    }

    pub fn redo_with_remap(&mut self, world: &mut World) -> Result<HistoryChange, TxError> {
        self.redo_inner(world, None)
    }

    /// Rebind the same clipboard and return the remap table for selection history.
    pub fn redo_with_clipboard_and_remap(
        &mut self,
        world: &mut World,
        clipboard: Option<&mut SceneSubtree>,
    ) -> Result<HistoryChange, TxError> {
        self.redo_inner(world, clipboard)
    }

    /// Rebind the same clipboard on replayed spawns or a rollback that restored entities.
    pub fn redo_with_clipboard(
        &mut self,
        world: &mut World,
        clipboard: Option<&mut SceneSubtree>,
    ) -> Result<String, TxError> {
        self.redo_inner(world, clipboard).map(|change| change.label)
    }

    fn redo_inner(
        &mut self,
        world: &mut World,
        mut clipboard: Option<&mut SceneSubtree>,
    ) -> Result<HistoryChange, TxError> {
        let tx = self.redo_stack.last().ok_or(TxError::NothingToRedo)?;
        if tx.editor_history.is_some() { return Err(TxError::EditorHistory); }
        let id = tx.id;
        let mut remapped = HashMap::new();
        if let Some(edit) = &tx.prefab_source_edit {
            if self.pending_prefab_source_edits.iter().any(|pending| pending.conflicts_with(edit)) { return Err(PrefabApplyError::PendingRefresh.into()); }
            edit.replay(world, true)?;
            crate::hierarchy::refresh_group_order(world, false);
            let label = tx.label.clone();
            self.undo_stack.push(self.redo_stack.pop().expect("checked transaction"));
            return Ok(HistoryChange { id, label, remapped });
        }
        sprite_shape_transaction::preflight(&tx.forward_ops)?;
        for op in &tx.forward_ops { transient::validate(world, op)?; }
        prefab_transaction::preflight_topology(world, &tx.forward_ops)?;
        preflight_mixed_patches(world, &tx.forward_ops, true)?;
        camera_follow_transaction::preflight(world, &tx.forward_ops)?;
        let tx = self.redo_stack.pop().ok_or(TxError::NothingToRedo)?;
        let label = tx.label.clone();
        let mut batch = TransactionBatch {
            label: tx.label,
            ops: tx.forward_ops,
        };
        let mut spawned = Vec::new();
        let mut inverse_ops = Vec::with_capacity(batch.ops.len());
        let hierarchy_changed = sorting_group_transaction::changes_hierarchy(&batch.ops);
        let mut effects = PatchEffects::new(batch.ops.len(), true);
        for (op, replay) in batch.ops.iter().zip(&tx.prefab_replay) {
            match prefab_transaction::replay(world, op, replay.as_ref(), &mut spawned, &mut effects, &mut inverse_ops, &tx.spawned_record_ids) {
                Ok(()) => {}
                Err(err) => {
                    self.redo_stack.push(CommittedTransaction { label: batch.label, forward_ops: batch.ops, ..tx });
                    let remapped = reverse_ops(world, inverse_ops, None);
                    effects.rollback(world, &remapped);
                    crate::hierarchy::refresh_group_order(world, hierarchy_changed);
                    self.rebind_history(&remapped, &restored_stable_ids(world, &remapped));
                    if let Some(clipboard) = clipboard { clipboard.rebind_scene_entities(&remapped); }
                    return Err(err);
                }
            }
        }
        if !spawned.is_empty() {
            restore_spawned_document_ids(world, &spawned, &tx.spawned_record_ids);
            remapped.extend(tx.spawned_entities.iter().zip(&spawned).map(|(old, &new)| (old.to_bits(), new)));
            let stable_ids = restored_stable_ids(world, &remapped);
            joint_bindings::rebind_world(world, &remapped, &stable_ids);
            camera_follow::rebind_world(world, &remapped);
            sprite_ik_transaction::rebind_world(world, &remapped, &stable_ids);
            camera_stack::rebind_world(world, &remapped);
            crate::format::virtual_camera::rebind_world(world, &remapped);
            crate::format::lod_group::rebind_world(world, &remapped);
            crate::format::composite_2d::rebind_world(world, &remapped);
            self.rebind_history(&remapped, &stable_ids);
            if let Some(clipboard) = clipboard.as_deref_mut() { clipboard.rebind_scene_entities(&remapped); }
        }
        camera_stack_transaction::prepare_ids(world, &mut batch.ops, &mut inverse_ops, &spawned);
        lod_group_transaction::prepare_ids(world, &mut batch.ops, &mut inverse_ops);
        if camera_follow_transaction::needs_document_ids(&batch.ops, world, &spawned) { crate::record_keys::assign_document_ids(world); }
        joint_3d_transaction::assign_target_ids(world, &batch.ops);
        composite_2d_transaction::prepare_ids(world, &mut inverse_ops);
        nav_3d::assign_link_ids(world, &inverse_ops);
        SceneSubtree::connect_cut_slots(world, &mut batch.ops, &spawned);
        if let Some(clipboard) = clipboard { clipboard.set_cut_active(tx.id, true); }
        self.undo_stack.push(CommittedTransaction {
            id: tx.id,
            label: batch.label,
            spawned_entities: spawned,
            spawned_record_ids: Vec::new(),
            forward_ops: batch.ops,
            prefab_replay: tx.prefab_replay,
            inverse_ops,
            prefab_source_edit: None,
            editor_history: None,
        });
        effects.publish(world);
        crate::hierarchy::refresh_group_order(world, hierarchy_changed);
        Ok(HistoryChange { id, label, remapped })
    }
}
