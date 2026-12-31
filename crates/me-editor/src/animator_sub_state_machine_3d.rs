//! Hierarchical `SubStateMachine3D` editor UI, breadcrumb navigation, and graph authoring
//! for both the Base Layer (`AnimatorController`) and per-layer `layers_3d[i]`.

use crate::{inspector_anim2d as doc, kit, state::{EditorState, FocusPanel, FocusedInput}, theme_ext::{hex, pk, with_alpha}, tool_state::AnimatorSelection};
use me_anim::controller::{GraphEdge3D, GraphEntry3D, GraphGroup3D, GraphId3D, GraphScope3D, GraphSource3D, GraphTarget3D, SubStateMachine3D};
use me_anim::{AnimatorController, AnimatorLayer3D, AnimatorParam, AnimatorParamValue, AnimatorStateNode, ConditionOp, ParamCondition};
use me_app::App;
use me_ecs::Entity;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

const NODE_W: f32 = 128.0;
const NODE_H: f32 = 50.0;
const GROUP_W: f32 = 148.0;
const GROUP_H: f32 = 58.0;
const COL_GROUP: [f32; 4] = hex(0x5B3E8C);
const COL_GROUP_BORDER: [f32; 4] = hex(0x9E7CE0);
const COL_DEFAULT: [f32; 4] = [0.88, 0.42, 0.08, 1.0];
const COL_STATE: [f32; 4] = [0.22, 0.27, 0.36, 1.0];
const COL_ACTIVE: [f32; 4] = [0.12, 0.54, 0.86, 1.0];

#[derive(Default, Clone, Debug)]
pub struct Session3D {
    pub layer_index: Option<usize>,
    pub scope: GraphScope3D,
    pub selected_group: Option<GraphId3D>,
    pub selected_edge: Option<GraphId3D>,
    pub pending_source: Option<GraphSource3D>,
}

impl Session3D {
    pub(crate) fn select_layer(&mut self, layer_index: Option<usize>) { if self.layer_index != layer_index { *self = Self { layer_index, ..Default::default() }; } }
    pub(crate) fn on_layer_removed(&mut self, removed: usize) {
        match self.layer_index { Some(cur) if cur == removed => *self = Self::default(), Some(cur) if cur > removed => *self = Self { layer_index: Some(cur - 1), ..Default::default() }, _ => {} }
    }
    pub(crate) fn on_layers_swapped(&mut self, a: usize, b: usize) {
        match self.layer_index { Some(cur) if cur == a => *self = Self { layer_index: Some(b), ..Default::default() }, Some(cur) if cur == b => *self = Self { layer_index: Some(a), ..Default::default() }, _ => {} }
    }
}

pub(crate) fn active_ssm<'a>(state: &EditorState, ctrl: &'a AnimatorController) -> Option<&'a SubStateMachine3D> {
    ssm_at(ctrl, state.ssm3d.layer_index)
}
fn ssm_at(ctrl: &AnimatorController, idx: Option<usize>) -> Option<&SubStateMachine3D> {
    match idx { None => ctrl.sub_state_machine_3d.as_ref(), Some(i) => ctrl.layers_3d.get(i).and_then(|l| l.sub_state_machine_3d.as_ref()) }
}
pub(crate) fn is_active_3d_ssm(state: &EditorState, ctrl: &AnimatorController) -> bool {
    state.animator2d.active.is_none() && ctrl.incompatible_3d_extension().is_none() && active_ssm(state, ctrl).is_some()
}
fn active_scope(state: &EditorState, g: &SubStateMachine3D) -> GraphScope3D {
    match state.ssm3d.scope { GraphScope3D::Group(id) if g.groups.iter().any(|x| x.id == id) => GraphScope3D::Group(id), _ => GraphScope3D::Root }
}
fn clamp_scope(state: &mut EditorState, app: &App) -> (Option<usize>, GraphScope3D) {
    let layer_idx = state.ssm3d.layer_index;
    let Some(ctrl) = state.inspected_entity().and_then(|o| app.world.get::<AnimatorController>(o)) else { return (layer_idx, state.ssm3d.scope); };
    if let Some(i) = layer_idx && i >= ctrl.layers_3d.len() { state.ssm3d = Session3D::default(); return (None, GraphScope3D::Root); }
    let valid = ssm_at(ctrl, layer_idx).map_or(GraphScope3D::Root, |g| active_scope(state, g));
    if state.ssm3d.scope != valid { state.ssm3d.scope = valid; state.ssm3d.selected_group = None; state.ssm3d.pending_source = None; }
    (layer_idx, valid)
}
fn active_states<'a>(state: &EditorState, ctrl: &'a AnimatorController) -> &'a [AnimatorStateNode] {
    match state.ssm3d.layer_index { None => &ctrl.states, Some(i) => ctrl.layers_3d.get(i).map_or(&ctrl.states, |l| &l.states) }
}
fn active_current_state<'a>(state: &EditorState, app: &'a App, owner: Option<Entity>, ctrl: &'a AnimatorController) -> &'a str {
    match state.ssm3d.layer_index {
        None => &ctrl.current_state,
        Some(i) => {
            if state.is_playing
                && let Some(live) = owner.and_then(|e| app.world.get::<me_anim::AnimatorStateMachine>(e)).and_then(|sm| sm.animator_layer_state(i + 1)).map(|(s, ..)| s)
            { return live; }
            ctrl.layers_3d.get(i).map_or(ctrl.current_state.as_str(), |l| l.default_state.as_str())
        }
    }
}
fn scope_default(g: &SubStateMachine3D, scope: GraphScope3D) -> Option<GraphEntry3D> {
    match scope { GraphScope3D::Root => g.root_entry, GraphScope3D::Group(id) => g.groups.iter().find(|x| x.id == id).and_then(|x| x.default_entry) }
}
fn entry_lbl(g: &SubStateMachine3D, e: GraphEntry3D) -> String {
    match e {
        GraphEntry3D::Leaf(id) => g.leaves.iter().find(|l| l.id == id).map_or("?".into(), |l| l.state.clone()),
        GraphEntry3D::GroupEntry(id) => g.groups.iter().find(|x| x.id == id).map_or("?".into(), |x| format!("[{}]", x.name)),
    }
}
fn target_lbl(g: &SubStateMachine3D, t: GraphTarget3D) -> String {
    match t { GraphTarget3D::Leaf(id) => entry_lbl(g, GraphEntry3D::Leaf(id)), GraphTarget3D::GroupEntry(id) => entry_lbl(g, GraphEntry3D::GroupEntry(id)), GraphTarget3D::ViaExit(e) => format!("Exit → {}", entry_lbl(g, e)) }
}
fn source_lbl(g: &SubStateMachine3D, s: GraphSource3D) -> String {
    match s {
        GraphSource3D::Leaf(id) => entry_lbl(g, GraphEntry3D::Leaf(id)),
        GraphSource3D::AnyState(GraphScope3D::Root) => "Any State (Root)".into(),
        GraphSource3D::AnyState(GraphScope3D::Group(id)) => format!("Any State ({})", g.groups.iter().find(|x| x.id == id).map_or("?", |x| x.name.as_str())),
    }
}
fn parent_targets(g: &SubStateMachine3D, gid: GraphId3D) -> Vec<GraphEntry3D> {
    let Some(parent) = g.groups.iter().find(|x| x.id == gid).map(|x| x.parent) else { return Vec::new() };
    let mut out: Vec<_> = g.leaves.iter().filter(|l| l.scope == parent).map(|l| GraphEntry3D::Leaf(l.id)).collect();
    out.extend(g.groups.iter().filter(|x| x.parent == parent && x.id != gid && x.default_entry.is_some()).map(|x| GraphEntry3D::GroupEntry(x.id)));
    out
}
fn unique_group_name(g: &SubStateMachine3D, p: GraphScope3D) -> String {
    (1..).map(|n| format!("Group {n}")).find(|name| g.groups.iter().all(|x| x.parent != p || &x.name != name) && g.leaves.iter().all(|l| l.scope != p || &l.state != name)).unwrap()
}
fn unique_state_name(states: &[AnimatorStateNode], g: &SubStateMachine3D) -> String {
    (1..).map(|n| format!("State {n}")).find(|name| states.iter().all(|s| &s.name != name) && g.groups.iter().all(|x| &x.name != name)).unwrap()
}
fn next_slot(count: usize, y: f32) -> [f32; 2] { [160.0 + (count % 3) as f32 * 172.0, y + (count / 3) as f32 * 82.0] }
fn parse_id(name: &str, prefix: &str) -> Option<GraphId3D> { name.strip_prefix(prefix)?.parse().ok() }

fn editable_owner(state: &EditorState, app: &App) -> Option<Entity> {
    if state.is_playing || state.animator2d.active.is_some() { return None; }
    let owner = state.inspected_entity()?;
    crate::inspector_actions::components::edit_lock(state, owner).is_empty().then_some(())?;
    app.world.get::<AnimatorController>(owner).map(|_| owner)
}
fn edit_ctrl(state: &mut EditorState, app: &mut App, label: &str, f: impl FnOnce(&mut AnimatorController) -> Result<bool, String>) -> bool {
    let Some(owner) = editable_owner(state, app) else { return false };
    let Some(mut next) = app.world.get::<AnimatorController>(owner).cloned() else { return false };
    if next.incompatible_3d_extension().is_some() { state.log("WARN", "SubStateMachine3D is incompatible with 2D subgraph or override controllers."); return true; }
    match f(&mut next) {
        Ok(true) => { crate::legacy_animation::set_controller(state, app, owner, Some(&next), label); }
        Ok(false) => {}
        Err(err) => state.log("WARN", format!("SubStateMachine3D: {err}")),
    }
    true
}
fn apply_layer<R>(ctrl: &mut AnimatorController, idx: Option<usize>, base: impl FnOnce(&mut AnimatorController) -> Result<R, String>, layer: impl FnOnce(&mut AnimatorLayer3D, &[AnimatorParam]) -> Result<R, String>) -> Result<R, String> {
    match idx {
        None => base(ctrl),
        Some(i) => { let p = ctrl.parameters.clone(); layer(ctrl.layers_3d.get_mut(i).ok_or("Selected 3D layer no longer exists")?, &p) }
    }
}
fn start_draft(state: &mut EditorState, field: &str, value: String) {
    state.numeric_field = Some(field.to_owned());
    state.numeric_draft = value;
    state.focused_input = FocusedInput::InspectorCanvas;
    state.ime_preedit.clear();
}

pub(crate) fn build_toolbar(tree: &mut UiTree, state: &EditorState, bar: UiNodeId, ctrl: &AnimatorController) {
    if state.animator2d.active.is_some() || ctrl.incompatible_3d_extension().is_some() { return; }
    let Some(g) = active_ssm(state, ctrl) else {
        if !state.is_playing { doc::button(tree, state, bar, "AnimSSM3dEnable", "+ Sub-State Machine", pk::INFO); }
        return;
    };
    let scope = active_scope(state, g);
    doc::button(tree, state, bar, "AnimSSM3dScope_Root", "Root", if scope == GraphScope3D::Root { pk::WARN } else { pk::INFO });
    for gid in g.group_path(scope) {
        if let Some(grp) = g.groups.iter().find(|x| x.id == gid) {
            let sep = kit::text(tree, format!("AnimSSM3dCrumbSep_{gid}"), "›", 11.0, pk::MUTED, FontKind::Sans, None);
            tree.add_child(bar, sep);
            doc::button(tree, state, bar, &format!("AnimSSM3dScope_{gid}"), &grp.name, if scope == GraphScope3D::Group(gid) { pk::WARN } else { pk::INFO });
        }
    }
    if !state.is_playing {
        doc::button(tree, state, bar, "AnimSSM3dAddGroup", "+ Group", pk::INFO);
        doc::button(tree, state, bar, "AnimSSM3dAddLeaf", "+ State", pk::PINK);
    } else { doc::button(tree, state, bar, "AnimSSM3dLocate", "Locate", pk::INFO); }
    if state.ssm3d.pending_source.is_some() { doc::button(tree, state, bar, "AnimSSM3dCancelLink", "Cancel Link", pk::WARN); }
}

pub(crate) fn build_sidebar(tree: &mut UiTree, state: &EditorState, side: UiNodeId, ctrl: &AnimatorController, width: f32) {
    if state.animator2d.active.is_some() || ctrl.incompatible_3d_extension().is_some() { return; }
    let w = width.max(60.0);
    let lrow = kit::row(tree, "AnimSSM3dLayerStrip", 22.0, 3.0, [0.0, 0.0]);
    doc::button(tree, state, lrow, "AnimSSM3dLayer_Base", "Base", if state.ssm3d.layer_index.is_none() { pk::PINK } else { pk::TEXT });
    for (i, layer) in ctrl.layers_3d.iter().enumerate() {
        doc::button(tree, state, lrow, &format!("AnimSSM3dLayer_{i}"), &doc::short(&layer.name, 10), if state.ssm3d.layer_index == Some(i) { pk::PINK } else { pk::TEXT });
    }
    tree.add_child(side, lrow);

    let Some(g) = active_ssm(state, ctrl) else { return };
    let scope = active_scope(state, g);
    let editable = !state.is_playing;
    let default = scope_default(g, scope);
    let hdr = kit::text(tree, "AnimSSM3dScopeHdr", "SUB-STATE MACHINE 3D", 10.0, COL_GROUP_BORDER, FontKind::SansSemibold, Some(w));
    tree.add_child(side, hdr);
    if let Some(src) = state.ssm3d.pending_source {
        let hint = kit::text(tree, "AnimSSM3dPendingHint", &format!("Linking: {} → …", source_lbl(g, src)), 10.0, pk::WARN, FontKind::SansSemibold, Some(w));
        tree.add_child(side, hint);
    }
    for grp in g.groups.iter().filter(|x| x.parent == scope) {
        let row = kit::row(tree, format!("AnimSSM3dSideGroup_{}", grp.id), 22.0, 3.0, [0.0, 0.0]);
        let def = default == Some(GraphEntry3D::GroupEntry(grp.id));
        doc::button(tree, state, row, &format!("AnimSSM3dOpen_{}", grp.id), "›", COL_GROUP_BORDER);
        if editable {
            doc::field(tree, state, row, &format!("Input_AnimSSM3dGroupName_{}", grp.id), (w - 94.0).max(40.0), &grp.name);
            doc::button(tree, state, row, &format!("AnimSSM3dSetDefaultGroup_{}", grp.id), if def { "★" } else { "☆" }, COL_DEFAULT);
            doc::button(tree, state, row, &format!("AnimSSM3dDelGroup_{}", grp.id), "×", pk::ERR);
        } else { let lbl = kit::text_grow(tree, format!("AnimSSM3dSideGroupLbl_{}", grp.id), &grp.name, 11.0, pk::HI, FontKind::Sans); tree.add_child(row, lbl); }
        tree.add_child(side, row);
    }
    for leaf in g.leaves.iter().filter(|l| l.scope == scope) {
        let row = kit::row(tree, format!("AnimSSM3dSideLeaf_{}", leaf.id), 22.0, 3.0, [0.0, 0.0]);
        let def = default == Some(GraphEntry3D::Leaf(leaf.id));
        let lbl = kit::text_grow(tree, format!("AnimSSM3dSideLeafLbl_{}", leaf.id), &doc::short(&leaf.state, 14), 10.5, pk::TEXT, FontKind::Sans);
        tree.add_child(row, lbl);
        if editable {
            doc::button(tree, state, row, &format!("AnimSSM3dSetDefaultLeaf_{}", leaf.id), if def { "★" } else { "☆" }, COL_DEFAULT);
            doc::button(tree, state, row, &format!("AnimSSM3dBeginLeaf_{}", leaf.id), "→", pk::INFO);
            doc::button(tree, state, row, &format!("AnimSSM3dMoveLeaf_{}", leaf.id), "⇄", pk::TEXT);
            doc::button(tree, state, row, &format!("AnimSSM3dDelLeaf_{}", leaf.id), "×", pk::ERR);
        }
        tree.add_child(side, row);
    }
    if editable {
        doc::button(tree, state, side, "AnimSSM3dBeginAny", "Any State → ...", pk::INFO);
        if let GraphScope3D::Group(gid) = scope {
            let targets = parent_targets(g, gid);
            if !targets.is_empty() {
                let eh = kit::text(tree, "AnimSSM3dExitHdr", "EXIT → PARENT TARGET", 9.5, pk::MUTED, FontKind::SansSemibold, Some(w));
                tree.add_child(side, eh);
                for target in targets {
                    let id = match target { GraphEntry3D::Leaf(t) => format!("AnimSSM3dExitToLeaf_{t}"), GraphEntry3D::GroupEntry(t) => format!("AnimSSM3dExitToGroup_{t}") };
                    doc::button(tree, state, side, &id, &format!("Exit → {}", entry_lbl(g, target)), pk::ERR);
                }
            }
        }
    }
    if !g.edges.is_empty() {
        let eh = kit::text(tree, "AnimSSM3dEdgesHdr", "EDGES", 9.5, pk::MUTED, FontKind::SansSemibold, Some(w));
        tree.add_child(side, eh);
        for e in &g.edges {
            let txt = format!("#{} {} → {}", e.id, source_lbl(g, e.source), target_lbl(g, e.target));
            doc::button(tree, state, side, &format!("AnimSSM3dSelectEdge_{}", e.id), &doc::short(&txt, 26), if state.ssm3d.selected_edge == Some(e.id) { pk::WARN } else { pk::TEXT });
        }
    }
    if let Some(edge) = state.ssm3d.selected_edge.and_then(|eid| g.edges.iter().find(|e| e.id == eid)) {
        build_edge_inspector(tree, state, side, g, edge, editable, w);
    }
}

fn build_edge_inspector(tree: &mut UiTree, state: &EditorState, side: UiNodeId, g: &SubStateMachine3D, e: &GraphEdge3D, editable: bool, w: f32) {
    let hdr = kit::text(tree, "AnimSSM3dEdgeHdr", &format!("EDGE #{}: {} → {}", e.id, source_lbl(g, e.source), target_lbl(g, e.target)), 10.0, pk::INFO, FontKind::SansSemibold, Some(w));
    tree.add_child(side, hdr);
    if !editable { return; }
    let drow = kit::row(tree, "AnimSSM3dEdgeDurRow", 22.0, 4.0, [0.0, 0.0]);
    let dlbl = kit::text(tree, "AnimSSM3dEdgeDurLbl", "Duration", 10.5, pk::TEXT, FontKind::Sans, Some(58.0));
    tree.add_child(drow, dlbl);
    doc::field(tree, state, drow, "Input_AnimSSM3dEdgeDur", (w - 64.0).max(40.0), &format!("{:.2}", e.duration));
    tree.add_child(side, drow);
    doc::button(tree, state, side, "AnimSSM3dEdgeHasExit", if e.has_exit_time { "Has Exit Time: On" } else { "Has Exit Time: Off" }, if e.has_exit_time { pk::OK } else { pk::TEXT });
    if e.has_exit_time {
        let erow = kit::row(tree, "AnimSSM3dEdgeExitRow", 22.0, 4.0, [0.0, 0.0]);
        let elbl = kit::text(tree, "AnimSSM3dEdgeExitLbl", "Exit Time", 10.5, pk::TEXT, FontKind::Sans, Some(58.0));
        tree.add_child(erow, elbl);
        doc::field(tree, state, erow, "Input_AnimSSM3dEdgeExit", (w - 64.0).max(40.0), &format!("{:.2}", e.exit_time));
        tree.add_child(side, erow);
    }
    let cnd = e.condition.as_ref().map(ParamCondition::summary).unwrap_or_else(|| "None".into());
    let crow = kit::row(tree, "AnimSSM3dEdgeCondRow", 22.0, 3.0, [0.0, 0.0]);
    doc::button(tree, state, crow, "AnimSSM3dEdgeCondCycle", &format!("Cond: {}", doc::short(&cnd, 16)), pk::INFO);
    if e.condition.is_some() { doc::button(tree, state, crow, "AnimSSM3dEdgeCondClear", "×", pk::MUTED); }
    tree.add_child(side, crow);
    doc::button(tree, state, side, "AnimSSM3dEdgeDel", "Delete Edge", pk::ERR);
}

pub(crate) fn build_canvas_nodes(tree: &mut UiTree, app: &App, owner: Entity, state: &EditorState, canvas: UiNodeId, ctrl: &AnimatorController, pan: [f32; 2]) {
    let Some(g) = active_ssm(state, ctrl) else { return };
    let (scope, states, cur, default) = (active_scope(state, g), active_states(state, ctrl), active_current_state(state, app, Some(owner), ctrl), scope_default(g, active_scope(state, g)));
    for grp in g.groups.iter().filter(|x| x.parent == scope) {
        let cnt = g.leaves.iter().filter(|l| l.scope == GraphScope3D::Group(grp.id)).count() + g.groups.iter().filter(|x| x.parent == GraphScope3D::Group(grp.id)).count();
        spawn_group_card(tree, state, canvas, grp, pan, state.ssm3d.selected_group == Some(grp.id), default == Some(GraphEntry3D::GroupEntry(grp.id)), cnt);
    }
    for leaf in g.leaves.iter().filter(|l| l.scope == scope) {
        let Some(st) = states.iter().find(|s| s.name == leaf.state) else { continue };
        let (is_def, is_cur) = (default == Some(GraphEntry3D::Leaf(leaf.id)), st.name == cur && state.is_playing && state.tools.anim_live_link);
        let is_sel = state.ssm3d.layer_index.is_none() && matches!(state.tools.anim_selected, AnimatorSelection::State(si) if states.get(si).is_some_and(|s| s.name == leaf.state));
        let id = format!("AnimSSM3dLeaf_{}", leaf.id);
        let card = tree.spawn(id.clone(), WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
            direction: FlexDir::Column, width: Some(NODE_W), height: Some(NODE_H), corner_radius: 6.0,
            border_width: if is_sel || is_cur { 2.0 } else { 1.0 }, border_color: if is_sel { pk::WHITE } else if is_cur { pk::OK } else { pk::INPUT_BORDER },
            fill_color: with_alpha(pk::SUB_BAR, 0.96), clip_children: true, absolute_pos: Some([st.position[0] + pan[0], st.position[1] + pan[1]]), ..Default::default()
        });
        tree.get_mut(card).unwrap().accessible_label = Some(st.name.clone());
        let hdr = kit::row(tree, format!("{id}::hdr"), 22.0, 4.0, [8.0, 8.0]);
        tree.set_style(hdr, UiStyle { width: Some(NODE_W), fill_color: if is_def { COL_DEFAULT } else if is_cur { COL_ACTIVE } else { COL_STATE }, ..tree.get(hdr).unwrap().style });
        let ttl = kit::text_grow(tree, format!("{id}::t"), &st.name, 11.5, pk::WHITE, FontKind::SansSemibold);
        tree.add_child(hdr, ttl);
        tree.add_child(card, hdr);
        let body = kit::row(tree, format!("{id}::b"), 22.0, 4.0, [8.0, 8.0]);
        let sub = kit::text_grow(tree, format!("{id}::m"), if is_def { "Entry" } else { "State" }, 10.0, pk::TEXT, FontKind::Mono);
        tree.add_child(body, sub);
        tree.add_child(card, body);
        tree.add_child(canvas, card);
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_group_card(tree: &mut UiTree, state: &EditorState, canvas: UiNodeId, grp: &GraphGroup3D, pan: [f32; 2], is_sel: bool, is_def: bool, cnt: usize) {
    let id = format!("AnimSSM3dGroup_{}", grp.id);
    let card = tree.spawn(id.clone(), WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        direction: FlexDir::Column, width: Some(GROUP_W), height: Some(GROUP_H), corner_radius: 8.0,
        border_width: if is_sel { 2.5 } else { 1.5 }, border_color: if is_sel { pk::WARN } else if is_def { COL_DEFAULT } else { COL_GROUP_BORDER },
        shadow_blur: 10.0, fill_color: with_alpha(COL_GROUP, 0.96), clip_children: true, absolute_pos: Some([grp.position[0] + pan[0], grp.position[1] + pan[1]]), ..Default::default()
    });
    tree.get_mut(card).unwrap().accessible_label = Some(grp.name.clone());
    let hdr = kit::row(tree, format!("{id}::hdr"), 26.0, 4.0, [8.0, 6.0]);
    let ttl = kit::text_grow(tree, format!("{id}::t"), &grp.name, 11.5, pk::WHITE, FontKind::SansSemibold);
    tree.add_child(hdr, ttl);
    if is_def { let def = kit::text(tree, format!("{id}::def"), "ENTRY", 8.5, COL_DEFAULT, FontKind::Mono, None); tree.add_child(hdr, def); }
    tree.add_child(card, hdr);
    let foot = kit::row(tree, format!("{id}::foot"), 26.0, 4.0, [8.0, 6.0]);
    tree.set_style(foot, UiStyle { align_items: Some(Align::Center), ..tree.get(foot).unwrap().style });
    let cnt_lbl = kit::text_grow(tree, format!("{id}::cnt"), &format!("{cnt} items"), 9.5, with_alpha(pk::WHITE, 0.8), FontKind::Mono);
    tree.add_child(foot, cnt_lbl);
    doc::button(tree, state, foot, &format!("AnimSSM3dOpen_{}", grp.id), "Open ›", pk::WHITE);
    tree.add_child(card, foot);
    tree.add_child(canvas, card);
}

fn cycle_condition(params: &[AnimatorParam], cur: &Option<ParamCondition>) -> Option<ParamCondition> {
    let next = cur.as_ref().map_or(0, |c| params.iter().position(|p| p.name == c.param).map_or(0, |i| i + 1));
    let p = params.get(next)?;
    let (op, threshold) = match p.value {
        AnimatorParamValue::Float(_) | AnimatorParamValue::Int(_) => (ConditionOp::Greater, 0.5),
        AnimatorParamValue::Bool(_) | AnimatorParamValue::Trigger(_) => (ConditionOp::IfTrue, 1.0),
    };
    Some(ParamCondition { param: p.name.clone(), op, threshold })
}

fn create_edge(state: &mut EditorState, app: &mut App, idx: Option<usize>, label: &str, f: impl FnOnce(&mut AnimatorController) -> Result<(GraphSource3D, GraphTarget3D), String>) -> bool {
    let mut created = None;
    let ok = edit_ctrl(state, app, label, |c| {
        let (s, t) = f(c)?;
        created = Some(apply_layer(c, idx, |b| b.add_graph_edge_3d(s, t, 0.2, true, 0.85, None), |l, p| l.add_graph_edge_3d(s, t, 0.2, true, 0.85, None, p))?);
        Ok(true)
    });
    if let Some(eid) = created { state.ssm3d.selected_edge = Some(eid); }
    ok
}

fn edit_edge(state: &mut EditorState, app: &mut App, idx: Option<usize>, eid: GraphId3D, label: &str, f: impl FnOnce(&mut GraphEdge3D, &[AnimatorParam]) -> Result<(), String>) -> bool {
    edit_ctrl(state, app, label, |ctrl| {
        let (slot, params) = match idx {
            None => (&mut ctrl.sub_state_machine_3d, &ctrl.parameters),
            Some(i) => { let p = &ctrl.parameters; (&mut ctrl.layers_3d.get_mut(i).ok_or("Selected 3D layer no longer exists")?.sub_state_machine_3d, p) }
        };
        let edge = slot.as_mut().ok_or("Missing SubStateMachine3D")?.edges.iter_mut().find(|e| e.id == eid).ok_or("Missing edge")?;
        f(edge, params)?;
        match idx {
            None => ctrl.sync_sub_state_machine_3d_flat_fields(),
            Some(i) => { let p = ctrl.parameters.clone(); if let Some(l) = ctrl.layers_3d.get_mut(i) { l.sync_sub_state_machine_3d_flat_fields(&p); } }
        }
        Ok(true)
    })
}

fn clear_flat_selection(state: &mut EditorState) { state.tools.anim_selected = AnimatorSelection::None; state.tools.anim_pending_src = None; }

fn layer_view(ctrl: &AnimatorController, idx: Option<usize>) -> Option<(&[AnimatorStateNode], &SubStateMachine3D)> {
    match idx { None => Some((ctrl.states.as_slice(), ctrl.sub_state_machine_3d.as_ref()?)), Some(i) => ctrl.layers_3d.get(i).and_then(|l| Some((l.states.as_slice(), l.sub_state_machine_3d.as_ref()?))) }
}

fn reconcile_after_delete(state: &mut EditorState, app: &App, removed_state: Option<&str>) {
    let Some(ctrl) = state.inspected_entity().and_then(|o| app.world.get::<AnimatorController>(o)) else { return };
    match active_ssm(state, ctrl) {
        Some(g) => {
            if state.ssm3d.selected_group.is_some_and(|gid| !g.groups.iter().any(|x| x.id == gid)) { state.ssm3d.selected_group = None; }
            if matches!(state.ssm3d.scope, GraphScope3D::Group(gid) if !g.groups.iter().any(|x| x.id == gid)) { state.ssm3d.scope = GraphScope3D::Root; }
            if state.ssm3d.selected_edge.is_some_and(|eid| !g.edges.iter().any(|e| e.id == eid)) { state.ssm3d.selected_edge = None; }
            let ok = match state.ssm3d.pending_source {
                Some(GraphSource3D::Leaf(id)) => g.leaves.iter().any(|l| l.id == id),
                Some(GraphSource3D::AnyState(GraphScope3D::Group(id))) => g.groups.iter().any(|x| x.id == id),
                _ => true,
            };
            if !ok { state.ssm3d.pending_source = None; }
        }
        None => { state.ssm3d.selected_group = None; state.ssm3d.selected_edge = None; state.ssm3d.pending_source = None; }
    }
    let states = active_states(state, ctrl);
    let stale = match state.tools.anim_selected {
        AnimatorSelection::None => false,
        AnimatorSelection::State(si) => state.ssm3d.layer_index.is_some() || si >= states.len() || removed_state.is_some_and(|n| !states.iter().any(|s| s.name == n)),
        AnimatorSelection::Transition(_) => active_ssm(state, ctrl).is_some() || state.ssm3d.layer_index.is_some(),
    };
    if stale { clear_flat_selection(state); }
}

pub(crate) fn toolbar_action(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if state.animator2d.active.is_some() { return false; }
    let Some(ctrl) = state.inspected_entity().and_then(|o| app.world.get::<AnimatorController>(o)) else { return false };
    let layer_idx = state.ssm3d.layer_index;
    if !is_active_3d_ssm(state, ctrl) {
        if layer_idx.is_some() { state.log("WARN", "Enable Sub-State Machine on the selected 3D layer to edit its states."); return true; }
        return false;
    }
    if state.is_playing { return true; }
    match name {
        "AnimAddStateBtn" => command("AnimSSM3dAddLeaf", state, app),
        "AnimBeginTransBtn" => {
            if let AnimatorSelection::State(si) = state.tools.anim_selected {
                state.focus_panel = FocusPanel::Animator;
                state.tools.anim_pending_src = None;
                if let Some((states, g)) = layer_view(ctrl, layer_idx)
                    && let Some(lid) = states.get(si).and_then(|st| g.leaves.iter().find(|l| l.state == st.name).map(|l| l.id))
                { state.ssm3d.pending_source = Some(GraphSource3D::Leaf(lid)); }
            }
            true
        }
        "AnimDelStateBtn" | "AnimSetDefaultBtn" => {
            let is_del = name == "AnimDelStateBtn";
            let AnimatorSelection::State(si) = state.tools.anim_selected else {
                if is_del && matches!(state.tools.anim_selected, AnimatorSelection::Transition(_)) { state.log("WARN", "Delete transitions from the SubStateMachine3D edges list."); }
                return true;
            };
            let (mut prev, mut removed) = (None, false);
            edit_ctrl(state, app, if is_del { "Delete Animator State" } else { "Set Default Animator State" }, |next| {
                let Some((states, g)) = layer_view(next, layer_idx) else { return Ok(false) };
                let Some(st) = states.get(si) else { return Ok(false) };
                let Some((lid, scope)) = g.leaves.iter().find(|l| l.state == st.name).map(|l| (l.id, l.scope)) else { return Ok(false) };
                if is_del {
                    prev = Some(st.name.clone());
                    apply_layer(next, layer_idx, |c| { c.remove_graph_node_3d(GraphEntry3D::Leaf(lid))?; Ok(true) }, |l, p| { l.remove_graph_node_3d(GraphEntry3D::Leaf(lid), p)?; Ok(true) })?;
                    removed = true;
                } else {
                    apply_layer(next, layer_idx, |c| { c.set_graph_entry_3d(scope, GraphEntry3D::Leaf(lid))?; if scope == GraphScope3D::Root { crate::inspector_components::animator::reset_playhead(c); } Ok(true) }, |l, p| { l.set_graph_entry_3d(scope, GraphEntry3D::Leaf(lid), p)?; Ok(true) })?;
                }
                Ok(true)
            });
            if removed { reconcile_after_delete(state, app, prev.as_deref()); }
            true
        }
        _ => false,
    }
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == "AnimNode_Exit::box" && state.animator2d.active.is_none()
        && let Some(GraphSource3D::Leaf(_)) = state.ssm3d.pending_source
    {
        let (layer_idx, scope) = clamp_scope(state, app);
        if let (Some(src @ GraphSource3D::Leaf(_)), GraphScope3D::Group(gid)) = (state.ssm3d.pending_source, scope) {
            state.ssm3d.pending_source = None;
            return create_edge(state, app, layer_idx, "Add 3D ViaExit Edge", |c| {
                let t = ssm_at(c, layer_idx).and_then(|g| parent_targets(g, gid).into_iter().next()).ok_or("No valid parent scope target for ViaExit")?;
                Ok((src, GraphTarget3D::ViaExit(t)))
            });
        }
    }
    if !name.starts_with("AnimSSM3d") && !name.starts_with("Input_AnimSSM3d") || state.animator2d.active.is_some() { return false; }
    state.focus_panel = FocusPanel::Animator;
    let next_layer = if name == "AnimSSM3dLayer_Base" { Some(None) } else { parse_id(name, "AnimSSM3dLayer_").map(|i| Some(i as usize)) };
    if let Some(next) = next_layer { if state.ssm3d.layer_index != next { state.ssm3d.select_layer(next); clear_flat_selection(state); } return true; }
    if name == "AnimSSM3dScope_Root" { state.ssm3d.scope = GraphScope3D::Root; state.ssm3d.selected_group = None; return true; }
    if let Some(id) = parse_id(name, "AnimSSM3dScope_").or_else(|| parse_id(name, "AnimSSM3dOpen_")) {
        state.ssm3d.scope = GraphScope3D::Group(id); state.ssm3d.selected_group = None; return true;
    }
    if name == "AnimSSM3dCancelLink" { state.ssm3d.pending_source = None; return true; }
    if name == "AnimSSM3dLocate" {
        let owner = state.inspected_entity();
        let found = owner.and_then(|o| app.world.get::<AnimatorController>(o))
            .and_then(|c| active_ssm(state, c)?.leaves.iter().find(|l| l.state == active_current_state(state, app, owner, c)).map(|l| l.scope));
        if let Some(s) = found { state.ssm3d.scope = s; }
        return true;
    }
    let (layer_idx, scope) = clamp_scope(state, app);
    if let Some(eid) = parse_id(name, "AnimSSM3dSelectEdge_") { state.ssm3d.selected_edge = Some(eid); return true; }
    if let Some(id) = parse_id(name, "AnimSSM3dBeginLeaf_") { state.ssm3d.pending_source = Some(GraphSource3D::Leaf(id)); return true; }
    if name == "AnimSSM3dBeginAny" { state.ssm3d.pending_source = Some(GraphSource3D::AnyState(scope)); return true; }

    if name == "AnimSSM3dEnable" {
        let mut enabled = false;
        let handled = edit_ctrl(state, app, "Enable SubStateMachine3D", |ctrl| {
            let res = apply_layer(ctrl, layer_idx, |c| { c.ensure_sub_state_machine_3d(1)?; Ok(true) }, |l, p| { l.ensure_sub_state_machine_3d(p, 1)?; Ok(true) });
            enabled = res.is_ok();
            res
        });
        if enabled && state.inspected_entity().and_then(|o| app.world.get::<AnimatorController>(o)).is_some_and(|c| ssm_at(c, layer_idx).is_some()) { clear_flat_selection(state); }
        return handled;
    }
    if name == "AnimSSM3dAddGroup" {
        let mut new_id = None;
        edit_ctrl(state, app, "Add 3D SSM Group", |ctrl| {
            let (gn, pos) = { let g = ssm_at(ctrl, layer_idx).ok_or("Enable Sub-State Machine first")?; (unique_group_name(g, scope), next_slot(g.groups.iter().filter(|x| x.parent == scope).count(), 70.0)) };
            new_id = Some(apply_layer(ctrl, layer_idx, |c| c.add_graph_group_3d(gn.clone(), scope, pos, 1), |l, p| l.add_graph_group_3d(gn.clone(), scope, pos, p, 1))?);
            Ok(true)
        });
        if let Some(id) = new_id { state.ssm3d.selected_group = Some(id); }
        return true;
    }
    if name == "AnimSSM3dAddLeaf" {
        return edit_ctrl(state, app, "Add 3D SSM State", |ctrl| {
            let (sn, pos) = {
                let g = ssm_at(ctrl, layer_idx).ok_or("Enable Sub-State Machine first")?;
                let st = match layer_idx { None => &ctrl.states, Some(i) => &ctrl.layers_3d.get(i).ok_or("Selected 3D layer no longer exists")?.states };
                (unique_state_name(st, g), next_slot(g.leaves.iter().filter(|l| l.scope == scope).count(), 190.0))
            };
            let node = AnimatorStateNode::empty(sn, pos);
            apply_layer(ctrl, layer_idx, |c| { c.add_graph_leaf_3d(node.clone(), scope)?; Ok(true) }, |l, p| { l.add_graph_leaf_3d(node.clone(), scope, p)?; Ok(true) })
        });
    }
    if let Some(id) = parse_id(name, "AnimSSM3dGroup_") {
        if let Some(src) = state.ssm3d.pending_source.take() { return create_edge(state, app, layer_idx, "Add 3D GroupEntry Edge", |_| Ok((src, GraphTarget3D::GroupEntry(id)))); }
        state.ssm3d.selected_group = Some(id); state.ssm3d.selected_edge = None; return true;
    }
    if let Some(id) = parse_id(name, "AnimSSM3dLeaf_") {
        if let Some(src) = state.ssm3d.pending_source.take() { return create_edge(state, app, layer_idx, "Add 3D Leaf Edge", |_| Ok((src, GraphTarget3D::Leaf(id)))); }
        if state.ssm3d.layer_index.is_none()
            && let Some(si) = state.inspected_entity().and_then(|o| app.world.get::<AnimatorController>(o)).and_then(|c| {
                let leaf = active_ssm(state, c)?.leaves.iter().find(|l| l.id == id)?;
                active_states(state, c).iter().position(|s| s.name == leaf.state)
            })
        { state.tools.anim_selected = AnimatorSelection::State(si); }
        state.ssm3d.selected_group = None; state.ssm3d.selected_edge = None;
        return true;
    }
    if let Some(tid) = parse_id(name, "AnimSSM3dExitToLeaf_").or_else(|| parse_id(name, "AnimSSM3dExitToGroup_")) {
        let entry = if name.starts_with("AnimSSM3dExitToLeaf_") { GraphEntry3D::Leaf(tid) } else { GraphEntry3D::GroupEntry(tid) };
        let pending = state.ssm3d.pending_source.take();
        return create_edge(state, app, layer_idx, "Add 3D ViaExit Edge", |c| {
            let src = match pending {
                Some(GraphSource3D::Leaf(lid)) => GraphSource3D::Leaf(lid),
                _ => GraphSource3D::Leaf(ssm_at(c, layer_idx).ok_or("Missing SubStateMachine3D")?.leaves.iter().find(|l| l.scope == scope).map(|l| l.id).ok_or("Add a leaf state to this group first")?),
            };
            Ok((src, GraphTarget3D::ViaExit(entry)))
        });
    }
    if let Some(id) = parse_id(name, "AnimSSM3dSetDefaultGroup_").or_else(|| parse_id(name, "AnimSSM3dSetDefaultLeaf_")) {
        let entry = if name.starts_with("AnimSSM3dSetDefaultGroup_") { GraphEntry3D::GroupEntry(id) } else { GraphEntry3D::Leaf(id) };
        return edit_ctrl(state, app, "Set 3D Default Entry", |ctrl| {
            apply_layer(ctrl, layer_idx, |c| { c.set_graph_entry_3d(scope, entry)?; Ok(true) }, |l, p| { l.set_graph_entry_3d(scope, entry, p)?; Ok(true) })
        });
    }
    if let Some(id) = parse_id(name, "AnimSSM3dDelGroup_").or_else(|| parse_id(name, "AnimSSM3dDelLeaf_")) {
        let is_grp = name.starts_with("AnimSSM3dDelGroup_");
        let node = if is_grp { GraphEntry3D::GroupEntry(id) } else { GraphEntry3D::Leaf(id) };
        let prev_selected = state.inspected_entity().and_then(|o| app.world.get::<AnimatorController>(o)).and_then(|c| {
            let AnimatorSelection::State(si) = state.tools.anim_selected else { return None };
            active_states(state, c).get(si).map(|s| s.name.clone())
        });
        let ok = edit_ctrl(state, app, "Delete 3D SSM Node", |ctrl| {
            apply_layer(ctrl, layer_idx, |c| { c.remove_graph_node_3d(node)?; Ok(true) }, |l, p| { l.remove_graph_node_3d(node, p)?; Ok(true) })
        });
        reconcile_after_delete(state, app, prev_selected.as_deref());
        return ok;
    }
    if let Some(id) = parse_id(name, "AnimSSM3dMoveLeaf_") {
        return edit_ctrl(state, app, "Move 3D SSM Leaf", |ctrl| {
            let (target, pos) = {
                let g = ssm_at(ctrl, layer_idx).ok_or("Missing SubStateMachine3D")?;
                let mut scopes = vec![GraphScope3D::Root];
                scopes.extend(g.groups.iter().map(|x| GraphScope3D::Group(x.id)));
                let cur = g.leaves.iter().find(|l| l.id == id).ok_or("Missing leaf")?.scope;
                let t = scopes[(scopes.iter().position(|&s| s == cur).unwrap_or(0) + 1) % scopes.len()];
                (t, next_slot(g.leaves.iter().filter(|l| l.scope == t).count(), 190.0))
            };
            apply_layer(ctrl, layer_idx, |c| { c.move_graph_leaf_3d(id, target, pos)?; Ok(true) }, |l, p| { l.move_graph_leaf_3d(id, target, pos, p)?; Ok(true) })
        });
    }
    if let Some(id) = parse_id(name, "Input_AnimSSM3dGroupName_") {
        if let Some(g) = editable_owner(state, app).and_then(|o| app.world.get::<AnimatorController>(o)).and_then(|c| active_ssm(state, c)).and_then(|g| g.groups.iter().find(|x| x.id == id)) { start_draft(state, name, g.name.clone()); }
        return true;
    }
    if matches!(name, "Input_AnimSSM3dEdgeDur" | "Input_AnimSSM3dEdgeExit") {
        if let Some(eid) = state.ssm3d.selected_edge
            && let Some(e) = editable_owner(state, app).and_then(|o| app.world.get::<AnimatorController>(o)).and_then(|c| active_ssm(state, c)).and_then(|g| g.edges.iter().find(|x| x.id == eid))
        { start_draft(state, name, format!("{:.2}", if name == "Input_AnimSSM3dEdgeDur" { e.duration } else { e.exit_time })); }
        return true;
    }
    if let Some(eid) = state.ssm3d.selected_edge {
        return match name {
            "AnimSSM3dEdgeHasExit" => edit_edge(state, app, layer_idx, eid, "Toggle 3D Edge Exit Time", |e, _| { e.has_exit_time = !e.has_exit_time; Ok(()) }),
            "AnimSSM3dEdgeCondCycle" => edit_edge(state, app, layer_idx, eid, "Cycle 3D Edge Condition", |e, p| { e.condition = cycle_condition(p, &e.condition); Ok(()) }),
            "AnimSSM3dEdgeCondClear" => edit_edge(state, app, layer_idx, eid, "Clear 3D Edge Condition", |e, _| { e.condition = None; Ok(()) }),
            "AnimSSM3dEdgeDel" => {
                state.ssm3d.selected_edge = None;
                edit_ctrl(state, app, "Delete 3D SSM Edge", |ctrl| { apply_layer(ctrl, layer_idx, |c| { c.remove_graph_edge_3d(eid)?; Ok(true) }, |l, p| { l.remove_graph_edge_3d(eid, p)?; Ok(true) }) })
            }
            _ => false,
        };
    }
    false
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App, field: &str) -> bool {
    let layer_idx = state.ssm3d.layer_index;
    if let Some(id) = parse_id(field, "Input_AnimSSM3dGroupName_") {
        let next_name = state.numeric_draft.trim().to_owned();
        edit_ctrl(state, app, "Rename 3D SSM Group", |ctrl| { apply_layer(ctrl, layer_idx, |c| { c.rename_graph_group_3d(id, next_name.clone())?; Ok(true) }, |l, p| { l.rename_graph_group_3d(id, next_name.clone(), p)?; Ok(true) }) });
        return true;
    }
    if matches!(field, "Input_AnimSSM3dEdgeDur" | "Input_AnimSSM3dEdgeExit") {
        let Some(eid) = state.ssm3d.selected_edge else { return true };
        let Some(val) = state.numeric_draft.trim().parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.0) else {
            state.log("WARN", "Transition duration/exit time must be a finite non-negative number.");
            return true;
        };
        let is_dur = field == "Input_AnimSSM3dEdgeDur";
        edit_edge(state, app, layer_idx, eid, "Edit 3D SSM Edge", |e, _| { if is_dur { e.duration = val; } else { e.exit_time = val; } Ok(()) });
        return true;
    }
    false
}

#[cfg(test)]
#[path = "animator_sub_state_machine_3d_tests.rs"]
mod tests;
