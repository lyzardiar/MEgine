use super::super::{Content, OPEN_EXTERNAL, OPEN_NATIVE, Selection, State};
use super::{Action, Link, NodeIdentity, node_identity, player_size};
use serde_json::{Value, json};

impl State {
    pub(crate) fn block_link_exit(&mut self) -> bool {
        let Some(link) = self.link.as_mut() else {
            return false;
        };
        if link.committing() {
            link.message(true, "Wait for Creator to finish the edit.");
            return true;
        }
        if !link.dirty() {
            return false;
        }
        link.editing = true;
        link.message(true, "Save, Apply or Revert your changes first.");
        self.references = false;
        self.content = Content::Details;
        true
    }

    pub(in super::super) fn block_link_switch(&mut self, path: &str) -> bool {
        if let Some(link) = &mut self.link
            && link.remote_dirty
            && link.open_path.as_deref().is_some_and(|open| open != path)
        {
            link.message(
                true,
                "Save with Ctrl+S before changing documents. Sync after saving in Creator.",
            );
            return true;
        }
        false
    }

    pub(in super::super) fn link_navigation_blocked(&mut self, name: &str) -> bool {
        if self.link.is_none() {
            return false;
        }
        let leave = matches!(
            name,
            OPEN_EXTERNAL | OPEN_NATIVE | "ExternalClosePreview" | "ExternalDisableConfirm"
        );
        if leave {
            return self.block_link_exit();
        }
        if matches!(name, "ExternalRefresh" | "ExternalRetry") && self.block_link_switch("") {
            return true;
        }
        let navigation = matches!(name, "ExternalRefresh" | "ExternalRetry" | "ExternalLocate")
            || [
                "ExternalNode_",
                "ExternalComponent_",
                "ExternalScene_",
                "ExternalAsset_",
                "ExternalSource_",
                "ExternalTarget_",
            ]
            .iter()
            .any(|p| name.starts_with(p));
        navigation && (self.block_link_exit() || self.link_busy() || self.registry.busy())
    }

    pub(super) fn link_locator(&self) -> Option<Value> {
        let scene = self.scene()?;
        let mut node = match &self.selected {
            Some(Selection::Node(id)) => scene.nodes.iter().find(|n| n.id == *id)?,
            Some(Selection::Component(id)) => {
                scene.node(scene.components.iter().find(|c| c.id == *id)?.node_index)?
            }
            _ => scene.node(scene.root)?,
        };
        let identity = node_identity(scene, node);
        let name = node.name.clone();
        let mut indices = Vec::new();
        while node.object_index != scene.root {
            let parent = scene.node(node.parent?)?;
            indices.push(
                parent
                    .children
                    .iter()
                    .position(|i| *i == node.object_index)?,
            );
            if indices.len() > 512 {
                return None;
            }
            node = parent;
        }
        indices.reverse();
        let mut locator = json!({"indices":indices,"name":name});
        match identity {
            Some(NodeIdentity::SerializedId(id)) => locator["_id"] = json!(id),
            Some(NodeIdentity::PrefabFileId(id)) => locator["fileId"] = json!(id),
            None => {}
        }
        Some(locator)
    }

    pub(in super::super) fn link_script(&self) -> Option<&str> {
        let path = match self.selected.as_ref()? {
            Selection::Asset(id) => self
                .session()?
                .data
                .assets
                .entries()
                .iter()
                .find(|a| a.id == *id)?
                .path
                .as_str(),
            Selection::Component(id) => self
                .scene()?
                .components
                .iter()
                .find(|c| c.id == *id)?
                .script_path
                .as_deref()?,
            Selection::Node(id) => {
                let scene = self.scene()?;
                let mut scripts = scene
                    .components
                    .iter()
                    .filter(|c| c.node_id == *id)
                    .filter_map(|c| c.script_path.as_deref());
                let script = scripts.next()?;
                if scripts.next().is_some() {
                    return None;
                }
                script
            }
        };
        (path.ends_with(".js") || path.ends_with(".ts")).then_some(path)
    }

    pub(in super::super) fn link_command(&mut self, name: &str) {
        let name = if name == "LinkSaveForm" {
            "LinkSave"
        } else {
            name
        };
        // Only a previously authorized link may change the startup request.
        // Neither button executes the game directly or cancels the import.
        if matches!(name, "LinkQueuePlay" | "LinkCancelQueuedPlay") {
            if (self.opening_creator() || self.dialog.is_none() && name == "LinkCancelQueuedPlay")
                && let Some(startup) = self.link.as_mut().and_then(|link| link.startup.as_mut())
            {
                startup.play = name == "LinkQueuePlay";
            }
            return;
        }
        if self.link.is_none() || self.dialog.is_some() {
            return;
        }
        if name == "LinkCancel" {
            let link = self.link.as_mut().unwrap();
            if link.job.as_ref().is_some_and(|job| !job.changes_document) {
                link.job = None;
                link.startup = None;
                link.message(false, "Stopped waiting. Creator remains open.");
            } else if link.play_queued() {
                link.startup.as_mut().unwrap().play = false;
                link.message(false, "Queued Play cancelled.");
            }
            return;
        }
        if name == "LinkStop" {
            if let Some(link) = &mut self.link
                && link.job.is_none()
                && (link.game_running() || link.player.closed_by_user())
            {
                link.start(link.entry.clone(), Action::Stop(link.player.clone()));
            }
            return;
        }
        if name == "LinkPlay"
            && let Some(startup) = self.link.as_mut().and_then(|link| link.startup.as_mut())
        {
            startup.play = true;
            return;
        }
        if self.link_busy() || self.registry.busy() {
            return;
        }
        if name.starts_with("LinkField_") {
            self.select_link_field(name);
            return;
        }
        if !matches!(
            name,
            "LinkApply" | "LinkSave" | "LinkRevert" | "LinkEditTab"
        ) && self.block_link_exit()
        {
            return;
        }
        let mut path = self.scene().map(|s| s.path.clone()).unwrap_or_default();
        let dirty = self.link.as_ref().is_some_and(Link::dirty);
        let inspect = matches!(name, "LinkInspect" | "LinkOpen") || name == "LinkEditTab" && !dirty;
        if !path.is_empty()
            && (inspect || dirty && matches!(name, "LinkApply" | "LinkSave"))
            && !self.ensure_linked_snapshot(&path)
        {
            return;
        }
        let locator = (matches!(name, "LinkInspect" | "LinkEditTab")
            || name == "LinkOpen"
                && matches!(
                    self.selected,
                    Some(Selection::Node(_) | Selection::Component(_))
                ))
        .then(|| self.link_locator())
        .flatten();
        let design = self.scene().and_then(|scene| scene.design_resolution);
        let script = (name == "LinkScript")
            .then(|| self.link_script().map(str::to_owned))
            .flatten();
        let link = self.link.as_mut().unwrap();
        let action = match name {
            "LinkConnect" => {
                link.start = false;
                if path.is_empty() {
                    path.clone_from(&link.entry);
                }
                Action::Connect {
                    engine: link.engine.clone(),
                }
            }
            "LinkOpen" | "LinkInspect" | "LinkEditTab" => {
                self.references = false;
                self.pages.details = 0;
                if name != "LinkOpen" {
                    self.content = Content::Details;
                    link.editing = true;
                    if name == "LinkEditTab" && link.form.is_some() {
                        return;
                    }
                    if locator.is_none() {
                        link.message(true, "Select a node in the hierarchy.");
                        return;
                    }
                }
                link.form = None;
                if path.is_empty() {
                    link.message(true, "Open a scene or prefab first.");
                    return;
                }
                Action::Select {
                    locator,
                    focus: name == "LinkOpen",
                }
            }
            "LinkPlay" | "LinkPlayCurrent" => {
                if name == "LinkPlay" {
                    path.clone_from(&link.entry);
                } else if !path.ends_with(".scene") {
                    link.message(true, "Open a scene to run it, or use Play to run the game.");
                    return;
                }
                let monitor = link
                    .window
                    .upgrade()
                    .and_then(|window| window.current_monitor())
                    .map(|monitor| {
                        let size = monitor.size().to_logical::<f32>(monitor.scale_factor());
                        [size.width, size.height]
                    });
                Action::Play {
                    size: player_size(design, monitor),
                    player: link.player.clone(),
                }
            }
            "LinkScript" => {
                let Some(script) = script else {
                    link.message(true, "Select a script or script component first.");
                    return;
                };
                path = script;
                Action::Script
            }
            "LinkSync" => Action::Sync,
            "LinkRevert" => {
                if let Some(form) = &mut link.form {
                    form.revert();
                }
                link.message(false, "Draft reverted");
                return;
            }
            "LinkUndo" | "LinkRedo" => {
                let uuid = link
                    .form
                    .as_ref()
                    .filter(|f| f.path == path)
                    .map(|f| f.uuid.clone());
                Action::History {
                    method: if name == "LinkUndo" { "undo" } else { "redo" },
                    uuid,
                }
            }
            "LinkApply" | "LinkSave" => {
                let changes = if let Some(form) = link.form.as_ref().filter(|f| f.dirty()) {
                    if form.path != path {
                        link.message(true, "The active document has changed.");
                        return;
                    }
                    let edits = match form.patch() {
                        Ok(v) => v,
                        Err(e) => {
                            link.message(true, e);
                            return;
                        }
                    };
                    Some(
                        json!({"path":form.path,"node":{"uuid":form.uuid},"precondition":form.precondition,"edits":edits}),
                    )
                } else {
                    None
                };
                if changes.is_none() && name == "LinkApply" {
                    link.message(false, "No pending changes");
                    return;
                }
                Action::Write {
                    changes,
                    save: name == "LinkSave",
                }
            }
            _ => return,
        };
        if !matches!(&action, Action::Connect { .. }) {
            link.startup = None;
        }
        link.start(path, action);
    }
}
