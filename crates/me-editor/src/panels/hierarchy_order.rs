//! Row ordering shared by the Hierarchy tree and keyboard navigation.

use super::{SCENE_ROOT_KEY, hierarchy_search};
use crate::state::{EditorState, FocusPanel};
use me_app::App;
use me_ecs::{Entity, FromWorld, ParentEntity, Resource, SiblingIndex, SiblingOrdinal, World, bevy_ecs::{self, query::QueryState}, sibling_sort_key};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub(super) struct Row {
    pub(super) entity: Option<Entity>,
    pub(super) depth: usize,
    pub(super) has_children: bool,
}

pub(super) struct Rows {
    pub(super) entities: Vec<Entity>,
    pub(super) flat: Vec<Row>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Candidate {
    entity: Entity,
    parent: Option<Entity>,
    index: Option<SiblingIndex>,
    ordinal: Option<SiblingOrdinal>,
}

impl Candidate {
    fn sort_key(&self) -> (u32, usize, u32) { sibling_sort_key(self.entity, self.index.as_ref(), self.ordinal.as_ref()) }
}

type CandidateQuery = (Entity, Option<&'static ParentEntity>, Option<&'static SiblingIndex>, Option<&'static SiblingOrdinal>);

#[derive(Resource)]
struct RowCache {
    query: QueryState<CandidateQuery, hierarchy_search::SceneEntities>,
    candidates: Vec<Candidate>,
    collapsed: HashSet<u64>,
    rows: Option<Arc<Rows>>,
}

impl FromWorld for RowCache {
    fn from_world(world: &mut World) -> Self {
        Self { query: world.query_filtered(), candidates: Vec::new(), collapsed: HashSet::new(), rows: None }
    }
}

impl RowCache {
    fn rows(&mut self, world: &World, state: &EditorState) -> Arc<Rows> {
        let candidate = |(entity, parent, index, ordinal): (Entity, Option<&ParentEntity>, Option<&SiblingIndex>, Option<&SiblingOrdinal>)| Candidate {
            entity, parent: parent.map(|parent| parent.0), index: index.copied(), ordinal: ordinal.copied(),
        };
        if let Some(rows) = &self.rows && self.collapsed == state.collapsed_nodes
            && self.query.iter(world).map(candidate).eq(self.candidates.iter().copied())
        {
            return Arc::clone(rows);
        }
        self.candidates.clear();
        self.candidates.extend(self.query.iter(world).map(candidate));
        self.collapsed.clone_from(&state.collapsed_nodes);
        let rows = Arc::new(Rows {
            entities: self.candidates.iter().map(|candidate| candidate.entity).collect(),
            flat: tree_rows(&self.candidates, &self.collapsed),
        });
        self.rows = Some(Arc::clone(&rows));
        rows
    }
}

enum Children<'a> {
    One(&'a Candidate),
    Many(Vec<&'a Candidate>),
}

impl<'a> Children<'a> {
    fn push(&mut self, entity: &'a Candidate) {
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

fn scene_root_row() -> Row { Row { entity: None, depth: 0, has_children: false } }

fn tree_rows(candidates: &[Candidate], collapsed: &HashSet<u64>) -> Vec<Row> {
    let mut rows = vec![scene_root_row()];
    let members: HashSet<_> = candidates.iter().map(|candidate| candidate.entity).collect();
    let mut roots = Vec::new();
    let mut children: HashMap<Entity, Children> = HashMap::new();
    for candidate in candidates {
        match candidate.parent {
            Some(parent) if members.contains(&parent) => { children.entry(parent).and_modify(|siblings| siblings.push(candidate)).or_insert(Children::One(candidate)); }
            _ => roots.push(candidate),
        }
    }
    roots.sort_unstable_by_key(|candidate| candidate.sort_key());
    let mut stack: Vec<_> = roots.into_iter().rev().map(|candidate| (candidate, 1)).collect();
    while let Some((candidate, depth)) = stack.pop() {
        let descendants = children.get_mut(&candidate.entity);
        rows.push(Row { entity: Some(candidate.entity), depth, has_children: descendants.is_some() });
        if collapsed.contains(&candidate.entity.to_bits()) { continue; }
        match descendants {
            Some(Children::One(child)) => stack.push((*child, depth + 1)),
            Some(Children::Many(siblings)) => {
                siblings.sort_unstable_by_key(|candidate| candidate.sort_key());
                stack.extend(siblings.iter().rev().map(|&child| (child, depth + 1)));
            }
            None => {}
        }
    }
    rows
}

pub(super) fn rows(app: &mut App, state: &EditorState) -> Arc<Rows> {
    if !state.hierarchy_search.trim().is_empty() {
        let entities = hierarchy_search::entities(app, state);
        let flat = entities.iter().map(|&entity| Row { entity: Some(entity), depth: 0, has_children: false }).collect();
        return Arc::new(Rows { entities, flat });
    }
    if state.collapsed_nodes.contains(&SCENE_ROOT_KEY) {
        return Arc::new(Rows { entities: hierarchy_search::entities(app, state), flat: vec![scene_root_row()] });
    }
    app.world.init_resource::<RowCache>();
    app.world.resource_scope(|world, mut cache: me_ecs::Mut<RowCache>| cache.rows(world, state))
}

pub(crate) fn selectable(app: &mut App, state: &EditorState) -> Vec<Entity> {
    if state.show_sidebar_assets && state.fold_hierarchy { return Vec::new(); }
    // Fold actions and successive keys can arrive before a redraw updates the hit tree.
    rows(app, state).flat.iter().filter_map(|row| row.entity).collect()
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
