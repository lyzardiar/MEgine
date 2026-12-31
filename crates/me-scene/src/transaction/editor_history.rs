use super::{CommittedTransaction, TransactionLog};
use bevy_ecs::entity::Entity;
use std::{any::Any, sync::Arc};

#[derive(Clone, Debug)]
pub(super) struct EditorHistory {
    data: Arc<dyn Any + Send + Sync>,
    pub(super) targets: Vec<Entity>,
}

impl CommittedTransaction {
    pub(super) fn affects_scene(&self) -> bool {
        self.editor_history.as_ref().is_none_or(|entry| !entry.targets.is_empty())
    }
}

impl TransactionLog {
    /// Record an action already applied by the editor in the same order as scene edits.
    pub fn record_editor_history(&mut self, label: String, data: impl Any + Send + Sync, targets: Vec<Entity>) -> u64 {
        self.record(CommittedTransaction {
            id: 0,
            label,
            spawned_entities: Vec::new(),
            spawned_record_ids: Vec::new(),
            forward_ops: Vec::new(),
            prefab_replay: Vec::new(),
            inverse_ops: Vec::new(),
            prefab_source_edit: None,
            editor_history: Some(EditorHistory { data: Arc::new(data), targets }),
        })
    }

    /// Only scene-affecting actions advance the scene savepoint cursor.
    pub fn last_scene_undo_id(&self) -> Option<u64> {
        self.undo_stack.iter().rev().find(|tx| tx.affects_scene()).map(|tx| tx.id).or(self.retired_scene_id)
    }

    fn editor_history_at(&self, redo: bool) -> Option<(&CommittedTransaction, &EditorHistory)> {
        let tx = if redo { self.redo_stack.last()? } else { self.undo_stack.last()? };
        Some((tx, tx.editor_history.as_ref()?))
    }

    pub fn is_editor_history<T: Any>(&self, redo: bool) -> bool {
        self.editor_history_at(redo).is_some_and(|(_, entry)| entry.data.is::<T>())
    }

    pub fn editor_history<T: Any + Send + Sync>(&self, redo: bool) -> Option<(u64, Arc<T>, Vec<Entity>)> {
        let (tx, entry) = self.editor_history_at(redo)?;
        Some((tx.id, entry.data.clone().downcast().ok()?, entry.targets.clone()))
    }

    /// Advance the exact entry after the editor has replayed it successfully.
    pub fn finish_editor_history(&mut self, redo: bool, id: u64) -> Option<String> {
        let (from, to) = if redo { (&mut self.redo_stack, &mut self.undo_stack) } else { (&mut self.undo_stack, &mut self.redo_stack) };
        let top = from.last()?;
        if top.id != id || top.editor_history.is_none() { return None; }
        let tx = from.pop()?;
        let label = tx.label.clone();
        to.push(tx);
        Some(label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transaction::TxError;
    use bevy_ecs::world::World;

    #[test]
    fn generic_history_cannot_skip_or_advance_editor_entries() {
        let mut log = TransactionLog::default();
        let mut world = World::new();
        let id = log.record_editor_history("Move Asset".into(), "asset", Vec::new());
        assert!(matches!(log.undo(&mut world), Err(TxError::EditorHistory)));
        assert_eq!(log.last_scene_undo_id(), None);
        assert!(log.finish_editor_history(false, id + 1).is_none());
        assert_eq!(log.editor_history::<&str>(false).unwrap().0, id);
        assert_eq!(log.finish_editor_history(false, id).as_deref(), Some("Move Asset"));
        assert!(matches!(log.redo(&mut world), Err(TxError::EditorHistory)));
        assert_eq!(log.editor_history::<&str>(true).unwrap().0, id);
    }
}
