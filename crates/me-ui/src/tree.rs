//! Retained UI node tree backed by `me_base::FlatSlotPool` + `taffy` incremental Flexbox/Grid layout.

use me_base::{FlatSlotPool, FxHashMap, Handle};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use taffy::prelude::*;

mod layout_cache;
mod style;
mod subtree_cache;
#[cfg(test)]
mod tests;

pub use me_base::rect_layout::UiRect;
pub use style::{Align, FlexDir, UiPaintBand, UiStyle, WidgetKind};
use style::LayoutStyle;
pub use subtree_cache::{SnapshotNode, UiSubtreeSnapshot};

pub type UiNodeId = Handle<UiNode>;

pub struct UiNode {
    pub name: String,
    pub accessible_label: Option<String>,
    pub tooltip: Option<String>,
    pub kind: WidgetKind,
    pub style: UiStyle,
    pub parent: Option<UiNodeId>,
    pub children: Vec<UiNodeId>,
    pub computed_rect: UiRect,
    paint_bands: std::ops::Range<usize>,
    solver: SolverNode,
    pending_style_check: bool,
    pub layout_dirty: bool,
}

#[derive(Clone, Copy)]
enum SolverNode {
    Immediate(NodeId),
    Recorded(usize),
}

enum LayoutEngine {
    Immediate(TaffyTree<()>),
    Recorded(layout_cache::Inputs),
}

pub struct UiTree {
    nodes: FlatSlotPool<UiNode>,
    name_index: RefCell<FxHashMap<String, UiNodeId>>,
    name_index_dirty: Cell<bool>,
    paint_bands: Vec<UiPaintBand>,
    layout: LayoutEngine,
    sync_stack: Vec<(UiNodeId, f32, f32)>,
    pending_style_checks: Vec<(UiNodeId, LayoutStyle)>,
    slider_marks: Vec<(UiNodeId, UiNodeId, UiNodeId, f32)>,
    inline_edit_marks: Vec<(UiNodeId, f32)>,
    #[cfg(test)]
    solver_style_updates: usize,
    root: Option<UiNodeId>,
    surface_roots: Vec<UiNodeId>,
    pub scale_factor: f32,
}

impl Default for UiTree {
    fn default() -> Self {
        Self::new()
    }
}

impl UiTree {
    pub fn new() -> Self {
        Self::with_engine(LayoutEngine::Immediate(TaffyTree::new()))
    }

    /// Build a fresh visual tree with per-thread reuse of exact Taffy inputs.
    /// Intended for repeatedly rebuilt workspace roots. Set
    /// `MENGINE_UI_LAYOUT_REUSE=0` before launch to compare with a fresh solver.
    pub fn new_reusing_layout() -> Self {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *ENABLED.get_or_init(|| {
            std::env::var_os("MENGINE_UI_LAYOUT_REUSE").is_none_or(|value| value != "0")
        }) {
            Self::with_engine(LayoutEngine::Recorded(layout_cache::Inputs::default()))
        } else {
            Self::new()
        }
    }

    fn with_engine(layout: LayoutEngine) -> Self {
        Self {
            nodes: FlatSlotPool::new(),
            name_index: RefCell::new(FxHashMap::default()),
            name_index_dirty: Cell::new(false),
            paint_bands: Vec::new(),
            layout,
            sync_stack: Vec::new(),
            pending_style_checks: Vec::new(),
            slider_marks: Vec::new(),
            inline_edit_marks: Vec::new(),
            #[cfg(test)]
            solver_style_updates: 0,
            root: None,
            surface_roots: Vec::new(),
            scale_factor: 1.0,
        }
    }

    pub fn set_scale_factor(&mut self, factor: f32) {
        self.scale_factor = factor.clamp(0.5, 4.0);
    }

    pub fn root(&self) -> Option<UiNodeId> {
        self.root
    }

    pub fn set_root(&mut self, id: UiNodeId) {
        self.root = Some(id);
    }

    pub fn spawn(&mut self, name: impl Into<String>, kind: WidgetKind, style: UiStyle) -> UiNodeId {
        let layout_style = LayoutStyle::from(&style);
        let solver = match &mut self.layout {
            LayoutEngine::Immediate(taffy) => SolverNode::Immediate(
                taffy
                    .new_leaf(layout_style.taffy())
                    .expect("taffy new_leaf"),
            ),
            LayoutEngine::Recorded(inputs) => SolverNode::Recorded(inputs.spawn(layout_style)),
        };
        let name = name.into();
        let id = self.nodes.insert(UiNode {
            name: name.clone(),
            accessible_label: None,
            tooltip: None,
            kind,
            style,
            parent: None,
            children: Vec::new(),
            computed_rect: UiRect::default(),
            paint_bands: 0..0,
            solver,
            pending_style_check: false,
            layout_dirty: true,
        });
        self.name_index.get_mut().entry(name).or_insert(id);
        id
    }

    /// Paint ordered bands over the node's background and under its children.
    pub fn spawn_with_paint_bands(&mut self, name: impl Into<String>, kind: WidgetKind, style: UiStyle, bands: &[UiPaintBand]) -> UiNodeId {
        let id = self.spawn(name, kind, style);
        let start = self.paint_bands.len();
        self.paint_bands.extend_from_slice(bands);
        self.nodes.get_mut(id).unwrap().paint_bands = start..self.paint_bands.len();
        id
    }

    pub(crate) fn paint_bands(&self, node: &UiNode) -> &[UiPaintBand] {
        &self.paint_bands[node.paint_bands.clone()]
    }

    /// Permute a complete sibling list at construction time, without detaching nodes.
    /// Both the widget traversal and the solver must see the same children.
    pub fn reorder_children(&mut self, parent: UiNodeId, order: &[UiNodeId]) -> bool {
        let Some(node) = self.nodes.get(parent) else { return false };
        if node.children.as_slice() == order {
            return true;
        }
        if node.children.len() != order.len() {
            return false;
        }
        let mut remaining: HashSet<_> = node.children.iter().copied().collect();
        if !order.iter().all(|&id| {
            remaining.remove(&id) && self.nodes.get(id).is_some_and(|n| n.parent == Some(parent))
        }) {
            return false;
        }
        match (&mut self.layout, node.solver) {
            (LayoutEngine::Immediate(taffy), SolverNode::Immediate(id)) => {
                let children: Vec<_> = order.iter().map(|&child| {
                    let SolverNode::Immediate(slot) = self.nodes.get(child).unwrap().solver else {
                        unreachable!("a UI tree owns one layout engine")
                    };
                    slot
                }).collect();
                if taffy.set_children(id, &children).is_err() {
                    return false;
                }
            }
            (LayoutEngine::Recorded(inputs), SolverNode::Recorded(id)) => {
                if !inputs.reorder_children(id, order.iter().map(|&child| {
                    let SolverNode::Recorded(slot) = self.nodes.get(child).unwrap().solver else {
                        unreachable!("a UI tree owns one layout engine")
                    };
                    slot
                })) {
                    return false;
                }
            }
            _ => unreachable!("a UI tree owns one layout engine"),
        }
        let node = self.nodes.get_mut(parent).unwrap();
        node.children.copy_from_slice(order);
        node.layout_dirty = true;
        true
    }

    /// Retain only the specified children of `parent` in the given order.
    /// Both widget traversal and layout solver edges (`Immediate` and `Recorded`),
    /// `parent = None` links, `slider_marks`, and `inline_edit_marks` stay synchronized.
    pub fn retain_children(&mut self, parent: UiNodeId, kept: &[UiNodeId]) -> bool {
        let Some(node) = self.nodes.get(parent) else { return false };
        if kept.len() > node.children.len() {
            return false;
        }
        if node.children.as_slice() == kept {
            return true;
        }
        let existing: HashSet<UiNodeId> = node.children.iter().copied().collect();
        let mut kept_set = HashSet::with_capacity(kept.len());
        for &id in kept {
            if !existing.contains(&id)
                || !kept_set.insert(id)
                || !self.nodes.get(id).is_some_and(|n| n.parent == Some(parent))
            {
                return false;
            }
        }
        let mut perm = Vec::with_capacity(node.children.len());
        perm.extend_from_slice(kept);
        for &id in &node.children {
            if !kept_set.contains(&id) {
                perm.push(id);
            }
        }
        if !self.reorder_children(parent, &perm) {
            return false;
        }
        self.truncate_children(parent, kept.len());
        true
    }

    /// At construction time, detach any children after the specified prefix.
    /// Detached subtrees keep their handles and are outside the parent's layout.
    pub fn truncate_children(&mut self, parent: UiNodeId, keep: usize) {
        let Some(node) = self.nodes.get(parent) else { return; };
        let total = node.children.len();
        if total <= keep { return; }
        match (&mut self.layout, node.solver) {
            (LayoutEngine::Immediate(taffy), SolverNode::Immediate(id)) => {
                taffy.remove_children_range(id, keep..).expect("valid child range");
            }
            (LayoutEngine::Recorded(inputs), SolverNode::Recorded(id)) => {
                inputs.remove_last_children(id, total - keep);
            }
            _ => unreachable!("a UI tree owns one layout engine"),
        }
        let detached: Vec<UiNodeId> = self.nodes.get(parent).unwrap().children[keep..total].to_vec();
        for &child in &detached {
            self.nodes.get_mut(child).unwrap().parent = None;
        }
        let node = self.nodes.get_mut(parent).unwrap();
        node.children.truncate(keep);
        node.layout_dirty = true;

        if !self.slider_marks.is_empty() || !self.inline_edit_marks.is_empty() {
            let mut removed = HashSet::with_capacity(detached.len());
            let mut stack = detached;
            while let Some(id) = stack.pop() {
                if removed.insert(id)
                    && let Some(n) = self.nodes.get(id)
                {
                    stack.extend_from_slice(&n.children);
                }
            }
            self.slider_marks.retain(|&(rail, fill, thumb, _)| {
                !removed.contains(&rail) && !removed.contains(&fill) && !removed.contains(&thumb)
            });
            self.inline_edit_marks.retain(|&(view, _)| !removed.contains(&view));
        }
    }

    pub fn add_child(&mut self, parent: UiNodeId, child: UiNodeId) {
        let Some(p_taffy) = self.nodes.get(parent).map(|n| n.solver) else {
            return;
        };
        let Some(c_taffy) = self.nodes.get(child).map(|n| n.solver) else {
            return;
        };
        if let Some(p) = self.nodes.get_mut(parent) {
            p.children.push(child);
            p.layout_dirty = true;
        }
        if let Some(c) = self.nodes.get_mut(child) {
            c.parent = Some(parent);
        }
        match (&mut self.layout, p_taffy, c_taffy) {
            (
                LayoutEngine::Immediate(taffy),
                SolverNode::Immediate(parent),
                SolverNode::Immediate(child),
            ) => {
                let _ = taffy.add_child(parent, child);
            }
            (
                LayoutEngine::Recorded(inputs),
                SolverNode::Recorded(parent),
                SolverNode::Recorded(child),
            ) => {
                inputs.add_child(parent, child);
            }
            _ => unreachable!("a UI tree owns one layout engine"),
        }
    }

    pub fn get(&self, id: UiNodeId) -> Option<&UiNode> {
        self.nodes.get(id)
    }

    pub fn map_colors(&mut self, mut map: impl FnMut([f32; 4]) -> [f32; 4]) {
        for (_, node) in self.nodes.iter_mut() {
            node.style.fill_color = map(node.style.fill_color);
            node.style.border_color = map(node.style.border_color);
            node.style.text_color = map(node.style.text_color);
            if let Some(end) = &mut node.style.gradient_end_color {
                *end = map(*end);
            }
        }
    }

    /// Mutable access may change layout fields or the node name. Queue each borrowed node once;
    /// paint-only changes are discarded by the exact layout comparison before solving.
    pub fn get_mut(&mut self, id: UiNodeId) -> Option<&mut UiNode> {
        let node = self.nodes.get_mut(id)?;
        self.name_index_dirty.set(true);
        if !node.pending_style_check {
            node.pending_style_check = true;
            self.pending_style_checks.push((id, LayoutStyle::from(&node.style)));
        }
        Some(node)
    }

    /// Mutable access strictly to `UiStyle` without marking `name_index` dirty.
    pub fn get_mut_style(&mut self, id: UiNodeId) -> Option<&mut UiStyle> {
        let node = self.nodes.get_mut(id)?;
        if !node.pending_style_check {
            node.pending_style_check = true;
            self.pending_style_checks.push((id, LayoutStyle::from(&node.style)));
        }
        Some(&mut node.style)
    }

    pub fn set_style(&mut self, id: UiNodeId, style: UiStyle) {
        if let Some(node) = self.nodes.get_mut(id) {
            let before = LayoutStyle::from(&node.style);
            let after = LayoutStyle::from(&style);
            node.style = style;
            node.layout_dirty = true;
            // A pending borrow already captured the solver's input. Defer to the
            // same comparison so interleaved setter/borrow calls coalesce.
            if !node.pending_style_check && before != after {
                update_solver_style(&mut self.layout, node.solver, after);
                #[cfg(test)]
                { self.solver_style_updates += 1; }
            }
        }
    }

    pub fn rebuild_name_index(&mut self) {
        let index = self.name_index.get_mut();
        index.clear();
        for (id, node) in self.nodes.iter() {
            index.entry(node.name.clone()).or_insert(id);
        }
        self.name_index_dirty.set(false);
    }

    fn sync_pending_styles(&mut self) {
        while let Some((id, before)) = self.pending_style_checks.pop() {
            let Some(node) = self.nodes.get_mut(id) else { continue };
            node.pending_style_check = false;
            let after = LayoutStyle::from(&node.style);
            if before == after { continue; }
            update_solver_style(&mut self.layout, node.solver, after);
            node.layout_dirty = true;
            #[cfg(test)]
            { self.solver_style_updates += 1; }
        }
        if self.name_index_dirty.get() {
            self.rebuild_name_index();
        }
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (UiNodeId, &UiNode)> {
        self.nodes.iter()
    }

    /// O(1) lookup by node name, keeping the first-inserted node for duplicate names.
    /// Lazily rebuilds the index once if any node was mutated directly via `get_mut`.
    pub fn find_by_name(&self, name: &str) -> Option<UiNodeId> {
        if self.name_index_dirty.get() {
            let mut index = self.name_index.borrow_mut();
            index.clear();
            for (id, node) in self.nodes.iter() {
                index.entry(node.name.clone()).or_insert(id);
            }
            self.name_index_dirty.set(false);
            return index.get(name).copied();
        }
        self.name_index.borrow().get(name).copied()
    }

    /// O(1) lookup of a node's computed rectangle by name.
    pub fn find_rect(&self, name: &str) -> Option<UiRect> {
        let id = self.find_by_name(name)?;
        self.nodes.get(id).map(|node| node.computed_rect)
    }

    /// Run `taffy` Flexbox/Grid layout and propagate absolute pixel rectangles down the tree.
    pub fn compute_layout(&mut self, viewport_w: f32, viewport_h: f32) {
        me_base::profile_function!();
        let Some(root_id) = self.root else {
            return;
        };
        self.sync_pending_styles();
        let viewport = [viewport_w.max(1.0), viewport_h.max(1.0)];
        match &mut self.layout {
            LayoutEngine::Immediate(taffy) => {
                let Some(SolverNode::Immediate(root_taffy)) =
                    self.nodes.get(root_id).map(|n| n.solver)
                else {
                    return;
                };
                let avail = Size {
                    width: AvailableSpace::Definite(viewport[0]),
                    height: AvailableSpace::Definite(viewport[1]),
                };
                let _ = taffy.compute_layout(root_taffy, avail);
                sync_rects(&mut self.nodes, root_id, &mut self.sync_stack, |node| {
                    let SolverNode::Immediate(id) = node else {
                        return None;
                    };
                    let layout = taffy.layout(id).ok()?;
                    Some(UiRect {
                        x: layout.location.x,
                        y: layout.location.y,
                        width: layout.size.width,
                        height: layout.size.height,
                    })
                });
            }
            LayoutEngine::Recorded(inputs) => {
                inputs.compute(root_id, viewport, &mut self.nodes, &mut self.sync_stack)
            }
        }
        // Only the decoration depends on the final width. It cannot change the flex layout.
        for &(rail, fill, thumb, t) in &self.slider_marks {
            let Some(rect) = self.nodes.get(rail).map(|n| n.computed_rect) else { continue };
            let x = rect.width * t;
            for id in [fill, thumb] {
                let Some(mark) = self.nodes.get_mut(id).filter(|n| n.parent == Some(rail)) else { continue };
                let r = &mut mark.computed_rect;
                if id == fill {
                    r.width = x.round();
                    r.x = rect.x;
                } else {
                    r.x = rect.x + (x - r.width * 0.5).clamp(0.0, (rect.width - r.width).max(0.0)).round();
                }
                r.y = rect.y + ((rect.height - r.height) * 0.5).round();
            }
        }
        for &(view, caret_x) in &self.inline_edit_marks {
            let Some(node) = self.nodes.get(view) else { continue };
            let rect = node.computed_rect;
            let count = node.children.len();
            let inset = 6.0_f32.min((rect.width - 1.0).max(0.0) * 0.5);
            let offset = inset - (caret_x + 2.0 * inset + 1.0 - rect.width).max(0.0);
            for index in 0..count {
                let Some(id) = self.nodes.get(view).and_then(|n| n.children.get(index).copied()) else { break };
                let Some(mark) = self.nodes.get_mut(id) else { continue };
                if let Some([x, _]) = mark.style.absolute_pos { mark.computed_rect.x = rect.x + x + offset; }
            }
        }
    }

    /// Scroll a clipped row of absolute text and decoration leaves to reveal its caret.
    /// Their authored X coordinates share the same unscrolled text origin.
    pub fn follow_inline_edit_caret(&mut self, view: UiNodeId, caret_x: f32) {
        debug_assert!(caret_x.is_finite() && self.get(view).is_some_and(|node| node.style.clip_children));
        self.inline_edit_marks.push((view, caret_x));
    }

    /// Attach two absolutely positioned leaves to a horizontal rail. Resolve their rectangles
    /// after each layout, including resizes, without a second solve or a global name lookup.
    pub fn add_slider_marks(&mut self, rail: UiNodeId, fill: UiNodeId, thumb: UiNodeId, fraction: f32) {
        debug_assert!(fill != thumb && [fill, thumb].into_iter().all(|id| self.get(id).is_some_and(|n| {
            n.parent.is_none() && n.children.is_empty() && n.style.absolute_pos.is_some() && n.style.hit_test_transparent
        })));
        self.add_child(rail, fill);
        self.add_child(rail, thumb);
        let t = if fraction.is_finite() { fraction.clamp(0.0, 1.0) } else { 0.0 };
        self.slider_marks.push((rail, fill, thumb, t));
    }

    /// Register a separate native client area laid out outside the primary root.
    /// Its contents use ordinary base-layer hit testing below overlays and popups.
    pub fn register_surface_root(&mut self, id: UiNodeId) {
        self.surface_roots.push(id);
    }

    /// Depth-first hit test prioritizing `popup` > `overlay` > base panels.
    pub fn hit_test(&self, px: f32, py: f32) -> Option<UiNodeId> {
        let root = self.root?;
        if let Some(hit) = self.hit_test_layer(root, px, py, 0, 2) {
            return Some(hit);
        }
        if let Some(hit) = self.hit_test_layer(root, px, py, 0, 1) {
            return Some(hit);
        }
        for &surface in self.surface_roots.iter().rev() {
            if let Some(hit) = self.hit_test_layer(surface, px, py, 0, 0) {
                return Some(hit);
            }
        }
        self.hit_test_layer(root, px, py, 0, 0)
    }

    fn hit_test_layer(
        &self,
        id: UiNodeId,
        px: f32,
        py: f32,
        cur_layer: u8,
        want_layer: u8,
    ) -> Option<UiNodeId> {
        let node = self.nodes.get(id)?;
        if node.style.hit_test_transparent { return None; }
        let layer = if node.style.popup {
            2
        } else if node.style.overlay {
            cur_layer.max(1)
        } else {
            cur_layer
        };
        let inside = node.computed_rect.contains(px, py);
        // Clipped containers always cull descendants outside their bounds, matching `UiPainter::walk`.
        // Otherwise, during overlay/popup passes, keep descending past unclipped lower-layer ancestors.
        if !inside && (node.style.clip_children || want_layer == 0 || layer >= want_layer) {
            return None;
        }
        for &child in node.children.iter().rev() {
            if let Some(hit) = self.hit_test_layer(child, px, py, layer, want_layer) {
                return Some(hit);
            }
        }
        if inside && layer == want_layer {
            Some(id)
        } else {
            None
        }
    }
}

fn update_solver_style(layout: &mut LayoutEngine, node: SolverNode, style: LayoutStyle) {
    match (layout, node) {
        (LayoutEngine::Immediate(taffy), SolverNode::Immediate(id)) => {
            let _ = taffy.set_style(id, style.taffy());
        }
        (LayoutEngine::Recorded(inputs), SolverNode::Recorded(id)) => inputs.set_style(id, style),
        _ => unreachable!("a UI tree owns one layout engine"),
    }
}

/// Write in the same depth-first order as rendering and hit testing, without
/// allocating a cloned child vector at every container.
fn sync_rects(
    nodes: &mut FlatSlotPool<UiNode>,
    root: UiNodeId,
    stack: &mut Vec<(UiNodeId, f32, f32)>,
    layout: impl Fn(SolverNode) -> Option<UiRect>,
) {
    stack.clear();
    stack.push((root, 0.0, 0.0));
    while let Some((id, offset_x, offset_y)) = stack.pop() {
        let Some(node) = nodes.get_mut(id) else {
            continue;
        };
        let Some(rect) = layout(node.solver) else {
            continue;
        };
        let x = offset_x + rect.x;
        let y = offset_y + rect.y;
        node.computed_rect = UiRect { x, y, ..rect };
        node.layout_dirty = false;
        stack.extend(node.children.iter().rev().map(|&child| (child, x, y)));
    }
}
