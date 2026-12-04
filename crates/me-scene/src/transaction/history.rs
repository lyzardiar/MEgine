use super::TransactionLog;

impl TransactionLog {
    pub(crate) fn clear_scene_history(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.pending_prefab_source_edits.clear();
    }
}
