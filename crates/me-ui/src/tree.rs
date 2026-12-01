//! Retained UI node tree backed by `me_base::FlatSlotPool` + `taffy` incremental Flexbox/Grid layout.

use crate::text::{FontKind, TextAlign};
use me_base::{FlatSlotPool, Handle};
use taffy::prelude::*;

pub type UiNodeId = Handle<UiNode>;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UiRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl UiRect {
    #[inline]
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.width && py >= self.y && py <= self.y + self.height
    }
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
    /// When true, renders in the topmost popup layer ABOVE both 3D viewports and floating HUDs (menus, modals, color pickers).
    pub popup: bool,
    /// Draw this node while allowing a sibling or ancestor to receive pointer hits.
    pub pointer_passthrough: bool,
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
            popup: false,
            pointer_passthrough: false,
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
    pub kind: WidgetKind,
    pub style: UiStyle,
    pub parent: Option<UiNodeId>,
    pub children: Vec<UiNodeId>,
    pub computed_rect: UiRect,
    taffy_node: NodeId,
    pub layout_dirty: bool,
}

pub struct UiTree {
    nodes: FlatSlotPool<UiNode>,
    taffy: TaffyTree<()>,
    root: Option<UiNodeId>,
    pub scale_factor: f32,
}

impl Default for UiTree {
    fn default() -> Self {
        Self::new()
    }
}

impl UiTree {
    pub fn new() -> Self {
        Self {
            nodes: FlatSlotPool::new(),
            taffy: TaffyTree::new(),
            root: None,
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
        let t_style = to_taffy_style(&style);
        let taffy_node = self.taffy.new_leaf(t_style).expect("taffy new_leaf");
        self.nodes.insert(UiNode {
            name: name.into(),
            kind,
            style,
            parent: None,
            children: Vec::new(),
            computed_rect: UiRect::default(),
            taffy_node,
            layout_dirty: true,
        })
    }

    pub fn add_child(&mut self, parent: UiNodeId, child: UiNodeId) {
        let Some(p_taffy) = self.nodes.get(parent).map(|n| n.taffy_node) else {
            return;
        };
        let Some(c_taffy) = self.nodes.get(child).map(|n| n.taffy_node) else {
            return;
        };
        if let Some(p) = self.nodes.get_mut(parent) {
            p.children.push(child);
            p.layout_dirty = true;
        }
        if let Some(c) = self.nodes.get_mut(child) {
            c.parent = Some(parent);
        }
        let _ = self.taffy.add_child(p_taffy, c_taffy);
    }

    pub fn get(&self, id: UiNodeId) -> Option<&UiNode> {
        self.nodes.get(id)
    }

    pub fn get_mut(&mut self, id: UiNodeId) -> Option<&mut UiNode> {
        self.nodes.get_mut(id)
    }

    pub fn set_style(&mut self, id: UiNodeId, style: UiStyle) {
        let t_style = to_taffy_style(&style);
        if let Some(node) = self.nodes.get_mut(id) {
            node.style = style;
            node.layout_dirty = true;
            let _ = self.taffy.set_style(node.taffy_node, t_style);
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

    /// Run `taffy` Flexbox/Grid layout and propagate absolute pixel rectangles down the tree.
    pub fn compute_layout(&mut self, viewport_w: f32, viewport_h: f32) {
        me_base::profile_function!();
        let Some(root_id) = self.root else {
            return;
        };
        let Some(root_taffy) = self.nodes.get(root_id).map(|n| n.taffy_node) else {
            return;
        };
        let avail = Size {
            width: AvailableSpace::Definite(viewport_w.max(1.0)),
            height: AvailableSpace::Definite(viewport_h.max(1.0)),
        };
        let _ = self.taffy.compute_layout(root_taffy, avail);
        self.sync_rects_recursive(root_id, 0.0, 0.0);
    }

    fn sync_rects_recursive(&mut self, id: UiNodeId, offset_x: f32, offset_y: f32) {
        let (taffy_node, children) = match self.nodes.get(id) {
            Some(n) => (n.taffy_node, n.children.clone()),
            None => return,
        };
        let layout = match self.taffy.layout(taffy_node) {
            Ok(l) => *l,
            Err(_) => return,
        };
        let x = offset_x + layout.location.x;
        let y = offset_y + layout.location.y;
        if let Some(n) = self.nodes.get_mut(id) {
            n.computed_rect = UiRect {
                x,
                y,
                width: layout.size.width,
                height: layout.size.height,
            };
            n.layout_dirty = false;
        }
        for child in children {
            self.sync_rects_recursive(child, x, y);
        }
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
        let layer = if node.style.popup {
            2
        } else if node.style.overlay {
            cur_layer.max(1)
        } else {
            cur_layer
        };
        let inside = node.computed_rect.contains(px, py);
        // For overlay/popup passes, keep descending even if parent rect doesn't clip absolute children.
        if !inside && (node.style.clip_children || want_layer == 0 || layer >= want_layer) {
            return None;
        }
        for &child in node.children.iter().rev() {
            if let Some(hit) = self.hit_test_layer(child, px, py, layer, want_layer) {
                return Some(hit);
            }
        }
        if inside && layer == want_layer && !node.style.pointer_passthrough {
            Some(id)
        } else {
            None
        }
    }
}

fn to_taffy_style(s: &UiStyle) -> Style {
    let (position, inset) = if let Some([x, y]) = s.absolute_pos {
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
    let [pl, pt, pr, pb] = s.padding_sides();
    let base: Style = Style::default();
    Style {
        display: Display::Flex,
        position,
        inset,
        flex_direction: match s.direction {
            FlexDir::Column => FlexDirection::Column,
            FlexDir::Row => FlexDirection::Row,
        },
        flex_grow: s.flex_grow,
        flex_shrink: s.flex_shrink,
        align_items: s.align_items.map(map_align).unwrap_or(base.align_items),
        justify_content: s.justify.map(map_justify).unwrap_or(base.justify_content),
        size: Size {
            width: s.width.map(Dimension::length).unwrap_or_else(Dimension::auto),
            height: s.height.map(Dimension::length).unwrap_or_else(Dimension::auto),
        },
        min_size: Size {
            width: if s.flex_shrink > 1.5 { LengthPercentageAuto::length(0.0) } else { LengthPercentageAuto::auto() },
            height: if s.flex_shrink > 1.5 { LengthPercentageAuto::length(0.0) } else { LengthPercentageAuto::auto() },
        },
        padding: Rect {
            left: LengthPercentage::length(pl),
            right: LengthPercentage::length(pr),
            top: LengthPercentage::length(pt),
            bottom: LengthPercentage::length(pb),
        },
        gap: Size::length(s.gap),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

        let decoration = tree.spawn("decoration", WidgetKind::Panel, UiStyle {
            width: Some(40.0), height: Some(40.0), absolute_pos: Some([210.0, 280.0]), overlay: true, pointer_passthrough: true, ..Default::default()
        });
        tree.add_child(viewport, decoration);
        tree.compute_layout(1280.0, 720.0);
        assert!(tree.get(decoration).unwrap().computed_rect.contains(500.0, 300.0));
        assert_eq!(tree.hit_test(500.0, 300.0), Some(viewport));
    }
}
