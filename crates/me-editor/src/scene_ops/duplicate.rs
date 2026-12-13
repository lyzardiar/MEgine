//! Native Hierarchy commands share scene-record capture and one paste transaction.
use crate::{inspector_panel::prefab::prefab_ops, state::EditorState};
use me_app::App;
use me_ecs::{Entity, LocalTransform, ParentEntity};
use me_scene::{PrefabInstanceNode, SceneName, SceneOp, SceneSubtree, TransactionBatch};
use std::collections::HashSet;

impl EditorState {
    pub fn copy_selected_entity(&mut self, app: &mut App) {
        self.store_subtree(app, false);
    }

    pub fn cut_selected_entity(&mut self, app: &mut App) {
        self.store_subtree(app, true);
    }

    fn store_subtree(&mut self, app: &mut App, cut: bool) {
        if self.is_playing || self.block_single_entity_action() { return; }
        let Some(root) = self.selected else { return };
        if cut && prefab_ops::child_locked(app, root) {
            prefab_ops::topology_feedback(self, root);
            return;
        }
        let Some(mut subtree) = self.capture_hierarchy(app, root) else { return };
        if let Err(error) = subtree.validate_for_paste() {
            self.log("WARN", format!("Cannot copy this hierarchy: {error}"));
            return;
        }
        let name = object_name(app, root);
        subtree.rename_root(format!("{name}_Paste"));
        // Never fall back to an earlier clipboard entry. A failed delete must also keep it intact.
        if cut {
            if !self.delete_entity_tree(root, app) { return; }
            subtree.remember_cut(app.world.resource::<me_scene::TransactionLog>());
        }
        self.copied_entity = Some(subtree);
        let action = if cut { "Cut" } else { "Copied" };
        self.log("INFO", format!("{action} GameObject '{name}'"));
    }

    fn capture_hierarchy(&mut self, app: &mut App, root: Entity) -> Option<SceneSubtree> {
        let Some(subtree) = me_scene::capture_scene_subtree(&mut app.world, root) else {
            self.log("WARN", "Cannot copy this GameObject. Select an authored scene entity.");
            return None;
        };
        // Scene records omit transient and transform-less rows. Deleting a prefab root
        // also removes linked members, even if a broken parent link detached them.
        let captured: HashSet<_> = subtree.source_entities().collect();
        let mut links = app.world.query::<(Entity, Option<&ParentEntity>, Option<&PrefabInstanceNode>)>();
        let incomplete = links.iter(&app.world).any(|(entity, parent, prefab)| {
            !captured.contains(&entity) && (parent.is_some_and(|parent| captured.contains(&parent.0))
                || prefab.is_some_and(|node| captured.contains(&node.instance_root)))
        });
        if incomplete {
            self.log("WARN", "Cannot copy the complete hierarchy. No objects were changed.");
            return None;
        }
        Some(subtree)
    }

    pub fn paste_entity(&mut self, as_child: bool, app: &mut App) {
        if self.is_playing || self.block_single_entity_action() { return; }
        let parent = if as_child {
            let Some(parent) = self.selected else { return };
            Some(parent)
        } else { None };
        let Some(subtree) = self.copied_entity.clone() else { return };
        let offset = if as_child { 0.0 } else { 0.8 };
        if self.insert_hierarchy(app, subtree, parent, offset, "paste_entity")
            && let Some(clipboard) = &mut self.copied_entity
        {
            // The committed transaction keeps its own copy for undo/redo.
            clipboard.finish_cut();
        }
    }

    pub fn duplicate_selected(&mut self, app: &mut App) {
        if self.is_playing || self.block_single_entity_action() { return; }
        let Some(root) = self.selected else { return };
        if prefab_ops::child_locked(app, root) {
            prefab_ops::topology_feedback(self, root);
            return;
        }
        let Some(mut subtree) = self.capture_hierarchy(app, root) else { return };
        let parent = app.world.get::<ParentEntity>(root).map(|parent| parent.0);
        let skinned = subtree.has_skinning_3d();
        let animated = !skinned && !subtree.has_constant_force_2d() && subtree.source_entities().any(|entity|
            app.world.get::<me_scene::AnimationPlayer2D>(entity).is_some() || app.world.get::<me_render::SpriteIk2D>(entity).is_some()
        );
        // Keep animation names and the history labels used by the specialized authoring flows.
        let label = if animated {
            "Duplicate Animation Subtree"
        } else {
            subtree.rename_root(format!("{}_Copy", object_name(app, root)));
            if skinned { "Duplicate Skinned Mesh 3D" } else { "Duplicate Entity" }
        };
        self.insert_hierarchy(app, subtree, parent, 1.2, label);
    }

    fn insert_hierarchy(&mut self, app: &mut App, mut subtree: SceneSubtree, parent: Option<Entity>, offset: f32, label: &str) -> bool {
        if let Some(parent) = parent {
            if prefab_ops::child_locked(app, parent) {
                prefab_ops::topology_feedback(self, parent);
                return false;
            }
            if app.world.get::<LocalTransform>(parent).is_none() {
                self.log("WARN", "Cannot paste under a missing or invalid parent.");
                return false;
            }
        }
        // Inheriting the source index plus a fresh ordinal of zero can place a copy
        // before the source or inside an unrelated block of destination siblings.
        subtree.place_hierarchy_root(crate::canvas_ops::next_sibling(&app.world, parent), parent.is_none());
        let op = SceneOp::PasteSubtree { subtree: Box::new(subtree), parent, root_offset: [offset, 0.0, 0.0] };
        let batch = TransactionBatch { label: label.into(), ops: vec![op] };
        if let Some(root) = self.commit_tx(app, batch).and_then(|entities| entities.first().copied()) {
            self.collapsed_nodes.remove(&crate::panels::SCENE_ROOT_KEY);
            if let Some(parent) = parent { self.collapsed_nodes.remove(&parent.to_bits()); }
            self.select_entity(Some(root), app);
            self.script_ui.reveal_hierarchy.set(Some(root));
            return true;
        }
        false
    }
}

fn object_name(app: &App, entity: Entity) -> String {
    app.world.get::<SceneName>(entity).map_or_else(|| "Entity".into(), |name| name.0.clone())
}
