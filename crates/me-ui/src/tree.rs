//! Retained UI node tree backed by `me_base::FlatSlotPool` + `taffy` incremental Flexbox/Grid layout.

use crate::text::{FontKind, TextAlign};
use me_base::{FlatSlotPool, FxHashMap, Handle};
use taffy::prelude::*;

mod layout_cache;

pub type UiNodeId = Handle<UiNode>;

pub use me_base::rect_layout::UiRect;

/// A full-width, node-local horizontal rectangle. Its geometry has no layout or hit-test cost.
#[derive(Clone, Copy, Debug)]
pub struct UiPaintBand {
    pub top: f32,
    pub bottom: f32,
    pub color: [f32; 4],
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FlexDir {
    #[default]
    Column,
    Row,
}

/// Cross-axis (`align-items`) / main-axis (`justify-content`) alignment.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Align {
    Start,
    Center,
    End,
    Stretch,
    SpaceBetween,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiStyle {
    pub direction: FlexDir,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub flex_grow: f32,
    pub padding: f32,
    pub gap: f32,
    pub corner_radius: f32,
    pub border_width: f32,
    pub shadow_blur: f32,
    pub fill_color: [f32; 4],
    pub border_color: [f32; 4],
    pub text_color: [f32; 4],
    pub clip_children: bool,
    /// When true, renders in the top overlay layer ABOVE 3D viewports (for floating HUDs).
    pub overlay: bool,
    pub hit_test_transparent: bool,
    /// When true, renders in the topmost popup layer ABOVE both 3D viewports and floating HUDs (menus, modals, color pickers).
    pub popup: bool,
    /// Optional absolute `(x, y)` offset within parent (for floating HUDs, dropdowns, popovers).
    pub absolute_pos: Option<[f32; 2]>,
    /// When true, left-align button text instead of centering (for hierarchy trees, menus, fold headers).
    pub text_align_left: bool,
    /// Explicit text alignment (overrides `text_align_left` unless `Auto`). Explicit modes use
    /// `pad`/`padding` as the inset and vertically center the line.
    pub text_align: TextAlign,
    /// Font role for Label / Button / TextInput text.
    pub font: FontKind,
    /// Button / TextInput font size (0 = default 12px). Labels use their own `font_size`.
    pub font_size: f32,
    /// Single-line text truncated with `…` instead of wrapping.
    pub ellipsis: bool,
    /// `align-items` for children (None = taffy default stretch).
    pub align_items: Option<Align>,
    /// `justify-content` for children.
    pub justify: Option<Align>,
    /// Per-side padding `[left, top, right, bottom]`, overrides `padding` when set.
    pub pad: Option<[f32; 4]>,
    /// Allow shrinking below the fixed size when the parent is too small.
    pub flex_shrink: f32,
}

impl Default for UiStyle {
    fn default() -> Self {
        Self {
            direction: FlexDir::Column,
            width: None,
            height: None,
            flex_grow: 0.0,
            padding: 0.0,
            gap: 4.0,
            corner_radius: 6.0,
            border_width: 0.0,
            shadow_blur: 0.0,
            fill_color: [0.0; 4],
            border_color: [0.0; 4],
            text_color: [0.92, 0.94, 0.98, 1.0],
            clip_children: false,
            overlay: false,
            hit_test_transparent: false,
            popup: false,
            absolute_pos: None,
            text_align_left: false,
            text_align: TextAlign::Auto,
            font: FontKind::Sans,
            font_size: 0.0,
            ellipsis: false,
            align_items: None,
            justify: None,
            pad: None,
            flex_shrink: 1.0,
        }
    }
}

impl UiStyle {
    /// Effective `[left, top, right, bottom]` padding.
    pub fn padding_sides(&self) -> [f32; 4] {
        self.pad.unwrap_or([self.padding; 4])
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum WidgetKind {
    Panel,
    Label { text: String, font_size: f32 },
    Button { label: String, hovered: bool, pressed: bool },
    Toggle { label: String, checked: bool },
    Slider { label: String, value: f32, min: f32, max: f32 },
    TextInput { value: String, placeholder: String, focused: bool, ime_preedit: String },
    /// Zero-copy GPU viewport surface slot ID bound directly to a `me-gpu` `ViewTarget`.
    ViewportSlot { view_id: u32, title: String },
    /// Single glyph from the embedded Lucide icon font, centered in the rect.
    Icon { glyph: char, size: f32 },
}

pub struct UiNode {
    pub name: String,
    pub accessible_label: Option<String>,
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
    name_index: FxHashMap<String, UiNodeId>,
    name_index_dirty: bool,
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
            name_index: FxHashMap::default(),
            name_index_dirty: false,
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
        self.name_index.entry(name).or_insert(id);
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
        let mut remaining: std::collections::HashSet<_> = node.children.iter().copied().collect();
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
        for index in keep..total {
            let child = self.nodes.get(parent).unwrap().children[index];
            self.nodes.get_mut(child).unwrap().parent = None;
        }
        let node = self.nodes.get_mut(parent).unwrap();
        node.children.truncate(keep);
        node.layout_dirty = true;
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
        }
    }

    /// Mutable access may change layout fields. Queue each borrowed node only once;
    /// paint-only changes are discarded by the exact layout comparison before solving.
    pub fn get_mut(&mut self, id: UiNodeId) -> Option<&mut UiNode> {
        let node = self.nodes.get_mut(id)?;
        self.name_index_dirty = true;
        if !node.pending_style_check {
            node.pending_style_check = true;
            self.pending_style_checks.push((id, LayoutStyle::from(&node.style)));
        }
        Some(node)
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
    /// Falls back to a linear scan if the indexed entry was mutated directly via `get_mut`.
    pub fn find_by_name(&self, name: &str) -> Option<UiNodeId> {
        if let Some(&id) = self.name_index.get(name) {
            if self.nodes.get(id).is_some_and(|node| node.name == name) {
                return Some(id);
            }
            return self.nodes.iter().find(|(_, node)| node.name == name).map(|(id, _)| id);
        }
        if self.name_index_dirty {
            return self.nodes.iter().find(|(_, node)| node.name == name).map(|(id, _)| id);
        }
        None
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

/// Only values passed to Taffy. Float bits are kept to detect exact changes,
/// including signed zero. Names, widget contents and paint styles stay frame-local.
#[derive(Clone, Copy, PartialEq, Eq)]
struct LayoutStyle {
    direction: FlexDir,
    width: Option<u32>,
    height: Option<u32>,
    flex_grow: u32,
    flex_shrink: u32,
    gap: u32,
    pad: [u32; 4],
    absolute_pos: Option<[u32; 2]>,
    align_items: Option<Align>,
    justify: Option<Align>,
}

impl From<&UiStyle> for LayoutStyle {
    fn from(style: &UiStyle) -> Self {
        Self {
            direction: style.direction,
            width: style.width.map(f32::to_bits),
            height: style.height.map(f32::to_bits),
            flex_grow: style.flex_grow.to_bits(),
            flex_shrink: style.flex_shrink.to_bits(),
            gap: style.gap.to_bits(),
            pad: style.padding_sides().map(f32::to_bits),
            absolute_pos: style.absolute_pos.map(|point| point.map(f32::to_bits)),
            align_items: style.align_items,
            justify: style.justify,
        }
    }
}

impl LayoutStyle {
    fn taffy(&self) -> Style {
        let s = self;
        let (position, inset) =
            if let Some([x, y]) = s.absolute_pos.map(|point| point.map(f32::from_bits)) {
                (
                    Position::Absolute,
                    Rect {
                        left: LengthPercentageAuto::length(x),
                        top: LengthPercentageAuto::length(y),
                        right: LengthPercentageAuto::auto(),
                        bottom: LengthPercentageAuto::auto(),
                    },
                )
            } else {
                (Position::Relative, Rect::auto())
            };
        let map_align = |a: Align| match a {
            Align::Start => AlignItems::FLEX_START,
            Align::Center => AlignItems::CENTER,
            Align::End => AlignItems::FLEX_END,
            Align::Stretch | Align::SpaceBetween => AlignItems::STRETCH,
        };
        let map_justify = |a: Align| match a {
            Align::Start | Align::Stretch => JustifyContent::FLEX_START,
            Align::Center => JustifyContent::CENTER,
            Align::End => JustifyContent::FLEX_END,
            Align::SpaceBetween => JustifyContent::SPACE_BETWEEN,
        };
        let [pl, pt, pr, pb] = s.pad.map(f32::from_bits);
        let base: Style = Style::default();
        Style {
            display: Display::Flex,
            position,
            inset,
            flex_direction: match s.direction {
                FlexDir::Column => FlexDirection::Column,
                FlexDir::Row => FlexDirection::Row,
            },
            flex_grow: f32::from_bits(s.flex_grow),
            flex_shrink: f32::from_bits(s.flex_shrink),
            align_items: s.align_items.map(map_align).unwrap_or(base.align_items),
            justify_content: s.justify.map(map_justify).unwrap_or(base.justify_content),
            size: Size {
                width: s
                    .width
                    .map(f32::from_bits)
                    .map(Dimension::length)
                    .unwrap_or_else(Dimension::auto),
                height: s
                    .height
                    .map(f32::from_bits)
                    .map(Dimension::length)
                    .unwrap_or_else(Dimension::auto),
            },
            min_size: Size {
                width: if f32::from_bits(s.flex_shrink) > 1.5 {
                    LengthPercentageAuto::length(0.0)
                } else {
                    LengthPercentageAuto::auto()
                },
                height: if f32::from_bits(s.flex_shrink) > 1.5 {
                    LengthPercentageAuto::length(0.0)
                } else {
                    LengthPercentageAuto::auto()
                },
            },
            padding: Rect {
                left: LengthPercentage::length(pl),
                right: LengthPercentage::length(pr),
                top: LengthPercentage::length(pt),
                bottom: LengthPercentage::length(pb),
            },
            gap: Size::length(f32::from_bits(s.gap)),
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reorder_children_validates_permutation_and_updates_both_layout_engines() {
        for mut tree in [
            UiTree::new(),
            UiTree::with_engine(LayoutEngine::Recorded(layout_cache::Inputs::default())),
        ] {
            let style = UiStyle {
                direction: FlexDir::Column,
                width: Some(120.0),
                height: Some(30.0),
                ..Default::default()
            };
            let root = tree.spawn("root", WidgetKind::Panel, UiStyle { height: Some(120.0), ..style });
            tree.set_root(root);
            let a = tree.spawn("a", WidgetKind::Panel, style);
            let b = tree.spawn("b", WidgetKind::Panel, style);
            let nested = tree.spawn("nested", WidgetKind::Panel, style);
            tree.add_child(root, a);
            tree.add_child(a, nested);
            tree.add_child(root, b);
            tree.compute_layout(120.0, 120.0);
            assert!(!tree.reorder_children(root, &[b, b]));
            assert!(!tree.reorder_children(root, &[b, nested]));
            assert!(!tree.reorder_children(root, &[b]));
            assert_eq!(tree.get(root).unwrap().children, [a, b]);
            for [first, second] in [[b, a], [a, b]] {
                assert!(tree.reorder_children(root, &[first, second]));
                tree.compute_layout(120.0, 120.0);
                let top = |id| tree.get(id).unwrap().computed_rect.y;
                assert!(top(first) < top(second));
                assert_eq!(top(nested), top(a));
                assert_eq!(tree.get(nested).unwrap().parent, Some(a));
            }
        }
    }

    #[test]
    fn truncate_children_updates_layout_and_preserves_other_edges() {
        for mut tree in [
            UiTree::new(),
            UiTree::with_engine(LayoutEngine::Recorded(layout_cache::Inputs::default())),
        ] {
            let root = tree.spawn("root", WidgetKind::Panel, UiStyle {
                direction: FlexDir::Row, width: Some(100.0), height: Some(24.0), gap: 0.0,
                ..Default::default()
            });
            tree.set_root(root);
            let strip = tree.spawn("strip", WidgetKind::Panel, UiStyle {
                direction: FlexDir::Row, gap: 0.0, ..Default::default()
            });
            let badge_style = UiStyle { width: Some(30.0), flex_shrink: 0.0, ..Default::default() };
            let kept = tree.spawn("kept", WidgetKind::Panel, badge_style);
            let removed = tree.spawn("removed", WidgetKind::Panel, badge_style);
            let removed_last = tree.spawn("removed-last", WidgetKind::Panel, badge_style);
            let kept_child = tree.spawn("kept-child", WidgetKind::Panel, UiStyle::default());
            let suffix = tree.spawn("suffix", WidgetKind::Panel, badge_style);
            tree.add_child(root, strip);
            tree.add_child(strip, kept);
            tree.add_child(strip, removed);
            tree.add_child(kept, kept_child);
            tree.add_child(strip, removed_last);
            tree.add_child(root, suffix);
            tree.truncate_children(strip, 1);
            tree.compute_layout(100.0, 24.0);

            assert_eq!(tree.get(strip).unwrap().children, [kept]);
            assert_eq!(tree.get(kept_child).unwrap().parent, Some(kept));
            assert_eq!(tree.get(removed).unwrap().parent, None);
            assert_eq!(tree.get(removed_last).unwrap().parent, None);
            assert_eq!(tree.get(suffix).unwrap().computed_rect.x, 30.0);
            assert_eq!(tree.hit_test(45.0, 12.0), Some(suffix));
        }
    }

    #[test]
    fn taffy_layout_computes_nested_flex_and_hit_tests() {
        let mut tree = UiTree::new();
        let root = tree.spawn(
            "root",
            WidgetKind::Panel,
            UiStyle {
                direction: FlexDir::Row,
                width: Some(1280.0),
                height: Some(720.0),
                padding: 8.0,
                gap: 8.0,
                ..Default::default()
            },
        );
        let sidebar = tree.spawn(
            "sidebar",
            WidgetKind::Panel,
            UiStyle {
                width: Some(260.0),
                height: Some(704.0),
                ..Default::default()
            },
        );
        let viewport = tree.spawn(
            "viewport",
            WidgetKind::ViewportSlot {
                view_id: 0,
                title: "Scene".into(),
            },
            UiStyle {
                flex_grow: 1.0,
                height: Some(704.0),
                ..Default::default()
            },
        );
        tree.add_child(root, sidebar);
        tree.add_child(root, viewport);
        tree.set_root(root);
        tree.compute_layout(1280.0, 720.0);

        let vp_rect = tree.get(viewport).unwrap().computed_rect;
        assert!((vp_rect.x - 276.0).abs() < 1.0);
        assert!(vp_rect.width > 980.0);
        assert_eq!(tree.hit_test(500.0, 300.0), Some(viewport));
    }
}
