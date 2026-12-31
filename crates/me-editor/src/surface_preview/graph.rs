//! Full-window editor for the typed graph embedded in a project surface shader.
use crate::{code_editor::ShaderSource, state::{EditorState, FocusedInput, WindowAction}};
use me_asset::surface_shader::graph::{
    Channel, CompiledGraph, CustomPort, Graph, Kind, Link, MAX_CUSTOM_EXPR_BYTES, MAX_CUSTOM_NAME_BYTES,
    MAX_NODES, Node, Port, SUBGRAPH_SCHEMA_VERSION, Slot, SubGraphAsset, SubGraphResolver,
    compile_graph_with, compile_subgraph_preview_with, read_graph, read_graph_with,
};
use me_base::AssetGuid;
use me_ui::{UiRect, UiTree, WidgetKind};
use std::{borrow::Cow, cell::Cell, path::{Path, PathBuf}, time::Instant};

pub(crate) mod ext_input;
pub(crate) mod ext_ui;
pub(crate) mod input;
mod preview;
mod render_state_ui;
mod view;

use preview::{LastGood, PreviewMode};
pub(super) use preview::Preview;
pub(crate) use preview::preview_state;
#[cfg(test)]
mod ext_regression_tests;
#[cfg(test)]
mod ext_tests;
#[cfg(test)]
mod tests;

const ADD: [Kind; 23] = [
    Kind::Uv, Kind::U, Kind::V, Kind::Float(0.5), Kind::Color([0.8, 0.3, 0.15]), Kind::Rgb,
    Kind::Add, Kind::Multiply, Kind::AddRgb, Kind::MultiplyRgb, Kind::Scale, Kind::Mix,
    Kind::Sample(Slot::Albedo), Kind::Channel(Channel::R), Kind::Time, Kind::Sin, Kind::Vec2,
    Kind::TilingAndOffset, Kind::OneMinus, Kind::Saturate, Kind::Subtract, Kind::ValueNoise, Kind::Fresnel,
];
const ADD_CUSTOM_INDEX: usize = 23;
const ADD_SUBGRAPH_INDEX: usize = 24;
const SLOTS: [Slot; 4] = [Slot::Albedo, Slot::Normal, Slot::Orm, Slot::Emissive];
const CHANNELS: [Channel; 3] = [Channel::R, Channel::G, Channel::B];
const HISTORY: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SubGraphMeta {
    pub(super) name: String,
    pub(super) inputs: Vec<CustomPort>,
    pub(super) output: Port,
}

impl SubGraphMeta {
    pub(super) fn to_asset(&self, graph: &Graph) -> SubGraphAsset {
        SubGraphAsset {
            schema_version: SUBGRAPH_SCHEMA_VERSION,
            name: self.name.clone(),
            inputs: self.inputs.clone(),
            output: self.output,
            nodes: graph.nodes.clone(),
            links: graph.links.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Snapshot {
    pub(super) graph: Graph,
    pub(super) subgraph: Option<SubGraphMeta>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum TextTarget {
    CustomName,
    CustomInputName(usize),
    CustomExpr,
    SubGraphPath,
    SubGraphName,
    SubGraphInputName(usize),
}

impl TextTarget {
    pub(super) fn multiline(&self) -> bool {
        matches!(self, Self::CustomExpr)
    }

    pub(super) fn limit(&self) -> usize {
        match self {
            Self::CustomName => MAX_CUSTOM_NAME_BYTES,
            Self::CustomInputName(_) | Self::SubGraphInputName(_) => 32,
            Self::CustomExpr => MAX_CUSTOM_EXPR_BYTES,
            Self::SubGraphPath => 260,
            Self::SubGraphName => 64,
        }
    }
}

pub(super) struct TextField {
    pub(super) target: TextTarget,
    pub(super) text: String,
    pub(super) replace: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Confirm { Close, Reload, Quit }

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    Wire { from: u32, cursor: [f32; 2] },
    Move { id: u32, origin: [f32; 2], start: [f32; 2] },
    Pan { origin: [f32; 2], start: [f32; 2] },
    Value { axis: usize, initial: f32, start: f32 },
}

struct Number { axis: usize, text: String, replace: bool }

pub(super) struct Document {
    path: PathBuf,
    project: PathBuf,
    mount: PathBuf,
    source: ShaderSource,
    graph: Graph,
    subgraph: Option<SubGraphMeta>,
    saved: Snapshot,
    available_subgraphs: Vec<(Option<AssetGuid>, String)>,
    subgraph_pick_page: usize,
    depth_write_override: bool,
    selection: Option<u32>,
    pan: [f32; 2],
    zoom: f32,
    canvas: Cell<Option<UiRect>>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    drag: Option<Drag>,
    number: Option<Number>,
    text_field: Option<TextField>,
    confirm: Option<Confirm>,
    notice: String,
    error: Option<String>,
    pending: bool,
    mode: PreviewMode,
    seconds: f32,
    playing_since: Option<Instant>,
    last: Option<LastGood>,
    preview_error: Option<String>,
}

impl Document {
    fn load(state: &EditorState, path: &Path) -> Result<Self, String> {
        let source = ShaderSource::load(state, path)?;
        let (graph, subgraph) = if super::is_subgraph_path(path) {
            let asset = SubGraphAsset::from_ron(source.text())?;
            let meta = SubGraphMeta { name: asset.name.clone(), inputs: asset.inputs.clone(), output: asset.output };
            (asset.to_graph(), Some(meta))
        } else {
            let index = me_asset::surface_shader::Index::scan(&state.project_root).ok();
            let resolver = index.as_ref().map(|i| i as &dyn SubGraphResolver);
            let parsed = match read_graph_with(source.text(), resolver) {
                Ok(graph) => graph,
                Err(err) if resolver.is_some()
                    && (err.starts_with("Missing surface subgraph") || err.contains("interface changed; sync node")) =>
                {
                    read_graph_with(source.text(), None)?
                }
                Err(err) => return Err(err),
            };
            (parsed.ok_or("This shader has no Material Graph. Use Edit WGSL to edit the source.")?, None)
        };
        let selection = graph.nodes.iter().find(|node| matches!(node.kind, Kind::Color(_) | Kind::Float(_))).map(|node| node.id);
        let depth_write_override = render_state_ui::inferred_depth_override(&graph.render_state);
        let saved = Snapshot { graph: graph.clone(), subgraph: subgraph.clone() };
        let mut doc = Self {
            path: path.to_owned(), project: state.project_root.clone(), mount: state.assets_root.clone(),
            source, saved, subgraph, available_subgraphs: Vec::new(), subgraph_pick_page: 0, depth_write_override, graph, selection, pan: [0.0; 2], zoom: 1.0, canvas: Cell::new(None),
            undo: Vec::new(), redo: Vec::new(), drag: None, number: None, text_field: None, confirm: None, notice: String::new(),
            error: None, pending: true, mode: PreviewMode::Uv, seconds: 0.0, playing_since: None, last: None, preview_error: None,
        };
        doc.refresh_available_subgraphs();
        Ok(doc)
    }

    pub(super) fn is_subgraph(&self) -> bool { self.subgraph.is_some() }

    pub(super) fn snapshot(&self) -> Snapshot {
        Snapshot { graph: self.graph.clone(), subgraph: self.subgraph.clone() }
    }

    pub(super) fn node_inputs<'a>(&'a self, node: &'a Node) -> Vec<(Cow<'a, str>, Port)> {
        node.kind.input_specs(self.subgraph.as_ref().map(|m| m.output))
    }

    pub(super) fn node_output(&self, node: &Node) -> Option<Port> {
        node.kind.output_port(self.subgraph.as_ref().map_or(&[], |m| m.inputs.as_slice()))
    }

    pub(super) fn node_title(&self, node: &Node) -> String {
        if let (Kind::SubGraphInput(i), Some(meta)) = (&node.kind, &self.subgraph)
            && let Some(port) = meta.inputs.get(usize::from(*i))
        {
            return port.name.clone();
        }
        node.kind.display_title()
    }

    pub(super) fn can_delete_node(&self, node: &Node) -> bool {
        !matches!(node.kind, Kind::Tint | Kind::Pbr | Kind::SubGraphOutput)
    }

    pub(super) fn connect(&mut self, link: Link) -> Result<bool, String> {
        if let Some(meta) = &self.subgraph {
            let mut asset = meta.to_asset(&self.graph);
            let changed = asset.connect(link)?;
            if changed {
                self.graph.links = asset.links;
            }
            Ok(changed)
        } else {
            self.graph.connect(link)
        }
    }

    pub(super) fn resolver(&self) -> Option<me_asset::surface_shader::Index> {
        me_asset::surface_shader::Index::scan(&self.project).ok()
    }

    fn self_rel_path(&self) -> Option<String> {
        self.path.strip_prefix(&self.project).ok()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
    }

    pub(super) fn refresh_available_subgraphs(&mut self) {
        let self_rel = self.self_rel_path();
        self.available_subgraphs = self.resolver()
            .map(|idx| idx.list_subgraphs())
            .unwrap_or_default()
            .into_iter()
            .filter(|(_, p)| self_rel.as_deref() != Some(p.as_str()))
            .collect();
        let pages = self.available_subgraphs.len().div_ceil(ext_ui::SUBGRAPH_PICK_PAGE).max(1);
        self.subgraph_pick_page = self.subgraph_pick_page.min(pages - 1);
    }

    pub(super) fn compile_current(&self) -> Result<CompiledGraph, String> {
        let index = self.resolver();
        let resolver = index.as_ref().map(|i| i as &dyn SubGraphResolver);
        match &self.subgraph {
            None => compile_graph_with(&self.graph, resolver),
            Some(meta) => {
                let asset = meta.to_asset(&self.graph);
                let self_rel = self.self_rel_path();
                compile_subgraph_preview_with(&asset, self_rel.as_deref(), resolver)
            }
        }
    }

    fn current(&self, state: &EditorState) -> bool {
        self.project == state.project_root && self.mount == state.assets_root && state.selected_asset.as_ref() == Some(&self.path)
    }

    fn dirty(&self) -> bool {
        self.graph != self.saved.graph
            || self.subgraph != self.saved.subgraph
            || ext_input::text_dirty(self)
            || self.selected_kind() != Some(Kind::Time) && self.number.as_ref().is_some_and(|number| {
                let parsed = number.text.trim().parse::<f32>().ok();
                parsed.is_none() || parsed != self.value(number.axis)
            })
    }

    fn selected_kind(&self) -> Option<Kind> {
        self.graph.nodes.iter().find(|node| Some(node.id) == self.selection).map(|node| node.kind.clone())
    }

    fn busy(&self) -> bool {
        self.pending || self.last.as_ref().is_some_and(|last| last.mode != self.mode || last.seconds != self.seconds && self.preview_error.is_none())
    }

    fn value(&self, axis: usize) -> Option<f32> {
        match self.selected_kind()? {
            Kind::Float(value) if axis == 0 => Some(value),
            Kind::Color(rgb) => rgb.get(axis).copied(),
            Kind::Time if axis == 0 => Some(self.seconds),
            _ => None,
        }
    }

    fn set_value(&mut self, axis: usize, value: f32) {
        let Some(node) = self.graph.nodes.iter_mut().find(|node| Some(node.id) == self.selection) else { return };
        let slot = match &mut node.kind {
            Kind::Float(value) if axis == 0 => value,
            Kind::Color(rgb) if axis < 3 => &mut rgb[axis],
            Kind::Time if axis == 0 => {
                self.playing_since = None;
                self.seconds = value.max(0.0);
                self.preview_error = None;
                self.notice.clear();
                return;
            }
            _ => return,
        };
        if *slot != value {
            *slot = value;
            self.queue();
        }
    }

    fn select(&mut self, id: Option<u32>) {
        self.number = None;
        self.text_field = None;
        self.selection = id;
    }

    fn fail(&mut self, error: impl Into<String>) { self.error = Some(error.into()); }

    fn queue(&mut self) {
        self.pending = true;
        self.preview_error = None;
        self.notice.clear();
        self.error = None;
    }

    fn changed(&mut self, before: Graph) {
        self.changed_snapshot(Snapshot { graph: before, subgraph: self.subgraph.clone() });
    }

    pub(super) fn changed_snapshot(&mut self, before: Snapshot) {
        if before.graph == self.graph && before.subgraph == self.subgraph { return; }
        if self.undo.len() == HISTORY { self.undo.remove(0); }
        self.undo.push(before);
        self.redo.clear();
        self.queue();
    }

    fn restore(&mut self, snap: Snapshot) -> Snapshot {
        self.cancel();
        if !snap.graph.nodes.iter().any(|node| Some(node.id) == self.selection) { self.select(None); }
        self.depth_write_override = render_state_ui::inferred_depth_override(&snap.graph.render_state);
        self.queue();
        Snapshot {
            graph: std::mem::replace(&mut self.graph, snap.graph),
            subgraph: std::mem::replace(&mut self.subgraph, snap.subgraph),
        }
    }

    fn undo(&mut self) {
        if let Some(snap) = self.undo.pop() {
            let prior = self.restore(snap);
            self.redo.push(prior);
        }
    }

    fn redo(&mut self) {
        if let Some(snap) = self.redo.pop() {
            let prior = self.restore(snap);
            self.undo.push(prior);
        }
    }

    fn cancel(&mut self) {
        match self.drag.take() {
            Some(Drag::Move { id, origin, .. }) => {
                if let Some(node) = self.graph.nodes.iter_mut().find(|node| node.id == id) { node.at = origin; }
            }
            Some(Drag::Pan { origin, .. }) => self.pan = origin,
            Some(Drag::Value { axis, initial, .. }) => self.set_value(axis, initial),
            _ => {}
        }
        if self.number.take().is_some() { self.notice.clear(); }
        if self.text_field.take().is_some() { self.notice.clear(); }
    }

    fn save(&mut self, state: &mut EditorState) -> Result<(), String> {
        if let Some(meta) = &self.subgraph {
            let asset = meta.to_asset(&self.graph);
            let ron = asset.to_ron()?;
            let _ = self.compile_current()?;
            self.source.save(state, &ron)?;
            self.saved = self.snapshot();
            self.error = None;
            self.notice = "Saved".into();
            state.refresh_assets();
            return Ok(());
        }
        let compiled = self.compile_current()?;
        self.source.save(state, &compiled.source)?;
        if let Ok(Some(synced)) = read_graph(&compiled.source) {
            for node in &mut self.graph.nodes {
                if let Kind::SubGraph(r) = &mut node.kind
                    && let Some(Kind::SubGraph(sr)) = synced.nodes.iter().find(|sn| sn.id == node.id).map(|sn| &sn.kind)
                {
                    r.hash.clone_from(&sr.hash);
                }
            }
        }
        self.saved = self.snapshot();
        self.error = None;
        self.notice = "Saved".into();
        state.surface_preview.grid = None;
        Ok(())
    }
}

pub(crate) fn active(state: &EditorState) -> bool { state.surface_preview.graph.is_some() }

fn editable(state: &EditorState) -> bool {
    !state.inspector_locked && !state.is_playing && !state.is_paused && state.code.debugger.paused.is_none()
        && state.surface_preview.graph.as_ref().is_none_or(|doc| doc.current(state))
}

pub(super) fn open(state: &mut EditorState, path: &Path) -> Result<(), String> {
    if active(state) || state.selected_asset.as_deref() != Some(path) { return Err("Select this shader in Project first.".into()); }
    if !editable(state) { return Err("Stop Play mode and unlock the Inspector to edit a Material Graph.".into()); }
    let doc = Document::load(state, path)?;
    state.close_menus();
    state.focused_input = FocusedInput::None;
    state.ime_preedit.clear();
    state.hovered.clear();
    state.surface_preview.session = None;
    state.surface_preview.graph = Some(doc);
    Ok(())
}

pub(crate) fn workspace(state: &EditorState, width: f32, height: f32) -> Option<UiTree> {
    let doc = state.surface_preview.graph.as_ref()?;
    let tree = view::build(state, doc, width, height);
    doc.canvas.set(crate::workspace::find_rect(&tree, "GraphCanvas"));
    Some(tree)
}

pub(crate) fn ime_field(state: &EditorState) -> Option<(u32, usize)> {
    let doc = state.surface_preview.graph.as_ref()?;
    if !editable(state) || doc.confirm.is_some() { return None; }
    if let Some(field) = &doc.text_field {
        let slot = match field.target {
            TextTarget::CustomName => 100,
            TextTarget::CustomExpr => 101,
            TextTarget::CustomInputName(i) => 110 + i,
            TextTarget::SubGraphPath => 120,
            TextTarget::SubGraphName => 121,
            TextTarget::SubGraphInputName(i) => 130 + i,
        };
        return Some((doc.selection.unwrap_or(0), slot));
    }
    Some((doc.selection?, doc.number.as_ref()?.axis))
}

pub(crate) fn blur(state: &mut EditorState) {
    if let Some(doc) = state.surface_preview.graph.as_mut() {
        doc.playing_since = None;
        if doc.drag.is_some() { doc.cancel(); }
    }
}

pub(crate) fn intercept_quit(state: &mut EditorState) -> bool {
    let Some(doc) = state.surface_preview.graph.as_mut() else { return false };
    if doc.drag.is_some() { doc.cancel(); }
    if doc.dirty() { doc.confirm = Some(Confirm::Quit); return true; }
    state.surface_preview.graph = None;
    false
}

fn action(state: &mut EditorState, name: &str) {
    let can_edit = editable(state);
    let Some(mut doc) = state.surface_preview.graph.take() else { return };
    let outcome = match name {
        "GraphCancel" => { doc.confirm = None; None }
        "GraphFit" => { if let Some(rect) = doc.canvas.get() { view::fit(&mut doc, rect); } None }
        "GraphTitle" | "GraphMax" | "GraphMin" => {
            state.window_action = Some(match name {
                "GraphMax" => WindowAction::ToggleMaximize,
                "GraphMin" => WindowAction::Minimize,
                _ => WindowAction::Drag,
            });
            None
        }
        "GraphClose" | "GraphReload" | "GraphQuit" if name != "GraphReload" || can_edit => {
            let next = match name {
                "GraphQuit" => Confirm::Quit,
                "GraphReload" => Confirm::Reload,
                _ => Confirm::Close,
            };
            if doc.dirty() { doc.confirm = Some(next); None } else { Some(next) }
        }
        "GraphDiscard" => doc.confirm.take(),
        "GraphSave" | "GraphSaveChanges" if can_edit => {
            let next = doc.confirm.take();
            if !input::commit_number(&mut doc) || !ext_input::commit_text(&mut doc) { None }
            else if let Err(error) = doc.save(state) { doc.fail(error); None }
            else { next }
        }
        _ => None,
    };
    match outcome {
        Some(Confirm::Reload) if can_edit => match Document::load(state, &doc.path) {
            Ok(fresh) => doc = fresh,
            Err(error) => doc.fail(error),
        },
        Some(Confirm::Close | Confirm::Quit) => {
            state.hovered.clear();
            state.ime_preedit.clear();
            state.focus_panel = crate::state::FocusPanel::Project;
            if outcome == Some(Confirm::Quit) { state.window_action = Some(WindowAction::Close); }
            return;
        }
        _ => {}
    }
    state.surface_preview.graph = Some(doc);
}
