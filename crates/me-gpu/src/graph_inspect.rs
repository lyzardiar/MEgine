//! Read-only diagnostics for a successfully compiled render graph.

use super::{CompiledGraph, GraphNodeId, GraphResourceId, RenderGraph, ResourceDesc, other_writers};
use std::{cell::Cell, collections::HashSet};

thread_local! { static INSPECTION_COUNT: Cell<u64> = const { Cell::new(0) }; }

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GraphInspection {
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

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GraphNodeRecord {
    pub node_id: GraphNodeId,
    pub name: String,
    pub status: GraphNodeStatus,
    pub reads: Vec<GraphResourceId>,
    pub writes: Vec<GraphResourceId>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GraphNodeStatus {
    Live { exec_step: u32 },
    Culled { reason: GraphCullReason },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GraphCullReason {
    NoDeclaredWrites,
    OutputsUnconsumed,
    DownstreamCulled,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum GraphEdgeKind {
    ReadAfterWrite,
    WriteAfterWrite,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GraphDependencyEdge {
    pub from_node: GraphNodeId,
    pub to_node: GraphNodeId,
    pub resource_id: GraphResourceId,
    pub kind: GraphEdgeKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GraphResourceKind {
    Transient,
    External,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnusedResourceReason {
    NeverReferenced,
    UnreadTerminalExternal,
    OnlyCulledNodes,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GraphResourceRecord {
    pub resource_id: GraphResourceId,
    pub label: String,
    pub has_explicit_label: bool,
    pub kind: GraphResourceKind,
    pub is_terminal_output: bool,
    pub desc: GraphResourceDescRecord,
    pub declared_writers: Vec<GraphNodeId>,
    pub declared_readers: Vec<GraphNodeId>,
    pub live_writers: Vec<GraphNodeId>,
    pub live_readers: Vec<GraphNodeId>,
    pub live_lifetime: Option<(u32, u32)>,
    pub physical_slot: Option<u32>,
    pub unused_reason: Option<UnusedResourceReason>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GraphResourceDescRecord {
    pub width: u32,
    pub height: u32,
    pub format: String,
    pub usage_bits: u32,
    pub usage_flags: Vec<String>,
    pub sample_count: u32,
    pub estimated_bytes: u64,
}

impl GraphResourceDescRecord {
    fn new(desc: ResourceDesc) -> Self {
        let bytes_per_texel = match desc.format {
            wgpu::TextureFormat::Depth24PlusStencil8 => 4,
            format if format.is_compressed() => 0,
            format => format.block_copy_size(None).unwrap_or(0) as u64,
        };
        Self {
            width: desc.width, height: desc.height, format: format!("{:?}", desc.format),
            usage_bits: desc.usage.bits(), usage_flags: desc.usage.iter_names().map(|(name, _)| name.to_owned()).collect(),
            sample_count: desc.sample_count,
            estimated_bytes: u64::from(desc.width.max(1)).saturating_mul(u64::from(desc.height.max(1)))
                .saturating_mul(u64::from(desc.sample_count.max(1))).saturating_mul(bytes_per_texel),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TransientSlotRecord {
    pub slot_index: u32,
    pub desc: GraphResourceDescRecord,
    pub occupants: Vec<SlotOccupantSpan>,
    pub reused: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SlotOccupantSpan {
    pub resource_id: GraphResourceId,
    pub label: String,
    pub first_step: u32,
    pub last_step: u32,
}

impl<D> RenderGraph<D> {
    /// Number of graph inspections on this thread, for synchronous capture verification.
    #[doc(hidden)]
    pub fn inspection_count() -> u64 { INSPECTION_COUNT.get() }

    /// Export the compiled snapshot for this graph. Supply the result of compiling the current declarations.
    pub fn inspect(&self, compiled: &CompiledGraph) -> GraphInspection {
        INSPECTION_COUNT.set(INSPECTION_COUNT.get().wrapping_add(1));
        let mut resources: Vec<_> = self.resources.iter().enumerate().map(|(index, resource)| {
            let resource_id = GraphResourceId(index as u32);
            GraphResourceRecord {
                resource_id, label: resource.label.map_or_else(|| format!("unnamed_resource_{index}"), str::to_owned),
                has_explicit_label: resource.label.is_some(),
                kind: if resource.external { GraphResourceKind::External } else { GraphResourceKind::Transient },
                is_terminal_output: self.outputs.contains(&resource_id), desc: GraphResourceDescRecord::new(resource.desc),
                declared_writers: Vec::new(), declared_readers: Vec::new(), live_writers: Vec::new(), live_readers: Vec::new(),
                live_lifetime: None, physical_slot: None, unused_reason: None,
            }
        }).collect();
        let mut nodes: Vec<_> = self.passes.iter().enumerate().map(|(index, pass)| {
            let node_id = GraphNodeId(index as u32);
            let reads = distinct_accesses(&pass.reads);
            let writes = distinct_accesses(&pass.writes);
            for &id in &reads {
                resources[id.0 as usize].declared_readers.push(node_id);
            }
            for &id in &writes {
                resources[id.0 as usize].declared_writers.push(node_id);
            }
            GraphNodeRecord {
                node_id, name: pass.node.name().to_owned(), reads, writes,
                status: GraphNodeStatus::Culled { reason: GraphCullReason::NoDeclaredWrites },
            }
        }).collect();

        let mut steps = vec![None; nodes.len()];
        for (step, &index) in compiled.pass_order.iter().enumerate() {
            let exec_step = step as u32;
            steps[index] = Some(exec_step);
            let node = &mut nodes[index];
            node.status = GraphNodeStatus::Live { exec_step };
            for &id in &node.reads {
                let resource = &mut resources[id.0 as usize];
                resource.live_readers.push(node.node_id);
                record_step(resource, exec_step);
            }
            for &id in &node.writes {
                let resource = &mut resources[id.0 as usize];
                resource.live_writers.push(node.node_id);
                record_step(resource, exec_step);
            }
        }
        for node in &mut nodes {
            if steps[node.node_id.0 as usize].is_none() {
                let reason = if node.writes.is_empty() {
                    GraphCullReason::NoDeclaredWrites
                } else if node.writes.iter().any(|id| resources[id.0 as usize].declared_readers.iter().any(|&reader| reader != node.node_id)) {
                    GraphCullReason::DownstreamCulled
                } else {
                    GraphCullReason::OutputsUnconsumed
                };
                node.status = GraphNodeStatus::Culled { reason };
            }
        }

        let mut edges = Vec::new();
        let mut slots = vec![None; compiled.physical_slot_count];
        let mut unaliased_transient_bytes = 0u64;
        for resource in &mut resources {
            let resource_id = resource.resource_id;
            for &to_node in &resource.live_readers {
                edges.extend(other_writers(&resource.live_writers, to_node).map(|from_node| GraphDependencyEdge {
                    from_node, to_node, resource_id, kind: GraphEdgeKind::ReadAfterWrite,
                }));
            }
            // The compiler's WAW edges already preserve declaration order for a resource's live writers.
            for pair in resource.live_writers.windows(2) {
                edges.push(GraphDependencyEdge {
                    from_node: pair[0], to_node: pair[1], resource_id, kind: GraphEdgeKind::WriteAfterWrite,
                });
            }

            if let Some((first_step, last_step)) = resource.live_lifetime {
                if let Some(&(slot, desc)) = compiled.resource_to_slot.get(&resource_id) {
                    resource.physical_slot = Some(slot as u32);
                    unaliased_transient_bytes = unaliased_transient_bytes.saturating_add(resource.desc.estimated_bytes);
                    let entry = slots[slot].get_or_insert_with(|| TransientSlotRecord {
                        slot_index: slot as u32, desc: GraphResourceDescRecord::new(desc), occupants: Vec::new(), reused: false,
                    });
                    entry.occupants.push(SlotOccupantSpan { resource_id, label: resource.label.clone(), first_step, last_step });
                }
            } else {
                resource.unused_reason = Some(if resource.is_terminal_output && resource.declared_writers.is_empty() {
                    UnusedResourceReason::UnreadTerminalExternal
                } else if resource.declared_readers.is_empty() && resource.declared_writers.is_empty() {
                    UnusedResourceReason::NeverReferenced
                } else {
                    UnusedResourceReason::OnlyCulledNodes
                });
            }
        }
        edges.sort_unstable_by_key(|edge| (steps[edge.from_node.0 as usize], steps[edge.to_node.0 as usize], edge.resource_id, edge.kind));
        let transient_slots: Vec<_> = slots.into_iter().map(|slot| {
            let mut slot = slot.expect("compiled physical slot has an occupant");
            slot.occupants.sort_unstable_by_key(|span| (span.first_step, span.resource_id));
            slot.reused = slot.occupants.len() >= 2;
            slot
        }).collect();
        let aliased_pool_bytes = transient_slots.iter().map(|slot| slot.desc.estimated_bytes).fold(0u64, u64::saturating_add);

        GraphInspection {
            declared_node_count: nodes.len() as u32, live_node_count: compiled.pass_order.len() as u32,
            culled_node_count: compiled.culled_pass_count as u32, declared_resource_count: resources.len() as u32,
            physical_slot_count: compiled.physical_slot_count as u32, nodes, resources, edges, transient_slots,
            unaliased_transient_bytes, aliased_pool_bytes, saved_transient_bytes: unaliased_transient_bytes - aliased_pool_bytes,
        }
    }
}

fn record_step(resource: &mut GraphResourceRecord, step: u32) {
    let (first, last) = resource.live_lifetime.get_or_insert((step, step));
    *last = step;
    debug_assert!(*first <= step);
}

fn distinct_accesses(accesses: &[GraphResourceId]) -> Vec<GraphResourceId> {
    let mut seen = HashSet::new();
    accesses.iter().copied().filter(|&id| seen.insert(id)).collect()
}

#[cfg(test)]
#[path = "graph_inspect_tests.rs"]
mod tests;
