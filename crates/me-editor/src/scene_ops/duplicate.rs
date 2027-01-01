use crate::{inspector_panel::prefab::prefab_ops, selection::Selection, state::{EditorState, audio}};
use me_app::App;
use me_ecs::{Entity, LocalTransform, ParentEntity, With};
use me_scene::{PrefabInstanceNode, SceneName, SceneOp, SceneSubtree, TransactionBatch};
use std::collections::{HashMap, HashSet};

impl EditorState {
    fn capture_selected_hierarchy(&mut self, app: &mut App) -> Option<SceneSubtree> {
        let Some(tree) = SceneSubtree::capture_selection(&mut app.world, self.selected_entities()) else {
            self.log("WARN", "Cannot copy this GameObject. Select an authored scene entity.");
            return None;
        };
        // Scene records omit transient and transform-less rows. Deleting a prefab root
        // also removes linked members, even if a broken parent link detached them.
        let captured: HashSet<_> = tree.source_entities().collect();
        let mut links = app.world.query::<(Entity, Option<&ParentEntity>, Option<&PrefabInstanceNode>)>();
        let incomplete = links.iter(&app.world).any(|(entity, parent, prefab)| {
            !captured.contains(&entity) && (parent.is_some_and(|parent| captured.contains(&parent.0))
                || prefab.is_some_and(|node| captured.contains(&node.instance_root)))
        });
        if incomplete {
            self.log("WARN", "Cannot copy the complete hierarchy. No objects were changed.");
            return None;
        }
        Some(tree)
    }

    pub fn copy_selected_entity(&mut self, app: &mut App) {
        if self.is_playing { return; }
        let Some(tree) = self.capture_selected_hierarchy(app) else { return; };
        if let Err(error) = tree.validate_for_paste() {
            self.log("WARN", format!("Cannot copy this hierarchy: {error}"));
            return;
        }
        self.log("INFO", format!("Copied {} GameObject(s)", tree.root_indices().len()));
        self.copied_entity = Some(tree);
    }

    pub fn cut_selected_entity(&mut self, app: &mut App) {
        if self.is_playing { return; }
        let single = match self.selected_entities() { &[e] => Some(e), _ => None };
        if let Some(e) = single.filter(|&e| prefab_ops::child_locked(app, e)) {
            prefab_ops::topology_feedback(self, e);
            return;
        }
        let Some(mut tree) = self.capture_selected_hierarchy(app) else { return; };
        let sources: Vec<_> = tree.source_entities().collect();
        if let Some(e) = tree.root_indices().map(|i| sources[i]).find(|&e| prefab_ops::child_locked(app, e)) {
            prefab_ops::topology_feedback(self, e);
            return;
        }
        if let Err(error) = tree.validate_for_paste() {
            self.log("WARN", format!("Cannot copy this hierarchy: {error}"));
            return;
        }
        let count = tree.root_indices().len();
        if self.remove_hierarchies(app, sources) {
            tree.remember_cut(app.world.resource::<me_scene::TransactionLog>());
            self.copied_entity = Some(tree);
            self.log("INFO", format!("Cut {count} GameObject(s)"));
        }
    }

    pub fn delete_selected(&mut self, app: &mut App) {
        if self.is_playing { return; }
        let order = me_scene::selected_subtrees(&mut app.world, self.selected_entities());
        self.remove_hierarchies(app, order);
    }

    fn remove_hierarchies(&mut self, app: &mut App, order: Vec<Entity>) -> bool {
        let Some(active) = self.selected.filter(|_| !order.is_empty()) else { return false; };
        let mut roots = HashSet::new();
        let mut ops = Vec::with_capacity(order.len());
        for e in order {
            if self.locked_entities.contains(&e.to_bits()) {
                self.log("WARN", "Cannot delete a hierarchy containing locked GameObjects");
                return false;
            }
            if self.is_playing && crate::physics_2d::has_physics(&app.world, e) { return false; }
            if let Some(node) = app.world.get::<PrefabInstanceNode>(e) {
                if node.instance_root != e {
                    if roots.contains(&node.instance_root) { continue; }
                    prefab_ops::topology_feedback(self, e);
                    return false;
                }
                roots.insert(e);
            }
            ops.push(SceneOp::Despawn { entity_bits: e.to_bits() });
        }
        ops.reverse();
        let before = self.capture_selection();
        crate::color_picker::cancel_canvas_picker(app, self);
        crate::controls::terrain_brush::cancel(&mut self.tools.terrain_brush, Some(&mut app.world));
        let host = crate::scene_ik2d_overlay::host_for_deleted_target(self, app, active);
        if self.commit_tx(app, TransactionBatch { label: "delete_entity".into(), ops }).is_none() { return false; }
        audio::importer::invalidate_preview(self, app);
        self.select_entity(host.filter(|&e| app.world.get_entity(e).is_ok()), app);
        self.remember_hierarchy_selection(app, before);
        true
    }

    pub fn paste_entity(&mut self, as_child: bool, app: &mut App) {
        if self.is_playing { return; }
        let parent = if as_child { let Some(e) = self.selected else { return; }; Some(e) } else { None };
        let Some(mut tree) = self.copied_entity.clone() else { return; };
        tree.detach_missing_parents(&app.world);
        if self.insert_hierarchies(app, tree, parent, if as_child { "Paste As Child" } else { "Paste" })
            && let Some(clipboard) = &mut self.copied_entity
        {
            // The committed transaction keeps its own copy for undo/redo.
            clipboard.finish_cut();
        }
    }

    pub fn duplicate_selected(&mut self, app: &mut App) {
        if self.is_playing { return; }
        let single = match self.selected_entities() { &[e] => Some(e), _ => None };
        if let Some(e) = single.filter(|&e| prefab_ops::child_locked(app, e)) {
            prefab_ops::topology_feedback(self, e);
            return;
        }
        let Some(tree) = self.capture_selected_hierarchy(app) else { return; };
        let sources: Vec<_> = tree.source_entities().collect();
        if let Some(e) = tree.root_indices().map(|i| sources[i]).find(|&e| prefab_ops::child_locked(app, e)) {
            prefab_ops::topology_feedback(self, e);
            return;
        }
        let label = if tree.has_skinning_3d() { "Duplicate Skinned Mesh 3D" } else { "Duplicate Entity" };
        self.insert_hierarchies(app, tree, None, label);
    }

    fn insert_hierarchies(&mut self, app: &mut App, mut tree: SceneSubtree, parent: Option<Entity>, label: &str) -> bool {
        let parents: HashSet<_> = if let Some(e) = parent { HashSet::from([e]) } else { tree.root_parents().collect() };
        if parents.iter().any(|e| self.locked_entities.contains(&e.to_bits())) {
            self.log("WARN", "Cannot paste under a locked GameObject");
            return false;
        }
        // Preserve deterministic Defect 5 check: reject linked prefab child destinations with feedback.
        if let Some(e) = parent.filter(|&e| prefab_ops::child_locked(app, e))
            .or_else(|| parent.is_none().then(|| tree.root_parents().find(|&e| prefab_ops::child_locked(app, e))).flatten())
        {
            prefab_ops::topology_feedback(self, e);
            return false;
        }
        if let Some(parent) = parent && app.world.get::<LocalTransform>(parent).is_none() {
            self.log("WARN", "Cannot paste under a missing or invalid parent.");
            return false;
        }
        let mut names: HashMap<Option<Entity>, HashSet<String>> = HashMap::new();
        let mut existing = app.world.query_filtered::<(&SceneName, Option<&ParentEntity>), With<LocalTransform>>();
        for (name, p) in existing.iter(&app.world) {
            let p = p.map(|p| p.0);
            if p.is_none() && parent.is_none() || p.is_some_and(|e| parents.contains(&e)) {
                names.entry(p).or_default().insert(name.0.clone());
            }
        }
        if tree.root_indices().len() == 1 {
            let mut next_name = None;
            tree.rename_roots(|source, name| {
                let renamed = unique_sibling_name(names.entry(parent.or(source)).or_default(), name);
                if renamed != name { next_name = Some(renamed.clone()); }
                name.to_owned()
            });
            if let Some(name) = next_name { tree.rename_root(name); }
            // Inheriting the source index plus a fresh ordinal of zero can place a copy
            // before the source or inside an unrelated block of destination siblings.
            let dest = parent.or_else(|| tree.root_parents().next());
            tree.place_hierarchy_root(crate::canvas_ops::next_sibling(&app.world, dest), dest.is_none());
        } else {
            tree.rename_roots(|source, name| unique_sibling_name(names.entry(parent.or(source)).or_default(), name));
        }
        let roots: Vec<_> = tree.root_indices().collect();
        let before = self.capture_selection();
        let op = SceneOp::PasteSubtree { subtree: Box::new(tree), parent, root_offset: [0.0; 3] };
        if let Some(created) = self.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![op] }) {
            self.collapsed_nodes.remove(&crate::panels::SCENE_ROOT_KEY);
            for p in parents { self.collapsed_nodes.remove(&p.to_bits()); }
            let selected = Selection::group(roots.into_iter().map(|i| created[i]).collect());
            if let Some(primary) = selected.active() {
                let mut order = selected.entities().to_vec();
                if order.len() > 1 {
                    self.select_entities(selected, app);
                } else {
                    self.select_entity(order.pop().or(Some(primary)), app);
                }
            }
            self.remember_hierarchy_selection(app, before);
            self.script_ui.reveal_hierarchy.set(self.selected);
            return true;
        }
        false
    }
}

pub(super) fn unique_sibling_name(used: &mut HashSet<String>, name: &str) -> String {
    if used.insert(name.into()) { return name.into(); }
    let (base, mut index) = name.strip_suffix(')').and_then(|s| s.rsplit_once(" ("))
        .and_then(|(base, n)| Some((base, n.parse::<u32>().ok()? as u64))).unwrap_or((name, 0));
    loop {
        index += 1;
        let candidate = format!("{base} ({index})");
        if used.insert(candidate.clone()) { return candidate; }
    }
}
