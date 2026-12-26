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

enum Children {
    One(Entity),
    Many(Vec<Entity>),
}

impl Children {
    fn push(&mut self, entity: Entity) {
        match self {
            Self::One(first) => {
                let mut siblings = Vec::with_capacity(4);
                siblings.extend([*first, entity]);
                *self = Self::Many(siblings);
            }
            Self::Many(siblings) => siblings.push(entity),
        }
    }
}

type SiblingKey = (u32, usize, u32);

fn sort_siblings(world: &World, siblings: &mut [Entity], keys: &mut Vec<(SiblingKey, Entity)>) {
    match siblings {
        [] | [_] => return,
        [first, second] => {
            if crate::canvas_ops::order_key(world, *second) < crate::canvas_ops::order_key(world, *first) {
                std::mem::swap(first, second);
            }
            return;
        }
        _ => {}
    }
    keys.clear();
    keys.extend(siblings.iter().map(|&entity| (crate::canvas_ops::order_key(world, entity), entity)));
    if keys.is_sorted_by(|left, right| left.0 <= right.0) { return; }
    keys.sort_unstable_by_key(|entry| entry.0);
    for (sibling, &(_, sorted)) in siblings.iter_mut().zip(keys.iter()) { *sibling = sorted; }
}

pub(super) fn rows(world: &World, state: &EditorState, entities: &[Entity]) -> Vec<Row> {
    if !state.hierarchy_search.trim().is_empty() {
        return entities.iter().map(|&entity| Row { entity: Some(entity), depth: 0, has_children: false }).collect();
    }
    let mut rows = vec![Row { entity: None, depth: 0, has_children: false }];
    if state.collapsed_nodes.contains(&SCENE_ROOT_KEY) { return rows; }

    let members: HashSet<_> = entities.iter().copied().collect();
    let mut roots = Vec::new();
    let mut children: HashMap<Entity, Children> = HashMap::new();
    for &entity in entities {
        match world.get::<ParentEntity>(entity) {
            Some(&ParentEntity(parent)) if members.contains(&parent) => { children.entry(parent).and_modify(|siblings| siblings.push(entity)).or_insert(Children::One(entity)); }
            _ => roots.push(entity),
        }
    }
    let mut keys = Vec::new();
    sort_siblings(world, &mut roots, &mut keys);
    let mut stack: Vec<_> = roots.into_iter().rev().map(|entity| (entity, 1)).collect();
    while let Some((entity, depth)) = stack.pop() {
        let descendants = children.get_mut(&entity);
        rows.push(Row { entity: Some(entity), depth, has_children: descendants.is_some() });
        if state.collapsed_nodes.contains(&entity.to_bits()) { continue; }
        match descendants {
            Some(Children::One(child)) => stack.push((*child, depth + 1)),
            Some(Children::Many(siblings)) => {
                sort_siblings(world, siblings, &mut keys);
                stack.extend(siblings.iter().rev().map(|&child| (child, depth + 1)));
            }
            None => {}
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
