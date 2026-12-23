use super::{parent_of, rect};
use crate::{canvas_ops, inspector_panel::prefab::prefab_ops, state::EditorState};
use me_app::App;
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform, World};
use me_scene::{SceneLayer, SceneOp, TransactionBatch, UiLayoutElement, UiLayoutGroup};
use me_scene::transaction::{CanvasComponentEdit as Edit, CanvasSpawn, CanvasSpawnParent, reparent_local_preserving_world};
use std::collections::HashSet;

pub(super) fn movable_roots(state: &mut EditorState, app: &mut App, selection: &[Entity]) -> Option<Vec<Entity>> {
    if state.is_playing || selection.is_empty() { return None; }
    let rows = me_scene::selected_subtrees(&mut app.world, selection);
    let included: HashSet<_> = rows.iter().copied().collect();
    if included.is_empty() { return None; }
    let mut roots = Vec::new();
    for e in rows {
        let parent = parent_of(&app.world, e);
        if state.locked_entities.contains(&e.to_bits()) || parent.is_some_and(|p| state.locked_entities.contains(&p.to_bits())) {
            state.log("WARN", "Cannot move a hierarchy containing locked GameObjects");
            return None;
        }
        if parent.is_some_and(|p| included.contains(&p)) { continue; }
        if prefab_ops::child_locked(app, e) { prefab_ops::topology_feedback(state, e); return None; }
        roots.push(e);
    }
    (!roots.is_empty()).then_some(roots)
}

fn common_parent(world: &World, roots: &[Entity]) -> Option<(Option<Entity>, Entity)> {
    let path = |mut e| {
        let mut chain = Vec::new();
        let mut seen = HashSet::new();
        while let Some(parent) = parent_of(world, e) {
            if !seen.insert(parent) { return None; }
            chain.push(parent);
            e = parent;
        }
        chain.reverse();
        Some(chain)
    };
    let first = path(roots[0])?;
    let mut depth = first.len();
    for &root in &roots[1..] {
        depth = first[..depth].iter().zip(path(root)?).take_while(|(a, b)| **a == *b).count();
        if depth == 0 { break; }
    }
    Some((first[..depth].last().copied(), first.get(depth).copied().unwrap_or(roots[0])))
}

impl EditorState {
    pub fn create_empty_parent_selected(&mut self, app: &mut App) {
        let selection = self.capture_selection();
        let Some(roots) = movable_roots(self, app, selection.entities()) else { return; };
        let Some((parent, branch)) = common_parent(&app.world, &roots) else { return; };
        if !self.can_create_under(app, parent) { return; }
        let peers = canvas_ops::siblings(&app.world, parent);
        let Some(index) = peers.iter().position(|&e| e == branch) else { return; };
        let name = crate::scene_ops::create::sibling_name(&app.world, &peers, "GameObject");
        let layer = app.world.get::<SceneLayer>(roots[0]).map_or(0, |v| v.0);
        let Ok(mut locals) = roots.iter().map(|&e| reparent_local_preserving_world(&app.world, e, parent)).collect::<Result<Vec<_>, _>>() else { return; };
        let mut components = Vec::new();
        let mut edits = Vec::new();
        let mut pivot = Vec3::ZERO;
        if roots.iter().any(|&e| rect::is_control(&app.world, e)) {
            if !rect::preserve(self, app, &roots, parent, true, &mut edits) { return; }
            components.push(Edit::Rect(Some(canvas_ops::stretch_rect())));
            if parent.is_some_and(|p| app.world.get::<UiLayoutGroup>(p).is_some_and(|group| group.enabled)) {
                components.push(Edit::LayoutElement(Some(UiLayoutElement { ignore_layout: true, ..Default::default() })));
            }
        } else {
            let count = locals.len() as f32;
            for local in &locals { pivot += Vec3::from_array(local.translation) / count; }
            for local in &mut locals { local.translation = (Vec3::from_array(local.translation) - pivot).to_array(); }
        }
        if !pivot.is_finite() || locals.iter().any(|v| !v.translation.into_iter().chain(v.rotation).chain(v.scale).all(f32::is_finite)) { return; }
        let record = CanvasSpawn { name, layer, parent: parent.map(CanvasSpawnParent::Existing), local: LocalTransform::from_translation(pivot),
            sibling_index: peers.last().map_or(0, |&e| canvas_ops::order_key(&app.world, e).0.saturating_add(1)), components };
        let mut ops = vec![SceneOp::SpawnCanvas(vec![record])];
        ops.extend(roots.into_iter().zip(locals).enumerate().map(|(i, (e, local))| SceneOp::ReparentToSpawned {
            entity_bits: e.to_bits(), parent_index: 0, new_sibling_index: i as u32, new_local: local,
        }));
        ops.push(SceneOp::ReorderSpawned { index: 0, new_sibling_index: index as u32 });
        ops.extend(edits);
        self.commit_creation(app, TransactionBatch { label: "Create Empty Parent".into(), ops });
    }
}
