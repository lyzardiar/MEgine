//! Empty hierarchy nodes are created at their final position in a single undo step.

use super::{App, EditorState, Entity, LocalTransform, ParentEntity, SceneName, SceneOp, TransactionBatch};
use crate::{canvas_ops, inspector_panel::prefab::prefab_ops};
use me_ecs::{SiblingIndex, World};
use me_scene::{RectTransform, SceneTag};

#[cfg(test)]
mod tests;

fn empty_node(name: String, tag: &str, local: LocalTransform, parent: Option<Entity>, index: u32, stretch: bool) -> SceneOp {
    authored_node(name, tag, local, parent, index, |seed, root| {
        if stretch { seed.entity_mut(root).insert(canvas_ops::stretch_rect()); }
    })
}

/// Capture components before recording the creation so redo can rebuild the whole object.
pub(super) fn authored_node(
    name: String, tag: &str, local: LocalTransform, parent: Option<Entity>, index: u32,
    setup: impl FnOnce(&mut World, Entity),
) -> SceneOp {
    let mut seed = World::new();
    let root = seed.spawn((SceneName(name), SceneTag(tag.into()), local, SiblingIndex(index))).id();
    setup(&mut seed, root);
    let subtree = me_scene::capture_scene_subtree(&mut seed, root).expect("authored scene node");
    SceneOp::PasteSubtree { subtree: Box::new(subtree), parent, root_offset: [0.0; 3] }
}

impl EditorState {
    pub(super) fn can_add_under(&mut self, app: &App, entity: Entity) -> bool {
        if prefab_ops::child_locked(app, entity) {
            prefab_ops::topology_feedback(self, entity);
            return false;
        }
        app.world.get::<LocalTransform>(entity).is_some()
    }

    fn commit_empty_node(&mut self, app: &mut App, parent: Option<Entity>, batch: TransactionBatch) {
        if let Some(root) = self.commit_tx(app, batch).and_then(|entities| entities.first().copied()) {
            self.collapsed_nodes.remove(&crate::panels::SCENE_ROOT_KEY);
            if let Some(parent) = parent { self.collapsed_nodes.remove(&parent.to_bits()); }
            self.select_entity(Some(root), app);
            self.script_ui.reveal_hierarchy.set(Some(root));
        }
    }

    pub(super) fn create_empty_child(&mut self, app: &mut App, parent: Entity, name: String, translation: [f32; 3], kind: &str) {
        if self.is_playing || !self.can_add_under(app, parent) { return; }
        let local = LocalTransform { translation, ..LocalTransform::IDENTITY };
        let index = canvas_ops::next_sibling(&app.world, Some(parent));
        let op = empty_node(name, "EditorCreated", local, Some(parent), index, false);
        self.commit_empty_node(app, Some(parent), TransactionBatch { label: format!("create_{kind}"), ops: vec![op] });
    }

    pub fn create_empty_parent_selected(&mut self, app: &mut App) {
        if self.multi_selected() { self.group_selected_entities(app); return; }
        if self.block_single_entity_action() { return; }
        if self.is_playing { return; }
        let Some(child) = self.selected else { return };
        if !self.can_add_under(app, child) { return; }
        if app.world.get::<me_ecs::tilemap::Tilemap>(child).is_some() {
            self.log("WARN", "A Tilemap must remain directly under its Grid.");
            return;
        }
        let parent = app.world.get::<ParentEntity>(child).map(|p| p.0);
        if parent.is_some_and(|p| !self.can_add_under(app, p)) { return; }
        if let Err(error) = me_scene::validate_reparent(&app.world, child, parent) {
            self.log("WARN", format!("Cannot create parent: {error}"));
            return;
        }

        // Split T * R * S without inverting the parent matrix. This preserves the
        // complete affine pose even under rotated, non-uniformly scaled ancestors.
        let Some(&local) = app.world.get::<LocalTransform>(child) else { return };
        let wrapper = LocalTransform { translation: local.translation, ..LocalTransform::IDENTITY };
        let new_local = LocalTransform { translation: [0.0; 3], ..local };
        let name = app.world.get::<SceneName>(child).map_or("Object", |name| name.0.as_str());
        let index = canvas_ops::order_key(&app.world, child).0;
        let stretch = parent.is_some() && app.world.get::<RectTransform>(child).is_some()
            && app.world.get::<me_scene::UiCanvas>(child).is_none();
        let spawn = empty_node(format!("{name}_Parent"), "Untagged", wrapper, parent, index, stretch);
        let wrap = SceneOp::WrapWithSpawnedParent { entity_bits: child.to_bits(), parent_index: 0, new_local };
        self.commit_empty_node(app, parent, TransactionBatch { label: "create_empty_parent".into(), ops: vec![spawn, wrap] });
    }
}
