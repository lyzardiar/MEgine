use crate::{inspector_panel::prefab::prefab_ops, selection::Selection, state::{EditorState, audio}};
use me_app::App;
use me_ecs::{Entity, LocalTransform, ParentEntity, With};
use me_scene::{PrefabInstanceNode, SceneName, SceneOp, SceneSubtree, TransactionBatch};
use std::collections::{HashMap, HashSet};

impl EditorState {
    pub fn copy_selected_entity(&mut self, app: &mut App) {
        if let Some(tree) = SceneSubtree::capture_selection(&mut app.world, self.selected_entities()) {
            self.log("INFO", format!("Copied {} GameObject(s)", tree.root_indices().len()));
            self.copied_entity = Some(tree);
        }
    }

    pub fn cut_selected_entity(&mut self, app: &mut App) {
        let Some(tree) = SceneSubtree::capture_selection(&mut app.world, self.selected_entities()) else { return; };
        if self.remove_hierarchies(app, tree.source_entities().collect()) { self.copied_entity = Some(tree); }
    }

    pub fn delete_selected(&mut self, app: &mut App) {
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
        let host = crate::scene_ik2d_overlay::host_for_deleted_target(self, app, active);
        if self.commit_tx(app, TransactionBatch { label: "delete_entity".into(), ops }).is_none() { return false; }
        audio::importer::invalidate_preview(self, app);
        self.select_entity(host.filter(|&e| app.world.get_entity(e).is_ok()), app);
        self.remember_hierarchy_selection(app, before);
        true
    }

    pub fn paste_entity(&mut self, as_child: bool, app: &mut App) {
        let parent = if as_child { let Some(e) = self.selected else { return; }; Some(e) } else { None };
        let Some(mut tree) = self.copied_entity.clone() else { return; };
        tree.detach_missing_parents(&app.world);
        self.insert_hierarchies(app, tree, parent, if as_child { "Paste As Child" } else { "Paste" });
    }

    pub fn duplicate_selected(&mut self, app: &mut App) {
        let Some(tree) = SceneSubtree::capture_selection(&mut app.world, self.selected_entities()) else { return; };
        let label = if tree.has_skinning_3d() { "Duplicate Skinned Mesh 3D" } else { "Duplicate Entity" };
        self.insert_hierarchies(app, tree, None, label);
    }

    fn insert_hierarchies(&mut self, app: &mut App, mut tree: SceneSubtree, parent: Option<Entity>, label: &str) {
        let parents: HashSet<_> = if let Some(e) = parent { HashSet::from([e]) } else { tree.root_parents().collect() };
        if parents.iter().any(|e| self.locked_entities.contains(&e.to_bits())) {
            self.log("WARN", "Cannot paste under a locked GameObject");
            return;
        }
        if let Some(e) = parent.filter(|&e| prefab_ops::child_locked(app, e))
            .or_else(|| parent.is_none().then(|| tree.root_parents().find(|&e| prefab_ops::child_locked(app, e))).flatten())
        {
            prefab_ops::topology_feedback(self, e);
            return;
        }
        let mut names: HashMap<Option<Entity>, HashSet<String>> = HashMap::new();
        let mut existing = app.world.query_filtered::<(&SceneName, Option<&ParentEntity>), With<LocalTransform>>();
        for (name, p) in existing.iter(&app.world) {
            let p = p.map(|p| p.0);
            if p.is_none() && parent.is_none() || p.is_some_and(|e| parents.contains(&e)) { names.entry(p).or_default().insert(name.0.clone()); }
        }
        tree.rename_roots(|source, name| unique_sibling_name(names.entry(parent.or(source)).or_default(), name));
        let roots: Vec<_> = tree.root_indices().collect();
        let before = self.capture_selection();
        let op = SceneOp::PasteSubtree { subtree: Box::new(tree), parent, root_offset: [0.0; 3] };
        if let Some(created) = self.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![op] }) {
            for p in parents { self.collapsed_nodes.remove(&p.to_bits()); }
            self.select_entities(Selection::group(roots.into_iter().map(|i| created[i]).collect()), app);
            self.remember_hierarchy_selection(app, before);
            self.script_ui.reveal_hierarchy.set(self.selected);
        }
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
