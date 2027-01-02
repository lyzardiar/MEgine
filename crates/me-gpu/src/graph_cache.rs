//! Reusable flat-`Vec` compile scratch buffers, deterministic topology hashing,
//! and zero-allocation `CompiledGraphCache` with exact collision-proof verification.

use super::{CompiledGraph, GraphError, GraphResourceId, RenderGraph, ResourceDesc};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};
use std::hash::{Hash, Hasher};

/// Reusable flat scratch buffers for `RenderGraph::compile_with_scratch`.
#[derive(Default)]
pub struct GraphCompileScratch {
    pub(super) writers: Vec<Vec<usize>>,
    pub(super) live: Vec<bool>,
    pub(super) work: VecDeque<usize>,
    pub(super) adj: Vec<Vec<usize>>,
    pub(super) indegree: Vec<usize>,
    pub(super) last_reader: Vec<usize>,
    pub(super) ready: BinaryHeap<Reverse<usize>>,
    pub(super) lifetimes: Vec<(usize, usize)>,
    pub(super) sorted_res: Vec<(GraphResourceId, usize, usize)>,
    pub(super) physical_slots: Vec<(ResourceDesc, usize)>,
}

/// Deterministic FNV-1a 64-bit hasher for `RenderGraph::topology_hash`.
struct TopologyHasher(u64);

impl TopologyHasher {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    #[inline]
    fn new() -> Self {
        Self(Self::OFFSET_BASIS)
    }

    #[inline]
    fn write_u64_val(&mut self, v: u64) {
        self.write(&v.to_le_bytes());
    }
}

impl Hasher for TopologyHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(Self::PRIME);
        }
        self.0 = h;
    }
}

impl<D> RenderGraph<D> {
    /// Deterministic hash over resource descriptors, external flags, declared outputs,
    /// pass names, read sets, and write sets.
    pub fn topology_hash(&self) -> u64 {
        let mut hasher = TopologyHasher::new();
        hasher.write_u64_val(self.resources.len() as u64);
        for res in &self.resources {
            res.desc.hash(&mut hasher);
            hasher.write(&[u8::from(res.external)]);
        }
        hasher.write_u64_val(self.outputs.len() as u64);
        for &out in &self.outputs {
            hasher.write_u64_val(u64::from(out.0));
        }
        hasher.write_u64_val(self.passes.len() as u64);
        for pass in &self.passes {
            let name = pass.node.name().as_bytes();
            hasher.write_u64_val(name.len() as u64);
            hasher.write(name);
            hasher.write_u64_val(pass.reads.len() as u64);
            for &r in &pass.reads {
                hasher.write_u64_val(u64::from(r.0));
            }
            hasher.write_u64_val(pass.writes.len() as u64);
            for &w in &pass.writes {
                hasher.write_u64_val(u64::from(w.0));
            }
        }
        hasher.finish()
    }
}

#[derive(Default)]
struct TopologyPassSnapshot {
    name: String,
    reads: Vec<GraphResourceId>,
    writes: Vec<GraphResourceId>,
}

#[derive(Default)]
struct TopologySnapshot {
    resources: Vec<(ResourceDesc, bool)>,
    outputs: Vec<GraphResourceId>,
    passes: Vec<TopologyPassSnapshot>,
}

impl TopologySnapshot {
    fn matches<D>(&self, graph: &RenderGraph<D>) -> bool {
        if self.resources.len() != graph.resources.len()
            || self.outputs.as_slice() != graph.outputs.as_slice()
            || self.passes.len() != graph.passes.len()
        {
            return false;
        }
        for (&(desc, external), entry) in self.resources.iter().zip(&graph.resources) {
            if desc != entry.desc || external != entry.external {
                return false;
            }
        }
        for (snap, pass) in self.passes.iter().zip(&graph.passes) {
            if snap.name != pass.node.name()
                || snap.reads.as_slice() != pass.reads.as_slice()
                || snap.writes.as_slice() != pass.writes.as_slice()
            {
                return false;
            }
        }
        true
    }

    fn capture<D>(&mut self, graph: &RenderGraph<D>) {
        self.resources.clear();
        self.resources
            .extend(graph.resources.iter().map(|r| (r.desc, r.external)));
        self.outputs.clear();
        self.outputs.extend_from_slice(&graph.outputs);
        self.passes.resize_with(graph.passes.len(), TopologyPassSnapshot::default);
        for (snap, pass) in self.passes.iter_mut().zip(&graph.passes) {
            snap.name.clear();
            snap.name.push_str(pass.node.name());
            snap.reads.clear();
            snap.reads.extend_from_slice(&pass.reads);
            snap.writes.clear();
            snap.writes.extend_from_slice(&pass.writes);
        }
    }

    fn clear(&mut self) {
        self.resources.clear();
        self.outputs.clear();
        self.passes.clear();
    }
}

/// Caches the most recent `CompiledGraph` and reuses it in `O(N_passes)` with zero
/// allocations whenever both `topology_hash` and the exact topology snapshot match.
#[derive(Default)]
pub struct CompiledGraphCache {
    hash: u64,
    snapshot: TopologySnapshot,
    compiled: Option<CompiledGraph>,
    scratch: GraphCompileScratch,
    compile_count: u64,
}

impl CompiledGraphCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Clears the cached schedule while retaining internal scratch and snapshot capacities.
    pub fn clear(&mut self) {
        self.hash = 0;
        self.snapshot.clear();
        self.compiled = None;
    }

    #[inline]
    pub fn cached_hash(&self) -> Option<u64> {
        self.compiled.is_some().then_some(self.hash)
    }

    #[inline]
    pub fn compiled(&self) -> Option<&CompiledGraph> {
        self.compiled.as_ref()
    }

    /// Total number of full compilations performed by this cache (for diagnostics and tests).
    #[inline]
    pub fn compile_count(&self) -> u64 {
        self.compile_count
    }

    /// Returns the cached `CompiledGraph` on exact topology match, or recompiles in place.
    pub fn compile_or_reuse<D>(&mut self, graph: &RenderGraph<D>) -> Result<&CompiledGraph, GraphError> {
        if self.compiled.is_some() && self.snapshot.matches(graph) {
            return Ok(self.compiled.as_ref().expect("checked Some"));
        }
        match graph.compile_with_scratch(&mut self.scratch) {
            Ok(compiled) => {
                self.snapshot.capture(graph);
                self.hash = graph.topology_hash();
                self.compile_count += 1;
                self.compiled = Some(compiled);
                Ok(self.compiled.as_ref().expect("just assigned Some"))
            }
            Err(err) => {
                self.clear();
                Err(err)
            }
        }
    }
}
