//! Supply the actual layout inputs to a retained Taffy solver across workspace builds.
//! UiTree still owns its nodes and published rectangles, so older frames remain usable.

use super::{LayoutStyle, SolverNode, UiNode, UiNodeId, UiRect, sync_rects};
use me_base::FlatSlotPool;
use std::{cell::RefCell, collections::VecDeque};
use taffy::prelude::*;

#[cfg(test)]
mod tests;

const MAX_SOLVERS: usize = 8;
const MAX_NODES: usize = 16384;

const EDGE_HASH_SEED: u64 = 0xcbf29ce484222325;
const EDGE_HASH_MUL: u64 = 0x517cc1b727220a95;

#[inline]
fn mix_edge(hash: u64, parent: usize, child: usize) -> u64 {
    let h = (hash.rotate_left(5) ^ (parent as u64)).wrapping_mul(EDGE_HASH_MUL);
    (h.rotate_left(5) ^ (child as u64)).wrapping_mul(EDGE_HASH_MUL)
}

fn hash_edges(edges: &[(usize, usize)]) -> u64 {
    edges.iter().fold(EDGE_HASH_SEED, |h, &(p, c)| mix_edge(h, p, c))
}

pub(super) struct Inputs {
    styles: Vec<LayoutStyle>,
    edges: Vec<(usize, usize)>,
    edges_hash: std::cell::Cell<Option<u64>>,
}

impl Default for Inputs {
    fn default() -> Self {
        Self { styles: Vec::new(), edges: Vec::new(), edges_hash: std::cell::Cell::new(Some(EDGE_HASH_SEED)) }
    }
}

impl Inputs {
    pub(super) fn spawn(&mut self, style: LayoutStyle) -> usize {
        let index = self.styles.len();
        self.styles.push(style);
        index
    }

    pub(super) fn add_child(&mut self, parent: usize, child: usize) {
        self.edges.push((parent, child));
        if let Some(hash) = self.edges_hash.get_mut() {
            *hash = mix_edge(*hash, parent, child);
        }
    }

    /// Bulk-append a precomputed subtree's layout styles and relative edges.
    pub(super) fn splice_precomputed(
        &mut self,
        styles: &[LayoutStyle],
        relative_edges: &[(usize, usize)],
    ) -> usize {
        let base = self.styles.len();
        self.styles.extend_from_slice(styles);
        self.edges.reserve(relative_edges.len());
        if let Some(hash) = self.edges_hash.get_mut() {
            let mut h = *hash;
            for &(p, c) in relative_edges {
                let ep = base + p;
                let ec = base + c;
                self.edges.push((ep, ec));
                h = mix_edge(h, ep, ec);
            }
            *hash = h;
        } else {
            for &(p, c) in relative_edges {
                self.edges.push((base + p, base + c));
            }
        }
        base
    }

    fn edges_hash(&self) -> u64 {
        if let Some(hash) = self.edges_hash.get() {
            return hash;
        }
        let hash = hash_edges(&self.edges);
        self.edges_hash.set(Some(hash));
        hash
    }

    // The caller provides a permutation of existing children. Replace only those
    // slots so intervening edges for other parents keep their original positions.
    pub(super) fn reorder_children(
        &mut self,
        parent: usize,
        children: impl ExactSizeIterator<Item = usize>,
    ) -> bool {
        if self.edges.iter().filter(|edge| edge.0 == parent).count() != children.len() {
            return false;
        }
        let edges = self.edges.iter_mut().filter(|edge| edge.0 == parent);
        for (edge, child) in edges.zip(children) {
            edge.1 = child;
        }
        self.edges_hash.set(None);
        true
    }

    pub(super) fn remove_last_children(&mut self, parent: usize, mut count: usize) {
        if count == 0 {
            return;
        }
        // O(K) fast path when the removed children sit at the tail of the edge list.
        while count > 0 && self.edges.last().is_some_and(|&(owner, _)| owner == parent) {
            self.edges.pop();
            count -= 1;
        }
        if count > 0 {
            // Single-pass O(E) compaction when other parents' edges are interleaved.
            let total = self.edges.iter().filter(|&&(owner, _)| owner == parent).count();
            let keep = total.checked_sub(count).expect("recorded child edge");
            let mut seen = 0usize;
            self.edges.retain(|&(owner, _)| {
                if owner != parent {
                    return true;
                }
                let keep_edge = seen < keep;
                seen += 1;
                keep_edge
            });
        }
        self.edges_hash.set(None);
    }

    pub(super) fn set_style(&mut self, slot: usize, style: LayoutStyle) {
        self.styles[slot] = style;
    }

    pub(super) fn compute(
        &self,
        root: UiNodeId,
        viewport: [f32; 2],
        nodes: &mut FlatSlotPool<UiNode>,
        stack: &mut Vec<(UiNodeId, f32, f32)>,
    ) {
        let Some(SolverNode::Recorded(root_slot)) = nodes.get(root).map(|node| node.solver) else {
            return;
        };
        SOLVERS.with_borrow_mut(|solvers| {
            solvers.solve(self, root_slot, viewport, |solver| {
                sync_rects(nodes, root, stack, |node| {
                    let SolverNode::Recorded(slot) = node else {
                        return None;
                    };
                    solver.rect(slot)
                });
            });
        });
    }
}

thread_local! {
    static SOLVERS: RefCell<Solvers> = RefCell::new(Solvers::default());
}

#[derive(Default)]
struct Solvers {
    recent: VecDeque<Solver>,
    #[cfg(test)]
    reused: usize,
    #[cfg(test)]
    solved: usize,
}

impl Solvers {
    fn solve(
        &mut self,
        inputs: &Inputs,
        root: usize,
        viewport: [f32; 2],
        write: impl FnOnce(&Solver),
    ) {
        if inputs.styles.len() > MAX_NODES || inputs.edges.len() >= MAX_NODES {
            // Build exceptional trees without retaining their allocation or evicting
            // the normal workspace's solvers.
            let mut solver = Solver::new(inputs, root);
            solver.compute(inputs, viewport);
            write(&solver);
            return;
        }
        // Check the precomputed structural hash before comparing the edge slice.
        // Exact comparison (including child order) still guarantees zero aliasing.
        let edges_hash = inputs.edges_hash();
        let matching = self.recent.iter().position(|solver| {
            solver.root == root
                && solver.ids.len() == inputs.styles.len()
                && solver.edges_hash == edges_hash
                && solver.edges == inputs.edges
        });
        let mut solver = if let Some(index) = matching {
            #[cfg(test)]
            {
                self.reused += 1;
            }
            self.recent.remove(index).unwrap()
        } else {
            if self.recent.len() >= MAX_SOLVERS {
                self.recent.pop_back();
            }
            Solver::new(inputs, root)
        };
        let solved = solver.compute(inputs, viewport);
        #[cfg(test)]
        {
            self.solved += usize::from(solved);
        }
        #[cfg(not(test))]
        let _ = solved;
        write(&solver);
        self.recent.push_front(solver);
    }
}

struct Solver {
    tree: TaffyTree<()>,
    ids: Vec<NodeId>,
    root: usize,
    edges_hash: u64,
    edges: Vec<(usize, usize)>,
    styles: Vec<LayoutStyle>,
    viewport: Option<[u32; 2]>,
}

impl Solver {
    fn new(inputs: &Inputs, root: usize) -> Self {
        let mut tree = TaffyTree::with_capacity(inputs.styles.len());
        let ids: Vec<_> = inputs
            .styles
            .iter()
            .map(|style| tree.new_leaf(style.taffy()).expect("taffy new_leaf"))
            .collect();
        for &(parent, child) in &inputs.edges {
            let _ = tree.add_child(ids[parent], ids[child]);
        }
        Self {
            tree,
            ids,
            root,
            edges_hash: inputs.edges_hash(),
            edges: inputs.edges.clone(),
            styles: inputs.styles.clone(),
            viewport: None,
        }
    }

    fn compute(&mut self, inputs: &Inputs, viewport: [f32; 2]) -> bool {
        let bits = viewport.map(f32::to_bits);
        let mut changed = self.viewport != Some(bits);
        for (index, (previous, current)) in self.styles.iter_mut().zip(&inputs.styles).enumerate() {
            if *previous == *current {
                continue;
            }
            let _ = self.tree.set_style(self.ids[index], current.taffy());
            *previous = *current;
            changed = true;
        }
        if changed {
            let available = Size {
                width: AvailableSpace::Definite(viewport[0]),
                height: AvailableSpace::Definite(viewport[1]),
            };
            self.viewport = self
                .tree
                .compute_layout(self.ids[self.root], available)
                .ok()
                .map(|()| bits);
        }
        changed
    }

    fn rect(&self, slot: usize) -> Option<UiRect> {
        let layout = self.tree.layout(*self.ids.get(slot)?).ok()?;
        Some(UiRect {
            x: layout.location.x,
            y: layout.location.y,
            width: layout.size.width,
            height: layout.size.height,
        })
    }
}
