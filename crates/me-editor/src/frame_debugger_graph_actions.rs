//! State and pointer commands shared by the RenderGraph pane and its input routing.

use super::frame_debugger_panel::FrameDebuggerUiState;
use crate::state::{EditorState, FocusedInput};
use me_render::{CompiledGraphReport, FrameCaptureReport, GraphNodeRecord, GraphNodeStatus, GraphResourceKind, GraphResourceRecord, TransientSlotRecord};
use std::{cell::Cell, collections::HashSet};
use winit::keyboard::KeyCode;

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
pub(crate) enum RgSelection { Node(u32), Resource(u32), Slot(u32) }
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
    pub(crate) focus: RgFocus, pub(crate) menu: Option<RgMenu>, pub(crate) expanded: HashSet<u32>,
    pub(crate) culled_closed: bool, pub(crate) unused_closed: bool,
    pub(crate) node_scroll: Cell<f32>, pub(crate) node_max: Cell<f32>, pub(crate) lane_scroll: Cell<f32>, pub(crate) lane_max: Cell<f32>,
    pub(crate) timeline_scroll: Cell<f32>, pub(crate) timeline_max: Cell<f32>, pub(crate) detail_scroll: Cell<f32>, pub(crate) detail_max: Cell<f32>,
    pub(crate) node_follow: Cell<Option<usize>>, pub(crate) timeline_follow: Cell<Option<usize>>,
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
        }
    }
}
impl FrameDebuggerGraphUiState {
    pub(crate) fn zoom_at(&self, narrow: bool) -> RgZoom { self.zoom.unwrap_or(if narrow { RgZoom::Compact } else { RgZoom::Std }) }
    pub(crate) fn reset_capture(&mut self) {
        *self = Self { view: self.view, section: self.section, ..Self::default() };
    }
    fn reset_lists(&self) {
        self.node_scroll.set(0.0);
        self.lane_scroll.set(0.0);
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
pub(crate) fn active_step(report: &FrameCaptureReport, graph: &CompiledGraphReport, event: usize) -> Option<u32> {
    let pass = report.passes.get(report.events.get(event)?.pass_index as usize)?;
    let (submit, _, step) = pass.graph_key()?;
    (submit == graph.submit_index).then_some(step)
}

pub(super) struct GraphFilter<'a> {
    pub graph: &'a CompiledGraphReport, pub report: &'a FrameCaptureReport,
    filter: RgFilter, query: String,
}
impl<'a> GraphFilter<'a> {
    pub fn new(graph: &'a CompiledGraphReport, report: &'a FrameCaptureReport, ui: &FrameDebuggerGraphUiState) -> Self {
        Self { graph, report, filter: ui.filter, query: ui.search.trim().to_lowercase() }
    }
    pub fn searching(&self) -> bool { !self.query.is_empty() }
    fn matches(&self, text: &str) -> bool { text.to_lowercase().contains(&self.query) }
    fn aliased(&self, resource: &GraphResourceRecord) -> bool {
        resource.physical_slot.and_then(|slot| self.graph.transient_slots.get(slot as usize)).is_some_and(|slot| slot.reused)
    }
    fn resource_text(&self, r: &GraphResourceRecord) -> bool {
        [&r.label, &r.desc.format, &format!("r{} {}", r.resource_id, r.resource_id), &format!("{:?}", r.unused_reason)]
            .into_iter().any(|text| self.matches(text))
            || r.physical_slot.is_some_and(|slot| self.matches(&format!("slot #{slot}")))
    }
    pub fn resource(&self, r: &GraphResourceRecord) -> bool {
        let category = match self.filter {
            RgFilter::All => true, RgFilter::Live => r.live_lifetime.is_some(), RgFilter::Culled => r.unused_reason.is_some(),
            RgFilter::Aliased => self.aliased(r), RgFilter::External => r.kind == GraphResourceKind::External || r.is_terminal_output,
        };
        category && (self.resource_text(r) || r.declared_readers.iter().chain(&r.declared_writers)
            .filter_map(|&id| self.graph.node(id)).any(|node| self.node_text(node)))
    }
    fn node_text(&self, n: &GraphNodeRecord) -> bool {
        [&n.name, &format!("n{} {}", n.node_id, n.node_id), &format!("{:?}", n.status)].into_iter().any(|text| self.matches(text))
            || n.pass_indices.iter().filter_map(|&id| self.report.passes.get(id as usize)).any(|pass| self.matches(&pass.pass_label))
    }
    pub fn node(&self, n: &GraphNodeRecord) -> bool {
        let resources = || n.reads.iter().chain(&n.writes).filter_map(|&id| self.graph.resources.get(id as usize));
        let category = match self.filter {
            RgFilter::All => true, RgFilter::Live => matches!(n.status, GraphNodeStatus::Live { .. }),
            RgFilter::Culled => matches!(n.status, GraphNodeStatus::Culled { .. }),
            RgFilter::Aliased => resources().any(|r| self.aliased(r)),
            RgFilter::External => resources().any(|r| r.kind == GraphResourceKind::External || r.is_terminal_output),
        };
        category && (self.node_text(n) || resources().any(|r| self.resource_text(r)))
    }
    pub fn slot(&self, slot: &TransientSlotRecord) -> bool {
        !matches!(self.filter, RgFilter::Culled | RgFilter::External) && (self.filter != RgFilter::Aliased || slot.reused)
            && (self.matches(&format!("slot #{}", slot.slot_index)) || self.matches(&slot.desc.format) || slot.occupants.iter()
                .filter_map(|span| self.graph.resources.get(span.resource_id as usize)).any(|r| self.resource(r)))
    }
}

pub(super) fn command(name: &str, state: &mut EditorState, double: bool) -> bool {
    let fd = &mut state.tools.frame_dbg;
    let index = |prefix| name.strip_prefix(prefix).and_then(|value| value.parse::<u32>().ok());
    let mut jump = None;
    let mut select = None;
    match name {
        "Tab_FdGraph" | "Tab_FdViewGraph" => { fd.graph.view = RgView::Graph; fd.details = false; fd.graph.focus = RgFocus::Graph; }
        "Tab_FdViewPreview" | "Btn_FdRgBackToPreview" => { fd.graph.view = RgView::Preview; fd.details = false; }
        "Tab_FdViewSplit" => { fd.graph.view = RgView::Split; fd.details = false; }
        "Btn_FdRgFocusTree" => { fd.graph.focus = RgFocus::Tree; fd.reveal.set(true); }
        "Btn_FdRgNodes" => fd.graph.section = RgSection::Nodes,
        "Btn_FdRgSlots" => fd.graph.section = RgSection::Slots,
        "Btn_FdRgGroupSlots" => fd.graph.grouping = RgGrouping::Slots,
        "Btn_FdRgGroupResources" => fd.graph.grouping = RgGrouping::Resources,
        "Btn_FdRgFollowStep" => {
            fd.graph.follow_step = !fd.graph.follow_step;
            fd.graph.node_follow.set(None);
            fd.graph.timeline_follow.set(None);
        }
        "Drop_FdRgFilter" => fd.graph.menu = (fd.graph.menu != Some(RgMenu::Filter)).then_some(RgMenu::Filter),
        "Drop_FdRgSubmit" => fd.graph.menu = (fd.graph.menu != Some(RgMenu::Submit)).then_some(RgMenu::Submit),
        "Input_FdRgSearch" => { state.focused_input = FocusedInput::FrameDebugGraphSearch; fd.graph.search_cursor = fd.graph.search.len(); }
        "Btn_FdRgFoldCulled" => fd.graph.culled_closed = !fd.graph.culled_closed,
        "Btn_FdRgFoldUnused" => fd.graph.unused_closed = !fd.graph.unused_closed,
        "Btn_FdOpenInGraph" => {
            if let Some((submit, id)) = shared(fd).and_then(|report| report.graph_node_for_event(fd.selected as u32)).map(|(g, n)| (g.submit_index, n.node_id)) {
                fd.graph.submit = Some(submit);
                fd.graph.view = RgView::Graph;
                fd.graph.focus = RgFocus::Graph;
                fd.graph.section = RgSection::Nodes;
                fd.details = false;
                select = Some(RgSelection::Node(id));
            }
        }
        "Btn_FdRgJumpStart" | "Btn_FdRgJumpEnd" => {
            if let Some(RgSelection::Node(id)) = fd.graph.selection {
                jump = graph_for_view(fd).and_then(|g| g.node(id)).and_then(|n| n.event_span)
                    .map(|(start, end)| if name.ends_with("Start") { start } else { end - 1 });
            }
        }
        _ => {
            if let Some((filter, ..)) = FILTERS.iter().find(|(_, id, ..)| *id == name) {
                fd.graph.filter = *filter; fd.graph.menu = None; fd.graph.reset_lists();
            } else if let Some((zoom, ..)) = ZOOMS.iter().find(|(_, id, _)| *id == name) {
                fd.graph.zoom = Some(*zoom); fd.graph.timeline_follow.set(None);
            } else if let Some(id) = index("FdRgSubmit_") {
                fd.graph.reset_capture(); fd.graph.submit = Some(id);
            } else if let Some(id) = index("FdRgNodeRow_") {
                select = Some(RgSelection::Node(id));
                if double { jump = graph_for_view(fd).and_then(|g| g.node(id)).and_then(|n| n.event_span).map(|(_, end)| end - 1); }
            } else if let Some(id) = index("FdRgExpand_") {
                if !fd.graph.expanded.remove(&id) { fd.graph.expanded.insert(id); }
            } else if let Some(id) = index("FdRgSubPass_") {
                jump = shared(fd).and_then(|r| r.passes.get(id as usize)).map(|p| p.event_range.1.saturating_sub(1));
            } else if let Some(id) = index("FdRgOcc_").or_else(|| index("FdRgResourceRow_")) {
                select = Some(RgSelection::Resource(id));
            } else if let Some(id) = index("FdRgSlotRow_") {
                select = Some(RgSelection::Slot(id));
            } else if let Some(id) = index("Btn_FdRgWriter_").or_else(|| index("Btn_FdRgReader_")) {
                select = Some(RgSelection::Node(id));
                jump = graph_for_view(fd).and_then(|g| g.node(id)).and_then(|n| n.event_span).map(|(_, end)| end - 1);
            } else { fd.graph.menu = None; return false; }
        }
    }
    if let Some(selection) = select {
        fd.graph.selection = Some(selection);
        fd.graph.focus = RgFocus::Graph;
        fd.graph.detail_scroll.set(0.0);
    }
    if let Some(step) = jump { fd.set_step(step as usize); }
    true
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
        Some(KeyCode::Enter) => state.focused_input = FocusedInput::None,
        _ => return false,
    }
    true
}
