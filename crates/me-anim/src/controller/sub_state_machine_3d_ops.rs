//! Authoring mutation helpers for `SubStateMachine3D`, shared by `AnimatorController` and `AnimatorLayer3D`.

use super::sub_state_machine_3d::{
    GraphEdge3D, GraphEntry3D, GraphGroup3D, GraphId3D, GraphLeaf3D, GraphScope3D, GraphSource3D,
    GraphTarget3D, SubStateMachine3D,
};
use super::{AnimatorController, AnimatorLayer3D, AnimatorParam, AnimatorStateNode, AnimatorTransition, ParamCondition};
use std::collections::{BTreeMap, BTreeSet};

struct GraphView3D<'a> {
    default_state: &'a mut String,
    states: &'a mut Vec<AnimatorStateNode>,
    transitions: &'a mut Vec<AnimatorTransition>,
    parameters: &'a [AnimatorParam],
    graph: &'a mut Option<SubStateMachine3D>,
}

impl GraphView3D<'_> {
    fn sync_flat_fields(&mut self) {
        let Some(graph) = self.graph.as_ref() else { return; };
        let resolved = graph.resolve(self.states, self.parameters);
        if resolved.issues.is_empty() {
            if let Some(entry_idx) = resolved.entry {
                self.default_state.clone_from(&self.states[entry_idx].name);
            } else if self.states.is_empty() {
                self.default_state.clear();
            }
            *self.transitions = graph.runtime_transitions(&resolved, self.states);
        }
    }

    fn add_group(&mut self, name: String, parent: GraphScope3D, position: [f32; 2], watermark: GraphId3D) -> Result<GraphId3D, String> {
        let mut graph = match self.graph.as_ref() {
            Some(g) => g.clone(),
            None => SubStateMachine3D::migrate(self.states, self.default_state, self.transitions, self.parameters, watermark)?,
        };
        let id = graph.allocate()?;
        graph.groups.push(GraphGroup3D {
            id,
            name,
            parent,
            position,
            entry_pos: [12.0, 42.0],
            exit_pos: [455.0, 145.0],
            any_state_pos: [12.0, 145.0],
            default_entry: None,
        });
        graph.repair_entries();
        graph.validate(self.states, self.parameters)?;
        *self.graph = Some(graph);
        self.sync_flat_fields();
        Ok(id)
    }

    fn add_leaf(&mut self, state: AnimatorStateNode, scope: GraphScope3D) -> Result<GraphId3D, String> {
        let mut graph = self.graph.clone().ok_or("Missing hierarchical 3D graph")?;
        let id = graph.allocate()?;
        graph.leaves.push(GraphLeaf3D { id, state: state.name.clone(), scope });
        self.states.push(state);
        graph.repair_entries();
        if let Err(error) = graph.validate(self.states, self.parameters) {
            self.states.pop();
            return Err(error);
        }
        *self.graph = Some(graph);
        self.sync_flat_fields();
        Ok(id)
    }

    fn rename_leaf(&mut self, id: GraphId3D, name: String) -> Result<(), String> {
        let mut graph = self.graph.clone().ok_or("Missing hierarchical 3D graph")?;
        let leaf = graph.leaves.iter_mut().find(|l| l.id == id).ok_or("Missing leaf")?;
        let index = self.states.iter().position(|s| s.name == leaf.state).ok_or("Missing state")?;
        leaf.state.clone_from(&name);
        let previous = std::mem::replace(&mut self.states[index].name, name);
        if let Err(error) = graph.validate(self.states, self.parameters) {
            self.states[index].name = previous;
            return Err(error);
        }
        *self.graph = Some(graph);
        self.sync_flat_fields();
        Ok(())
    }

    fn rename_group(&mut self, id: GraphId3D, name: String) -> Result<(), String> {
        let mut graph = self.graph.clone().ok_or("Missing hierarchical 3D graph")?;
        let group = graph.groups.iter_mut().find(|g| g.id == id).ok_or("Missing group")?;
        group.name = name;
        graph.validate(self.states, self.parameters)?;
        *self.graph = Some(graph);
        Ok(())
    }

    fn remove_node(&mut self, node: GraphEntry3D) -> Result<(), String> {
        let mut graph = self.graph.clone().ok_or("Missing hierarchical 3D graph")?;
        let mut removed_groups = BTreeSet::new();
        if let GraphEntry3D::GroupEntry(root_gid) = node {
            if !graph.groups.iter().any(|g| g.id == root_gid) {
                return Err("Missing group".into());
            }
            removed_groups.insert(root_gid);
            let mut changed = true;
            while changed {
                changed = false;
                for group in &graph.groups {
                    if let GraphScope3D::Group(pid) = group.parent
                        && removed_groups.contains(&pid)
                        && removed_groups.insert(group.id)
                    {
                        changed = true;
                    }
                }
            }
        }
        let mut removed_leaves = BTreeSet::new();
        let mut removed_states = BTreeSet::new();
        graph.leaves.retain(|leaf| {
            let drop = match node {
                GraphEntry3D::Leaf(id) => leaf.id == id,
                GraphEntry3D::GroupEntry(_) => matches!(leaf.scope, GraphScope3D::Group(gid) if removed_groups.contains(&gid)),
            };
            if drop {
                removed_leaves.insert(leaf.id);
                removed_states.insert(leaf.state.clone());
            }
            !drop
        });
        if matches!(node, GraphEntry3D::Leaf(_)) && removed_leaves.is_empty() {
            return Err("Missing leaf".into());
        }
        graph.groups.retain(|g| !removed_groups.contains(&g.id));
        graph.edges.retain(|edge| {
            let source_ok = match edge.source {
                GraphSource3D::Leaf(id) => !removed_leaves.contains(&id),
                GraphSource3D::AnyState(GraphScope3D::Group(gid)) => !removed_groups.contains(&gid),
                GraphSource3D::AnyState(GraphScope3D::Root) => true,
            };
            let target_ok = match edge.target {
                GraphTarget3D::Leaf(id) | GraphTarget3D::ViaExit(GraphEntry3D::Leaf(id)) => !removed_leaves.contains(&id),
                GraphTarget3D::GroupEntry(gid) | GraphTarget3D::ViaExit(GraphEntry3D::GroupEntry(gid)) => !removed_groups.contains(&gid),
            };
            source_ok && target_ok
        });
        let mut next_states = self.states.clone();
        next_states.retain(|s| !removed_states.contains(&s.name));
        graph.repair_entries();
        let resolved = graph.resolve(&next_states, self.parameters);
        let mut routes = resolved.edges.into_iter();
        graph.edges.retain(|_| routes.next().flatten().is_some());
        graph.validate(&next_states, self.parameters)?;
        *self.states = next_states;
        *self.graph = Some(graph);
        self.sync_flat_fields();
        Ok(())
    }

    fn move_leaf(&mut self, id: GraphId3D, scope: GraphScope3D, position: [f32; 2]) -> Result<(), String> {
        let mut graph = self.graph.clone().ok_or("Missing hierarchical 3D graph")?;
        graph.validate(self.states, self.parameters)?;
        let leaf = graph.leaves.iter_mut().find(|l| l.id == id).ok_or("Missing leaf")?;
        let state_idx = self.states.iter().position(|s| s.name == leaf.state).ok_or("Missing state")?;
        let mut next_states = self.states.clone();
        leaf.scope = scope;
        next_states[state_idx].position = position;
        graph.repair_entries();
        let resolved = graph.resolve(&next_states, self.parameters);
        let mut routes = resolved.edges.into_iter();
        graph.edges.retain(|_| routes.next().flatten().is_some());
        graph.validate(&next_states, self.parameters)?;
        *self.states = next_states;
        *self.graph = Some(graph);
        self.sync_flat_fields();
        Ok(())
    }

    fn set_entry(&mut self, scope: GraphScope3D, target: GraphEntry3D) -> Result<(), String> {
        let mut graph = self.graph.clone().ok_or("Missing hierarchical 3D graph")?;
        match scope {
            GraphScope3D::Root => graph.root_entry = Some(target),
            GraphScope3D::Group(gid) => {
                graph.groups.iter_mut().find(|g| g.id == gid).ok_or("Missing group")?.default_entry = Some(target);
            }
        }
        graph.validate(self.states, self.parameters)?;
        *self.graph = Some(graph);
        self.sync_flat_fields();
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn add_edge(
        &mut self,
        source: GraphSource3D,
        target: GraphTarget3D,
        duration: f32,
        has_exit_time: bool,
        exit_time: f32,
        condition: Option<ParamCondition>,
    ) -> Result<GraphId3D, String> {
        let mut graph = self.graph.clone().ok_or("Missing hierarchical 3D graph")?;
        let id = graph.allocate()?;
        graph.edges.push(GraphEdge3D { id, source, target, duration, has_exit_time, exit_time, condition });
        graph.validate(self.states, self.parameters)?;
        *self.graph = Some(graph);
        self.sync_flat_fields();
        Ok(id)
    }

    fn remove_edge(&mut self, id: GraphId3D) -> Result<(), String> {
        let mut graph = self.graph.clone().ok_or("Missing hierarchical 3D graph")?;
        let before = graph.edges.len();
        graph.edges.retain(|e| e.id != id);
        if graph.edges.len() == before {
            return Err("Missing edge".into());
        }
        graph.validate(self.states, self.parameters)?;
        *self.graph = Some(graph);
        self.sync_flat_fields();
        Ok(())
    }
}

impl SubStateMachine3D {
    fn repair_entries(&mut self) {
        let rounds = self.groups.len() + 1;
        for _ in 0..rounds {
            let group_entries: BTreeSet<GraphId3D> = self.groups.iter().filter(|g| g.default_entry.is_some()).map(|g| g.id).collect();
            let group_parents: BTreeMap<GraphId3D, GraphScope3D> = self.groups.iter().map(|g| (g.id, g.parent)).collect();
            let mut changed = false;
            for i in 0..self.groups.len() {
                let gid = self.groups[i].id;
                let scope = GraphScope3D::Group(gid);
                let current_valid = match self.groups[i].default_entry {
                    Some(GraphEntry3D::Leaf(lid)) => self.leaves.iter().any(|l| l.id == lid && l.scope == scope),
                    Some(GraphEntry3D::GroupEntry(cid)) => {
                        group_parents.get(&cid) == Some(&scope) && group_entries.contains(&cid)
                    }
                    None => false,
                };
                if !current_valid {
                    let next = self
                        .leaves
                        .iter()
                        .filter(|l| l.scope == scope)
                        .map(|l| l.id)
                        .min()
                        .map(GraphEntry3D::Leaf)
                        .or_else(|| {
                            self.groups
                                .iter()
                                .filter(|g| g.parent == scope && group_entries.contains(&g.id))
                                .map(|g| g.id)
                                .min()
                                .map(GraphEntry3D::GroupEntry)
                        });
                    if self.groups[i].default_entry != next {
                        self.groups[i].default_entry = next;
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        let group_entries: BTreeSet<GraphId3D> = self.groups.iter().filter(|g| g.default_entry.is_some()).map(|g| g.id).collect();
        self.edges.retain(|edge| match edge.target {
            GraphTarget3D::GroupEntry(gid) | GraphTarget3D::ViaExit(GraphEntry3D::GroupEntry(gid)) => group_entries.contains(&gid),
            _ => true,
        });
        let root_valid = match self.root_entry {
            Some(GraphEntry3D::Leaf(lid)) => self.leaves.iter().any(|l| l.id == lid && l.scope == GraphScope3D::Root),
            Some(GraphEntry3D::GroupEntry(gid)) => {
                self.groups.iter().any(|g| g.id == gid && g.parent == GraphScope3D::Root) && group_entries.contains(&gid)
            }
            None => false,
        };
        if !root_valid {
            self.root_entry = self
                .leaves
                .iter()
                .filter(|l| l.scope == GraphScope3D::Root)
                .map(|l| l.id)
                .min()
                .map(GraphEntry3D::Leaf)
                .or_else(|| {
                    self.groups
                        .iter()
                        .filter(|g| g.parent == GraphScope3D::Root && group_entries.contains(&g.id))
                        .map(|g| g.id)
                        .min()
                        .map(GraphEntry3D::GroupEntry)
                });
        }
    }
}

impl AnimatorController {
    fn graph_view_3d(&mut self) -> GraphView3D<'_> {
        GraphView3D {
            default_state: &mut self.default_state,
            states: &mut self.states,
            transitions: &mut self.transitions,
            parameters: &self.parameters,
            graph: &mut self.sub_state_machine_3d,
        }
    }

    fn check_ssm_3d_compat(&self) -> Result<(), String> {
        if let Some(field) = self.incompatible_3d_extension() {
            return Err(format!("sub_state_machine_3d cannot be used with {field}"));
        }
        if self.states.iter().any(AnimatorStateNode::has_motion_2d) {
            return Err("sub_state_machine_3d cannot be used with 2D clips".into());
        }
        Ok(())
    }

    fn active_edge_id_3d(&self) -> Option<(GraphId3D, f32)> {
        let (idx, prog) = self.active_transition?;
        let id = self.sub_state_machine_3d.as_ref()?.edges.get(idx)?.id;
        Some((id, prog))
    }

    fn restore_active_edge_3d(&mut self, saved: Option<(GraphId3D, f32)>) {
        self.active_transition = saved.and_then(|(id, prog)| {
            let idx = self.sub_state_machine_3d.as_ref()?.edges.iter().position(|e| e.id == id)?;
            Some((idx, prog))
        });
    }

    pub fn ensure_sub_state_machine_3d(&mut self, watermark: GraphId3D) -> Result<&mut SubStateMachine3D, String> {
        self.check_ssm_3d_compat()?;
        if self.sub_state_machine_3d.is_none() {
            let migrated = SubStateMachine3D::migrate(&self.states, &self.default_state, &self.transitions, &self.parameters, watermark)?;
            self.sub_state_machine_3d = Some(migrated);
        }
        Ok(self.sub_state_machine_3d.as_mut().expect("graph initialized"))
    }

    pub fn add_graph_group_3d(&mut self, name: String, parent: GraphScope3D, position: [f32; 2], watermark: GraphId3D) -> Result<GraphId3D, String> {
        self.check_ssm_3d_compat()?;
        self.graph_view_3d().add_group(name, parent, position, watermark)
    }

    pub fn add_graph_leaf_3d(&mut self, state: AnimatorStateNode, scope: GraphScope3D) -> Result<GraphId3D, String> {
        self.graph_view_3d().add_leaf(state, scope)
    }

    pub fn rename_graph_leaf_3d(&mut self, id: GraphId3D, name: String) -> Result<(), String> {
        let old = self.sub_state_machine_3d.as_ref().and_then(|g| g.leaves.iter().find(|l| l.id == id).map(|l| l.state.clone()));
        self.graph_view_3d().rename_leaf(id, name.clone())?;
        if old.as_deref() == Some(self.current_state.as_str()) {
            self.current_state = name;
        }
        Ok(())
    }

    pub fn rename_graph_group_3d(&mut self, id: GraphId3D, name: String) -> Result<(), String> {
        self.graph_view_3d().rename_group(id, name)
    }

    pub fn remove_graph_node_3d(&mut self, node: GraphEntry3D) -> Result<(), String> {
        let saved = self.active_edge_id_3d();
        self.graph_view_3d().remove_node(node)?;
        self.restore_active_edge_3d(saved);
        if !self.states.iter().any(|s| s.name == self.current_state) {
            self.current_state.clone_from(&self.default_state);
        }
        Ok(())
    }

    pub fn move_graph_leaf_3d(&mut self, id: GraphId3D, scope: GraphScope3D, position: [f32; 2]) -> Result<(), String> {
        let saved = self.active_edge_id_3d();
        self.graph_view_3d().move_leaf(id, scope, position)?;
        self.restore_active_edge_3d(saved);
        Ok(())
    }

    pub fn set_graph_entry_3d(&mut self, scope: GraphScope3D, target: GraphEntry3D) -> Result<(), String> {
        self.graph_view_3d().set_entry(scope, target)
    }

    pub fn add_graph_edge_3d(
        &mut self,
        source: GraphSource3D,
        target: GraphTarget3D,
        duration: f32,
        has_exit_time: bool,
        exit_time: f32,
        condition: Option<ParamCondition>,
    ) -> Result<GraphId3D, String> {
        self.graph_view_3d().add_edge(source, target, duration, has_exit_time, exit_time, condition)
    }

    pub fn remove_graph_edge_3d(&mut self, id: GraphId3D) -> Result<(), String> {
        let saved = self.active_edge_id_3d();
        self.graph_view_3d().remove_edge(id)?;
        self.restore_active_edge_3d(saved);
        Ok(())
    }

    pub fn sync_sub_state_machine_3d_flat_fields(&mut self) {
        self.graph_view_3d().sync_flat_fields();
    }

    pub fn active_sub_state_path_3d(&self) -> Vec<String> {
        self.sub_state_machine_3d.as_ref().map_or_else(Vec::new, |g| g.scope_path_for_state(&self.current_state))
    }
}

impl AnimatorLayer3D {
    fn graph_view_3d<'a>(&'a mut self, parameters: &'a [AnimatorParam]) -> GraphView3D<'a> {
        GraphView3D {
            default_state: &mut self.default_state,
            states: &mut self.states,
            transitions: &mut self.transitions,
            parameters,
            graph: &mut self.sub_state_machine_3d,
        }
    }

    pub fn ensure_sub_state_machine_3d(&mut self, parameters: &[AnimatorParam], watermark: GraphId3D) -> Result<&mut SubStateMachine3D, String> {
        if self.sub_state_machine_3d.is_none() {
            let migrated = SubStateMachine3D::migrate(&self.states, &self.default_state, &self.transitions, parameters, watermark)?;
            self.sub_state_machine_3d = Some(migrated);
        }
        Ok(self.sub_state_machine_3d.as_mut().expect("graph initialized"))
    }

    pub fn add_graph_group_3d(&mut self, name: String, parent: GraphScope3D, position: [f32; 2], parameters: &[AnimatorParam], watermark: GraphId3D) -> Result<GraphId3D, String> {
        self.graph_view_3d(parameters).add_group(name, parent, position, watermark)
    }

    pub fn add_graph_leaf_3d(&mut self, state: AnimatorStateNode, scope: GraphScope3D, parameters: &[AnimatorParam]) -> Result<GraphId3D, String> {
        self.graph_view_3d(parameters).add_leaf(state, scope)
    }

    pub fn rename_graph_leaf_3d(&mut self, id: GraphId3D, name: String, parameters: &[AnimatorParam]) -> Result<(), String> {
        self.graph_view_3d(parameters).rename_leaf(id, name)
    }

    pub fn rename_graph_group_3d(&mut self, id: GraphId3D, name: String, parameters: &[AnimatorParam]) -> Result<(), String> {
        self.graph_view_3d(parameters).rename_group(id, name)
    }

    pub fn remove_graph_node_3d(&mut self, node: GraphEntry3D, parameters: &[AnimatorParam]) -> Result<(), String> {
        self.graph_view_3d(parameters).remove_node(node)
    }

    pub fn move_graph_leaf_3d(&mut self, id: GraphId3D, scope: GraphScope3D, position: [f32; 2], parameters: &[AnimatorParam]) -> Result<(), String> {
        self.graph_view_3d(parameters).move_leaf(id, scope, position)
    }

    pub fn set_graph_entry_3d(&mut self, scope: GraphScope3D, target: GraphEntry3D, parameters: &[AnimatorParam]) -> Result<(), String> {
        self.graph_view_3d(parameters).set_entry(scope, target)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_graph_edge_3d(
        &mut self,
        source: GraphSource3D,
        target: GraphTarget3D,
        duration: f32,
        has_exit_time: bool,
        exit_time: f32,
        condition: Option<ParamCondition>,
        parameters: &[AnimatorParam],
    ) -> Result<GraphId3D, String> {
        self.graph_view_3d(parameters).add_edge(source, target, duration, has_exit_time, exit_time, condition)
    }

    pub fn remove_graph_edge_3d(&mut self, id: GraphId3D, parameters: &[AnimatorParam]) -> Result<(), String> {
        self.graph_view_3d(parameters).remove_edge(id)
    }

    pub fn sync_sub_state_machine_3d_flat_fields(&mut self, parameters: &[AnimatorParam]) {
        self.graph_view_3d(parameters).sync_flat_fields();
    }

    pub fn active_sub_state_path_3d(&self) -> Vec<String> {
        self.sub_state_machine_3d.as_ref().map_or_else(Vec::new, |g| g.scope_path_for_state(&self.default_state))
    }

    pub fn state_sub_state_path_3d(&self, state: &str) -> Vec<String> {
        self.sub_state_machine_3d.as_ref().map_or_else(Vec::new, |g| g.scope_path_for_state(state))
    }
}
