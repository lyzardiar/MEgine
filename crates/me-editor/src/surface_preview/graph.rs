//! Full-window editor for the typed v4 graph embedded in a project surface shader.
use crate::{code_editor::ShaderSource, state::{EditorState, FocusedInput, WindowAction}};
use me_asset::surface_shader::{
    CompileStats, GraphDiagnostic,
    graph::{
        Channel, CompiledGraph, CustomPort, Graph, Kind, Link, MAX_CUSTOM_EXPR_BYTES,
        MAX_CUSTOM_NAME_BYTES, MAX_NODES, Node, Port, SUBGRAPH_SCHEMA_VERSION, Slot,
        SubGraphAsset, SubGraphResolver, compile_graph_detailed, compile_subgraph_preview_with,
        read_graph_with,
    },
};
#[cfg(test)]
use me_asset::surface_shader::graph::read_graph;
use me_base::AssetGuid;
use me_ui::{UiRect, UiTree, WidgetKind};
use std::{
    borrow::Cow,
    cell::Cell,
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

pub(crate) mod bezier;
pub(crate) mod blackboard_ui;
mod doc_io;
pub(crate) mod ext_input;
pub(crate) mod ext_ui;
pub(crate) mod input;
pub(crate) mod layout_ops;
mod preview;
mod render_state_ui;
pub(crate) mod search_menu;
mod view;
pub(crate) mod wgsl_drawer;
use doc_io::{action, is_layout_only_diff, navigate_back, open_subgraph_drilldown};

use preview::{LastGood, PreviewChannel, PreviewMode, PreviewShape};
pub(super) use preview::Preview;
#[cfg(any(test, feature = "qa-harness"))]
pub(crate) use preview::preview_state;
#[cfg(test)]
mod ext_regression_tests;
#[cfg(test)]
mod ext_tests;
#[cfg(test)]
mod preview_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod v4_tests;

const ADD: [Kind; 23] = [
    Kind::Uv, Kind::U, Kind::V, Kind::Float(0.5), Kind::Color([0.8, 0.3, 0.15]), Kind::Rgb,
    Kind::Add, Kind::Multiply, Kind::AddRgb, Kind::MultiplyRgb, Kind::Scale, Kind::Mix,
    Kind::Sample(Slot::Albedo), Kind::Channel(Channel::R), Kind::Time, Kind::Sin, Kind::Vec2,
    Kind::TilingAndOffset, Kind::OneMinus, Kind::Saturate, Kind::Subtract, Kind::ValueNoise, Kind::Fresnel,
];
const ADD_CUSTOM_INDEX: usize = 23;
const ADD_SUBGRAPH_INDEX: usize = 24;
const SLOTS: [Slot; 4] = [Slot::Albedo, Slot::Normal, Slot::Orm, Slot::Emissive];
const CHANNELS: [Channel; 4] = [Channel::R, Channel::G, Channel::B, Channel::A];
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

#[derive(Clone, Debug, PartialEq)]
enum Drag {
    Wire { from: u32, cursor: [f32; 2] },
    Move { primary: u32, origins: Vec<(u32, [f32; 2])>, start: [f32; 2] },
    GroupMove { group_id: u32, group_origin: [f32; 2], members: Vec<(u32, [f32; 2])>, start: [f32; 2] },
    NoteMove { note_id: u32, origin: [f32; 2], start: [f32; 2] },
    OrbitPreview { origin: [f32; 2], start: [f32; 2] },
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
    cached_index: Option<(u64, Arc<me_asset::surface_shader::Index>)>,
    asset_revision: u64,
    available_subgraphs: Vec<(Option<AssetGuid>, String)>,
    subgraph_pick_page: usize,
    depth_write_override: bool,
    selection: Option<u32>,
    selected_nodes: HashSet<u32>,
    snap_to_grid: bool,
    show_blackboard: bool,
    show_wgsl: bool,
    wgsl_scroll: usize,
    search_menu: Option<search_menu::SearchMenu>,
    clipboard: Option<layout_ops::SubgraphClipboard>,
    nav_stack: Vec<PathBuf>,
    last_click: Option<(Instant, u32)>,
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
    diagnostic: Option<GraphDiagnostic>,
    last_stats: Option<CompileStats>,
    last_wgsl: String,
    last_pipeline_key: Option<[u8; 32]>,
    pub(super) pipeline_rebuilds: usize,
    pub(super) param_hot_updates: usize,
    pub(super) compile_count: usize,
    pending: bool,
    mode: PreviewMode,
    channel: PreviewChannel,
    shape: PreviewShape,
    orbit: [f32; 2],
    seconds: f32,
    playing_since: Option<Instant>,
    last: Option<LastGood>,
    preview_error: Option<String>,
}

impl Document {
    fn load(state: &EditorState, path: &Path) -> Result<Self, String> {
        let source = ShaderSource::load(state, path)?;
        let scanned = me_asset::surface_shader::Index::scan(&state.project_root).ok().map(Arc::new);
        let (graph, subgraph) = if super::is_subgraph_path(path) {
            let asset = SubGraphAsset::from_ron(source.text())?;
            let meta = SubGraphMeta { name: asset.name.clone(), inputs: asset.inputs.clone(), output: asset.output };
            (asset.to_graph(), Some(meta))
        } else {
            let resolver = scanned.as_deref().map(|i| i as &dyn SubGraphResolver);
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
        let mut selected_nodes = HashSet::new();
        if let Some(id) = selection { selected_nodes.insert(id); }
        let depth_write_override = render_state_ui::inferred_depth_override(&graph.render_state);
        let saved = Snapshot { graph: graph.clone(), subgraph: subgraph.clone() };
        let rev = state.asset_index_revision;
        let cached_index = scanned.map(|idx| (rev, idx));
        let mut doc = Self {
            path: path.to_owned(), project: state.project_root.clone(), mount: state.assets_root.clone(),
            source, saved, subgraph, cached_index, asset_revision: rev,
            available_subgraphs: Vec::new(), subgraph_pick_page: 0, depth_write_override,
            graph, selection, selected_nodes, snap_to_grid: false, show_blackboard: false, show_wgsl: false,
            wgsl_scroll: 0, search_menu: None, clipboard: None, nav_stack: Vec::new(), last_click: None,
            pan: [0.0; 2], zoom: 1.0, canvas: Cell::new(None),
            undo: Vec::new(), redo: Vec::new(), drag: None, number: None, text_field: None, confirm: None,
            notice: String::new(), error: None, diagnostic: None, last_stats: None, last_wgsl: String::new(),
            last_pipeline_key: None, pipeline_rebuilds: 0, param_hot_updates: 0, compile_count: 0,
            pending: true, mode: PreviewMode::Uv, channel: PreviewChannel::Uv, shape: PreviewShape::Sphere,
            orbit: [0.35, 0.25], seconds: 0.0, playing_since: None, last: None, preview_error: None,
        };
        doc.refresh_available_subgraphs_from_cache();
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
        if let Kind::Property(name) = &node.kind {
            return self.graph.properties.iter().find(|p| p.name == *name).map(|p| p.kind.port());
        }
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
        !matches!(node.kind, Kind::Tint | Kind::Pbr | Kind::Unlit | Kind::SubGraphOutput)
    }

    pub(super) fn connect(&mut self, link: Link) -> Result<bool, String> {
        if let Some(meta) = &self.subgraph {
            let mut asset = meta.to_asset(&self.graph);
            let changed = asset.connect(link)?;
            if changed { self.graph.links = asset.links; }
            Ok(changed)
        } else {
            self.graph.connect(link)
        }
    }

    pub(super) fn sync_asset_revision(&mut self, revision: u64) {
        if self.asset_revision != revision {
            self.asset_revision = revision;
            self.cached_index = None;
        }
    }

    pub(super) fn invalidate_index_cache(&mut self) {
        self.cached_index = None;
    }

    pub(super) fn resolver_cached(&mut self) -> Option<Arc<me_asset::surface_shader::Index>> {
        if let Some((rev, idx)) = &self.cached_index
            && *rev == self.asset_revision
        {
            return Some(Arc::clone(idx));
        }
        let scanned = me_asset::surface_shader::Index::scan(&self.project).ok().map(Arc::new)?;
        self.cached_index = Some((self.asset_revision, Arc::clone(&scanned)));
        Some(scanned)
    }

    pub(super) fn resolver(&self) -> Option<Arc<me_asset::surface_shader::Index>> {
        if let Some((rev, idx)) = &self.cached_index
            && *rev == self.asset_revision
        {
            return Some(Arc::clone(idx));
        }
        me_asset::surface_shader::Index::scan(&self.project).ok().map(Arc::new)
    }

    fn self_rel_path(&self) -> Option<String> {
        self.path.strip_prefix(&self.project).ok()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
    }

    fn refresh_available_subgraphs_from_cache(&mut self) {
        let self_rel = self.self_rel_path();
        self.available_subgraphs = self.cached_index.as_ref()
            .map(|(_, idx)| idx.list_subgraphs())
            .unwrap_or_default()
            .into_iter()
            .filter(|(_, p)| self_rel.as_deref() != Some(p.as_str()))
            .collect();
        let pages = self.available_subgraphs.len().div_ceil(ext_ui::SUBGRAPH_PICK_PAGE).max(1);
        self.subgraph_pick_page = self.subgraph_pick_page.min(pages - 1);
    }

    pub(super) fn refresh_available_subgraphs(&mut self) {
        self.invalidate_index_cache();
        let _ = self.resolver_cached();
        self.refresh_available_subgraphs_from_cache();
    }

    /// Compiles using the cached SubGraph index (zero full-disk scans during interactive editing).
    pub(super) fn compile_current(&self) -> Result<CompiledGraph, GraphDiagnostic> {
        let has_subgraph = self.graph.nodes.iter().any(|n| matches!(n.kind, Kind::SubGraph(_)));
        let index_arc = if has_subgraph { self.resolver() } else { None };
        let resolver = index_arc.as_deref().map(|i| i as &dyn SubGraphResolver);
        match &self.subgraph {
            None => compile_graph_detailed(&self.graph, resolver),
            Some(meta) => {
                let asset = meta.to_asset(&self.graph);
                let self_rel = self.self_rel_path();
                compile_subgraph_preview_with(&asset, self_rel.as_deref(), resolver)
                    .map_err(GraphDiagnostic::plain)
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
            || !matches!(self.selected_kind(), Some(Kind::Time)) && self.number.as_ref().is_some_and(|number| {
                let parsed = number.text.trim().parse::<f32>().ok();
                parsed.is_none() || parsed != self.value(number.axis)
            })
    }

    fn selected_kind(&self) -> Option<Kind> {
        self.graph.nodes.iter().find(|node| Some(node.id) == self.selection).map(|node| node.kind.clone())
    }

    fn busy(&self) -> bool {
        self.pending || self.last.as_ref().is_some_and(|last| {
            last.mode != self.mode
                || last.channel != self.channel
                || last.shape != self.shape
                || last.orbit != self.orbit
                || last.seconds != self.seconds && self.preview_error.is_none()
        })
    }

    fn value(&self, axis: usize) -> Option<f32> {
        match self.selected_kind()? {
            Kind::Float(value) if axis == 0 => Some(value),
            Kind::Color(rgb) => rgb.get(axis).copied(),
            Kind::Vec3Const(v) => v.get(axis).copied(),
            Kind::Vec4Const(v) => v.get(axis).copied(),
            Kind::Time if axis == 0 => Some(self.seconds),
            _ => None,
        }
    }

    fn set_value(&mut self, axis: usize, value: f32) {
        let Some(node) = self.graph.nodes.iter_mut().find(|node| Some(node.id) == self.selection) else { return };
        let slot = match &mut node.kind {
            Kind::Float(v) if axis == 0 => v,
            Kind::Color(rgb) if axis < 3 => &mut rgb[axis],
            Kind::Vec3Const(v) if axis < 3 => &mut v[axis],
            Kind::Vec4Const(v) if axis < 4 => &mut v[axis],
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
        layout_ops::sync_single_select(self, id);
    }

    fn focus_node(&mut self, id: u32) {
        let Some((at, h)) = self.graph.nodes.iter().find(|n| n.id == id).map(|n| (n.at, view::node_height(self, n))) else { return };
        self.select(Some(id));
        let Some(canvas) = self.canvas.get() else { return };
        let cx = at[0] + view::NODE_W * 0.5;
        let cy = at[1] + h * 0.5;
        self.pan = [canvas.width * 0.5 - cx * self.zoom, canvas.height * 0.5 - cy * self.zoom];
    }

    fn fail(&mut self, error: impl Into<String>) {
        let message = error.into();
        self.diagnostic = Some(GraphDiagnostic::plain(message.clone()));
        self.error = Some(message);
    }

    fn fail_diagnostic(&mut self, diag: GraphDiagnostic) {
        self.error = Some(diag.message.clone());
        self.diagnostic = Some(diag);
    }

    fn queue(&mut self) {
        self.pending = true;
        self.preview_error = None;
        self.notice.clear();
        self.error = None;
        self.diagnostic = None;
    }

    /// Record a pure layout edit (node position, group, sticky note) with ZERO shader recompile.
    pub(super) fn changed_layout(&mut self, before: Graph) {
        if before == self.graph { return; }
        if self.undo.len() == HISTORY { self.undo.remove(0); }
        self.undo.push(Snapshot { graph: before, subgraph: self.subgraph.clone() });
        self.redo.clear();
    }

    /// Record a Blackboard property default value tweak (hot-updates params without PSO rebuild).
    pub(super) fn changed_property_value(&mut self, before: Graph) {
        self.changed(before);
    }

    fn changed(&mut self, before: Graph) {
        self.changed_snapshot(Snapshot { graph: before, subgraph: self.subgraph.clone() });
    }

    pub(super) fn changed_snapshot(&mut self, before: Snapshot) {
        if before.graph == self.graph && before.subgraph == self.subgraph { return; }
        let layout_only = is_layout_only_diff(&before, &self.graph, &self.subgraph);
        if self.undo.len() == HISTORY { self.undo.remove(0); }
        self.undo.push(before);
        self.redo.clear();
        if !layout_only {
            self.queue();
        }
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
    if doc.search_menu.is_some() { return Some((0, 200)); }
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
