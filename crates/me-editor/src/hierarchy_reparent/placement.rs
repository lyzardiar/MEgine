use super::{parent_of, rect};
use crate::{canvas_ops, inspector_panel::prefab::prefab_ops, state::EditorState};
use me_app::App;
use me_ecs::{Entity, LocalTransform, tilemap::Tilemap};
use me_scene::{SceneOp, TransactionBatch, TransientSceneEntity, transaction::{reparent_local_preserving_world, validate_reparent}};
use std::collections::HashSet;

#[derive(Default)]
pub(crate) struct DragSet {
    selection: Vec<Entity>,
    pub(super) roots: Vec<Entity>,
    error: Option<PlacementError>,
}

#[derive(Clone, Copy)]
pub(super) enum PlacementError {
    Prefab(Entity),
    Other(&'static str),
}

impl PlacementError {
    pub(super) fn message(self) -> &'static str {
        match self { Self::Prefab(_) => "Unpack the prefab before changing its children", Self::Other(message) => message }
    }
}

const LOCKED: &str = "Unlock the GameObject before moving it";
const UNAVAILABLE: &str = "The selection changed. Drag again";
const CYCLE: &str = "Invalid Parent: choose a row outside the selection";
const PLAYING: &str = "Stop playback before moving GameObjects";

fn collect(state: &EditorState, app: &mut App, selection: &[Entity]) -> Result<Vec<Entity>, PlacementError> {
    use PlacementError::{Other, Prefab};
    if state.is_playing { return Err(Other(PLAYING)); }
    let world = &mut app.world;
    if selection.is_empty() || selection.iter().any(|&e| world.get::<TransientSceneEntity>(e).is_some()
        || world.get::<LocalTransform>(e).is_none() && world.get::<Tilemap>(e).is_none()) { return Err(Other(UNAVAILABLE)); }
    if let &[e] = selection && state.locked_entities.is_empty() {
        return if prefab_ops::child_locked(app, e) { Err(Prefab(e)) } else { Ok(vec![e]) };
    }
    // Include Tilemap rows without a LocalTransform and check locked descendants even under collapsed parents.
    let mut included: HashSet<_> = selection.iter().copied().collect();
    let mut roots = Vec::new();
    for e in me_scene::scene_preorder(world) {
        if world.get::<TransientSceneEntity>(e).is_some() { continue; }
        let parent = parent_of(world, e);
        let nested = parent.is_some_and(|p| included.contains(&p));
        if !nested && !included.contains(&e) { continue; }
        if state.locked_entities.contains(&e.to_bits()) || parent.is_some_and(|p| state.locked_entities.contains(&p.to_bits())) { return Err(Other(LOCKED)); }
        if nested { included.insert(e); } else { roots.push(e); }
    }
    if roots.is_empty() { return Err(Other(UNAVAILABLE)); }
    if let Some(&e) = roots.iter().find(|&&e| prefab_ops::child_locked(app, e)) { return Err(Prefab(e)); }
    Ok(roots)
}

pub(super) fn movable_roots(state: &mut EditorState, app: &mut App, selection: &[Entity]) -> Option<Vec<Entity>> {
    collect(state, app, selection).map_err(|error| {
        if let PlacementError::Prefab(e) = error { prefab_ops::topology_feedback(state, e); } else { state.log("WARN", error.message()); }
    }).ok()
}

pub(crate) fn begin(state: &mut EditorState, app: &mut App, entity: Entity) {
    let selection = state.selected_entities().to_vec();
    let members = if selection.contains(&entity) { &selection[..] } else { std::slice::from_ref(&entity) };
    let result = collect(state, app, members);
    state.hier_drag_entity = Some(entity);
    state.hier_drag_set = match result {
        Ok(roots) => DragSet { selection, roots, error: None },
        Err(error) => DragSet { selection, roots: Vec::new(), error: Some(error) },
    };
}

fn destination(app: &App, target: Option<Entity>, edge: i8) -> Option<Entity> {
    if edge == 0 { target } else { target.and_then(|e| parent_of(&app.world, e)) }
}

pub(super) fn problem(state: &EditorState, app: &App, target: Option<Entity>, edge: i8) -> Option<PlacementError> {
    use PlacementError::{Other, Prefab};
    if state.is_playing { return Some(Other(PLAYING)); }
    let set = &state.hier_drag_set;
    if set.selection != state.selected_entities() { return Some(Other(UNAVAILABLE)); }
    match set.error {
        Some(Prefab(e)) if !prefab_ops::child_locked(app, e) => return Some(Other(UNAVAILABLE)),
        Some(error) => return Some(error),
        None if set.roots.is_empty() => return Some(Other(UNAVAILABLE)),
        None => {}
    }
    if set.roots.iter().any(|&e| validate_reparent(&app.world, e, target).is_err()) { return Some(Other(CYCLE)); }
    if let Some(p) = destination(app, target, edge) {
        if state.locked_entities.contains(&p.to_bits()) { return Some(Other(LOCKED)); }
        if prefab_ops::child_locked(app, p) { return Some(Prefab(p)); }
    }
    None
}

pub(super) fn drop_rows(state: &mut EditorState, app: &mut App, entity: Entity, target: Option<Entity>, edge: i8) {
    let selection = state.capture_selection();
    let members = if selection.entities().contains(&entity) { selection.entities() } else { std::slice::from_ref(&entity) };
    let Some(roots) = movable_roots(state, app, members) else { return; };
    if roots != state.hier_drag_set.roots { return; }
    place(state, app, &roots, destination(app, target, edge), target.filter(|_| edge != 0), edge > 0);
}

fn place(state: &mut EditorState, app: &mut App, roots: &[Entity], parent: Option<Entity>, target: Option<Entity>, after: bool) {
    if roots.is_empty() || !state.can_create_under(app, parent) { return; }
    let peers = canvas_ops::siblings(&app.world, parent);
    let mut index = if let Some(target) = target {
        let Some(i) = peers.iter().position(|&p| p == target) else { return; };
        i + usize::from(after)
    } else { peers.len() };
    let before: HashSet<_> = peers[..index].iter().copied().collect();
    let first = index - roots.iter().filter(|e| before.contains(e)).count();
    if peers.get(first..first + roots.len()) == Some(roots) { return; }
    let mut ops = Vec::new();
    if !rect::preserve(state, app, roots, parent, false, &mut ops) { return; }
    // A row already above the insertion point is removed before the transaction inserts it.
    let mut reparent = false;
    for &e in roots {
        if before.contains(&e) { index -= 1; }
        let entity_bits = e.to_bits();
        let new_sibling_index = index as u32;
        index += 1;
        ops.push(if parent_of(&app.world, e) == parent {
            SceneOp::ReorderSibling { entity_bits, new_sibling_index }
        } else {
            let Ok(new_local) = reparent_local_preserving_world(&app.world, e, parent) else { return; };
            reparent = true;
            SceneOp::ReparentEntity { entity_bits, new_parent_bits: parent.map(Entity::to_bits), new_sibling_index, new_local }
        });
    }
    let label = if !reparent { "Reorder Siblings" } else if parent.is_some() { "Reparent" } else { "Detach to Root" };
    if state.commit_tx(app, TransactionBatch { label: label.into(), ops }).is_some() {
        state.collapsed_nodes.remove(&parent.map_or(crate::panels::SCENE_ROOT_KEY, Entity::to_bits));
    }
}

impl EditorState {
    pub fn unparent_selected(&mut self, app: &mut App) {
        let selection = self.capture_selection();
        let Some(mut roots) = movable_roots(self, app, selection.entities()) else { return; };
        roots.retain(|&e| parent_of(&app.world, e).is_some());
        place(self, app, &roots, None, None, false);
    }

    pub(crate) fn drop_sibling(&mut self, app: &mut App, entity: Entity, target: Entity, after: bool) {
        let Some(roots) = movable_roots(self, app, &[entity]) else { return; };
        if validate_reparent(&app.world, entity, Some(target)).is_ok() {
            place(self, app, &roots, parent_of(&app.world, target), Some(target), after);
        }
    }

    pub(crate) fn move_sibling(&mut self, app: &mut App, delta: isize) {
        let selection = self.capture_selection();
        let Some(roots) = movable_roots(self, app, selection.entities()) else { return; };
        let moving: HashSet<_> = roots.iter().copied().collect();
        let mut parents = HashSet::new();
        let mut ops = Vec::new();
        for e in roots {
            let parent = parent_of(&app.world, e);
            if !parents.insert(parent) { continue; }
            let mut peers = canvas_ops::siblings(&app.world, parent);
            for step in 0..peers.len() {
                let i = if delta < 0 { step } else { peers.len() - 1 - step };
                if !moving.contains(&peers[i]) { continue; }
                let Some(j) = i.checked_add_signed(delta).filter(|&j| j < peers.len() && !moving.contains(&peers[j])) else { continue; };
                ops.push(SceneOp::ReorderSibling { entity_bits: peers[i].to_bits(), new_sibling_index: j as u32 });
                peers.swap(i, j);
            }
        }
        if !ops.is_empty() { self.commit_tx(app, TransactionBatch { label: "Reorder Siblings".into(), ops }); }
    }
}
