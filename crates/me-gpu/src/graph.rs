//! Real executable DAG `RenderGraph`:
//! - Cycle detection + topological sort
//! - Dead-pass culling (prunes passes unreachable from terminal outputs)
//! - Transient RenderTarget lifetime analysis & physical slot memory aliasing
//! - Direct execution into `wgpu::CommandEncoder` (NEVER a decorative stub!)

use crate::GpuDevice;
use std::collections::{HashMap, HashSet, VecDeque};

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
pub struct RenderPassContext<'a> {
    pub gpu: &'a GpuDevice,
    pub encoder: &'a mut wgpu::CommandEncoder,
    views: &'a HashMap<GraphResourceId, &'a wgpu::TextureView>,
}

impl<'a> RenderPassContext<'a> {
    #[inline]
    pub fn view(&self, id: GraphResourceId) -> Option<&'a wgpu::TextureView> {
        self.views.get(&id).copied()
    }
}

pub trait RenderNode: Send + Sync {
    fn name(&self) -> &str;
    fn execute(&self, ctx: &mut RenderPassContext<'_>);
}

struct PassEntry {
    node: Box<dyn RenderNode>,
    reads: Vec<GraphResourceId>,
    writes: Vec<GraphResourceId>,
}

struct ResourceEntry {
    desc: ResourceDesc,
    external: bool,
}

/// Physical transient RenderTarget cache indexed by aliased slot ID.
#[derive(Default)]
pub struct TransientTexturePool {
    slots: Vec<(ResourceDesc, wgpu::Texture, wgpu::TextureView)>,
}

impl TransientTexturePool {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn ensure_slot(&mut self, gpu: &GpuDevice, slot_idx: usize, desc: ResourceDesc) {
        if let Some((existing, _, _)) = self.slots.get(slot_idx)
            && *existing == desc
        {
            return;
        }
        let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-gpu-transient-rt"),
            size: wgpu::Extent3d {
                width: desc.width.max(1),
                height: desc.height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: desc.sample_count.max(1),
            dimension: wgpu::TextureDimension::D2,
            format: desc.format,
            usage: desc.usage,
            view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        if slot_idx < self.slots.len() {
            self.slots[slot_idx] = (desc, tex, view);
        } else {
            assert_eq!(slot_idx, self.slots.len());
            self.slots.push((desc, tex, view));
        }
    }

    pub fn view(&self, slot_idx: usize) -> &wgpu::TextureView {
        &self.slots[slot_idx].2
    }

    pub fn physical_slot_count(&self) -> usize {
        self.slots.len()
    }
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

#[derive(Default)]
pub struct RenderGraph {
    resources: Vec<ResourceEntry>,
    passes: Vec<PassEntry>,
    outputs: Vec<GraphResourceId>,
}

impl RenderGraph {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.resources.clear();
        self.passes.clear();
        self.outputs.clear();
    }

    pub fn create_transient(&mut self, desc: ResourceDesc) -> GraphResourceId {
        let id = GraphResourceId(self.resources.len() as u32);
        self.resources.push(ResourceEntry {
            desc,
            external: false,
        });
        id
    }

    pub fn import_external(&mut self, desc: ResourceDesc) -> GraphResourceId {
        let id = GraphResourceId(self.resources.len() as u32);
        self.resources.push(ResourceEntry {
            desc,
            external: true,
        });
        id
    }

    pub fn mark_output(&mut self, id: GraphResourceId) {
        if !self.outputs.contains(&id) {
            self.outputs.push(id);
        }
    }

    pub fn add_pass(&mut self, node: Box<dyn RenderNode>, accesses: &[PassAccess]) -> usize {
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

    /// Compile DAG: validate, cull dead passes, topologically sort, and alias transient RTs.
    pub fn compile(&self) -> Result<CompiledGraph, GraphError> {
        if self.outputs.is_empty() {
            return Err(GraphError::NoOutput);
        }
        let res_count = self.resources.len() as u32;
        for &o in &self.outputs {
            if o.0 >= res_count {
                return Err(GraphError::UnknownResource(o));
            }
        }

        // Map each resource to the list of passes that write to it (last writer defines producer).
        let mut writers: HashMap<GraphResourceId, Vec<usize>> = HashMap::new();
        for (p_idx, pass) in self.passes.iter().enumerate() {
            for &r in pass.reads.iter().chain(pass.writes.iter()) {
                if r.0 >= res_count {
                    return Err(GraphError::UnknownResource(r));
                }
            }
            for &w in &pass.writes {
                writers.entry(w).or_default().push(p_idx);
            }
        }

        // Backward reachability from `outputs` to cull dead passes.
        let mut live_passes = HashSet::new();
        let mut work = VecDeque::new();
        for &out in &self.outputs {
            if let Some(ws) = writers.get(&out) {
                for &p in ws {
                    if live_passes.insert(p) {
                        work.push_back(p);
                    }
                }
            }
        }
        while let Some(p) = work.pop_front() {
            for &r in &self.passes[p].reads {
                if let Some(ws) = writers.get(&r) {
                    for &producer in ws {
                        if producer != p && live_passes.insert(producer) {
                            work.push_back(producer);
                        }
                    }
                }
            }
        }

        // Build adjacency list & in-degree among live passes.
        let mut adj: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut indegree: HashMap<usize, usize> = HashMap::new();
        for &p in &live_passes {
            indegree.insert(p, 0);
            adj.insert(p, Vec::new());
        }
        for &p in &live_passes {
            let mut deps = HashSet::new();
            for &r in &self.passes[p].reads {
                if let Some(ws) = writers.get(&r) {
                    for &prod in ws {
                        if prod != p && live_passes.contains(&prod) && deps.insert(prod) {
                            adj.get_mut(&prod).unwrap().push(p);
                            *indegree.get_mut(&p).unwrap() += 1;
                        }
                    }
                }
            }
        }
        // Preserve multi-writer order on same resource.
        for ws in writers.values() {
            let live_ws: Vec<usize> = ws.iter().copied().filter(|p| live_passes.contains(p)).collect();
            for pair in live_ws.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                if !adj[&a].contains(&b) {
                    adj.get_mut(&a).unwrap().push(b);
                    *indegree.get_mut(&b).unwrap() += 1;
                }
            }
        }

        let mut ready: Vec<usize> = indegree
            .iter()
            .filter_map(|(&p, &deg)| (deg == 0).then_some(p))
            .collect();
        ready.sort_unstable();
        let mut queue: VecDeque<usize> = ready.into_iter().collect();
        let mut pass_order = Vec::with_capacity(live_passes.len());

        while let Some(u) = queue.pop_front() {
            pass_order.push(u);
            for &v in &adj[&u] {
                let deg = indegree.get_mut(&v).unwrap();
                *deg -= 1;
                if *deg == 0 {
                    queue.push_back(v);
                }
            }
        }

        if pass_order.len() != live_passes.len() {
            let stuck = indegree
                .iter()
                .find_map(|(&p, &deg)| (deg > 0).then(|| self.passes[p].node.name().to_owned()))
                .unwrap_or_else(|| "unknown".into());
            return Err(GraphError::Cycle(stuck));
        }

        // Compute transient resource lifetimes [first_step, last_step] & greedy memory aliasing.
        let mut lifetimes: HashMap<GraphResourceId, (usize, usize)> = HashMap::new();
        for (step, &p_idx) in pass_order.iter().enumerate() {
            let pass = &self.passes[p_idx];
            for &res in pass.reads.iter().chain(pass.writes.iter()) {
                if self.resources[res.0 as usize].external {
                    continue;
                }
                lifetimes
                    .entry(res)
                    .and_modify(|(first, last)| {
                        *first = (*first).min(step);
                        *last = (*last).max(step);
                    })
                    .or_insert((step, step));
            }
        }

        let mut sorted_res: Vec<(GraphResourceId, usize, usize)> = lifetimes
            .into_iter()
            .map(|(id, (f, l))| (id, f, l))
            .collect();
        sorted_res.sort_by_key(|&(id, first, _)| (first, id.0));

        // Each physical slot tracks (desc, last_used_step).
        let mut physical_slots: Vec<(ResourceDesc, usize)> = Vec::new();
        let mut resource_to_slot = HashMap::new();

        for (id, first, last) in sorted_res {
            let desc = self.resources[id.0 as usize].desc;
            let reused = physical_slots
                .iter_mut()
                .enumerate()
                .find(|(_, (s_desc, s_last))| *s_desc == desc && *s_last < first);
            if let Some((slot_idx, (_, s_last))) = reused {
                *s_last = last;
                resource_to_slot.insert(id, (slot_idx, desc));
            } else {
                let slot_idx = physical_slots.len();
                physical_slots.push((desc, last));
                resource_to_slot.insert(id, (slot_idx, desc));
            }
        }

        let culled_pass_count = self.passes.len() - pass_order.len();
        Ok(CompiledGraph {
            pass_order,
            resource_to_slot,
            physical_slot_count: physical_slots.len(),
            culled_pass_count,
        })
    }

    /// Execute the compiled DAG directly into `encoder`, resolving external & aliased transient views.
    pub fn execute<'a>(
        &self,
        compiled: &CompiledGraph,
        gpu: &GpuDevice,
        pool: &'a mut TransientTexturePool,
        encoder: &mut wgpu::CommandEncoder,
        external_views: &HashMap<GraphResourceId, &'a wgpu::TextureView>,
    ) {
        me_base::profile_function!();
        // Ensure all physical transient slots exist before borrowing immutable views.
        let mut slot_descs: Vec<Option<ResourceDesc>> = vec![None; compiled.physical_slot_count];
        for &(slot, desc) in compiled.resource_to_slot.values() {
            slot_descs[slot] = Some(desc);
        }
        for (slot, desc) in slot_descs.into_iter().enumerate() {
            if let Some(d) = desc {
                pool.ensure_slot(gpu, slot, d);
            }
        }

        let mut all_views: HashMap<GraphResourceId, &wgpu::TextureView> =
            HashMap::with_capacity(external_views.len() + compiled.resource_to_slot.len());
        for (&id, &v) in external_views {
            all_views.insert(id, v);
        }
        for (&id, &(slot, _)) in &compiled.resource_to_slot {
            all_views.insert(id, pool.view(slot));
        }

        for &pass_idx in &compiled.pass_order {
            let pass = &self.passes[pass_idx];
            me_base::profile_scope!("render_graph_pass", pass.node.name());
            let mut ctx = RenderPassContext {
                gpu,
                encoder,
                views: &all_views,
            };
            pass.node.execute(&mut ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    struct LogPass {
        name: &'static str,
        log: Arc<Mutex<Vec<&'static str>>>,
    }
    impl RenderNode for LogPass {
        fn name(&self) -> &str {
            self.name
        }
        fn execute(&self, _ctx: &mut RenderPassContext<'_>) {
            self.log.lock().unwrap().push(self.name);
        }
    }

    #[test]
    fn render_graph_culls_dead_passes_and_aliases_transient_rts() {
        let mut g = RenderGraph::new();
        let desc = ResourceDesc {
            width: 1280,
            height: 720,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            sample_count: 1,
        };
        let a = g.create_transient(desc);
        let b = g.create_transient(desc);
        let c = g.create_transient(desc);
        let dead = g.create_transient(desc);
        let swap = g.import_external(ResourceDesc {
            format: wgpu::TextureFormat::Bgra8UnormSrgb,
            ..desc
        });

        let log = Arc::new(Mutex::new(Vec::new()));
        g.add_pass(Box::new(LogPass { name: "p_a", log: Arc::clone(&log) }), &[PassAccess::Write(a)]);
        g.add_pass(Box::new(LogPass { name: "p_dead", log: Arc::clone(&log) }), &[PassAccess::Write(dead)]);
        g.add_pass(Box::new(LogPass { name: "p_b", log: Arc::clone(&log) }), &[PassAccess::Read(a), PassAccess::Write(b)]);
        g.add_pass(Box::new(LogPass { name: "p_c", log: Arc::clone(&log) }), &[PassAccess::Read(b), PassAccess::Write(c)]);
        g.add_pass(Box::new(LogPass { name: "p_out", log: Arc::clone(&log) }), &[PassAccess::Read(c), PassAccess::Write(swap)]);
        g.mark_output(swap);

        let compiled = g.compile().expect("valid DAG");
        assert_eq!(compiled.culled_pass_count, 1);
        assert_eq!(compiled.pass_order.len(), 4);
        // `a` dies at step 1 (`p_b`), `c` starts at step 2 (`p_c`) => `c` aliases `a`'s physical RT slot!
        assert_eq!(compiled.physical_slot_count, 2);
    }
}
