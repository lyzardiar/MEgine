//! Frozen RenderGraph inspection state and shared lookup helpers.

use super::frame_debugger_panel::FrameDebuggerUiState;
use crate::state::{EditorState, FocusedInput};
use me_render::{CompiledGraphReport, FrameCaptureReport, GraphNodeRecord};
use std::{cell::Cell, collections::HashSet};
use winit::keyboard::KeyCode;

#[path = "frame_debugger_graph_rows.rs"]
mod rows;
#[path = "frame_debugger_graph_commands.rs"]
mod commands;
#[path = "frame_debugger_graph_navigation.rs"]
mod navigation;
pub(super) use commands::command;
pub(super) use navigation::key;
pub(super) use rows::{GraphFilter, Lane, NodeRow, lane_rows, node_rows};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum RgView { #[default] Preview, Graph, Split }
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum RgSection { #[default] Nodes, Slots }
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum RgGrouping { #[default] Slots, Resources }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum RgFilter { #[default] All, Live, Culled, Aliased, External }
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RgZoom { Compact, Std, Wide }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RgSelection {
    // Node, resource, and slot IDs are local to a graph submission.
    Node(u32, u32), Resource(u32, u32), Slot(u32, u32), Culled(u32), Unused(u32),
}
impl RgSelection {
    pub(crate) fn submit_index(self) -> u32 {
        match self {
            Self::Node(submit, _) | Self::Resource(submit, _) | Self::Slot(submit, _) | Self::Culled(submit) | Self::Unused(submit) => submit,
        }
    }
    pub(crate) fn section(self) -> RgSection {
        match self {
            Self::Node(..) | Self::Culled(_) => RgSection::Nodes,
            Self::Resource(..) | Self::Slot(..) | Self::Unused(_) => RgSection::Slots,
        }
    }
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum RgFocus { #[default] Tree, Graph, State }
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RgMenu { Submit, Filter }

pub(super) const FILTERS: [(RgFilter, &str, &str, f32); 5] = [
    (RgFilter::All, "Chip_FdRgAll", "All", 26.0), (RgFilter::Live, "Chip_FdRgLive", "Live", 30.0),
    (RgFilter::Culled, "Chip_FdRgCulled", "Cull", 29.0), (RgFilter::Aliased, "Chip_FdRgAliased", "Alias", 33.0),
    (RgFilter::External, "Chip_FdRgExternal", "Ext", 27.0),
];
pub(super) const ZOOMS: [(RgZoom, &str, &str); 3] = [
    (RgZoom::Compact, "Btn_FdRgZoomCompact", "−"), (RgZoom::Std, "Btn_FdRgZoomStd", "Std"), (RgZoom::Wide, "Btn_FdRgZoomWide", "+"),
];

pub(crate) struct FrameDebuggerGraphUiState {
    pub(crate) view: RgView, pub(crate) section: RgSection, pub(crate) grouping: RgGrouping, pub(crate) filter: RgFilter,
    pub(crate) selection: Option<RgSelection>, pub(crate) submit: Option<u32>, pub(crate) follow_step: bool,
    pub(crate) search: String, pub(crate) search_cursor: usize, pub(crate) zoom: Option<RgZoom>,
    pub(crate) focus: RgFocus, pub(crate) menu: Option<RgMenu>, pub(crate) expanded: HashSet<(u32, u32)>,
    pub(crate) culled_closed: bool, pub(crate) unused_closed: bool,
    pub(crate) node_scroll: Cell<f32>, pub(crate) node_max: Cell<f32>, pub(crate) lane_scroll: Cell<f32>, pub(crate) lane_max: Cell<f32>,
    pub(crate) timeline_scroll: Cell<f32>, pub(crate) timeline_max: Cell<f32>, pub(crate) detail_scroll: Cell<f32>, pub(crate) detail_max: Cell<f32>,
    pub(crate) node_follow: Cell<Option<usize>>, pub(crate) timeline_follow: Cell<Option<usize>>,
    pub(crate) panel_width: Cell<f32>, pub(crate) reveal_row: Cell<Option<RgSelection>>, pub(crate) jumped_event: Option<usize>,
}
impl Default for FrameDebuggerGraphUiState {
    fn default() -> Self {
        Self {
            view: RgView::Preview, section: RgSection::Nodes, grouping: RgGrouping::Slots, filter: RgFilter::All,
            selection: None, submit: None, follow_step: true, search: String::new(), search_cursor: 0, zoom: None,
            focus: RgFocus::Tree, menu: None, expanded: HashSet::new(), culled_closed: false, unused_closed: false,
            node_scroll: Cell::new(0.0), node_max: Cell::new(0.0), lane_scroll: Cell::new(0.0), lane_max: Cell::new(0.0),
            timeline_scroll: Cell::new(0.0), timeline_max: Cell::new(0.0), detail_scroll: Cell::new(0.0), detail_max: Cell::new(0.0),
            node_follow: Cell::new(None), timeline_follow: Cell::new(None),
            panel_width: Cell::new(860.0), reveal_row: Cell::new(None), jumped_event: None,
        }
    }
}
impl FrameDebuggerGraphUiState {
    pub(crate) fn zoom_at(&self, narrow: bool) -> RgZoom { self.zoom.unwrap_or(if narrow { RgZoom::Compact } else { RgZoom::Std }) }
    pub(crate) fn reset_capture(&mut self) {
        *self = Self { view: self.view, section: self.section, panel_width: self.panel_width.clone(), ..Self::default() };
    }
    fn reset_lists(&self) {
        self.node_scroll.set(0.0);
        self.lane_scroll.set(0.0);
        self.reveal_row.set(None);
    }
    fn switch_submit(&mut self, submit: u32) {
        if self.submit == Some(submit) { return; }
        if self.submit.replace(submit).is_some() {
            self.selection = None;
            self.reset_lists();
            self.timeline_scroll.set(0.0);
            self.detail_scroll.set(0.0);
            self.node_follow.set(None);
            self.timeline_follow.set(None);
        }
    }
    fn select(&mut self, selection: RgSelection, reveal: bool) {
        self.switch_submit(selection.submit_index());
        if self.selection != Some(selection) { self.detail_scroll.set(0.0); }
        self.selection = Some(selection);
        if reveal { self.reveal_row.set(Some(selection)); }
    }
    fn toggle_node(&mut self, submit: u32, node: u32) {
        if !self.expanded.remove(&(submit, node)) { self.expanded.insert((submit, node)); }
    }
    pub(super) fn take_reveal(&self, section: RgSection) -> Option<RgSelection> {
        if self.reveal_row.get().is_some_and(|row| row.section() == section) { self.reveal_row.take() } else { None }
    }
    pub(crate) fn insert_search(&mut self, text: &str) {
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        self.search.insert_str(self.search_cursor, &text);
        self.search_cursor += text.len();
        self.reset_lists();
    }
}
impl RgZoom {
    pub(crate) fn pixels(self) -> f32 { match self { Self::Compact => 28.0, Self::Std => 56.0, Self::Wide => 92.0 } }
}

pub(crate) fn shared(fd: &FrameDebuggerUiState) -> Option<&FrameCaptureReport> {
    fd.session.as_ref()?.shared_report()
}
pub(crate) fn graph_for_view(fd: &FrameDebuggerUiState) -> Option<&CompiledGraphReport> {
    let report = shared(fd)?;
    let graphs = report.render_graph.graphs();
    fd.graph.submit.and_then(|index| report.graph_for_submit(index))
        .or_else(|| report.graph_node_for_event(fd.selected as u32).map(|(graph, _)| graph))
        .or_else(|| {
            let submit = report.events.get(fd.selected)?.submit_index;
            graphs.iter().rev().find(|graph| graph.submit_index <= submit)
        }).or_else(|| graphs.first())
}
pub(super) fn sync_frame_step(fd: &mut FrameDebuggerUiState) {
    fd.graph.jumped_event = None;
    if let Some((submit, node)) = current_node(fd) {
        let selection = RgSelection::Node(submit, node);
        if fd.graph.selection != Some(selection) { fd.graph.reveal_row.set(None); }
        fd.graph.select(selection, false);
    } else if fd.graph.submit.is_none() && let Some(submit) = graph_for_view(fd).map(|graph| graph.submit_index) {
        fd.graph.switch_submit(submit);
    }
}

fn current_node(fd: &FrameDebuggerUiState) -> Option<(u32, u32)> {
    let (graph, node) = shared(fd)?.graph_node_for_event(fd.selected as u32)?;
    Some((graph.submit_index, node.node_id))
}

fn selected_node(fd: &FrameDebuggerUiState) -> Option<&GraphNodeRecord> {
    let RgSelection::Node(submit, node) = fd.graph.selection? else { return None; };
    shared(fd)?.graph_for_submit(submit)?.node(node)
}

fn jump(fd: &mut FrameDebuggerUiState, step: usize) {
    fd.set_step(step);
    fd.graph.jumped_event = Some(fd.selected);
}

fn jump_node(fd: &mut FrameDebuggerUiState, first: bool) {
    if let Some((start, end)) = selected_node(fd).and_then(|node| node.event_span).filter(|(start, end)| start < end) {
        jump(fd, if first { start } else { end - 1 } as usize);
    }
}

pub(super) fn graph_visible(fd: &FrameDebuggerUiState) -> bool {
    let width = fd.graph.panel_width.get();
    (width >= 860.0 || !fd.details) && match fd.graph.view {
        RgView::Graph => true,
        RgView::Split => !(860.0..960.0).contains(&width),
        RgView::Preview => false,
    }
}

fn focus(fd: &mut FrameDebuggerUiState, domain: RgFocus) {
    fd.graph.focus = domain;
    match domain {
        RgFocus::Tree => fd.reveal.set(true),
        RgFocus::Graph => {
            if fd.graph.view == RgView::Preview || fd.graph.view == RgView::Split && (860.0..960.0).contains(&fd.graph.panel_width.get()) {
                fd.graph.view = RgView::Graph;
            }
            fd.details = false;
        }
        RgFocus::State if fd.graph.panel_width.get() < 860.0 => fd.details = true,
        RgFocus::State => {}
    }
}

pub(crate) fn active_step(report: &FrameCaptureReport, graph: &CompiledGraphReport, event: usize) -> Option<u32> {
    let pass = report.passes.get(report.events.get(event)?.pass_index as usize)?;
    let (submit, _, step) = pass.graph_key()?;
    (submit == graph.submit_index).then_some(step)
}

fn focus_graph_search(state: &mut EditorState) {
    let fd = &mut state.tools.frame_dbg;
    focus(fd, RgFocus::Graph);
    fd.menu = None;
    fd.graph.menu = None;
    fd.graph.search_cursor = fd.graph.search.len();
    state.focused_input = FocusedInput::FrameDebugGraphSearch;
}

pub(crate) fn search_key(code: Option<KeyCode>, state: &mut EditorState) -> bool {
    let ui = &mut state.tools.frame_dbg.graph;
    let p = ui.search_cursor;
    let prev = ui.search[..p].char_indices().next_back().map_or(0, |(at, _)| at);
    let next = p + ui.search[p..].chars().next().map_or(0, char::len_utf8);
    match code {
        Some(KeyCode::Backspace) => { ui.search.drain(prev..p); ui.search_cursor = prev; ui.reset_lists(); }
        Some(KeyCode::Delete) => { ui.search.drain(p..next); ui.reset_lists(); }
        Some(KeyCode::ArrowLeft) => ui.search_cursor = prev,
        Some(KeyCode::ArrowRight) => ui.search_cursor = next,
        Some(KeyCode::Home) => ui.search_cursor = 0,
        Some(KeyCode::End) => ui.search_cursor = ui.search.len(),
        Some(KeyCode::Escape) => { ui.search.clear(); ui.search_cursor = 0; ui.reset_lists(); state.focused_input = FocusedInput::None; }
        Some(KeyCode::Enter | KeyCode::NumpadEnter) => state.focused_input = FocusedInput::None,
        _ => return false,
    }
    if state.focused_input == FocusedInput::None { state.ime_preedit.clear(); }
    true
}
