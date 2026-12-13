//! Supply the actual layout inputs to a retained Taffy solver across workspace builds.
//! UiTree still owns its nodes and published rectangles, so older frames remain usable.

use super::{LayoutStyle, SolverNode, UiNode, UiNodeId, UiRect, sync_rects};
use me_base::FlatSlotPool;
use std::{cell::RefCell, collections::VecDeque};
use taffy::prelude::*;

#[cfg(test)]
mod tests;

const MAX_SOLVERS: usize = 3;
const MAX_NODES: usize = 4096;

#[derive(Default)]
pub(super) struct Inputs {
    styles: Vec<LayoutStyle>,
    edges: Vec<(usize, usize)>,
}

impl Inputs {
    pub(super) fn spawn(&mut self, style: LayoutStyle) -> usize {
        let index = self.styles.len();
        self.styles.push(style);
        index
    }

    pub(super) fn add_child(&mut self, parent: usize, child: usize) {
        self.edges.push((parent, child));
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
        true
    }

    pub(super) fn remove_last_children(&mut self, parent: usize, count: usize) {
        let mut end = self.edges.len();
        for _ in 0..count {
            let index = self.edges[..end].iter().rposition(|&(owner, _)| owner == parent)
                .expect("recorded child edge");
            self.edges.remove(index);
            end = index;
        }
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
        // Exact comparison, including child order. A change in topology cannot
        // accidentally address an older node with the same name or ordinal.
        let matching = self.recent.iter().position(|solver| {
            solver.root == root
                && solver.ids.len() == inputs.styles.len()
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
