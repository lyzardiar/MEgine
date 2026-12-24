use super::super::{Selection, State};
use super::form::Form;
use super::worker::Action;
use super::{NodeIdentity, node_identity, node_indices, take_startup_play};
use std::sync::mpsc::TryRecvError;

impl State {
    pub(in super::super) fn link_scene_changed(&mut self) {
        if self.link.is_none() {
            return;
        }
        let Some(path) = self.scene().map(|scene| scene.path.clone()) else {
            return;
        };
        let Some(link) = &self.link else { return };
        if link.reload.is_some() || link.dirty() || self.link_busy() || self.registry.busy() {
            return;
        }
        if !self.ensure_linked_snapshot(&path) {
            return;
        }
        let link = self.link.as_mut().unwrap();
        link.form = None;
        link.editing = false;
        if link.connected && link.open_path.as_ref() != Some(&path) {
            link.start(
                path,
                Action::Select {
                    locator: None,
                    focus: false,
                },
            );
        }
    }

    // A newly opened Creator document may have been saved after our index was
    // built. Never inspect a locator derived from that previous hierarchy.
    // A dirty draft remains available for copying/reverting if disk changed.
    pub(super) fn ensure_linked_snapshot(&mut self, path: &str) -> bool {
        if self.registry.linked_document_matches(path) {
            return true;
        }
        let Some(link) = &mut self.link else {
            return false;
        };
        if link.dirty() {
            link.message(
                true,
                "The saved file changed. Revert the draft and Sync before editing.",
            );
            return false;
        }
        link.form = None;
        link.editing = false;
        link.pending_selection = None;
        if matches!(
            self.selected,
            Some(Selection::Node(_) | Selection::Component(_))
        ) {
            self.selected = None;
            self.targeted_field = None;
        }
        link.message(
            false,
            "File changed. Select the node again after the layout refreshes.",
        );
        self.reload_linked_document(path.to_owned());
        false
    }

    fn reload_linked_document(&mut self, path: String) {
        // A saved prefab may receive new serialized IDs. Keep the node path
        // and updated form until the new tree can confirm its target.
        let locator = self.link_locator();
        if let Some(link) = &mut self.link {
            link.reload = Some(path.clone());
            if link.pending_selection.is_none()
                && let Some(form) = link.form.take()
                && form.path == path
                && let Some(indices) = locator.and_then(|v| node_indices(&v["indices"]))
            {
                link.pending_selection = Some((indices, form));
            }
        }
        if self.registry.start_linked_reload(&path).is_err() {
            self.registry.start_refresh(Some(path));
        }
    }

    pub(in super::super) fn finish_link_refresh(&mut self) {
        let Some(path) = self.link.as_ref().and_then(|link| link.reload.clone()) else {
            return;
        };
        let Some(id) = self
            .session()
            .and_then(|s| s.data.scenes.iter().find(|a| a.path == path))
            .map(|s| s.id.clone())
        else {
            if let Some(l) = &mut self.link {
                l.reload = None;
                l.pending_selection = None;
                l.message(true, "Document no longer indexed. Use Refresh.");
            }
            return;
        };
        if self.selected_scene.as_ref() != Some(&id) {
            self.open_scene(id);
        }
        let link = self.link.as_mut().unwrap();
        link.reload = None;
        link.message(false, "Saved file in sync");
        if let Some((indices, form)) = link.pending_selection.take() {
            if self.select_linked_node(&indices, &form).is_some() {
                let link = self.link.as_mut().unwrap();
                link.editing = true;
                link.form = Some(form);
                link.message(false, "Synced selected node");
            } else {
                self.selected = None;
                let link = self.link.as_mut().unwrap();
                link.editing = false;
                link.form = None;
                link.message(
                    true,
                    "File synced. Select the node again in the updated tree.",
                );
            }
        } else if link.connected && link.open_path.as_ref() != Some(&path) {
            link.start(
                path,
                Action::Select {
                    locator: None,
                    focus: false,
                },
            );
        }
    }

    pub(super) fn select_linked_node(&mut self, indices: &[usize], form: &Form) -> Option<()> {
        let scene = self.scene().filter(|scene| scene.path == form.path)?;
        let mut node = scene.node(scene.root)?;
        for &ordinal in indices {
            node = scene.node(*node.children.get(ordinal)?)?;
        }
        let identity_matches = match node_identity(scene, node) {
            Some(NodeIdentity::SerializedId(id)) => form.uuid == id,
            Some(NodeIdentity::PrefabFileId(id)) => form.file_id.as_deref() == Some(id),
            None => false,
        };
        if !identity_matches || form.value("name")? != node.name {
            return None;
        }
        self.reveal_node(node.object_index)
    }

    pub(in super::super) fn reject_link_refresh(&mut self) {
        if let Some(link) = &mut self.link {
            if link.reload.take().is_some() {
                link.pending_selection = None;
                link.message(true, "Snapshot out of date. Refresh the project.");
            } else if link.startup.take().is_some() {
                link.message(
                    true,
                    "Startup layout unavailable. Open a document before playing.",
                );
            }
        }
    }

    pub(crate) fn check_creator_changes(&mut self) {
        if self.registry.busy() || self.link_busy() || self.dialog.is_some() {
            return;
        }
        let Some(link) = &self.link else { return };
        let Some(path) = &link.open_path else { return };
        if self.scene().is_none_or(|s| s.path != *path)
            || link.dirty()
            || self.registry.linked_document_matches(path)
        {
            return;
        }
        self.link_command("LinkSync");
    }

    fn play_when_ready(&mut self) {
        let Some(link) = &self.link else { return };
        if link.startup.is_none()
            || !link.connected
            || link.job.is_some()
            || !self.active()
            || self.registry.busy()
            || self.dialog.is_some()
        {
            return;
        }
        let path = self.scene().map(|s| s.path.clone());
        let link = self.link.as_mut().unwrap();
        let dirty = link.remote_dirty || link.dirty();
        match take_startup_play(
            &mut link.startup,
            path.as_deref(),
            link.open_path.as_deref(),
            dirty,
        ) {
            Ok(true) => self.link_command("LinkPlay"),
            Ok(false) => {}
            Err(error) => link.message(true, error),
        }
    }

    pub(in super::super) fn poll_link(&mut self) {
        let Some(link) = &self.link else { return };
        // A trusted CLI link can start Creator while the read-only index is
        // built. Let the very first import finish the index first, since it
        // may create metadata. Ordinary project browsing never starts Creator.
        if link.start
            && !self.active()
            && self.pending.is_some()
            && link.root.join("library").is_dir()
            && let Some(path) = self.startup_scene_path.clone()
            && self
                .pending
                .as_deref()
                .and_then(|p| p.canonicalize().ok())
                .as_ref()
                == Some(&link.root)
        {
            let link = self.link.as_mut().unwrap();
            link.start = false;
            link.start(
                path,
                Action::Connect {
                    engine: link.engine.clone(),
                },
            );
            return;
        }
        if link.start && self.active() && !self.registry.busy() {
            self.link_command("LinkConnect");
            return;
        }
        let Some(job) = link.job.as_ref() else {
            if link.connected && link.player.closed_by_user() {
                self.link_command("LinkStop");
                return;
            }
            self.play_when_ready();
            return;
        };
        let result = match job.receiver.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("Creator Link worker stopped.".into()),
            Ok(reply) => reply,
        };
        let link = self.link.as_mut().unwrap();
        link.job = None;
        let was_connected = link.connected;
        match result.and_then(|reply| link.accept(reply)) {
            Ok(Some(path)) => self.reload_linked_document(path),
            Ok(None) => {
                // Connection and indexing can finish in either order. If the
                // index published first, opening the initial native document
                // did not run the usual scene-switch check.
                if !was_connected
                    && self.link.as_ref().is_some_and(|link| link.connected)
                    && !self.registry.busy()
                    && let Some(path) = self.scene().map(|scene| scene.path.clone())
                    && !self.ensure_linked_snapshot(&path)
                {
                    return;
                }
                self.play_when_ready();
            }
            Err(message) => {
                if message.contains("offline") || message.contains("expired") {
                    link.connected = false;
                }
                link.message(true, message);
            }
        }
    }
}
