//! Hierarchical 3D Animation Sub-State Machine with nested groups, scoped AnyState,
//! GroupEntry, ViaExit, crossfade durations, and strict graph validation.

use super::sub_state_machine_2d::{valid_condition, valid_graph_name_2d};
use super::{AnimatorController, AnimatorParam, AnimatorParamValue, AnimatorStateNode, AnimatorTransition, ParamCondition};
use crate::anim2d::TransitionBlend2D;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, hash_map::DefaultHasher};
use std::hash::{Hash, Hasher};

pub type GraphId3D = u64;

pub const MAX_GROUP_DEPTH_3D: usize = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum GraphScope3D {
    #[default]
    Root,
    Group(GraphId3D),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum GraphEntry3D {
    Leaf(GraphId3D),
    GroupEntry(GraphId3D),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum GraphSource3D {
    Leaf(GraphId3D),
    AnyState(GraphScope3D),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum GraphTarget3D {
    Leaf(GraphId3D),
    GroupEntry(GraphId3D),
    ViaExit(GraphEntry3D),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct GraphLeaf3D {
    pub id: GraphId3D,
    pub state: String,
    pub scope: GraphScope3D,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct GraphGroup3D {
    pub id: GraphId3D,
    pub name: String,
    #[serde(default)]
    pub parent: GraphScope3D,
    pub position: [f32; 2],
    pub entry_pos: [f32; 2],
    pub exit_pos: [f32; 2],
    pub any_state_pos: [f32; 2],
    pub default_entry: Option<GraphEntry3D>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct GraphEdge3D {
    pub id: GraphId3D,
    pub source: GraphSource3D,
    pub target: GraphTarget3D,
    pub duration: f32,
    pub has_exit_time: bool,
    pub exit_time: f32,
    pub condition: Option<ParamCondition>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct SubStateMachine3D {
    pub next_id: GraphId3D,
    pub root_entry: Option<GraphEntry3D>,
    pub groups: Vec<GraphGroup3D>,
    pub leaves: Vec<GraphLeaf3D>,
    pub edges: Vec<GraphEdge3D>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphIssue3D {
    pub id: Option<GraphId3D>,
    pub field: String,
    pub detail: &'static str,
}

impl std::fmt::Display for GraphIssue3D {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "sub_state_machine_3d.{}", self.field)?;
        if let Some(id) = self.id {
            write!(f, " [ID {id}]")?;
        }
        write!(f, ": {}", self.detail)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ResolvedGraphEdge3D {
    source: GraphSource3D,
    source_state: Option<usize>,
    pub target_state: usize,
    pub duration: f32,
}

impl ResolvedGraphEdge3D {
    pub fn source(self) -> GraphSource3D {
        self.source
    }

    pub fn source_state(self) -> Option<usize> {
        self.source_state
    }

    pub fn matches(self, state: usize, scope: GraphScope3D, resolved: &ResolvedGraph3D) -> bool {
        match self.source {
            GraphSource3D::Leaf(_) => self.source_state == Some(state),
            GraphSource3D::AnyState(required) => {
                resolved.scope_is_in(scope, required) && state != self.target_state
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct ResolvedGraph3D {
    pub entry: Option<usize>,
    pub issues: Vec<GraphIssue3D>,
    pub leaves: BTreeMap<GraphId3D, (usize, GraphScope3D)>,
    pub group_parents: BTreeMap<GraphId3D, GraphScope3D>,
    pub group_entries: BTreeMap<GraphId3D, usize>,
    pub edges: Vec<Option<ResolvedGraphEdge3D>>,
}

impl ResolvedGraph3D {
    pub fn state_identity(&self, index: usize) -> Option<(GraphId3D, GraphScope3D)> {
        self.leaves.iter().find_map(|(&id, &(state, scope))| (state == index).then_some((id, scope)))
    }

    /// Returns true if `scope` is equal to `required` or nested inside `required`.
    pub fn scope_is_in(&self, scope: GraphScope3D, required: GraphScope3D) -> bool {
        if required == GraphScope3D::Root || scope == required {
            return true;
        }
        let mut cursor = scope;
        let mut steps = 0;
        while let GraphScope3D::Group(id) = cursor {
            if cursor == required {
                return true;
            }
            let Some(&parent) = self.group_parents.get(&id) else {
                return false;
            };
            cursor = parent;
            steps += 1;
            if steps > MAX_GROUP_DEPTH_3D {
                return false;
            }
        }
        false
    }

    pub fn reachable(&self) -> BTreeSet<usize> {
        let mut seen = BTreeSet::new();
        let mut todo: Vec<_> = self.entry.into_iter().collect();
        while let Some(state) = todo.pop() {
            if !seen.insert(state) {
                continue;
            }
            let Some((_, scope)) = self.state_identity(state) else {
                continue;
            };
            todo.extend(
                self.edges
                    .iter()
                    .flatten()
                    .filter(|edge| edge.matches(state, scope, self))
                    .map(|edge| edge.target_state),
            );
        }
        seen
    }
}

fn issue(issues: &mut Vec<GraphIssue3D>, id: Option<GraphId3D>, field: impl Into<String>, detail: &'static str) {
    issues.push(GraphIssue3D { id: id.filter(|id| *id != 0), field: field.into(), detail });
}

fn entry_id(entry: GraphEntry3D) -> GraphId3D {
    match entry {
        GraphEntry3D::Leaf(id) | GraphEntry3D::GroupEntry(id) => id,
    }
}

impl SubStateMachine3D {
    pub fn empty() -> Self {
        Self { next_id: 1, root_entry: None, groups: Vec::new(), leaves: Vec::new(), edges: Vec::new() }
    }

    pub fn allocate(&mut self) -> Result<GraphId3D, String> {
        let id = self.next_id;
        self.next_id = id.checked_add(1).filter(|_| id != 0).ok_or("Animator 3D graph IDs exhausted or invalid")?;
        Ok(id)
    }

    pub fn group_path(&self, scope: GraphScope3D) -> Vec<GraphId3D> {
        let mut path = Vec::new();
        let mut seen = BTreeSet::new();
        let mut cursor = scope;
        while let GraphScope3D::Group(id) = cursor {
            if path.len() >= MAX_GROUP_DEPTH_3D || !seen.insert(id) {
                break;
            }
            let Some(group) = self.groups.iter().find(|g| g.id == id) else {
                break;
            };
            path.push(id);
            cursor = group.parent;
        }
        path.reverse();
        path
    }

    pub fn scope_path_for_state(&self, state_name: &str) -> Vec<String> {
        let Some(leaf) = self.leaves.iter().find(|leaf| leaf.state == state_name) else {
            return Vec::new();
        };
        self.group_path(leaf.scope)
            .into_iter()
            .filter_map(|id| self.groups.iter().find(|g| g.id == id).map(|g| g.name.clone()))
            .collect()
    }

    pub fn resolve(&self, states: &[AnimatorStateNode], parameters: &[AnimatorParam]) -> ResolvedGraph3D {
        let mut issues = Vec::new();
        let mut ids = BTreeMap::new();
        for id in self.groups.iter().map(|x| x.id).chain(self.leaves.iter().map(|x| x.id)).chain(self.edges.iter().map(|x| x.id)) {
            *ids.entry(id).or_insert(0usize) += 1;
        }
        let valid_id = |id| id != 0 && id < self.next_id && ids.get(&id) == Some(&1);
        if self.next_id == 0 {
            issue(&mut issues, None, "next_id", "invalid allocation watermark");
        }

        // Collect valid-ID groups and check sibling name collisions against groups and leaves.
        let mut leaf_names_by_scope: BTreeSet<(GraphScope3D, &str)> = BTreeSet::new();
        for leaf in &self.leaves {
            leaf_names_by_scope.insert((leaf.scope, leaf.state.as_str()));
        }
        let mut group_names_by_scope: BTreeMap<(GraphScope3D, &str), usize> = BTreeMap::new();
        for group in &self.groups {
            *group_names_by_scope.entry((group.parent, group.name.as_str())).or_insert(0) += 1;
        }
        let mut groups_by_id: BTreeMap<GraphId3D, (usize, &GraphGroup3D)> = BTreeMap::new();
        for (i, group) in self.groups.iter().enumerate() {
            if !valid_id(group.id) {
                issue(&mut issues, Some(group.id), format!("groups[{i}].id"), "ambiguous or invalid ID");
                continue;
            }
            if !group.position.into_iter().chain(group.entry_pos).chain(group.exit_pos).chain(group.any_state_pos).all(f32::is_finite) {
                issue(&mut issues, Some(group.id), format!("groups[{i}].position"), "non-finite group node position");
            }
            if !valid_graph_name_2d(&group.name)
                || group_names_by_scope[&(group.parent, group.name.as_str())] != 1
                || leaf_names_by_scope.contains(&(group.parent, group.name.as_str()))
            {
                issue(&mut issues, Some(group.id), format!("groups[{i}].name"), "invalid or conflicting group name");
            }
            groups_by_id.insert(group.id, (i, group));
        }

        // Validate group parent hierarchy: existing parent, cycle-free, depth <= MAX_GROUP_DEPTH_3D.
        let mut group_parents = BTreeMap::new();
        for (&gid, &(i, group)) in &groups_by_id {
            let mut cursor = group.parent;
            let mut depth = 1usize;
            let mut visited = BTreeSet::new();
            visited.insert(gid);
            let mut bad_detail: Option<&'static str> = None;
            while let GraphScope3D::Group(pid) = cursor {
                if !visited.insert(pid) {
                    bad_detail = Some("cycle in group parent hierarchy");
                    break;
                }
                let Some(&(_, parent)) = groups_by_id.get(&pid) else {
                    bad_detail = Some("missing or ambiguous parent group");
                    break;
                };
                depth += 1;
                if depth > MAX_GROUP_DEPTH_3D {
                    bad_detail = Some("group nesting exceeds maximum depth");
                    break;
                }
                cursor = parent.parent;
            }
            if let Some(detail) = bad_detail {
                issue(&mut issues, Some(gid), format!("groups[{i}].parent"), detail);
            } else {
                group_parents.insert(gid, group.parent);
            }
        }

        // Validate leaves and 1:1 binding with `states`.
        let mut state_indices: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        let mut bindings = BTreeMap::new();
        for (i, state) in states.iter().enumerate() {
            state_indices.entry(&state.name).or_default().push(i);
        }
        for leaf in &self.leaves {
            *bindings.entry(leaf.state.as_str()).or_insert(0usize) += 1;
        }
        let mut leaves = BTreeMap::new();
        for (i, leaf) in self.leaves.iter().enumerate() {
            if !valid_id(leaf.id) {
                issue(&mut issues, Some(leaf.id), format!("leaves[{i}].id"), "ambiguous or invalid ID");
                continue;
            }
            let indices = state_indices.get(leaf.state.as_str()).map(Vec::as_slice).unwrap_or_default();
            if let &[index] = indices
                && bindings[leaf.state.as_str()] == 1
                && valid_graph_name_2d(&leaf.state)
            {
                if let GraphScope3D::Group(id) = leaf.scope
                    && !group_parents.contains_key(&id)
                {
                    issue(&mut issues, Some(leaf.id), format!("leaves[{i}].scope"), "missing or invalid group");
                } else {
                    leaves.insert(leaf.id, (index, leaf.scope));
                }
            } else {
                issue(&mut issues, Some(leaf.id), format!("leaves[{i}].state"), "missing, ambiguous or reserved leaf name");
            }
        }
        for (i, state) in states.iter().enumerate() {
            if !bindings.contains_key(state.name.as_str()) {
                issue(&mut issues, None, format!("states[{i}].name"), "state has no leaf binding");
            }
        }

        // Resolve group entries with memoization and cycle guard.
        let mut group_entries = BTreeMap::new();
        let mut memo: BTreeMap<GraphId3D, Option<usize>> = BTreeMap::new();
        let mut visiting: BTreeSet<GraphId3D> = BTreeSet::new();
        let group_ids: Vec<GraphId3D> = group_parents.keys().copied().collect();
        for &gid in &group_ids {
            if let Some(index) = resolve_group_entry(
                gid,
                &groups_by_id,
                &group_parents,
                &leaves,
                &mut memo,
                &mut visiting,
            ) {
                group_entries.insert(gid, index);
            }
        }
        for gid in group_ids {
            if !group_entries.contains_key(&gid) {
                let (i, group) = groups_by_id[&gid];
                let has_resolvable_child = self.leaves.iter().any(|l| l.scope == GraphScope3D::Group(gid))
                    || self.groups.iter().any(|g| g.parent == GraphScope3D::Group(gid) && group_entries.contains_key(&g.id));
                if group.default_entry.is_some() || has_resolvable_child {
                    issue(&mut issues, Some(gid), format!("groups[{i}].default_entry"), "group default_entry must resolve to a direct child leaf or child group entry");
                }
            }
        }

        let resolve_entry_in = |scope: GraphScope3D, target: GraphEntry3D| -> Option<usize> {
            match target {
                GraphEntry3D::Leaf(id) => leaves.get(&id).filter(|&&(_, s)| s == scope).map(|&(idx, _)| idx),
                GraphEntry3D::GroupEntry(gid) => {
                    if group_parents.get(&gid) == Some(&scope) {
                        group_entries.get(&gid).copied()
                    } else {
                        None
                    }
                }
            }
        };

        let entry = self.root_entry.and_then(|target| resolve_entry_in(GraphScope3D::Root, target));
        if entry.is_none() && (self.root_entry.is_some() || !leaves.is_empty()) {
            issue(
                &mut issues,
                self.root_entry.map(entry_id),
                "root_entry",
                "root entry must resolve to a root leaf or valid root group entry",
            );
        }

        // Resolve edges with scope-aware GroupEntry and ViaExit rules.
        let edges = self
            .edges
            .iter()
            .enumerate()
            .map(|(i, edge)| {
                let id = Some(edge.id);
                if !valid_id(edge.id) {
                    issue(&mut issues, id, format!("edges[{i}].id"), "ambiguous or invalid ID");
                    return None;
                }
                let source = match edge.source {
                    GraphSource3D::Leaf(lid) => leaves.get(&lid).map(|&(state, scope)| (Some(state), scope)),
                    GraphSource3D::AnyState(scope) => match scope {
                        GraphScope3D::Root => Some((None, scope)),
                        GraphScope3D::Group(gid) => group_parents.contains_key(&gid).then_some((None, scope)),
                    },
                };
                let Some((source_state, scope)) = source else {
                    issue(&mut issues, id, format!("edges[{i}].source"), "missing or ambiguous source");
                    return None;
                };
                let target_state = match edge.target {
                    GraphTarget3D::Leaf(lid) => leaves.get(&lid).filter(|&&(_, s)| s == scope).map(|&(state, _)| state),
                    GraphTarget3D::GroupEntry(gid) => {
                        if group_parents.get(&gid) == Some(&scope) {
                            group_entries.get(&gid).copied()
                        } else {
                            None
                        }
                    }
                    GraphTarget3D::ViaExit(exit_target) => match scope {
                        GraphScope3D::Group(g) if source_state.is_some() => {
                            let parent_scope = group_parents.get(&g).copied()?;
                            if exit_target == GraphEntry3D::GroupEntry(g) {
                                None
                            } else {
                                resolve_entry_in(parent_scope, exit_target)
                            }
                        }
                        _ => None,
                    },
                };
                let Some(target_state) = target_state else {
                    issue(&mut issues, id, format!("edges[{i}].target"), "missing entry or invalid endpoint scope");
                    return None;
                };
                if !edge.duration.is_finite() || edge.duration < 0.0 {
                    issue(&mut issues, id, format!("edges[{i}].duration"), "invalid crossfade duration");
                    return None;
                }
                if edge.has_exit_time && (!edge.exit_time.is_finite() || edge.exit_time < 0.0) {
                    issue(&mut issues, id, format!("edges[{i}].exit_time"), "invalid Exit Time");
                    return None;
                }
                if let Some(condition) = &edge.condition && !valid_condition(parameters, condition) {
                    issue(&mut issues, id, format!("edges[{i}].condition"), "invalid parameter, operation or threshold");
                    return None;
                }
                Some(ResolvedGraphEdge3D { source: edge.source, source_state, target_state, duration: edge.duration })
            })
            .collect();

        ResolvedGraph3D { entry, issues, leaves, group_parents, group_entries, edges }
    }

    pub fn validate(&self, states: &[AnimatorStateNode], parameters: &[AnimatorParam]) -> Result<(), String> {
        let issues = self.resolve(states, parameters).issues;
        if issues.is_empty() {
            Ok(())
        } else {
            Err(issues.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n"))
        }
    }

    pub fn migrate(
        states: &[AnimatorStateNode],
        default_state: &str,
        transitions: &[AnimatorTransition],
        parameters: &[AnimatorParam],
        watermark: GraphId3D,
    ) -> Result<Self, String> {
        let mut graph = Self { next_id: watermark.max(1), root_entry: None, groups: Vec::new(), leaves: Vec::new(), edges: Vec::new() };
        let mut ids = BTreeMap::new();
        for state in states {
            let id = graph.allocate()?;
            if !valid_graph_name_2d(&state.name) || ids.insert(state.name.as_str(), id).is_some() {
                return Err(format!("Invalid or duplicate legacy state {:?}", state.name));
            }
            graph.leaves.push(GraphLeaf3D { id, state: state.name.clone(), scope: GraphScope3D::Root });
        }
        if !default_state.is_empty() || !states.is_empty() {
            graph.root_entry = Some(GraphEntry3D::Leaf(*ids.get(default_state).ok_or("Invalid legacy default state")?));
        }
        for edge in transitions {
            let source = if edge.from_state == "Any State" {
                GraphSource3D::AnyState(GraphScope3D::Root)
            } else {
                GraphSource3D::Leaf(*ids.get(edge.from_state.as_str()).ok_or_else(|| format!("Invalid legacy source {:?}", edge.from_state))?)
            };
            let target = GraphTarget3D::Leaf(*ids.get(edge.to_state.as_str()).ok_or_else(|| format!("Invalid legacy target {:?}", edge.to_state))?);
            let id = graph.allocate()?;
            graph.edges.push(GraphEdge3D {
                id,
                source,
                target,
                duration: edge.duration,
                has_exit_time: edge.has_exit_time,
                exit_time: edge.exit_time,
                condition: edge.condition.clone(),
            });
        }
        graph.validate(states, parameters)?;
        Ok(graph)
    }

    pub fn runtime_transitions(&self, resolved: &ResolvedGraph3D, states: &[AnimatorStateNode]) -> Vec<AnimatorTransition> {
        self.edges
            .iter()
            .zip(&resolved.edges)
            .map(|(edge, route)| AnimatorTransition {
                from_state: route.and_then(|r| r.source_state).map_or_else(|| "Any State".into(), |idx| states[idx].name.clone()),
                to_state: route.map_or_else(String::new, |r| states[r.target_state].name.clone()),
                duration: edge.duration,
                blend_2d: TransitionBlend2D::default(),
                has_exit_time: edge.has_exit_time,
                exit_time: edge.exit_time,
                condition: edge.condition.clone(),
            })
            .collect()
    }

    /// Find the first matching edge without consuming triggers.
    /// Returns `(edge_index, target_state_index, duration, optional_trigger_param_index)`.
    pub(crate) fn match_edge(
        &self,
        resolved: &ResolvedGraph3D,
        states: &[AnimatorStateNode],
        current_state: &str,
        parameters: &[AnimatorParam],
        exit_pending: impl Fn(f32) -> bool,
    ) -> Option<(usize, usize, f32, Option<usize>)> {
        let cur_idx = states.iter().position(|s| s.name == current_state)?;
        let (_, cur_scope) = resolved.state_identity(cur_idx)?;
        self.match_edge_with_scope(resolved, cur_idx, cur_scope, parameters, exit_pending)
    }

    pub(crate) fn match_edge_with_scope(
        &self,
        resolved: &ResolvedGraph3D,
        cur_idx: usize,
        cur_scope: GraphScope3D,
        parameters: &[AnimatorParam],
        exit_pending: impl Fn(f32) -> bool,
    ) -> Option<(usize, usize, f32, Option<usize>)> {
        for (i, (edge, route_opt)) in self.edges.iter().zip(&resolved.edges).enumerate() {
            let Some(route) = route_opt else { continue; };
            if !route.matches(cur_idx, cur_scope, resolved) {
                continue;
            }
            if edge.has_exit_time && exit_pending(edge.exit_time) {
                continue;
            }
            match &edge.condition {
                None => {
                    if edge.has_exit_time {
                        return Some((i, route.target_state, route.duration, None));
                    }
                }
                Some(c) => {
                    if let Some((param_idx, param)) = parameters.iter().enumerate().find(|(_, p)| p.name == c.param)
                        && AnimatorController::eval_condition(&param.value, c)
                    {
                        let consume = matches!(param.value, AnimatorParamValue::Trigger(true)).then_some(param_idx);
                        return Some((i, route.target_state, route.duration, consume));
                    }
                }
            }
        }
        None
    }

    /// Resolve using a caller-owned fingerprint-keyed cache (avoids rebuilding BTreeMaps every step).
    pub(crate) fn resolve_cached<'a>(
        &self,
        cache: &'a mut Option<ResolvedGraphCache3D>,
        states: &[AnimatorStateNode],
        parameters: &[AnimatorParam],
    ) -> &'a ResolvedGraphCache3D {
        let key = structural_fingerprint_3d(self, states, parameters);
        if !cache.as_ref().is_some_and(|c| c.key == key) {
            let resolved = self.resolve(states, parameters);
            let mut state_identities = vec![None; states.len()];
            for (&id, &(state_idx, scope)) in &resolved.leaves {
                if let Some(slot) = state_identities.get_mut(state_idx) {
                    *slot = Some((id, scope));
                }
            }
            *cache = Some(ResolvedGraphCache3D { key, resolved, state_identities });
        }
        cache.as_ref().unwrap()
    }

    /// Resolve using a thread-local fingerprint-keyed cache for stateless controller calls.
    pub(crate) fn with_resolved_cached<R>(
        &self,
        states: &[AnimatorStateNode],
        parameters: &[AnimatorParam],
        f: impl FnOnce(&ResolvedGraphCache3D) -> R,
    ) -> R {
        thread_local! {
            static TLS_CACHE: RefCell<Option<ResolvedGraphCache3D>> = const { RefCell::new(None) };
        }
        TLS_CACHE.with(|cell| {
            let mut slot = cell.borrow_mut();
            let entry = self.resolve_cached(&mut slot, states, parameters);
            f(entry)
        })
    }
}

/// Cached resolved 3D sub-state machine keyed by a 128-bit structural fingerprint.
#[derive(Clone, Debug)]
pub(crate) struct ResolvedGraphCache3D {
    key: (u64, u64),
    pub(crate) resolved: ResolvedGraph3D,
    pub(crate) state_identities: Vec<Option<(GraphId3D, GraphScope3D)>>,
}

impl ResolvedGraphCache3D {
    #[inline]
    pub(crate) fn scope_of(&self, state_idx: usize) -> Option<GraphScope3D> {
        self.state_identities.get(state_idx).copied().flatten().map(|(_, scope)| scope)
    }
}

struct Fnv1aHasher(u64);

impl Fnv1aHasher {
    const OFFSET: u64 = 0xcbf29ce484222325;
    const PRIME: u64 = 0x100000001b3;

    fn new() -> Self { Self(Self::OFFSET) }
}

impl Hasher for Fnv1aHasher {
    #[inline]
    fn finish(&self) -> u64 { self.0 }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(Self::PRIME);
        }
        self.0 = h;
    }
}

fn feed_scope(h: &mut impl Hasher, scope: GraphScope3D) {
    match scope {
        GraphScope3D::Root => 0u8.hash(h),
        GraphScope3D::Group(id) => { 1u8.hash(h); id.hash(h); }
    }
}

fn feed_entry(h: &mut impl Hasher, entry: GraphEntry3D) {
    match entry {
        GraphEntry3D::Leaf(id) => { 0u8.hash(h); id.hash(h); }
        GraphEntry3D::GroupEntry(id) => { 1u8.hash(h); id.hash(h); }
    }
}

fn feed_source(h: &mut impl Hasher, source: GraphSource3D) {
    match source {
        GraphSource3D::Leaf(id) => { 0u8.hash(h); id.hash(h); }
        GraphSource3D::AnyState(scope) => { 1u8.hash(h); feed_scope(h, scope); }
    }
}

fn feed_target(h: &mut impl Hasher, target: GraphTarget3D) {
    match target {
        GraphTarget3D::Leaf(id) => { 0u8.hash(h); id.hash(h); }
        GraphTarget3D::GroupEntry(id) => { 1u8.hash(h); id.hash(h); }
        GraphTarget3D::ViaExit(entry) => { 2u8.hash(h); feed_entry(h, entry); }
    }
}

fn feed_structure(
    h: &mut impl Hasher,
    ssm: &SubStateMachine3D,
    states: &[AnimatorStateNode],
    parameters: &[AnimatorParam],
) {
    ssm.next_id.hash(h);
    match ssm.root_entry {
        None => 0u8.hash(h),
        Some(e) => { 1u8.hash(h); feed_entry(h, e); }
    }
    ssm.groups.len().hash(h);
    for g in &ssm.groups {
        g.id.hash(h);
        g.name.hash(h);
        feed_scope(h, g.parent);
        for v in g.position.into_iter().chain(g.entry_pos).chain(g.exit_pos).chain(g.any_state_pos) {
            v.to_bits().hash(h);
        }
        match g.default_entry {
            None => 0u8.hash(h),
            Some(e) => { 1u8.hash(h); feed_entry(h, e); }
        }
    }
    ssm.leaves.len().hash(h);
    for l in &ssm.leaves {
        l.id.hash(h);
        l.state.hash(h);
        feed_scope(h, l.scope);
    }
    ssm.edges.len().hash(h);
    for e in &ssm.edges {
        e.id.hash(h);
        feed_source(h, e.source);
        feed_target(h, e.target);
        e.duration.to_bits().hash(h);
        e.has_exit_time.hash(h);
        e.exit_time.to_bits().hash(h);
        match &e.condition {
            None => 0u8.hash(h),
            Some(c) => {
                1u8.hash(h);
                c.param.hash(h);
                (c.op as u8).hash(h);
                c.threshold.to_bits().hash(h);
            }
        }
    }
    states.len().hash(h);
    for s in states {
        s.name.hash(h);
    }
    parameters.len().hash(h);
    for p in parameters {
        p.name.hash(h);
        let tag: u8 = match p.value {
            AnimatorParamValue::Float(_) => 0,
            AnimatorParamValue::Int(_) => 1,
            AnimatorParamValue::Bool(_) => 2,
            AnimatorParamValue::Trigger(_) => 3,
        };
        tag.hash(h);
    }
}

fn structural_fingerprint_3d(
    ssm: &SubStateMachine3D,
    states: &[AnimatorStateNode],
    parameters: &[AnimatorParam],
) -> (u64, u64) {
    let mut h1 = DefaultHasher::new();
    let mut h2 = Fnv1aHasher::new();
    feed_structure(&mut h1, ssm, states, parameters);
    feed_structure(&mut h2, ssm, states, parameters);
    (h1.finish(), h2.finish())
}

fn resolve_group_entry(
    gid: GraphId3D,
    groups_by_id: &BTreeMap<GraphId3D, (usize, &GraphGroup3D)>,
    group_parents: &BTreeMap<GraphId3D, GraphScope3D>,
    leaves: &BTreeMap<GraphId3D, (usize, GraphScope3D)>,
    memo: &mut BTreeMap<GraphId3D, Option<usize>>,
    visiting: &mut BTreeSet<GraphId3D>,
) -> Option<usize> {
    if let Some(&cached) = memo.get(&gid) {
        return cached;
    }
    if !visiting.insert(gid) {
        return None;
    }
    let &(_, group) = groups_by_id.get(&gid)?;
    let result = match group.default_entry {
        None => None,
        Some(GraphEntry3D::Leaf(lid)) => {
            leaves.get(&lid).filter(|&&(_, s)| s == GraphScope3D::Group(gid)).map(|&(idx, _)| idx)
        }
        Some(GraphEntry3D::GroupEntry(child_gid)) => {
            if group_parents.get(&child_gid) == Some(&GraphScope3D::Group(gid)) {
                resolve_group_entry(child_gid, groups_by_id, group_parents, leaves, memo, visiting)
            } else {
                None
            }
        }
    };
    visiting.remove(&gid);
    memo.insert(gid, result);
    result
}
