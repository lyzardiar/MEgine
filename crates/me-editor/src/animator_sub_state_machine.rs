use crate::{inspector_anim2d as doc, inspector_components::animator::graph::{condition_parameter, format_threshold, parse_threshold}, kit, state::{EditorState, FocusPanel}, theme_ext::pk, tool_state::AnimatorSelection};
use me_anim::{AnimatorController, AnimatorStateNode, controller::*};
use me_app::App;
use me_base::AssetGuid;
use me_ui::{FontKind, UiNodeId, UiTree};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Selection { Node(GraphEntry2D), Edge(GraphId2D) }

#[derive(Clone, Copy, Debug)]
pub(crate) enum LinkSource { Entry, Transition(GraphSource2D) }

#[derive(Clone, Copy, Debug)]
pub(crate) enum LayoutNode { Group(GraphId2D), Entry, Any, Exit }

impl LayoutNode {
    pub(crate) fn from_widget(name: &str) -> Option<Self> {
        match name {
            "AnimNode_Entry::box" => Some(Self::Entry),
            "AnimNode_Any::box" => Some(Self::Any),
            "AnimNode_Exit::box" => Some(Self::Exit),
            _ => name.strip_prefix("AnimSSMGroup_")?.parse().ok().map(Self::Group),
        }
    }

    pub(crate) fn position(self, controller: &mut AnimatorController, local: Option<GraphId2D>) -> Option<&mut [f32; 2]> {
        let graph = controller.sub_state_machine_2d.as_mut()?;
        if let Self::Group(id) = self { return Some(&mut graph.groups.iter_mut().find(|group| group.id == id)?.position); }
        let (entry, any, exit) = if let Some(id) = local {
            let group = graph.groups.iter_mut().find(|group| group.id == id)?;
            (&mut group.entry_pos, &mut group.any_state_pos, &mut group.exit_pos)
        } else { (&mut controller.entry_pos, &mut controller.any_state_pos, &mut controller.exit_pos) };
        match self { Self::Entry => Some(entry), Self::Any => Some(any), Self::Exit => Some(exit), Self::Group(_) => None }
    }
}

#[derive(Clone, Copy)]
struct View { pan: [f32; 2], scroll: f32, selection: Option<Selection> }

#[derive(Default)]
pub(crate) struct Session {
    pub group: Option<GraphId2D>,
    pub selection: Option<Selection>,
    pub watermark: HashMap<AssetGuid, GraphId2D>,
    views: HashMap<(AssetGuid, Option<GraphId2D>), View>,
    current_groups: HashMap<AssetGuid, Option<GraphId2D>>,
    edit_view: Option<(AssetGuid, Option<GraphId2D>, View)>,
    pending: Option<(AnimatorController, Vec<String>)>,
    restore_selection: Option<Selection>,
    source: Option<GraphSource2D>,
    target: Option<GraphTarget2D>,
    via_exit: bool,
    rule: Option<usize>,
    rule_op: usize,
    rule_threshold: f32,
    exit_time: Option<f32>,
    error: Option<String>,
}

impl Session {
    pub(crate) fn has_preview(&self) -> bool { self.pending.is_some() }

    fn clear_link(&mut self) {
        self.source = None;
        self.target = None;
        self.via_exit = false;
        self.rule = None;
        self.rule_op = 0;
        self.rule_threshold = 0.0;
        self.exit_time = None;
    }
}

fn scope(state: &EditorState) -> GraphScope2D {
    state.animator2d.graph.group.map_or(GraphScope2D::Root, GraphScope2D::Group)
}

fn rule_ops(value: &AnimatorParamValue) -> &'static [ConditionOp] {
    match value {
        AnimatorParamValue::Float(_) | AnimatorParamValue::Int(_) => &[ConditionOp::Greater, ConditionOp::Less, ConditionOp::Equals],
        AnimatorParamValue::Bool(_) | AnimatorParamValue::Trigger(_) => &[ConditionOp::IfTrue, ConditionOp::IfFalse],
    }
}

pub(crate) fn begin_play(state: &mut EditorState, app: &App) {
    let Some(guid) = state.animator2d.active.as_ref().map(|reference| reference.guid) else { return };
    if doc::controller(state, app).is_none_or(|controller| controller.sub_state_machine_2d.is_none()) { return; }
    save_view(state);
    let session = &mut state.animator2d.graph;
    session.edit_view = session.views.get(&(guid, session.group)).copied().map(|view| (guid, session.group, view));
}

pub(crate) fn end_play(state: &mut EditorState, app: &App) {
    let Some((guid, group, view)) = state.animator2d.graph.edit_view.take() else { return };
    state.animator2d.graph.views.insert((guid, group), view);
    state.animator2d.graph.current_groups.insert(guid, group);
    if state.animator2d.active.as_ref().is_some_and(|reference| reference.guid == guid) {
        restore_view(state, group);
        sync_selection(state, app);
    }
}

pub(crate) fn save_view(state: &mut EditorState) {
    let Some(reference) = &state.animator2d.active else { return };
    let session = &mut state.animator2d.graph;
    session.views.insert((reference.guid, session.group), View { pan: state.tools.anim_pan, scroll: state.animator2d.blend.scroll.get(), selection: session.selection });
    session.current_groups.insert(reference.guid, session.group);
}

pub(crate) fn restore_view(state: &mut EditorState, group: Option<GraphId2D>) {
    let session = &mut state.animator2d.graph;
    session.group = group;
    session.clear_link();
    session.pending = None;
    session.error = None;
    let saved = state.animator2d.active.as_ref().and_then(|reference| session.views.get(&(reference.guid, group))).copied();
    state.tools.anim_pan = saved.map_or([16.0, 14.0], |view| view.pan);
    state.animator2d.blend.scroll.set(saved.map_or(0.0, |view| view.scroll));
    session.selection = saved.and_then(|view| view.selection);
}

pub(crate) fn restore_controller_view(state: &mut EditorState) {
    let group = state.animator2d.active.as_ref().and_then(|reference| state.animator2d.graph.current_groups.get(&reference.guid)).copied().flatten();
    restore_view(state, group);
}

pub(crate) fn sync_selection(state: &mut EditorState, app: &App) {
    if state.animator2d.layer.override_selected { return; }
    let Some(ctrl) = doc::controller(state, app) else { return };
    let Some(graph) = &ctrl.sub_state_machine_2d else { return };
    if state.animator2d.graph.group.is_some_and(|id| !graph.groups.iter().any(|group| group.id == id)) {
        restore_view(state, None);
        return sync_selection(state, app);
    }
    let selected = state.animator2d.graph.selection;
    let leaf = match selected {
        Some(Selection::Node(GraphEntry2D::Leaf(id))) => graph.leaves.iter().find(|leaf| leaf.id == id && leaf.scope == scope(state))
            .and_then(|leaf| ctrl.states.iter().position(|node| node.name == leaf.state)),
        _ => None,
    };
    state.tools.anim_selected = leaf.map_or(AnimatorSelection::None, AnimatorSelection::State);
}

fn navigate(state: &mut EditorState, app: &App, group: Option<GraphId2D>, selection: Option<Selection>) {
    save_view(state);
    doc::blend::reset(state);
    restore_view(state, group);
    if selection.is_some() { state.animator2d.graph.selection = selection; }
    sync_selection(state, app);
}

fn focus_leaf(state: &mut EditorState, app: &App, id: GraphId2D) {
    let Some((scope, position)) = doc::controller(state, app).and_then(|ctrl| {
        let leaf = ctrl.sub_state_machine_2d.as_ref()?.leaves.iter().find(|leaf| leaf.id == id)?;
        let position = ctrl.states.iter().find(|node| node.name == leaf.state)?.position;
        Some((leaf.scope, position))
    }) else { return };
    let group = match scope { GraphScope2D::Root => None, GraphScope2D::Group(id) => Some(id) };
    navigate(state, app, group, Some(Selection::Node(GraphEntry2D::Leaf(id))));
    state.tools.anim_pan = [55.0 - position[0], 90.0 - position[1]];
}

pub(crate) fn select_leaf(state: &mut EditorState, app: &App, index: usize) -> bool {
    if state.animator2d.layer.override_selected { return false; }
    let Some((ctrl, graph)) = doc::controller(state, app).and_then(|ctrl| Some((ctrl, ctrl.sub_state_machine_2d.as_ref()?))) else { return false };
    let Some(leaf) = ctrl.states.get(index).and_then(|node| graph.leaves.iter().find(|leaf| leaf.state == node.name)) else { return true };
    let id = leaf.id;
    if let Some(source) = state.animator2d.graph.source && state.animator2d.graph.target.is_none() {
        let target = GraphTarget2D::Leaf(id);
        if !state.is_playing && !state.animator2d.graph.via_exit && targets(graph, scope(state), source).contains(&target) { state.animator2d.graph.target = Some(target); }
        else { state.animator2d.graph.error = Some("目标必须属于当前图。离组过渡请经过 Exit。".into()); }
        return true;
    }
    if state.tools.anim_selected != AnimatorSelection::State(index) { doc::blend::reset(state); }
    state.animator2d.graph.selection = Some(Selection::Node(GraphEntry2D::Leaf(id)));
    state.tools.anim_selected = AnimatorSelection::State(index);
    true
}

fn targets(graph: &SubStateMachine2D, scope: GraphScope2D, source: GraphSource2D) -> Vec<GraphTarget2D> {
    let mut targets: Vec<_> = graph.leaves.iter().filter(|leaf| leaf.scope == scope).map(|leaf| GraphTarget2D::Leaf(leaf.id)).collect();
    match scope {
        GraphScope2D::Root => targets.extend(graph.groups.iter().filter(|group| group.default_leaf.is_some()).map(|group| GraphTarget2D::GroupEntry(group.id))),
        GraphScope2D::Group(id) if matches!(source, GraphSource2D::Leaf(_)) => {
            targets.extend(graph.leaves.iter().filter(|leaf| leaf.scope == GraphScope2D::Root).map(|leaf| GraphTarget2D::ViaExit(GraphEntry2D::Leaf(leaf.id))));
            targets.extend(graph.groups.iter().filter(|group| group.id != id && group.default_leaf.is_some()).map(|group| GraphTarget2D::ViaExit(GraphEntry2D::GroupEntry(group.id))));
        }
        _ => {}
    }
    targets
}

pub(crate) fn drop_link(source: LinkSource, widget: &str, state: &mut EditorState, app: &mut App) {
    if state.is_playing { return; }
    let Some(ctrl) = doc::controller(state, app) else { return };
    let Some(graph) = &ctrl.sub_state_machine_2d else { return };
    let local = scope(state);
    let leaf = widget.strip_prefix("AnimState_").and_then(|index| ctrl.states.get(index.parse::<usize>().ok()?))
        .and_then(|node| graph.leaves.iter().find(|leaf| leaf.state == node.name)).map(|leaf| GraphTarget2D::Leaf(leaf.id));
    let target = leaf.or_else(|| widget.strip_prefix("AnimSSMGroup_")?.parse().ok().map(GraphTarget2D::GroupEntry));
    let LinkSource::Transition(source) = source else {
        let mut candidate = ctrl.clone();
        state.animator2d.graph.clear_link();
        state.animator2d.graph.error = None;
        match target.map(|target| candidate.set_graph_entry_2d(local, target_entry(target))) {
            Some(Ok(())) => apply(state, app, candidate),
            Some(Err(error)) => state.animator2d.graph.error = Some(error),
            None => state.animator2d.graph.error = Some("入口只能连接当前图中的有效目标。".into()),
        }
        return;
    };
    let available = targets(graph, local, source);
    let via_exit = widget == "AnimNode_Exit::box" && available.iter().any(|route| matches!(route, GraphTarget2D::ViaExit(_)));
    let target = target.filter(|target| available.contains(target));
    let session = &mut state.animator2d.graph;
    session.clear_link();
    session.source = (target.is_some() || via_exit).then_some(source);
    session.target = target;
    session.via_exit = via_exit;
    session.error = session.source.is_none().then(|| "连接目标无效。请选择当前图的状态，离组时请连接到 Exit。".into());
}

pub(crate) fn entry_name(graph: &SubStateMachine2D, target: GraphEntry2D) -> &str {
    match target {
        GraphEntry2D::Leaf(id) => graph.leaves.iter().find(|leaf| leaf.id == id).map_or("缺失的状态", |leaf| leaf.state.as_str()),
        GraphEntry2D::GroupEntry(id) => graph.groups.iter().find(|group| group.id == id).map_or("缺失的子图", |group| group.name.as_str()),
    }
}

pub(crate) fn target_entry(target: GraphTarget2D) -> GraphEntry2D {
    match target {
        GraphTarget2D::Leaf(id) => GraphEntry2D::Leaf(id),
        GraphTarget2D::GroupEntry(id) => GraphEntry2D::GroupEntry(id),
        GraphTarget2D::ViaExit(target) => target,
    }
}

fn focus_target(state: &mut EditorState, app: &App, graph: &SubStateMachine2D, target: GraphEntry2D) {
    match target {
        GraphEntry2D::Leaf(id) => focus_leaf(state, app, id),
        GraphEntry2D::GroupEntry(id) => {
            let leaf = graph.groups.iter().find(|group| group.id == id).and_then(|group| group.default_leaf);
            if let Some(leaf) = leaf.filter(|leaf| graph.leaves.iter().any(|node| node.id == *leaf && node.scope == GraphScope2D::Group(id))) {
                focus_leaf(state, app, leaf);
            } else { navigate(state, app, Some(id), None); }
        }
    }
}

fn apply(state: &mut EditorState, app: &mut App, candidate: AnimatorController) {
    doc::edit_controller(state, app, |_, ctrl| *ctrl = candidate);
    sync_selection(state, app);
}

fn preview(state: &mut EditorState, before: &SubStateMachine2D, candidate: AnimatorController) {
    let after = candidate.sub_state_machine_2d.as_ref().unwrap();
    let removed: Vec<_> = before.edges.iter().filter(|edge| !after.edges.iter().any(|other| other.id == edge.id)).collect();
    let members = before.leaves.len().saturating_sub(after.leaves.len());
    let root = after.root_entry.map_or("空", |target| entry_name(after, target));
    let mut summary = vec![format!("移除 {members} 个叶"), format!("根入口 {root}"), format!("清除 {} 条边", removed.len())];
    for edge in removed {
        let source = match edge.source {
            GraphSource2D::Leaf(id) => entry_name(before, GraphEntry2D::Leaf(id)),
            GraphSource2D::AnyState(_) => "Any State",
        };
        let target = entry_name(before, target_entry(edge.target));
        summary.push(format!("#{}  {source} → {target}", edge.id));
    }
    summary.extend(after.groups.iter().filter_map(|group| {
        let previous = before.groups.iter().find(|other| other.id == group.id)?;
        (previous.default_leaf != group.default_leaf).then(|| format!("{} 默认入口 → {}", group.name,
            group.default_leaf.map_or("空", |id| entry_name(after, GraphEntry2D::Leaf(id)))))
    }));
    let layout = after.leaves.iter().find_map(|leaf| {
        let previous = before.leaves.iter().find(|other| other.id == leaf.id)?;
        if previous.scope == leaf.scope { return None; }
        let position = candidate.states.iter().find(|node| node.name == leaf.state)?.position;
        Some(format!("位置 ({:.0}, {:.0})", position[0], position[1]))
    });
    summary.extend(layout);
    doc::blend::clear_focus(state);
    state.animator2d.blend.scroll.set(0.0);
    state.animator2d.graph.pending = Some((candidate, summary));
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if state.animator2d.layer.override_selected { return false; }
    let legacy = matches!(name, "AnimAddStateBtn" | "AnimDelStateBtn" | "AnimSetDefaultBtn" | "AnimBeginTransBtn");
    if !name.starts_with("AnimSSM") && !legacy { return false; }
    let Some(guid) = state.animator2d.active.as_ref().map(|reference| reference.guid) else { return false };
    let Some(ctrl) = doc::controller(state, app) else { return false };
    if ctrl.sub_state_machine_2d.is_none() && name != "AnimSSMCreate" { return false; }
    let mut candidate = ctrl.clone();
    let selected = state.animator2d.graph.selection;
    let route = |prefix: &str| name.strip_prefix(prefix).and_then(|value| value.parse::<u64>().ok());
    state.focus_panel = FocusPanel::Animator;
    if name == "AnimSSMRoot" { navigate(state, app, None, None); return true; }
    if let Some(id) = route("AnimSSMOpen_") {
        if candidate.sub_state_machine_2d.as_ref().is_some_and(|graph| graph.groups.iter().any(|group| group.id == id)) {
            navigate(state, app, Some(id), None);
        }
        return true;
    }
    if let Some(id) = route("AnimSSMGroup_") {
        state.animator2d.graph.selection = Some(Selection::Node(GraphEntry2D::GroupEntry(id)));
        sync_selection(state, app);
        return true;
    }
    if let Some(id) = route("AnimSSMEdge_") {
        state.animator2d.graph.selection = Some(Selection::Edge(id));
        sync_selection(state, app);
        return true;
    }
    if name == "AnimSSMLocate" {
        let leaf = app.world.get_resource::<me_scene::animation_2d::AnimationRuntime2D>().and_then(|runtime| runtime.animator_fixed_frame(state.inspected_entity()?)).and_then(|frame| frame.leaf_id);
        if let Some(id) = leaf { focus_leaf(state, app, id); }
        return true;
    }
    if name == "AnimSSMCancel" {
        state.animator2d.graph.pending = None;
        state.animator2d.graph.clear_link();
        state.animator2d.graph.error = None;
        doc::blend::clear_focus(state);
        return true;
    }
    let before = candidate.sub_state_machine_2d.clone();
    let graph = before.as_ref();
    if let Some(index) = route("AnimSSMIssueFocus_") && let Some(graph) = graph {
        let resolved = graph.resolve(&candidate);
        if let Some(issue) = resolved.issues.get(index as usize) && let Some(id) = issue.id {
            if issue.field.starts_with("edges[") && !issue.field.ends_with(".id")
                && let Some(edge) = graph.edges.iter().find(|edge| edge.id == id) {
                let view = match edge.source {
                    GraphSource2D::Leaf(leaf) => resolved.leaves.get(&leaf).map(|&(_, scope)| scope),
                    GraphSource2D::AnyState(scope) => Some(scope),
                };
                if let Some(view) = view {
                    navigate(state, app, match view { GraphScope2D::Root => None, GraphScope2D::Group(group) => Some(group) }, Some(Selection::Edge(id)));
                } else { focus_target(state, app, graph, target_entry(edge.target)); }
            } else if resolved.leaves.contains_key(&id) { focus_leaf(state, app, id); }
            else if graph.groups.iter().filter(|group| group.id == id).count() == 1 {
                navigate(state, app, None, Some(Selection::Node(GraphEntry2D::GroupEntry(id))));
            }
        }
        return true;
    }
    if let Some(graph) = graph && let Some(Selection::Edge(id)) = selected && let Some(edge) = graph.edges.iter().find(|edge| edge.id == id) {
        if name == "AnimSSMTarget" { focus_target(state, app, graph, target_entry(edge.target)); return true; }
        if name == "AnimSSMSource" {
            match edge.source {
                GraphSource2D::Leaf(id) => focus_leaf(state, app, id),
                GraphSource2D::AnyState(scope) => navigate(state, app, match scope { GraphScope2D::Root => None, GraphScope2D::Group(id) => Some(id) }, None),
            }
            return true;
        }
    }
    if state.is_playing { return true; }
    let local = scope(state);
    let result = (|| -> Result<(), String> {
        match name {
            "AnimSSMCreate" if local == GraphScope2D::Root => {
                let name = (1..).map(|n| format!("Sub State Machine {n}")).find(|name| candidate.states.iter().all(|node| node.name != *name)
                    && graph.is_none_or(|graph| graph.groups.iter().all(|node| node.name != *name))).ok_or("No group name")?;
                let floor = state.animator2d.graph.watermark.get(&guid).copied().unwrap_or(1);
                let id = candidate.add_graph_group_2d(name, [300.0, 66.0 + graph.map_or(0, |graph| graph.groups.len()) as f32 * 62.0], floor)?;
                state.animator2d.graph.selection = Some(Selection::Node(GraphEntry2D::GroupEntry(id)));
            }
            "AnimAddStateBtn" => {
                let n = (1..).find(|n| candidate.states.iter().all(|node| node.name != format!("State_{n}"))).ok_or("No state name")?;
                let node = AnimatorStateNode::empty(format!("State_{n}"), [162.0 + (n as f32 * 24.0) % 180.0, 65.0 + (n as f32 * 56.0) % 240.0]);
                let id = candidate.add_graph_leaf_2d(node, local)?;
                state.animator2d.graph.selection = Some(Selection::Node(GraphEntry2D::Leaf(id)));
            }
            "AnimSetDefaultBtn" => if let Some(Selection::Node(node)) = selected { candidate.set_graph_entry_2d(local, node)?; },
            "AnimDelStateBtn" => {
                if let Some(Selection::Node(node)) = selected {
                    candidate.remove_graph_node_2d(node)?;
                    preview(state, graph.ok_or("Missing graph")?, candidate);
                }
                return Ok(());
            }
            "AnimSSMConfirm" => {
                let Some((pending, _)) = state.animator2d.graph.pending.take() else { return Ok(()) };
                doc::blend::clear_focus(state);
                let after = pending.sub_state_machine_2d.as_ref().unwrap();
                state.animator2d.graph.restore_selection = selected;
                if let Some(Selection::Node(node)) = selected {
                    let replacement = match node {
                        GraphEntry2D::Leaf(id) if !after.leaves.iter().any(|leaf| leaf.id == id && leaf.scope == local) => match local {
                            GraphScope2D::Root => after.root_entry,
                            GraphScope2D::Group(group) => after.groups.iter().find(|item| item.id == group).and_then(|item| item.default_leaf).map(GraphEntry2D::Leaf),
                        },
                        GraphEntry2D::GroupEntry(id) if !after.groups.iter().any(|group| group.id == id) => after.root_entry,
                        _ => Some(node),
                    };
                    state.animator2d.graph.selection = replacement.map(Selection::Node);
                }
                candidate = pending;
            }
            "AnimBeginTransBtn" | "AnimSSMAny" => {
                state.animator2d.graph.clear_link();
                state.animator2d.graph.source = if name == "AnimSSMAny" { Some(GraphSource2D::AnyState(local)) }
                    else if let Some(Selection::Node(GraphEntry2D::Leaf(id))) = selected { Some(GraphSource2D::Leaf(id)) } else { None };
                return Ok(());
            }
            _ if route("AnimSSMMove_").is_some() => {
                let id = route("AnimSSMMove_").unwrap();
                let Some(Selection::Node(GraphEntry2D::Leaf(leaf))) = selected else { return Ok(()) };
                let destination = if id == 0 { GraphScope2D::Root } else { GraphScope2D::Group(id) };
                if destination == local { return Ok(()); }
                let graph = graph.ok_or("Missing graph")?;
                let used = |position: f32| graph.leaves.iter().filter(|leaf| leaf.scope == destination)
                    .filter_map(|leaf| candidate.states.iter().find(|node| node.name == leaf.state))
                    .any(|node| (node.position[0] - position).abs() < 124.0 && (node.position[1] - 92.0).abs() < 48.0);
                let position = (0..).map(|i| 170.0f32 + i as f32 * 142.0).find(|x| !used(*x)).ok_or("No available position")?;
                candidate.move_graph_leaf_2d(leaf, destination, [position, 92.0])?;
                preview(state, graph, candidate);
                return Ok(());
            }
            _ if route("AnimSSMRoute_").is_some() => {
                let graph = graph.ok_or("Missing graph")?;
                let source = state.animator2d.graph.source.ok_or("Choose a source first")?;
                state.animator2d.graph.target = targets(graph, local, source).get(route("AnimSSMRoute_").unwrap() as usize).copied()
                    .filter(|target| !state.animator2d.graph.via_exit || matches!(target, GraphTarget2D::ViaExit(_)));
                return Ok(());
            }
            _ if route("AnimSSMRule_").is_some() => {
                let index = route("AnimSSMRule_").unwrap() as usize;
                if index > candidate.parameters.len() { return Err("过渡条件无效".into()); }
                state.animator2d.graph.rule = Some(index);
                state.animator2d.graph.rule_op = 0;
                state.animator2d.graph.rule_threshold = 0.0;
                if index == candidate.parameters.len() && state.animator2d.graph.exit_time.is_none() { state.animator2d.graph.exit_time = Some(1.0); }
                return Ok(());
            }
            _ if route("AnimSSMRuleOp_").is_some() => {
                state.animator2d.graph.rule_op = route("AnimSSMRuleOp_").unwrap() as usize;
                return Ok(());
            }
            "AnimSSMCommitLink" => {
                let graph = candidate.sub_state_machine_2d.as_mut().ok_or("Missing graph")?;
                let source = state.animator2d.graph.source.ok_or("Choose a source first")?;
                let target = state.animator2d.graph.target.ok_or("Choose a target first")?;
                let index = state.animator2d.graph.rule.ok_or("请选择过渡条件")?;
                let condition = candidate.parameters.get(index).map(|param| {
                    let ops = rule_ops(&param.value);
                    let op = ops.get(state.animator2d.graph.rule_op).copied().unwrap_or(ops[0]);
                    let threshold = state.animator2d.graph.rule_threshold;
                    ParamCondition { param: param.name.clone(), op, threshold }
                });
                let exit_time = state.animator2d.graph.exit_time;
                if condition.is_none() && exit_time.is_none() { return Err("请设置条件或 Exit Time".into()); }
                let id = graph.allocate()?;
                graph.edges.push(GraphEdge2D { id, source, target, has_exit_time: exit_time.is_some(), exit_time: exit_time.unwrap_or(1.0), condition, blend_2d: Default::default() });
                candidate.sub_state_machine_2d.as_ref().unwrap().validate(&candidate)?;
                state.animator2d.graph.clear_link();
                state.animator2d.graph.selection = Some(Selection::Edge(id));
            }
            "AnimSSMDeleteEdge" => if let Some(Selection::Edge(id)) = selected {
                candidate.sub_state_machine_2d.as_mut().ok_or("Missing graph")?.edges.retain(|edge| edge.id != id);
                state.animator2d.graph.selection = None;
            },
            "AnimSSMInterruptible" => if let Some(Selection::Edge(id)) = selected {
                let edge = candidate.sub_state_machine_2d.as_mut().and_then(|graph| graph.edges.iter_mut().find(|edge| edge.id == id)).ok_or("Missing edge")?;
                edge.blend_2d.interruptible = !edge.blend_2d.interruptible;
            },
            _ => return Ok(()),
        }
        if let Some(graph) = &candidate.sub_state_machine_2d {
            state.animator2d.graph.watermark.insert(guid, graph.next_id);
        }
        apply(state, app, candidate);
        state.animator2d.graph.error = None;
        Ok(())
    })();
    if let Err(error) = result { state.animator2d.graph.error = Some(error); }
    true
}

pub(crate) fn key(code: winit::keyboard::KeyCode, ctrl: bool, alt: bool, state: &mut EditorState, app: &mut App) -> bool {
    use winit::keyboard::KeyCode::*;
    if state.focus_panel != FocusPanel::Animator || state.animator2d.active.is_none() || state.numeric_field.is_some() { return false; }
    match (code, ctrl, alt) {
        (ArrowUp, false, true) if state.animator2d.graph.group.is_some() && state.open_menu == crate::theme_ext::OpenMenu::None
            && state.animator2d.blend.focus().is_none() && !state.animator2d.graph.has_preview() => command("AnimSSMRoot", state, app),
        (Enter | NumpadEnter, false, false) if !state.animator2d.graph.has_preview() && state.open_menu == crate::theme_ext::OpenMenu::None => match state.animator2d.graph.selection {
            Some(Selection::Node(GraphEntry2D::GroupEntry(id))) => command(&format!("AnimSSMOpen_{id}"), state, app),
            _ => false,
        },
        (Escape, false, false) if state.animator2d.graph.pending.is_some() || state.animator2d.graph.source.is_some() => command("AnimSSMCancel", state, app),
        _ => false,
    }
}

pub(crate) fn sidebar(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, ctrl: &AnimatorController, w: f32) {
    let Some(graph) = &ctrl.sub_state_machine_2d else { return };
    let button = |tree: &mut UiTree, id: &str, label: &str| doc::button(tree, state, parent, id, label, pk::TEXT);
    let line = |tree: &mut UiTree, id: &str, label: &str| {
        let width = w - 20.0;
        let height = kit::wrapped_text_height(label, 11.0, FontKind::Sans, width).ceil().max(17.0);
        let node = tree.spawn(id, me_ui::WidgetKind::Label { text: label.into(), font_size: 11.0 },
            me_ui::UiStyle { width: Some(width), height: Some(height), flex_shrink: 0.0, text_color: pk::WARN,
                text_align: me_ui::TextAlign::Left, ..Default::default() });
        tree.add_child(parent, node);
    };
    let session = &state.animator2d.graph;
    let local = scope(state);
    if let Some(error) = &session.error { line(tree, "AnimSSMError", error); }
    if !state.is_playing && let Some((_, summary)) = &session.pending {
        for (index, row) in summary.iter().enumerate() { line(tree, &format!("AnimSSMPreview_{index}"), row); }
        button(tree, "AnimSSMConfirm", "确认");
        button(tree, "AnimSSMCancel", "取消");
        return;
    }
    if let Some(Selection::Edge(id)) = session.selection && let Some(edge) = graph.edges.iter().find(|edge| edge.id == id) {
        line(tree, "AnimSSMEdgeDetail", &format!("#{} → {}", id, entry_name(graph, target_entry(edge.target))));
        let condition = edge.condition.as_ref().map(|condition| {
            let param = condition_parameter(&ctrl.parameters, condition);
            if matches!(param, Some(AnimatorParamValue::Int(_))) && !matches!(condition.op, ConditionOp::IfTrue | ConditionOp::IfFalse) {
                format!("{} {} {}", condition.param, condition.op.symbol(), format_threshold(condition.threshold, param))
            } else { condition.summary() }
        });
        let condition = condition.as_deref().unwrap_or("Exit Time");
        line(tree, "AnimSSMCondition", condition);
        button(tree, "AnimSSMSource", "查看源");
        button(tree, "AnimSSMTarget", "查看目标");
        if !state.is_playing {
            doc::field(tree, state, parent, "Input_AnimSSMExit", w - 24.0, &format!("Exit Time {}", if edge.has_exit_time { edge.exit_time.to_string() } else { "off".into() }));
            doc::field(tree, state, parent, "Input_AnimSSMBlend", w - 24.0, &format!("Blend (s) {}", edge.blend_2d.duration_sec));
            button(tree, "AnimSSMInterruptible", if edge.blend_2d.interruptible { "打断：允许" } else { "打断：锁定" });
            button(tree, "AnimSSMDeleteEdge", "删除过渡");
        }
    }
    if let Some(Selection::Node(GraphEntry2D::GroupEntry(id))) = session.selection && local == GraphScope2D::Root {
        button(tree, &format!("AnimSSMOpen_{id}"), "打开子图");
        if !state.is_playing {
            button(tree, "AnimSetDefaultBtn", "设为根入口");
            button(tree, "AnimDelStateBtn", "删除子图");
        }
    }
    if state.is_playing { return; }
    if let Some(Selection::Node(node)) = session.selection {
        doc::field(tree, state, parent, "Input_AnimSSMName", w - 24.0, entry_name(graph, node));
        if matches!(node, GraphEntry2D::Leaf(_)) {
            button(tree, "AnimDelStateBtn", "删除状态");
            if local != GraphScope2D::Root { button(tree, "AnimSSMMove_0", "移到根图"); }
            for group in graph.groups.iter().filter(|group| local != GraphScope2D::Group(group.id)) {
                button(tree, &format!("AnimSSMMove_{}", group.id), &format!("移到 {}", group.name));
            }
        }
    }
    if let Some(source) = session.source {
        if session.target.is_some() {
            line(tree, "AnimSSMRule", "选择过渡条件");
            for (index, parameter) in ctrl.parameters.iter().enumerate() {
                button(tree, &format!("AnimSSMRule_{index}"), &parameter.name);
            }
            button(tree, &format!("AnimSSMRule_{}", ctrl.parameters.len()), "仅 Exit Time");
            if let Some(rule) = session.rule {
                let label = ctrl.parameters.get(rule).map_or("仅 Exit Time", |parameter| parameter.name.as_str());
                line(tree, "AnimSSMSelectedRule", label);
                if let Some(parameter) = ctrl.parameters.get(rule) {
                    for (index, op) in rule_ops(&parameter.value).iter().enumerate() {
                        let marker = if index == session.rule_op { "● " } else { "" };
                        button(tree, &format!("AnimSSMRuleOp_{index}"), &format!("{marker}{}", op.symbol()));
                    }
                    if matches!(parameter.value, AnimatorParamValue::Float(_) | AnimatorParamValue::Int(_)) {
                        let threshold = format_threshold(session.rule_threshold, Some(&parameter.value));
                        doc::field(tree, state, parent, "Input_AnimSSMDraftThreshold", w - 24.0, &format!("阈值 {threshold}"));
                    }
                }
                doc::field(tree, state, parent, "Input_AnimSSMDraftExit", w - 24.0, &format!("Exit Time {}", session.exit_time.map_or_else(|| "off".into(), |value| value.to_string())));
                button(tree, "AnimSSMCommitLink", "创建过渡");
            }
        } else {
            for (index, route) in targets(graph, local, source).into_iter().enumerate() {
                if session.via_exit && !matches!(route, GraphTarget2D::ViaExit(_)) { continue; }
                let via = if matches!(route, GraphTarget2D::ViaExit(_)) { "Exit → " } else { "" };
                button(tree, &format!("AnimSSMRoute_{index}"), &format!("{via}{}", entry_name(graph, target_entry(route))));
            }
        }
        button(tree, "AnimSSMCancel", "取消连接");
    } else { button(tree, "AnimSSMAny", "从 Any State 连线"); }
    for (index, issue) in graph.resolve(ctrl).issues.iter().enumerate() {
        line(tree, &format!("AnimSSMIssue_{index}"), &issue.to_string());
        if issue.id.is_some() && !issue.field.ends_with(".id") { button(tree, &format!("AnimSSMIssueFocus_{index}"), "定位记录"); }
    }
}
pub(crate) fn commit_field(state: &mut EditorState, app: &mut App, field: &str) -> bool {
    if !field.starts_with("Input_AnimSSM") { return false; }
    if state.is_playing { return true; }
    if field == "Input_AnimSSMDraftThreshold" {
        let parameter = state.animator2d.graph.rule.and_then(|index| doc::controller(state, app)?.parameters.get(index)).map(|param| &param.value);
        let Some(parameter @ (AnimatorParamValue::Float(_) | AnimatorParamValue::Int(_))) = parameter else { return true; };
        let threshold = parse_threshold(&state.numeric_draft, Some(parameter))
            .map_err(|error| if matches!(parameter, AnimatorParamValue::Float(_)) { "阈值要求有限数值" } else { error });
        let graph = &mut state.animator2d.graph;
        match threshold {
            Ok(value) => { graph.rule_threshold = value; graph.error = None; }
            Err(error) => graph.error = Some(error.into()),
        }
        return true;
    }
    if field == "Input_AnimSSMDraftExit" {
        let value = state.numeric_draft.trim();
        let graph = &mut state.animator2d.graph;
        if value == "off" { graph.exit_time = None; graph.error = None; }
        else if let Ok(value) = value.parse::<f32>() && value.is_finite() && value >= 0.0 { graph.exit_time = Some(value); graph.error = None; }
        else { graph.error = Some("Exit Time 要求非负数".into()); }
        return true;
    }
    let Some(mut candidate) = doc::controller(state, app).cloned() else { return true };
    let Some(selected) = state.animator2d.graph.selection else { return true };
    let value = state.numeric_draft.trim();
    let result = (|| -> Result<(), String> {
        if field == "Input_AnimSSMName" && let Selection::Node(GraphEntry2D::Leaf(id)) = selected {
            return candidate.rename_graph_leaf_2d(id, value.into());
        }
        let mut graph = candidate.sub_state_machine_2d.take().ok_or("Missing graph")?;
        match selected {
            Selection::Node(GraphEntry2D::GroupEntry(id)) if field == "Input_AnimSSMName" =>
                graph.groups.iter_mut().find(|group| group.id == id).ok_or("Missing group")?.name = value.into(),
            Selection::Edge(id) => {
                let edge = graph.edges.iter_mut().find(|edge| edge.id == id).ok_or("Missing edge")?;
                match field {
                    "Input_AnimSSMExit" if value == "off" && edge.condition.is_some() => edge.has_exit_time = false,
                    "Input_AnimSSMExit" => {
                        edge.exit_time = value.parse().map_err(|_| "Exit Time 要求非负数")?;
                        edge.has_exit_time = true;
                    }
                    "Input_AnimSSMBlend" => {
                        let seconds: f32 = value.parse().map_err(|_| "混合时间要求非负数")?;
                        if !seconds.is_finite() || seconds < 0.0 { return Err("混合时间要求非负数".into()); }
                        edge.blend_2d.duration_sec = seconds;
                    }
                    _ => return Ok(()),
                }
            }
            _ => { candidate.sub_state_machine_2d = Some(graph); return Ok(()); }
        }
        graph.validate(&candidate)?;
        candidate.sub_state_machine_2d = Some(graph);
        Ok(())
    })();
    match result {
        Ok(()) => { apply(state, app, candidate); state.animator2d.graph.error = None; }
        Err(error) => state.animator2d.graph.error = Some(error),
    }
    true
}

pub(crate) fn input(name: &str, state: &mut EditorState, app: &App) -> bool {
    if !name.starts_with("Input_AnimSSM") || state.is_playing { return false; }
    let Some(ctrl) = doc::controller(state, app) else { return false };
    let Some(graph) = &ctrl.sub_state_machine_2d else { return false };
    let value = if name == "Input_AnimSSMDraftThreshold" {
        let parameter = state.animator2d.graph.rule.and_then(|index| ctrl.parameters.get(index)).map(|param| &param.value);
        let Some(parameter @ (AnimatorParamValue::Float(_) | AnimatorParamValue::Int(_))) = parameter else { return true; };
        format_threshold(state.animator2d.graph.rule_threshold, Some(parameter))
    } else if name == "Input_AnimSSMDraftExit" {
        state.animator2d.graph.exit_time.map_or_else(|| "off".into(), |value| value.to_string())
    } else { match state.animator2d.graph.selection {
        Some(Selection::Node(node)) if name == "Input_AnimSSMName" => entry_name(graph, node).to_owned(),
        Some(Selection::Edge(id)) => {
            let Some(edge) = graph.edges.iter().find(|edge| edge.id == id) else { return false };
            match name {
                "Input_AnimSSMExit" if edge.has_exit_time => edge.exit_time.to_string(),
                "Input_AnimSSMExit" => "off".into(),
                "Input_AnimSSMBlend" => edge.blend_2d.duration_sec.to_string(),
                _ => return false,
            }
        }
        _ => return false,
    } };
    crate::timeline_2d_actions::focus_field(state, name, value);
    true
}

pub(crate) fn after_history(state: &mut EditorState, app: &App, redo: bool) {
    let graph = doc::controller(state, app).and_then(|ctrl| ctrl.sub_state_machine_2d.clone());
    let session = &mut state.animator2d.graph;
    let Some(graph) = graph else {
        session.group = None;
        session.selection = None;
        return;
    };
    let exists = |selection| match selection {
        Selection::Node(GraphEntry2D::Leaf(id)) => graph.leaves.iter().any(|leaf| leaf.id == id),
        Selection::Node(GraphEntry2D::GroupEntry(id)) => graph.groups.iter().any(|group| group.id == id),
        Selection::Edge(id) => graph.edges.iter().any(|edge| edge.id == id),
    };
    if !redo && session.restore_selection.is_some_and(exists) {
        session.selection = session.restore_selection.take();
    } else if session.selection.is_some_and(|selection| !exists(selection)) {
        let fallback = if let Some(id) = session.group {
            graph.groups.iter().find(|group| group.id == id).and_then(|group| group.default_leaf).map(GraphEntry2D::Leaf)
        } else { graph.root_entry };
        session.selection = fallback.map(Selection::Node);
    }
    sync_selection(state, app);
}
