//! Serializable render-graph snapshot and indices for a frozen frame.

use super::{FrameCaptureReport, PassGroupRecord};
use me_gpu as gpu;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub enum RenderGraphCaptureState {
    #[default]
    NotCaptured,
    NotApplicable { reason: NoGraphReason },
    Captured { graphs: Vec<CompiledGraphReport> },
}

impl RenderGraphCaptureState {
    /// Graph submissions in frame order. Their indices are shared with the pass and event records.
    pub fn graphs(&self) -> &[CompiledGraphReport] {
        match self { Self::Captured { graphs } => graphs, _ => &[] }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum NoGraphReason { PureOrtho2DBypass, NoGraphSubmitted }

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct CompiledGraphReport {
    pub submit_index: u32,
    pub encoder_label: String,
    pub declared_node_count: u32,
    pub live_node_count: u32,
    pub culled_node_count: u32,
    pub declared_resource_count: u32,
    pub physical_slot_count: u32,
    pub nodes: Vec<GraphNodeRecord>,
    pub resources: Vec<GraphResourceRecord>,
    pub edges: Vec<GraphDependencyEdge>,
    pub transient_slots: Vec<TransientSlotRecord>,
    pub unaliased_transient_bytes: u64,
    pub aliased_pool_bytes: u64,
    pub saved_transient_bytes: u64,
}

impl CompiledGraphReport {
    pub fn node(&self, node_id: u32) -> Option<&GraphNodeRecord> {
        self.nodes.get(node_id as usize).filter(|node| node.node_id == node_id)
    }

    pub(super) fn from_inspection(submit_index: u32, encoder_label: String, inspection: gpu::GraphInspection) -> Self {
        Self {
            submit_index, encoder_label,
            declared_node_count: inspection.declared_node_count, live_node_count: inspection.live_node_count,
            culled_node_count: inspection.culled_node_count, declared_resource_count: inspection.declared_resource_count,
            physical_slot_count: inspection.physical_slot_count,
            nodes: inspection.nodes.into_iter().map(Into::into).collect(),
            resources: inspection.resources.into_iter().map(Into::into).collect(),
            edges: inspection.edges.into_iter().map(Into::into).collect(),
            transient_slots: inspection.transient_slots.into_iter().map(Into::into).collect(),
            unaliased_transient_bytes: inspection.unaliased_transient_bytes,
            aliased_pool_bytes: inspection.aliased_pool_bytes, saved_transient_bytes: inspection.saved_transient_bytes,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct GraphNodeRecord {
    pub node_id: u32,
    pub name: String,
    pub status: GraphNodeStatus,
    pub reads: Vec<u32>,
    pub writes: Vec<u32>,
    pub pass_indices: Vec<u32>,
    /// Half-open range of frame-global event IDs for all of this node's passes.
    pub event_span: Option<(u32, u32)>,
    pub cpu_encode_us: f64,
    pub gpu_time_ms: Option<f64>,
}

impl GraphNodeRecord {
    pub fn replay_state_at(&self, step: u32) -> GraphNodeReplayState {
        use GraphNodeReplayState::*;
        if let GraphNodeStatus::Culled { reason } = self.status { return CulledAtCompile(reason); }
        match self.event_span {
            None => LiveZeroPasses,
            Some((start, _)) if step < start => PendingAfterStep,
            Some((_, end)) if step >= end => CompletedBeforeStep,
            Some(_) => ActiveAtStep,
        }
    }
}

impl From<gpu::GraphNodeRecord> for GraphNodeRecord {
    fn from(node: gpu::GraphNodeRecord) -> Self {
        let status = match node.status {
            gpu::GraphNodeStatus::Live { exec_step } => GraphNodeStatus::Live { exec_step },
            gpu::GraphNodeStatus::Culled { reason } => GraphNodeStatus::Culled { reason: reason.into() },
        };
        Self {
            node_id: node.node_id.0, name: node.name, status,
            reads: node.reads.into_iter().map(|id| id.0).collect(), writes: node.writes.into_iter().map(|id| id.0).collect(),
            pass_indices: Vec::new(), event_span: None, cpu_encode_us: 0.0, gpu_time_ms: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum GraphNodeStatus { Live { exec_step: u32 }, Culled { reason: GraphCullReason } }

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum GraphCullReason { NoDeclaredWrites, OutputsUnconsumed, DownstreamCulled }

impl From<gpu::GraphCullReason> for GraphCullReason {
    fn from(reason: gpu::GraphCullReason) -> Self {
        match reason {
            gpu::GraphCullReason::NoDeclaredWrites => Self::NoDeclaredWrites,
            gpu::GraphCullReason::OutputsUnconsumed => Self::OutputsUnconsumed,
            gpu::GraphCullReason::DownstreamCulled => Self::DownstreamCulled,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GraphNodeReplayState { CulledAtCompile(GraphCullReason), LiveZeroPasses, PendingAfterStep, ActiveAtStep, CompletedBeforeStep }

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum GraphEdgeKind { ReadAfterWrite, WriteAfterWrite }

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct GraphDependencyEdge {
    pub from_node: u32,
    pub to_node: u32,
    pub resource_id: u32,
    pub kind: GraphEdgeKind,
}

impl From<gpu::GraphDependencyEdge> for GraphDependencyEdge {
    fn from(edge: gpu::GraphDependencyEdge) -> Self {
        let kind = match edge.kind {
            gpu::GraphEdgeKind::ReadAfterWrite => GraphEdgeKind::ReadAfterWrite,
            gpu::GraphEdgeKind::WriteAfterWrite => GraphEdgeKind::WriteAfterWrite,
        };
        Self { from_node: edge.from_node.0, to_node: edge.to_node.0, resource_id: edge.resource_id.0, kind }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum GraphResourceKind { Transient, External }

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum UnusedResourceReason { NeverReferenced, UnreadTerminalExternal, OnlyCulledNodes }

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct GraphResourceRecord {
    pub resource_id: u32,
    pub label: String,
    pub has_explicit_label: bool,
    pub kind: GraphResourceKind,
    pub is_terminal_output: bool,
    pub desc: GraphResourceDescRecord,
    pub declared_writers: Vec<u32>,
    pub declared_readers: Vec<u32>,
    pub live_writers: Vec<u32>,
    pub live_readers: Vec<u32>,
    pub live_lifetime: Option<(u32, u32)>,
    pub physical_slot: Option<u32>,
    pub unused_reason: Option<UnusedResourceReason>,
}

impl From<gpu::GraphResourceRecord> for GraphResourceRecord {
    fn from(resource: gpu::GraphResourceRecord) -> Self {
        let ids = |nodes: Vec<gpu::GraphNodeId>| nodes.into_iter().map(|id| id.0).collect();
        let kind = match resource.kind {
            gpu::GraphResourceKind::Transient => GraphResourceKind::Transient,
            gpu::GraphResourceKind::External => GraphResourceKind::External,
        };
        let unused_reason = resource.unused_reason.map(|reason| match reason {
            gpu::UnusedResourceReason::NeverReferenced => UnusedResourceReason::NeverReferenced,
            gpu::UnusedResourceReason::UnreadTerminalExternal => UnusedResourceReason::UnreadTerminalExternal,
            gpu::UnusedResourceReason::OnlyCulledNodes => UnusedResourceReason::OnlyCulledNodes,
        });
        Self {
            resource_id: resource.resource_id.0, label: resource.label, has_explicit_label: resource.has_explicit_label,
            kind, is_terminal_output: resource.is_terminal_output, desc: resource.desc.into(),
            declared_writers: ids(resource.declared_writers), declared_readers: ids(resource.declared_readers),
            live_writers: ids(resource.live_writers), live_readers: ids(resource.live_readers),
            live_lifetime: resource.live_lifetime, physical_slot: resource.physical_slot, unused_reason,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct GraphResourceDescRecord {
    pub width: u32,
    pub height: u32,
    pub format: String,
    pub usage_bits: u32,
    pub usage_flags: Vec<String>,
    pub sample_count: u32,
    pub estimated_bytes: u64,
}

impl From<gpu::GraphResourceDescRecord> for GraphResourceDescRecord {
    fn from(desc: gpu::GraphResourceDescRecord) -> Self {
        Self { width: desc.width, height: desc.height, format: desc.format, usage_bits: desc.usage_bits,
            usage_flags: desc.usage_flags, sample_count: desc.sample_count, estimated_bytes: desc.estimated_bytes }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TransientSlotRecord {
    pub slot_index: u32,
    pub desc: GraphResourceDescRecord,
    pub occupants: Vec<SlotOccupantSpan>,
    pub reused: bool,
}

impl From<gpu::TransientSlotRecord> for TransientSlotRecord {
    fn from(slot: gpu::TransientSlotRecord) -> Self {
        let occupants = slot.occupants.into_iter().map(|span| SlotOccupantSpan {
            resource_id: span.resource_id.0, label: span.label, first_step: span.first_step, last_step: span.last_step,
        }).collect();
        Self { slot_index: slot.slot_index, desc: slot.desc.into(), occupants, reused: slot.reused }
    }
}

impl TransientSlotRecord {
    pub fn occupant_at(&self, exec_step: u32) -> Option<&SlotOccupantSpan> {
        self.occupants.iter().find(|span| (span.first_step..=span.last_step).contains(&exec_step))
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SlotOccupantSpan {
    pub resource_id: u32,
    pub label: String,
    pub first_step: u32,
    pub last_step: u32,
}

impl PassGroupRecord {
    /// (submit index, declaration node ID, execution step) for a pass encoded by a graph.
    pub fn graph_key(&self) -> Option<(u32, u32, u32)> {
        Some((self.graph_submit_index?, self.graph_node_id?, self.graph_exec_step?))
    }
}

impl FrameCaptureReport {
    pub fn graph_for_submit(&self, submit_index: u32) -> Option<&CompiledGraphReport> {
        let graphs = self.render_graph.graphs();
        let index = graphs.binary_search_by_key(&submit_index, |graph| graph.submit_index).ok()?;
        graphs.get(index)
    }

    pub fn graph_node_for_pass(&self, pass_index: u32) -> Option<(&CompiledGraphReport, &GraphNodeRecord)> {
        let pass = self.passes.get(pass_index as usize)?;
        let (submit_index, node_id, _) = pass.graph_key()?;
        let graph = self.graph_for_submit(submit_index)?;
        Some((graph, graph.node(node_id)?))
    }

    pub fn graph_node_for_event(&self, event_id: u32) -> Option<(&CompiledGraphReport, &GraphNodeRecord)> {
        self.graph_node_for_pass(self.events.get(event_id as usize)?.pass_index)
    }

    pub(super) fn finish_graph_capture(&mut self, mut graphs: Vec<CompiledGraphReport>, no_graph: NoGraphReason, gpu_timing_valid: bool) {
        if gpu_timing_valid {
            for node in graphs.iter_mut().flat_map(|graph| &mut graph.nodes) {
                if matches!(node.status, GraphNodeStatus::Live { .. }) { node.gpu_time_ms = Some(0.0); }
            }
        }
        for pass in &self.passes {
            let Some((submit_index, node_id, exec_step)) = pass.graph_key() else {
                self.unmapped_pass_indices.push(pass.pass_index);
                continue;
            };
            let graph_index = graphs.binary_search_by_key(&submit_index, |graph| graph.submit_index)
                .expect("a graph pass has a captured submission");
            let node = &mut graphs[graph_index].nodes[node_id as usize];
            debug_assert_eq!(node.status, GraphNodeStatus::Live { exec_step });
            debug_assert!(pass.event_range.0 < pass.event_range.1);
            node.pass_indices.push(pass.pass_index);
            let span = node.event_span.get_or_insert(pass.event_range);
            span.1 = pass.event_range.1;
            node.cpu_encode_us += pass.cpu_encode_us;
            node.gpu_time_ms = node.gpu_time_ms.zip(pass.gpu_time_ms).map(|(total, elapsed)| total + elapsed);
        }
        self.render_graph = if graphs.is_empty() {
            RenderGraphCaptureState::NotApplicable { reason: no_graph }
        } else {
            RenderGraphCaptureState::Captured { graphs }
        };
    }
}
