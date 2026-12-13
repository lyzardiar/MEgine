//! Row ordering shared by the Hierarchy tree and keyboard navigation.

use super::{SCENE_ROOT_KEY, hierarchy_search};
use crate::state::{EditorState, FocusPanel};
use me_app::App;
use me_ecs::{Entity, ParentEntity, World};
use std::collections::{HashMap, HashSet};

pub(super) struct Row {
    pub(super) entity: Option<Entity>,
    pub(super) depth: usize,
    pub(super) has_children: bool,
}

pub(super) fn rows(world: &World, state: &EditorState, entities: &[Entity]) -> Vec<Row> {
    if !state.hierarchy_search.trim().is_empty() {
        return entities.iter().map(|&entity| Row { entity: Some(entity), depth: 0, has_children: false }).collect();
    }
    let mut rows = vec![Row { entity: None, depth: 0, has_children: false }];
    if state.collapsed_nodes.contains(&SCENE_ROOT_KEY) { return rows; }

    let members: HashSet<_> = entities.iter().copied().collect();
    let mut roots = Vec::new();
    let mut children: HashMap<Entity, Vec<Entity>> = HashMap::new();
    for &entity in entities {
        match world.get::<ParentEntity>(entity) {
            Some(&ParentEntity(parent)) if members.contains(&parent) => children.entry(parent).or_default().push(entity),
            _ => roots.push(entity),
        }
    }
    roots.sort_unstable_by_key(|&entity| crate::canvas_ops::order_key(world, entity));
    let mut stack: Vec<_> = roots.into_iter().rev().map(|entity| (entity, 1)).collect();
    while let Some((entity, depth)) = stack.pop() {
        let descendants = children.get_mut(&entity);
        rows.push(Row { entity: Some(entity), depth, has_children: descendants.is_some() });
        if !state.collapsed_nodes.contains(&entity.to_bits()) && let Some(descendants) = descendants {
            descendants.sort_unstable_by_key(|&child| crate::canvas_ops::order_key(world, child));
            stack.extend(descendants.iter().rev().map(|&child| (child, depth + 1)));
        }
    }
    rows
}

pub(crate) fn selectable(app: &mut App, state: &EditorState) -> Vec<Entity> {
    if state.show_sidebar_assets && state.fold_hierarchy { return Vec::new(); }
    // Fold actions and successive keys can arrive before a redraw updates the hit tree.
    let entities = hierarchy_search::entities(app, state);
    rows(&app.world, state, &entities).into_iter().filter_map(|row| row.entity).collect()
}

pub(crate) fn expand_ancestors(world: &World, state: &mut EditorState, mut entity: Entity) {
    for _ in 0..world.entities().len() {
        let Some(&ParentEntity(parent)) = world.get::<ParentEntity>(entity) else { break };
        state.collapsed_nodes.remove(&parent.to_bits());
        entity = parent;
    }
}

pub(crate) fn reveal_selection(app: &App, state: &mut EditorState) {
    if state.focus_panel != FocusPanel::Hierarchy { return; }
    let Some(entity) = state.selected else { return; };
    state.fold_hierarchy = false;
    if state.hierarchy_search.trim().is_empty() {
        state.collapsed_nodes.remove(&SCENE_ROOT_KEY);
        expand_ancestors(&app.world, state, entity);
    }
    state.script_ui.reveal_hierarchy.set(Some(entity));
}
