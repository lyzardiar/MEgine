//! Full-window editor for the typed graph embedded in a project surface shader.
use crate::{code_editor::ShaderSource, state::{EditorState, FocusedInput, WindowAction}};
use me_asset::surface_shader::graph::{Channel, Graph, Kind, Link, MAX_NODES, Node, Port, Slot, compile_graph, read_graph};
use me_ui::{UiRect, UiTree, WidgetKind};
use std::{cell::Cell, path::{Path, PathBuf}, time::Instant};

pub(crate) mod input;
mod preview;
mod render_state_ui;
mod view;

use preview::{LastGood, PreviewMode};
pub(super) use preview::Preview;
pub(crate) use preview::preview_state;
#[cfg(test)]
mod tests;

const ADD: [Kind; 23] = [
    Kind::Uv, Kind::U, Kind::V, Kind::Float(0.5), Kind::Color([0.8, 0.3, 0.15]), Kind::Rgb,
    Kind::Add, Kind::Multiply, Kind::AddRgb, Kind::MultiplyRgb, Kind::Scale, Kind::Mix,
    Kind::Sample(Slot::Albedo), Kind::Channel(Channel::R), Kind::Time, Kind::Sin, Kind::Vec2,
    Kind::TilingAndOffset, Kind::OneMinus, Kind::Saturate, Kind::Subtract, Kind::ValueNoise, Kind::Fresnel,
];
const SLOTS: [Slot; 4] = [Slot::Albedo, Slot::Normal, Slot::Orm, Slot::Emissive];
const CHANNELS: [Channel; 3] = [Channel::R, Channel::G, Channel::B];
const HISTORY: usize = 64;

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
    saved: Graph,
    depth_write_override: bool,
    selection: Option<u32>,
    pan: [f32; 2],
    zoom: f32,
    canvas: Cell<Option<UiRect>>,
    undo: Vec<Graph>,
    redo: Vec<Graph>,
    drag: Option<Drag>,
    number: Option<Number>,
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
        let graph = read_graph(source.text())?.ok_or("This shader has no Material Graph. Use Edit WGSL to edit the source.")?;
        let selection = graph.nodes.iter().find(|node| matches!(node.kind, Kind::Color(_) | Kind::Float(_))).map(|node| node.id);
        let depth_write_override = render_state_ui::inferred_depth_override(&graph.render_state);
        Ok(Self {
            path: path.to_owned(), project: state.project_root.clone(), mount: state.assets_root.clone(),
            source, saved: graph.clone(), depth_write_override, graph, selection, pan: [0.0; 2], zoom: 1.0, canvas: Cell::new(None),
            undo: Vec::new(), redo: Vec::new(), drag: None, number: None, confirm: None, notice: String::new(),
            error: None, pending: true, mode: PreviewMode::Uv, seconds: 0.0, playing_since: None, last: None, preview_error: None,
        })
    }

    fn current(&self, state: &EditorState) -> bool {
        self.project == state.project_root && self.mount == state.assets_root && state.selected_asset.as_ref() == Some(&self.path)
    }

    fn dirty(&self) -> bool {
        self.graph != self.saved || self.selected_kind() != Some(Kind::Time) && self.number.as_ref().is_some_and(|number| {
            let parsed = number.text.trim().parse::<f32>().ok();
            parsed.is_none() || parsed != self.value(number.axis)
        })
    }

    fn selected_kind(&self) -> Option<Kind> {
        self.graph.nodes.iter().find(|node| Some(node.id) == self.selection).map(|node| node.kind)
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
        if before == self.graph { return; }
        if self.undo.len() == HISTORY { self.undo.remove(0); }
        self.undo.push(before);
        self.redo.clear();
        self.queue();
    }

    fn restore(&mut self, graph: Graph) -> Graph {
        self.cancel();
        if !graph.nodes.iter().any(|node| Some(node.id) == self.selection) { self.select(None); }
        self.depth_write_override = render_state_ui::inferred_depth_override(&graph.render_state);
        self.queue();
        std::mem::replace(&mut self.graph, graph)
    }

    fn undo(&mut self) {
        if let Some(graph) = self.undo.pop() {
            let prior = self.restore(graph);
            self.redo.push(prior);
        }
    }

    fn redo(&mut self) {
        if let Some(graph) = self.redo.pop() {
            let prior = self.restore(graph);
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
    }

    fn save(&mut self, state: &mut EditorState) -> Result<(), String> {
        let compiled = compile_graph(&self.graph)?;
        self.source.save(state, &compiled.source)?;
        self.saved.clone_from(&self.graph);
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
            if !input::commit_number(&mut doc) { None }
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
