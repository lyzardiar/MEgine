//! Real executable DAG `RenderGraph`:
//! - Cycle detection + topological sort
//! - Dead-pass culling (prunes passes unreachable from terminal outputs)
//! - Transient RenderTarget lifetime analysis & physical slot memory aliasing
//! - Direct execution into `wgpu::CommandEncoder` (NEVER a decorative stub!)

use crate::GpuDevice;
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::HashMap;

#[path = "graph_cache.rs"]
mod cache;
#[path = "graph_inspect.rs"]
mod inspect;
#[path = "graph_pool.rs"]
mod pool;

pub use cache::{CompiledGraphCache, GraphCompileScratch};
pub use inspect::{
    GraphCullReason, GraphDependencyEdge, GraphEdgeKind, GraphInspection, GraphNodeRecord, GraphNodeStatus,
    GraphResourceDescRecord, GraphResourceKind, GraphResourceRecord, SlotOccupantSpan, TransientSlotRecord,
    UnusedResourceReason,
};
pub use pool::TransientTexturePool;

/// Declaration index returned by `RenderGraph::add_pass`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct GraphNodeId(pub u32);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct GraphResourceId(pub u32);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct ResourceDesc {
    pub width: u32,
    pub height: u32,
    pub format: wgpu::TextureFormat,
    pub usage: wgpu::TextureUsages,
    pub sample_count: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PassAccess {
    Read(GraphResourceId),
    Write(GraphResourceId),
}

#[derive(Debug, thiserror::Error, Eq, PartialEq)]
pub enum GraphError {
    #[error("unknown graph resource {0:?}")]
    UnknownResource(GraphResourceId),
    #[error("render graph contains a dependency cycle involving pass `{0}`")]
    Cycle(String),
    #[error("no terminal output resource marked in graph")]
    NoOutput,
}

/// Runtime context passed to every live `RenderNode::execute` during `RenderGraph::execute`.
pub struct RenderPassContext<'a, D = ()> {
    pub gpu: &'a GpuDevice,
    pub encoder: &'a mut wgpu::CommandEncoder,
    pub data: &'a mut D,
    pub node: GraphNodeInfo<'a>,
    views: &'a [Option<wgpu::TextureView>],
    stopped: bool,
}

impl<'a, D> RenderPassContext<'a, D> {
    #[inline]
    pub fn view(&self, id: GraphResourceId) -> Option<&'a wgpu::TextureView> {
        self.views.get(id.0 as usize).and_then(Option::as_ref)
    }

    /// Ends graph execution after the current node returns.
    pub fn stop(&mut self) {
        self.stopped = true;
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped
    }
}

pub trait RenderNode<D = ()>: Send + Sync {
    fn name(&self) -> &str;
    fn execute(&self, ctx: &mut RenderPassContext<'_, D>);
}

struct PassEntry<D> {
    node: Box<dyn RenderNode<D>>,
    reads: Vec<GraphResourceId>,
    writes: Vec<GraphResourceId>,
}

struct ResourceEntry {
    desc: ResourceDesc,
    external: bool,
    label: Option<&'static str>,
}

/// Metadata for one live graph node. Each node may encode multiple render passes.
#[derive(Clone, Copy)]
pub struct GraphNodeInfo<'a> {
    pub node_id: GraphNodeId,
    pub exec_step: u32,
    pub name: &'a str,
    pub reads: &'a [GraphResourceId],
    pub writes: &'a [GraphResourceId],
    resources: &'a [ResourceEntry],
    compiled: &'a CompiledGraph,
}

impl GraphNodeInfo<'_> {
    pub fn resource(&self, id: GraphResourceId) -> Option<GraphResourceInfo> {
        let resource = self.resources.get(id.0 as usize)?;
        Some(GraphResourceInfo {
            id, label: resource.label, desc: resource.desc, external: resource.external,
            physical_slot: self.compiled.resource_to_slot.get(&id).map(|&(slot, _)| slot),
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GraphResourceInfo {
    pub id: GraphResourceId,
    pub label: Option<&'static str>,
    pub desc: ResourceDesc,
    pub external: bool,
    pub physical_slot: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct CompiledGraph {
    /// Indices of live passes in topological execution order (dead passes culled).
    pub pass_order: Vec<usize>,
    /// Maps each transient `GraphResourceId` to its aliased physical pool slot.
    pub resource_to_slot: HashMap<GraphResourceId, (usize, ResourceDesc)>,
    pub physical_slot_count: usize,
    pub culled_pass_count: usize,
}

pub struct RenderGraph<D = ()> {
    resources: Vec<ResourceEntry>,
    passes: Vec<PassEntry<D>>,
    outputs: Vec<GraphResourceId>,
}

impl Default for RenderGraph {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderGraph {
    pub fn new() -> Self {
        Self::with_context()
    }

    pub fn execute<'a>(
        &self,
        compiled: &CompiledGraph,
        gpu: &GpuDevice,
        pool: &'a mut TransientTexturePool,
        encoder: &mut wgpu::CommandEncoder,
        external_views: &HashMap<GraphResourceId, &'a wgpu::TextureView>,
    ) {
        self.execute_with_context(compiled, gpu, pool, encoder, external_views, &mut ());
    }
}

impl<D> RenderGraph<D> {
    pub fn with_context() -> Self {
        Self { resources: Vec::new(), passes: Vec::new(), outputs: Vec::new() }
    }

    pub fn clear(&mut self) {
        self.resources.clear();
        self.passes.clear();
        self.outputs.clear();
    }

    pub fn create_transient(&mut self, desc: ResourceDesc) -> GraphResourceId {
        let id = GraphResourceId(self.resources.len() as u32);
        self.resources.push(ResourceEntry { desc, external: false, label: None });
        id
    }

    pub fn import_external(&mut self, desc: ResourceDesc) -> GraphResourceId {
        let id = GraphResourceId(self.resources.len() as u32);
        self.resources.push(ResourceEntry { desc, external: true, label: None });
        id
    }

    pub fn mark_output(&mut self, id: GraphResourceId) {
        if !self.outputs.contains(&id) {
            self.outputs.push(id);
        }
    }

    pub fn label_resource(&mut self, id: GraphResourceId, label: &'static str) {
        self.resources[id.0 as usize].label = Some(label);
    }

    pub fn add_pass(&mut self, node: Box<dyn RenderNode<D>>, accesses: &[PassAccess]) -> usize {
        let mut reads = Vec::new();
        let mut writes = Vec::new();
        for &acc in accesses {
            match acc {
                PassAccess::Read(r) => reads.push(r),
                PassAccess::Write(w) => writes.push(w),
            }
        }
        let idx = self.passes.len();
        self.passes.push(PassEntry {
            node,
            reads,
            writes,
        });
        idx
    }

    /// Compile DAG using a thread-local `GraphCompileScratch`: validate, cull dead passes,
    /// topologically sort, and alias transient RTs.
    pub fn compile(&self) -> Result<CompiledGraph, GraphError> {
        thread_local! {
            static SCRATCH: RefCell<GraphCompileScratch> = RefCell::new(GraphCompileScratch::default());
        }
        SCRATCH.with(|scratch| self.compile_with_scratch(&mut scratch.borrow_mut()))
    }

    /// Compile DAG using caller-supplied flat `Vec` scratch buffers (no internal HashMaps/Sets).
    pub fn compile_with_scratch(&self, scratch: &mut GraphCompileScratch) -> Result<CompiledGraph, GraphError> {
        if self.outputs.is_empty() {
            return Err(GraphError::NoOutput);
        }
        let res_count = self.resources.len();
        let node_count = self.passes.len();
        for &o in &self.outputs {
            if o.0 >= res_count as u32 {
                return Err(GraphError::UnknownResource(o));
            }
        }

        // Index each resource's distinct writers in declaration order.
        if scratch.writers.len() < res_count {
            scratch.writers.resize_with(res_count, Vec::new);
        }
        for ws in &mut scratch.writers[..res_count] {
            ws.clear();
        }
        for (p_idx, pass) in self.passes.iter().enumerate() {
            for &r in pass.reads.iter().chain(pass.writes.iter()) {
                if r.0 >= res_count as u32 {
                    return Err(GraphError::UnknownResource(r));
                }
            }
            for &w in &pass.writes {
                let ws = &mut scratch.writers[w.0 as usize];
                if ws.last() != Some(&p_idx) {
                    ws.push(p_idx);
                }
            }
        }

        // Backward reachability from `outputs` to cull dead passes.
        scratch.live.clear();
        scratch.live.resize(node_count, false);
        scratch.work.clear();
        let mut live_count = 0usize;
        for &out in &self.outputs {
            for &p in &scratch.writers[out.0 as usize] {
                if !scratch.live[p] {
                    scratch.live[p] = true;
                    live_count += 1;
                    scratch.work.push_back(p);
                }
            }
        }
        while let Some(p) = scratch.work.pop_front() {
            for &r in &self.passes[p].reads {
                for producer in other_writers(&scratch.writers[r.0 as usize], p) {
                    if !scratch.live[producer] {
                        scratch.live[producer] = true;
                        live_count += 1;
                        scratch.work.push_back(producer);
                    }
                }
            }
        }

        // Build deduplicated adjacency list & in-degree among live passes.
        if scratch.adj.len() < node_count {
            scratch.adj.resize_with(node_count, Vec::new);
        }
        for adj_list in &mut scratch.adj[..node_count] {
            adj_list.clear();
        }
        scratch.indegree.clear();
        scratch.indegree.resize(node_count, 0);
        scratch.last_reader.clear();
        scratch.last_reader.resize(node_count, usize::MAX);

        for p in 0..node_count {
            if !scratch.live[p] {
                continue;
            }
            for &r in &self.passes[p].reads {
                for prod in other_writers(&scratch.writers[r.0 as usize], p) {
                    if !scratch.live[prod] || scratch.last_reader[prod] == p {
                        continue;
                    }
                    scratch.last_reader[prod] = p;
                    scratch.adj[prod].push(p);
                }
            }
        }
        // Preserve multi-writer order on same resource (WAW edges).
        for ws in &scratch.writers[..res_count] {
            if ws.len() < 2 {
                continue;
            }
            let mut prev: Option<usize> = None;
            for &w in ws {
                if !scratch.live[w] {
                    continue;
                }
                if let Some(a) = prev {
                    scratch.adj[a].push(w);
                }
                prev = Some(w);
            }
        }
        // Deduplicate combined RAW + WAW edges without O(N^2) contains scans.
        for u in 0..node_count {
            if !scratch.live[u] {
                continue;
            }
            let edges = &mut scratch.adj[u];
            if edges.len() > 1 {
                edges.sort_unstable();
                edges.dedup();
            }
            for &v in edges.iter() {
                scratch.indegree[v] += 1;
            }
        }

        // Kahn's topological sort with min-heap matching deterministic BTreeSet order.
        scratch.ready.clear();
        for p in 0..node_count {
            if scratch.live[p] && scratch.indegree[p] == 0 {
                scratch.ready.push(Reverse(p));
            }
        }
        let mut pass_order = Vec::with_capacity(live_count);
        while let Some(Reverse(u)) = scratch.ready.pop() {
            pass_order.push(u);
            for &v in &scratch.adj[u] {
                scratch.indegree[v] -= 1;
                if scratch.indegree[v] == 0 {
                    scratch.ready.push(Reverse(v));
                }
            }
        }

        if pass_order.len() != live_count {
            let stuck = (0..node_count)
                .find(|&p| scratch.live[p] && scratch.indegree[p] > 0)
                .map(|p| self.passes[p].node.name().to_owned())
                .unwrap_or_else(|| "unknown".into());
            return Err(GraphError::Cycle(stuck));
        }

        // Compute transient resource lifetimes [first_step, last_step] & greedy memory aliasing.
        scratch.lifetimes.clear();
        scratch.lifetimes.resize(res_count, (usize::MAX, 0));
        for (step, &p_idx) in pass_order.iter().enumerate() {
            let pass = &self.passes[p_idx];
            for &res in pass.reads.iter().chain(pass.writes.iter()) {
                let idx = res.0 as usize;
                if self.resources[idx].external {
                    continue;
                }
                let slot = &mut scratch.lifetimes[idx];
                slot.0 = slot.0.min(step);
                slot.1 = slot.1.max(step);
            }
        }

        scratch.sorted_res.clear();
        for (idx, &(first, last)) in scratch.lifetimes.iter().enumerate() {
            if first != usize::MAX {
                scratch.sorted_res.push((GraphResourceId(idx as u32), first, last));
            }
        }
        scratch.sorted_res.sort_unstable_by_key(|&(id, first, _)| (first, id.0));

        // Each physical slot tracks (desc, last_used_step).
        scratch.physical_slots.clear();
        let mut resource_to_slot = HashMap::with_capacity(scratch.sorted_res.len());
        for &(id, first, last) in &scratch.sorted_res {
            let desc = self.resources[id.0 as usize].desc;
            let reused = scratch
                .physical_slots
                .iter_mut()
                .enumerate()
                .find(|(_, (s_desc, s_last))| *s_desc == desc && *s_last < first);
            if let Some((slot_idx, (_, s_last))) = reused {
                *s_last = last;
                resource_to_slot.insert(id, (slot_idx, desc));
            } else {
                let slot_idx = scratch.physical_slots.len();
                scratch.physical_slots.push((desc, last));
                resource_to_slot.insert(id, (slot_idx, desc));
            }
        }

        let culled_pass_count = node_count - pass_order.len();
        Ok(CompiledGraph {
            pass_order,
            resource_to_slot,
            physical_slot_count: scratch.physical_slots.len(),
            culled_pass_count,
        })
    }

    pub fn live_nodes<'a>(&'a self, compiled: &'a CompiledGraph) -> impl Iterator<Item = GraphNodeInfo<'a>> + 'a {
        compiled.pass_order.iter().enumerate().map(|(step, &index)| self.node_info(compiled, index, step))
    }

    /// Names of compiled-out nodes, without materializing a graph inspection.
    pub fn culled_node_names<'a>(&'a self, compiled: &'a CompiledGraph) -> impl Iterator<Item = &'a str> + 'a {
        self.passes
            .iter()
            .enumerate()
            .filter(|(index, _)| !compiled.pass_order.contains(index))
            .map(|(_, pass)| pass.node.name())
    }

    fn node_info<'a>(&'a self, compiled: &'a CompiledGraph, index: usize, step: usize) -> GraphNodeInfo<'a> {
        let pass = &self.passes[index];
        GraphNodeInfo {
            node_id: GraphNodeId(index as u32), exec_step: step as u32, name: pass.node.name(),
            reads: &pass.reads, writes: &pass.writes, resources: &self.resources, compiled,
        }
    }

    /// Execute the live graph with caller-owned node data and an optional early stop.
    pub fn execute_with_context<'a>(
        &self,
        compiled: &CompiledGraph,
        gpu: &GpuDevice,
        pool: &'a mut TransientTexturePool,
        encoder: &mut wgpu::CommandEncoder,
        external_views: &HashMap<GraphResourceId, &'a wgpu::TextureView>,
        data: &mut D,
    ) {
        me_base::profile_function!();
        // Ensure all physical transient slots exist before borrowing views.
        let mut slot_descs = std::mem::take(&mut pool.slot_descs_scratch);
        slot_descs.clear();
        slot_descs.resize(compiled.physical_slot_count, None);
        for &(slot, desc) in compiled.resource_to_slot.values() {
            slot_descs[slot] = Some(desc);
        }
        for (slot, desc) in slot_descs.iter().copied().enumerate() {
            if let Some(d) = desc {
                pool.ensure_slot(gpu, slot, d);
            }
        }
        slot_descs.clear();
        pool.slot_descs_scratch = slot_descs;

        let max_res = self
            .resources
            .len()
            .max(external_views.keys().map(|id| id.0 as usize + 1).max().unwrap_or(0));
        let mut views = std::mem::take(&mut pool.views_scratch);
        views.clear();
        views.resize(max_res, None);
        for (&id, &v) in external_views {
            views[id.0 as usize] = Some(v.clone());
        }
        for (&id, &(slot, _)) in &compiled.resource_to_slot {
            let idx = id.0 as usize;
            if idx >= views.len() {
                views.resize(idx + 1, None);
            }
            views[idx] = Some(pool.view(slot).clone());
        }
        let guard = ViewsGuard {
            target: &mut pool.views_scratch,
            buf: views,
        };

        for (step, &pass_idx) in compiled.pass_order.iter().enumerate() {
            let pass = &self.passes[pass_idx];
            me_base::profile_scope!("render_graph_pass", pass.node.name());
            let mut ctx = RenderPassContext {
                gpu,
                encoder,
                data,
                node: self.node_info(compiled, pass_idx, step),
                views: &guard.buf,
                stopped: false,
            };
            pass.node.execute(&mut ctx);
            if ctx.stopped {
                break;
            }
        }
    }
}

struct ViewsGuard<'a> {
    target: &'a mut Vec<Option<wgpu::TextureView>>,
    buf: Vec<Option<wgpu::TextureView>>,
}

impl Drop for ViewsGuard<'_> {
    fn drop(&mut self) {
        // Release external swapchain view handles immediately while retaining allocation capacity.
        self.buf.clear();
        *self.target = std::mem::take(&mut self.buf);
    }
}

fn other_writers<T: Copy + PartialEq>(writers: &[T], reader: T) -> impl Iterator<Item = T> + '_ {
    writers.iter().copied().filter(move |&writer| writer != reader)
}

#[cfg(test)]
#[path = "graph_tests.rs"]
mod tests;
