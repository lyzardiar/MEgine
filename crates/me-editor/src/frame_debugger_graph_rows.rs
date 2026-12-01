//! Shared filtered rows for RenderGraph painting and keyboard navigation.

use super::{FrameDebuggerGraphUiState, RgFilter, RgGrouping, RgSelection};
use me_render::{CompiledGraphReport, FrameCaptureReport, GraphNodeRecord, GraphNodeStatus, GraphResourceKind, GraphResourceRecord, TransientSlotRecord};

pub(crate) enum NodeRow<'a> { Node(&'a GraphNodeRecord), Pass(u32), Culled(usize), Empty }
pub(crate) enum Lane<'a> { Slot(&'a TransientSlotRecord), Resource(&'a GraphResourceRecord), Unused(usize), Empty }

impl NodeRow<'_> {
    pub fn selection(&self, submit: u32) -> Option<RgSelection> {
        match self {
            Self::Node(n) => Some(RgSelection::Node(submit, n.node_id)),
            Self::Culled(_) => Some(RgSelection::Culled(submit)),
            Self::Pass(_) | Self::Empty => None,
        }
    }
}

impl Lane<'_> {
    pub fn selection(&self, submit: u32) -> Option<RgSelection> {
        match self {
            Self::Slot(slot) => Some(RgSelection::Slot(submit, slot.slot_index)),
            Self::Resource(r) => Some(RgSelection::Resource(submit, r.resource_id)),
            Self::Unused(_) => Some(RgSelection::Unused(submit)),
            Self::Empty => None,
        }
    }
}

pub(crate) struct GraphFilter<'a> {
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
        category && (!self.searching() || self.resource_text(r) || r.declared_readers.iter().chain(&r.declared_writers)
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
        category && (!self.searching() || self.node_text(n) || resources().any(|r| self.resource_text(r)))
    }
    pub fn slot(&self, slot: &TransientSlotRecord) -> bool {
        !matches!(self.filter, RgFilter::Culled | RgFilter::External) && (self.filter != RgFilter::Aliased || slot.reused)
            && (!self.searching() || self.matches(&format!("slot #{}", slot.slot_index)) || self.matches(&slot.desc.format) || slot.occupants.iter()
                .filter_map(|span| self.graph.resources.get(span.resource_id as usize)).any(|r| self.resource(r)))
    }
}

pub(crate) fn node_rows<'a>(data: &GraphFilter<'a>, ui: &FrameDebuggerGraphUiState) -> Vec<NodeRow<'a>> {
    let mut live = Vec::new();
    let mut culled = Vec::new();
    for n in data.graph.nodes.iter().filter(|n| data.node(n)) {
        match n.status { GraphNodeStatus::Live { exec_step } => live.push((exec_step, n)), GraphNodeStatus::Culled { .. } => culled.push(n) }
    }
    live.sort_unstable_by_key(|(step, _)| *step);
    let mut rows = Vec::new();
    for (_, n) in live {
        rows.push(NodeRow::Node(n));
        if n.pass_indices.len() > 1 && (ui.expanded.contains(&(data.graph.submit_index, n.node_id)) || data.searching()) {
            rows.extend(n.pass_indices.iter().copied().map(NodeRow::Pass));
        }
    }
    if !culled.is_empty() {
        rows.push(NodeRow::Culled(culled.len()));
        if !ui.culled_closed || data.searching() { rows.extend(culled.into_iter().map(NodeRow::Node)); }
    }
    if rows.is_empty() { rows.push(NodeRow::Empty); }
    rows
}

pub(crate) fn lane_rows<'a>(data: &GraphFilter<'a>, ui: &FrameDebuggerGraphUiState) -> Vec<Lane<'a>> {
    let graph = data.graph;
    let mut out = Vec::new();
    if ui.grouping == RgGrouping::Slots {
        out.extend(graph.transient_slots.iter().filter(|slot| data.slot(slot)).map(Lane::Slot));
        out.extend(graph.resources.iter().filter(|r| (r.kind == GraphResourceKind::External || ui.filter == RgFilter::External && r.is_terminal_output)
            && r.live_lifetime.is_some() && data.resource(r)).map(Lane::Resource));
        let unused: Vec<_> = graph.resources.iter().filter(|r| r.unused_reason.is_some() && data.resource(r)).collect();
        if !unused.is_empty() {
            out.push(Lane::Unused(unused.len()));
            if !ui.unused_closed || data.searching() { out.extend(unused.into_iter().map(Lane::Resource)); }
        }
    } else {
        out.extend(graph.resources.iter().filter(|r| data.resource(r)).map(Lane::Resource));
    }
    if out.is_empty() { out.push(Lane::Empty); }
    out
}
