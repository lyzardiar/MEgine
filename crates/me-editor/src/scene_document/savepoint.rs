//! The history cursor is a cheap candidate check. The scene itself is authoritative.
use crate::state::EditorState;
use me_app::App;
use me_scene::{
    SceneAsset, TransactionLog,
    format::{document_fingerprint, live_document_fingerprint},
};

pub(crate) struct Savepoint {
    transaction: Option<u64>,
    title: String,
    fingerprint: blake3::Hash,
}

impl Savepoint {
    pub(super) fn loaded(app: &mut App) -> Option<Self> {
        // Compare the restored representation of old files against later captures.
        // The title is not editable in history and does not affect this comparison.
        Some(Self {
            transaction: app.world.get_resource::<TransactionLog>()?.last_scene_undo_id(),
            title: String::new(),
            fingerprint: live_document_fingerprint(&mut app.world, "")?,
        })
    }

    pub(super) fn saved(app: &App, scene: &SceneAsset) -> Option<Self> {
        Some(Self {
            transaction: app.world.get_resource::<TransactionLog>()?.last_scene_undo_id(),
            title: scene.name.clone(),
            fingerprint: document_fingerprint(scene)?,
        })
    }
}

impl EditorState {
    /// Called after a successful history change and its edit-mode synchronization.
    /// The caller already marked the scene dirty. Only a proven match clears it.
    pub(crate) fn check_scene_savepoint(&mut self, app: &mut App) {
        if self.is_playing || self.scene_document.scene_save_conflict.is_some() {
            return;
        }
        if let Some(document) = &self.scene_document.prefab_document {
            self.scene_dirty = !document.at_savepoint(&mut app.world);
            return;
        }
        let Some(point) = &self.scene_document.scene_savepoint else {
            return;
        };
        let Some((path, revision)) = &self.scene_document.scene_disk_revision else {
            return;
        };
        let Some((meta_path, meta_identity)) = &self.scene_document.scene_meta_identity else {
            return;
        };
        if self.active_scene_path.as_ref() != Some(path) {
            return;
        }
        if meta_path != path { return; }
        let Some(log) = app.world.get_resource::<TransactionLog>() else {
            return;
        };
        if log.last_scene_undo_id() != point.transaction {
            return;
        }
        // A matching cursor can still hide direct edits, a truncated history or a
        // script's advancing next_slot_id. None of these may be silently discarded.
        // Only read the file for a candidate match. An external rewrite or deletion
        // must not allow Close to discard the last in-memory copy without a prompt.
        if live_document_fingerprint(&mut app.world, &point.title) == Some(point.fingerprint)
            && super::check_scene_revision(path, *revision).is_ok()
            && super::check_scene_meta_revision(path, &self.rel_path(path), *meta_identity).is_ok()
        {
            self.scene_dirty = false;
        }
    }
}
