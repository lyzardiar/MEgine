use super::{AnimatorController, AnimatorParamValue, AnimatorStateNode, AnimatorTransition, ConditionOp, ParamCondition};
use crate::anim2d::TransitionBlend2D;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type GraphId2D = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum GraphScope2D { Root, Group(GraphId2D) }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum GraphEntry2D { Leaf(GraphId2D), GroupEntry(GraphId2D) }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum GraphSource2D { Leaf(GraphId2D), AnyState(GraphScope2D) }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum GraphTarget2D { Leaf(GraphId2D), GroupEntry(GraphId2D), ViaExit(GraphEntry2D) }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct GraphLeaf2D { pub id: GraphId2D, pub state: String, pub scope: GraphScope2D }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct GraphGroup2D {
    pub id: GraphId2D,
    pub name: String,
    pub position: [f32; 2],
    pub entry_pos: [f32; 2],
    pub exit_pos: [f32; 2],
    pub any_state_pos: [f32; 2],
    pub default_leaf: Option<GraphId2D>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct GraphEdge2D {
    pub id: GraphId2D,
    pub source: GraphSource2D,
    pub target: GraphTarget2D,
    pub has_exit_time: bool,
    pub exit_time: f32,
    pub condition: Option<ParamCondition>,
    #[serde(default, skip_serializing_if = "TransitionBlend2D::is_default_hard_cut")]
    pub blend_2d: TransitionBlend2D,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct SubStateMachine2D {
    pub next_id: GraphId2D,
    pub root_entry: Option<GraphEntry2D>,
    pub groups: Vec<GraphGroup2D>,
    pub leaves: Vec<GraphLeaf2D>,
    pub edges: Vec<GraphEdge2D>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphIssue2D {
    pub id: Option<GraphId2D>,
    pub field: String,
    pub detail: &'static str,
}

impl std::fmt::Display for GraphIssue2D {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "sub_state_machine_2d.{}", self.field)?;
        if let Some(id) = self.id { write!(f, " [ID {id}]")?; }
        write!(f, ": {}", self.detail)
    }
}

#[derive(Clone, Debug)]
pub struct ResolvedGraph2D {
    pub entry: Option<usize>,
    pub issues: Vec<GraphIssue2D>,
    pub leaves: BTreeMap<GraphId2D, (usize, GraphScope2D)>,
    pub edges: Vec<Option<ResolvedGraphEdge2D>>,
}

#[derive(Clone, Copy, Debug)]
pub struct ResolvedGraphEdge2D {
    source: GraphSource2D,
    source_state: Option<usize>,
    pub target_state: usize,
}

impl ResolvedGraphEdge2D {
    pub fn matches(self, state: usize, scope: GraphScope2D) -> bool {
        match self.source {
            GraphSource2D::Leaf(_) => self.source_state == Some(state),
            GraphSource2D::AnyState(required) => (required == GraphScope2D::Root || required == scope) && state != self.target_state,
        }
    }
}

impl ResolvedGraph2D {
    pub fn state_identity(&self, index: usize) -> Option<(GraphId2D, GraphScope2D)> {
        self.leaves.iter().find_map(|(&id, &(state, scope))| (state == index).then_some((id, scope)))
    }

    pub fn reachable(&self) -> BTreeSet<usize> {
        let mut seen = BTreeSet::new();
        let mut todo: Vec<_> = self.entry.into_iter().collect();
        while let Some(state) = todo.pop() {
            if !seen.insert(state) { continue; }
            let Some((_, scope)) = self.state_identity(state) else { continue };
            todo.extend(self.edges.iter().flatten().filter(|edge| edge.matches(state, scope)).map(|edge| edge.target_state));
        }
        seen
    }
}

fn issue(issues: &mut Vec<GraphIssue2D>, id: Option<GraphId2D>, field: impl Into<String>, detail: &'static str) {
    issues.push(GraphIssue2D { id: id.filter(|id| *id != 0), field: field.into(), detail });
}

pub fn valid_graph_name_2d(name: &str) -> bool {
    !name.trim().is_empty() && !matches!(name, "Entry" | "Exit" | "Any State")
}

impl SubStateMachine2D {
    pub fn allocate(&mut self) -> Result<GraphId2D, String> {
        let id = self.next_id;
        self.next_id = id.checked_add(1).filter(|_| id != 0).ok_or("Animator graph IDs exhausted or invalid")?;
        Ok(id)
    }

    pub fn resolve(&self, controller: &AnimatorController) -> ResolvedGraph2D {
        let mut issues = Vec::new();
        let mut ids = BTreeMap::new();
        for id in self.groups.iter().map(|x| x.id).chain(self.leaves.iter().map(|x| x.id)).chain(self.edges.iter().map(|x| x.id)) {
            *ids.entry(id).or_insert(0usize) += 1;
        }
        let valid_id = |id| id != 0 && id < self.next_id && ids.get(&id) == Some(&1);
        if self.next_id == 0 { issue(&mut issues, None, "next_id", "invalid allocation watermark"); }
        let root_names: BTreeSet<_> = self.leaves.iter().filter(|leaf| leaf.scope == GraphScope2D::Root).map(|leaf| leaf.state.as_str()).collect();
        let mut group_names = BTreeMap::new();
        for group in &self.groups { *group_names.entry(group.name.as_str()).or_insert(0usize) += 1; }
        let mut groups = BTreeMap::new();
        for (i, group) in self.groups.iter().enumerate() {
            if !valid_id(group.id) { issue(&mut issues, Some(group.id), format!("groups[{i}].id"), "ambiguous or invalid ID"); continue; }
            if !valid_graph_name_2d(&group.name) || group_names[group.name.as_str()] != 1 || root_names.contains(group.name.as_str()) {
                issue(&mut issues, Some(group.id), format!("groups[{i}].name"), "invalid or conflicting group name");
            }
            groups.insert(group.id, group);
        }
        let mut state_indices: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        let mut bindings = BTreeMap::new();
        for (i, state) in controller.states.iter().enumerate() { state_indices.entry(&state.name).or_default().push(i); }
        for leaf in &self.leaves { *bindings.entry(leaf.state.as_str()).or_insert(0usize) += 1; }
        let mut leaves = BTreeMap::new();
        for (i, leaf) in self.leaves.iter().enumerate() {
            if !valid_id(leaf.id) { issue(&mut issues, Some(leaf.id), format!("leaves[{i}].id"), "ambiguous or invalid ID"); continue; }
            let indices = state_indices.get(leaf.state.as_str()).map(Vec::as_slice).unwrap_or_default();
            if let &[index] = indices && bindings[leaf.state.as_str()] == 1 && valid_graph_name_2d(&leaf.state) {
                if let GraphScope2D::Group(id) = leaf.scope && !groups.contains_key(&id) {
                    issue(&mut issues, Some(leaf.id), format!("leaves[{i}].scope"), "missing or ambiguous group");
                } else { leaves.insert(leaf.id, (index, leaf.scope)); }
            } else { issue(&mut issues, Some(leaf.id), format!("leaves[{i}].state"), "missing, ambiguous or reserved leaf name"); }
        }
        for (i, state) in controller.states.iter().enumerate() {
            if !bindings.contains_key(state.name.as_str()) { issue(&mut issues, None, format!("states[{i}].name"), "state has no leaf binding"); }
        }
        let mut entries = BTreeMap::new();
        for (i, group) in self.groups.iter().enumerate().filter(|(_, group)| groups.contains_key(&group.id)) {
            let member = |scope| scope == GraphScope2D::Group(group.id);
            match group.default_leaf.and_then(|id| leaves.get(&id)).filter(|&&(_, scope)| member(scope)) {
                Some(&(index, _)) => { entries.insert(group.id, index); }
                None if group.default_leaf.is_some() || self.leaves.iter().any(|leaf| member(leaf.scope)) =>
                    issue(&mut issues, Some(group.id), format!("groups[{i}].default_leaf"), "group entry must reference its own default leaf"),
                None => {}
            }
        }
        let entry_target = |target| match target {
            GraphEntry2D::Leaf(id) => leaves.get(&id).filter(|&&(_, scope)| scope == GraphScope2D::Root).map(|&(index, _)| index),
            GraphEntry2D::GroupEntry(id) => entries.get(&id).copied(),
        };
        let entry = self.root_entry.and_then(entry_target);
        if entry.is_none() && (self.root_entry.is_some() || !leaves.is_empty()) {
            issue(&mut issues, self.root_entry.map(|target| match target { GraphEntry2D::Leaf(id) | GraphEntry2D::GroupEntry(id) => id }),
                "root_entry", "root entry must resolve to a root leaf or a valid group entry");
        }
        let edges = self.edges.iter().enumerate().map(|(i, edge)| {
            let id = Some(edge.id);
            if !valid_id(edge.id) { issue(&mut issues, id, format!("edges[{i}].id"), "ambiguous or invalid ID"); return None; }
            let source = match edge.source {
                GraphSource2D::Leaf(id) => leaves.get(&id).map(|&(state, scope)| (Some(state), scope)),
                GraphSource2D::AnyState(scope) => match scope {
                    GraphScope2D::Root => Some((None, scope)),
                    GraphScope2D::Group(id) => groups.contains_key(&id).then_some((None, scope)),
                },
            };
            let Some((source_state, scope)) = source else { issue(&mut issues, id, format!("edges[{i}].source"), "missing or ambiguous source"); return None };
            let target = match (scope, edge.target) {
                (_, GraphTarget2D::Leaf(id)) => leaves.get(&id).filter(|&&(_, other)| other == scope).map(|&(state, _)| state),
                (GraphScope2D::Root, GraphTarget2D::GroupEntry(id)) => entries.get(&id).copied(),
                (GraphScope2D::Group(group), GraphTarget2D::ViaExit(target)) if source_state.is_some() && target != GraphEntry2D::GroupEntry(group) => entry_target(target),
                _ => None,
            };
            let Some(target_state) = target else { issue(&mut issues, id, format!("edges[{i}].target"), "missing entry or invalid endpoint scope"); return None };
            if edge.has_exit_time && (!edge.exit_time.is_finite() || edge.exit_time < 0.0) {
                issue(&mut issues, id, format!("edges[{i}].exit_time"), "invalid Exit Time"); return None;
            }
            if let Some(condition) = &edge.condition && !valid_condition(&controller.parameters, condition) {
                issue(&mut issues, id, format!("edges[{i}].condition"), "invalid parameter, operation or threshold"); return None;
            }
            Some(ResolvedGraphEdge2D { source: edge.source, source_state, target_state })
        }).collect();
        ResolvedGraph2D { entry, issues, leaves, edges }
    }

    pub fn migrate(controller: &AnimatorController, watermark: GraphId2D) -> Result<Self, String> {
        let mut graph = Self { next_id: watermark.max(1), root_entry: None, groups: Vec::new(), leaves: Vec::new(), edges: Vec::new() };
        let mut ids = BTreeMap::new();
        for state in &controller.states {
            let id = graph.allocate()?;
            if !valid_graph_name_2d(&state.name) || ids.insert(state.name.as_str(), id).is_some() {
                return Err(format!("Invalid or duplicate legacy state {:?}", state.name));
            }
            graph.leaves.push(GraphLeaf2D { id, state: state.name.clone(), scope: GraphScope2D::Root });
        }
        if !controller.default_state.is_empty() || !controller.states.is_empty() {
            graph.root_entry = Some(GraphEntry2D::Leaf(*ids.get(controller.default_state.as_str()).ok_or("Invalid legacy default state")?));
        }
        for edge in &controller.transitions {
            let source = if edge.from_state == "Any State" { GraphSource2D::AnyState(GraphScope2D::Root) } else {
                GraphSource2D::Leaf(*ids.get(edge.from_state.as_str()).ok_or_else(|| format!("Invalid legacy source {:?}", edge.from_state))?)
            };
            let target = GraphTarget2D::Leaf(*ids.get(edge.to_state.as_str()).ok_or_else(|| format!("Invalid legacy target {:?}", edge.to_state))?);
            let id = graph.allocate()?;
            graph.edges.push(GraphEdge2D { id, source, target, has_exit_time: edge.has_exit_time, exit_time: edge.exit_time,
                condition: edge.condition.clone(), blend_2d: edge.blend_2d });
        }
        graph.validate(controller)?;
        Ok(graph)
    }

    pub fn validate(&self, controller: &AnimatorController) -> Result<(), String> {
        let issues = self.resolve(controller).issues;
        if issues.is_empty() { Ok(()) } else { Err(issues.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")) }
    }

    pub fn runtime_transitions(&self, resolved: &ResolvedGraph2D, states: &[AnimatorStateNode]) -> Vec<AnimatorTransition> {
        self.edges.iter().zip(&resolved.edges).map(|(edge, route)| AnimatorTransition {
            from_state: route.and_then(|route| route.source_state).map_or_else(|| "Any State".into(), |index| states[index].name.clone()),
            to_state: route.map_or_else(String::new, |route| states[route.target_state].name.clone()),
            duration: 0.0, blend_2d: edge.blend_2d, has_exit_time: edge.has_exit_time, exit_time: edge.exit_time, condition: edge.condition.clone(),
        }).collect()
    }
}

pub(super) fn valid_condition(parameters: &[super::AnimatorParam], condition: &ParamCondition) -> bool {
    let mut parameters = parameters.iter().filter(|param| param.name == condition.param);
    let Some(parameter) = parameters.next() else { return false };
    if parameters.next().is_some() { return false; }
    match parameter.value {
        AnimatorParamValue::Float(_) | AnimatorParamValue::Int(_) =>
            matches!(condition.op, ConditionOp::Greater | ConditionOp::Less | ConditionOp::Equals) && condition.threshold.is_finite(),
        AnimatorParamValue::Bool(_) | AnimatorParamValue::Trigger(_) => matches!(condition.op, ConditionOp::IfTrue | ConditionOp::IfFalse),
    }
}

impl AnimatorController {
    pub fn add_graph_group_2d(&mut self, name: String, position: [f32; 2], watermark: GraphId2D) -> Result<GraphId2D, String> {
        let mut graph = match &self.sub_state_machine_2d { Some(graph) => graph.clone(), None => SubStateMachine2D::migrate(self, watermark)? };
        let id = graph.allocate()?;
        graph.groups.push(GraphGroup2D { id, name, position, entry_pos: [12.0, 42.0], exit_pos: [455.0, 145.0], any_state_pos: [12.0, 145.0], default_leaf: None });
        graph.validate(self)?;
        self.sub_state_machine_2d = Some(graph);
        Ok(id)
    }

    pub fn add_graph_leaf_2d(&mut self, state: AnimatorStateNode, scope: GraphScope2D) -> Result<GraphId2D, String> {
        let mut graph = self.sub_state_machine_2d.clone().ok_or("Missing hierarchical graph")?;
        let id = graph.allocate()?;
        graph.leaves.push(GraphLeaf2D { id, state: state.name.clone(), scope });
        self.states.push(state);
        graph.repair_entries();
        if let Err(error) = graph.validate(self) { self.states.pop(); return Err(error); }
        self.sub_state_machine_2d = Some(graph);
        Ok(id)
    }

    pub fn rename_graph_leaf_2d(&mut self, id: GraphId2D, name: String) -> Result<(), String> {
        let mut graph = self.sub_state_machine_2d.clone().ok_or("Missing hierarchical graph")?;
        let leaf = graph.leaves.iter_mut().find(|leaf| leaf.id == id).ok_or("Missing leaf")?;
        let index = self.states.iter().position(|state| state.name == leaf.state).ok_or("Missing state")?;
        leaf.state.clone_from(&name);
        let previous = std::mem::replace(&mut self.states[index].name, name);
        if let Err(error) = graph.validate(self) { self.states[index].name = previous; return Err(error); }
        self.sub_state_machine_2d = Some(graph);
        Ok(())
    }

    pub fn remove_graph_node_2d(&mut self, node: GraphEntry2D) -> Result<(), String> {
        let mut graph = self.sub_state_machine_2d.clone().ok_or("Missing hierarchical graph")?;
        let mut removed = BTreeMap::new();
        graph.leaves.retain(|leaf| {
            let remove = match node { GraphEntry2D::Leaf(id) => id == leaf.id, GraphEntry2D::GroupEntry(id) => leaf.scope == GraphScope2D::Group(id) };
            if remove { removed.insert(leaf.id, leaf.state.clone()); }
            !remove
        });
        if let GraphEntry2D::GroupEntry(id) = node { graph.groups.retain(|group| group.id != id); }
        graph.edges.retain(|edge| {
            let source = match edge.source {
                GraphSource2D::Leaf(id) => !removed.contains_key(&id),
                GraphSource2D::AnyState(GraphScope2D::Group(id)) => node != GraphEntry2D::GroupEntry(id),
                _ => true,
            };
            source && match edge.target {
                GraphTarget2D::Leaf(id) | GraphTarget2D::ViaExit(GraphEntry2D::Leaf(id)) => !removed.contains_key(&id),
                GraphTarget2D::GroupEntry(id) | GraphTarget2D::ViaExit(GraphEntry2D::GroupEntry(id)) => node != GraphEntry2D::GroupEntry(id),
            }
        });
        graph.repair_entries();
        let mut candidate = self.clone();
        candidate.states.retain(|state| !removed.values().any(|name| name == &state.name));
        graph.validate(&candidate)?;
        candidate.sub_state_machine_2d = Some(graph);
        *self = candidate;
        Ok(())
    }

    pub fn move_graph_leaf_2d(&mut self, id: GraphId2D, scope: GraphScope2D, position: [f32; 2]) -> Result<(), String> {
        let mut graph = self.sub_state_machine_2d.clone().ok_or("Missing hierarchical graph")?;
        graph.validate(self)?;
        let leaf = graph.leaves.iter_mut().find(|leaf| leaf.id == id).ok_or("Missing leaf")?;
        let mut candidate = self.clone();
        let state = candidate.states.iter_mut().find(|state| state.name == leaf.state).ok_or("Missing state")?;
        leaf.scope = scope;
        state.position = position;
        graph.repair_entries();
        let resolved = graph.resolve(&candidate);
        let mut routes = resolved.edges.into_iter();
        graph.edges.retain(|_| routes.next().flatten().is_some());
        graph.validate(&candidate)?;
        candidate.sub_state_machine_2d = Some(graph);
        *self = candidate;
        Ok(())
    }

    pub fn set_graph_entry_2d(&mut self, scope: GraphScope2D, target: GraphEntry2D) -> Result<(), String> {
        let mut graph = self.sub_state_machine_2d.clone().ok_or("Missing hierarchical graph")?;
        match (scope, target) {
            (GraphScope2D::Root, _) => graph.root_entry = Some(target),
            (GraphScope2D::Group(group), GraphEntry2D::Leaf(leaf)) =>
                graph.groups.iter_mut().find(|node| node.id == group).ok_or("Missing group")?.default_leaf = Some(leaf),
            _ => return Err("Group Entry requires a local leaf".into()),
        }
        graph.validate(self)?;
        self.sub_state_machine_2d = Some(graph);
        Ok(())
    }
}

impl SubStateMachine2D {
    fn repair_entries(&mut self) {
        for group in &mut self.groups {
            let leaves = self.leaves.iter().filter(|leaf| leaf.scope == GraphScope2D::Group(group.id)).map(|leaf| leaf.id);
            if !leaves.clone().any(|id| Some(id) == group.default_leaf) { group.default_leaf = leaves.min(); }
        }
        let group_entries: BTreeSet<_> = self.groups.iter().filter(|group| group.default_leaf.is_some()).map(|group| group.id).collect();
        self.edges.retain(|edge| match edge.target {
            GraphTarget2D::GroupEntry(id) | GraphTarget2D::ViaExit(GraphEntry2D::GroupEntry(id)) => group_entries.contains(&id),
            _ => true,
        });
        let roots = self.leaves.iter().filter(|leaf| leaf.scope == GraphScope2D::Root).map(|leaf| leaf.id);
        let valid = match self.root_entry {
            Some(GraphEntry2D::Leaf(id)) => roots.clone().any(|candidate| candidate == id),
            Some(GraphEntry2D::GroupEntry(id)) => group_entries.contains(&id),
            None => false,
        };
        if !valid {
            self.root_entry = roots.min().map(GraphEntry2D::Leaf).or_else(|| group_entries.first().copied().map(GraphEntry2D::GroupEntry));
        }
    }
}

#[cfg(all(test, feature = "ron-format"))]
#[path = "sub_state_machine_2d_tests.rs"]
mod tests;
