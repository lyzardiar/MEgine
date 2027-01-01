//! Translates `UiTree` into layered GPU batches:
//! 1. Base SDF rects + base text (below 3D viewports)
//! 2. Zero-copy 3D `ViewportSlotRect`s
//! 3. Overlay SDF rects + overlay text (floating viewport HUDs, dropdown menus, popovers ABOVE 3D viewports)
//!
//! Also emits an `accesskit::TreeUpdate` accessibility/automation snapshot.

use crate::text::{FontKind, TextAlign, TextEngine, TextRun};
use crate::tree::{UiNodeId, UiPaintBand, UiRect, UiTree, WidgetKind};
use accesskit::{Node, NodeId as AkNodeId, Rect as AkRect, Role, TreeId, TreeInfo, TreeUpdate};
use me_gpu::{GlyphAtlas, GpuDevice, SdfRectInstance, TextQuadInstance};
use std::collections::{HashSet, VecDeque};

#[derive(Clone, Copy, Debug)]
pub struct ViewportSlotRect {
    pub view_id: u32,
    pub rect: UiRect,
}

#[derive(Default)]
pub struct PaintOutput {
    pub sdf_rects: Vec<SdfRectInstance>,
    pub text_quads: Vec<TextQuadInstance>,
    pub viewports: Vec<ViewportSlotRect>,
    pub floating_viewports: Vec<u32>,
    pub viewport_clips: Vec<(u32, UiRect)>,
    pub overlay_sdf_rects: Vec<SdfRectInstance>,
    pub overlay_text_quads: Vec<TextQuadInstance>,
    pub popup_sdf_rects: Vec<SdfRectInstance>,
    pub popup_text_quads: Vec<TextQuadInstance>,
}

impl PaintOutput {
    /// Clear all batches while retaining their allocated heap capacities for frame reuse.
    pub fn clear(&mut self) {
        self.sdf_rects.clear();
        self.text_quads.clear();
        self.viewports.clear();
        self.floating_viewports.clear();
        self.viewport_clips.clear();
        self.overlay_sdf_rects.clear();
        self.overlay_text_quads.clear();
        self.popup_sdf_rects.clear();
        self.popup_text_quads.clear();
    }
}

pub struct UiPainter;

impl UiPainter {
    pub fn collect(tree: &UiTree) -> PaintOutput {
        let mut out = PaintOutput::default();
        Self::collect_into(tree, &mut out);
        out
    }

    pub fn collect_into(tree: &UiTree, out: &mut PaintOutput) {
        out.clear();
        if let Some(root) = tree.root() {
            Self::walk(tree, root, [0.0; 4], 0, None, out);
        }
    }

    pub fn collect_with_text(
        tree: &UiTree,
        gpu: &GpuDevice,
        atlas: &mut GlyphAtlas,
        text_engine: &mut TextEngine,
    ) -> PaintOutput {
        let mut out = PaintOutput::default();
        Self::collect_with_text_into(tree, gpu, atlas, text_engine, &mut out);
        out
    }

    pub fn collect_with_text_into(
        tree: &UiTree,
        gpu: &GpuDevice,
        atlas: &mut GlyphAtlas,
        text_engine: &mut TextEngine,
        out: &mut PaintOutput,
    ) {
        out.clear();
        if let Some(root) = tree.root() {
            let mut ctx = TextEmitCtx {
                gpu,
                atlas,
                text_engine,
                scratch: String::new(),
            };
            Self::walk(tree, root, [0.0; 4], 0, Some(&mut ctx), out);
        }
    }

    /// Find the scaled, clip-culled rectangle of a `ViewportSlot` without shaping any text.
    pub fn find_viewport_rect(tree: &UiTree, target_view_id: u32) -> Option<UiRect> {
        let root = tree.root()?;
        Self::find_viewport_walk(tree, root, [0.0; 4], target_view_id)
    }

    fn find_viewport_walk(
        tree: &UiTree,
        id: UiNodeId,
        clip: [f32; 4],
        target_view_id: u32,
    ) -> Option<UiRect> {
        let node = tree.get(id)?;
        let r = node.computed_rect;
        if clip[2] > 0.0
            && clip[3] > 0.0
            && (r.x >= clip[0] + clip[2] || r.y >= clip[1] + clip[3] || r.x + r.width <= clip[0] || r.y + r.height <= clip[1])
        {
            return None;
        }
        if let WidgetKind::ViewportSlot { view_id, .. } = &node.kind
            && *view_id == target_view_id
        {
            return Some(scale_rect(r, tree.scale_factor));
        }
        let child_clip = if node.style.clip_children && r.width > 0.0 && r.height > 0.0 {
            intersect_clip(clip, [r.x, r.y, r.width, r.height])
        } else {
            clip
        };
        for &child in &node.children {
            if let Some(found) = Self::find_viewport_walk(tree, child, child_clip, target_view_id) {
                return Some(found);
            }
        }
        None
    }

    fn walk(
        tree: &UiTree,
        id: UiNodeId,
        clip: [f32; 4],
        cur_layer: u8,
        mut text_ctx: Option<&mut TextEmitCtx<'_>>,
        out: &mut PaintOutput,
    ) {
        let Some(node) = tree.get(id) else {
            return;
        };
        let layer = if node.style.popup {
            2
        } else if node.style.overlay {
            cur_layer.max(1)
        } else {
            cur_layer
        };
        let r = node.computed_rect;
        let s = tree.scale_factor;

        // Cull subtrees entirely outside the active clip. (An empty intersection would otherwise
        // produce a zero-sized clip rect, which the shaders treat as "unclipped".)
        if clip[2] > 0.0
            && clip[3] > 0.0
            && (r.x >= clip[0] + clip[2] || r.y >= clip[1] + clip[3] || r.x + r.width <= clip[0] || r.y + r.height <= clip[1])
        {
            return;
        }

        if let WidgetKind::ViewportSlot { view_id, .. } = &node.kind {
            out.viewports.push(ViewportSlotRect { view_id: *view_id, rect: scale_rect(r, s) });
            if clip[2] > 0.0 && clip[3] > 0.0 {
                let bounds = [r.x, r.y, r.width, r.height];
                let [x, y, width, height] = intersect_clip(clip, bounds);
                if [x, y, width, height] != bounds {
                    out.viewport_clips.push((*view_id, scale_rect(UiRect { x, y, width, height }, s)));
                }
            }
            if layer == 1 { out.floating_viewports.push(*view_id); }
        }
        if node.style.fill_color[3] > 0.001 || node.style.border_width > 0.0 {
            let inst = SdfRectInstance {
                bounds: [r.x * s, r.y * s, r.width * s, r.height * s],
                corner_radii: [node.style.corner_radius * s; 4],
                fill_color: node.style.fill_color,
                border_color: node.style.border_color,
                clip_rect: scale_clip(clip, s),
                border_width: node.style.border_width * s,
                shadow_blur: node.style.shadow_blur * s,
                shadow_offset_x: 0.0,
                shadow_offset_y: if node.style.shadow_blur > 0.5 { 4.0 * s } else { 0.0 },
            };
            match layer {
                2 => out.popup_sdf_rects.push(inst),
                1 => out.overlay_sdf_rects.push(inst),
                _ => out.sdf_rects.push(inst),
            }
        }

        // Containers and buttons labelled by child nodes have no text of
        // their own. They only need an intersection if they clip children.
        let paints_text = text_ctx.is_some() && match &node.kind {
            WidgetKind::Label { text, .. } => !text.is_empty(),
            WidgetKind::Button { label, .. } => !label.is_empty(),
            WidgetKind::Icon { .. } | WidgetKind::Toggle { .. } | WidgetKind::TextInput { .. } => true,
            _ => false,
        };
        let effective_clip = if (paints_text || node.style.clip_children) && r.width > 0.0 && r.height > 0.0 {
            intersect_clip(clip, [r.x, r.y, r.width, r.height])
        } else {
            clip
        };
        let child_clip = if node.style.clip_children { effective_clip } else { clip };
        let bands = tree.paint_bands(node);
        if !bands.is_empty() {
            let target = match layer {
                2 => &mut out.popup_sdf_rects,
                1 => &mut out.overlay_sdf_rects,
                _ => &mut out.sdf_rects,
            };
            emit_bands(bands, r, child_clip, s, target);
        }

        if paints_text && let Some(ctx) = text_ctx.as_deref_mut() {
            let TextEmitCtx { gpu, atlas, text_engine, scratch } = ctx;
            let gpu = *gpu;
            let target_text = match layer {
                2 => &mut out.popup_text_quads,
                1 => &mut out.overlay_text_quads,
                _ => &mut out.text_quads,
            };
            let target_sdf = match layer {
                2 => &mut out.popup_sdf_rects,
                1 => &mut out.overlay_sdf_rects,
                _ => &mut out.sdf_rects,
            };
            let st = &node.style;
            let [pl, _, pr, _] = st.padding_sides();
            let inset = UiRect { x: r.x + pl, y: r.y, width: (r.width - pl - pr).max(0.0), height: r.height };
            let phys_clip = scale_clip(effective_clip, s);
            let mut run = |text: &str, font: FontKind, size: f32, align: TextAlign, rect: UiRect, color: [f32; 4], tq: &mut Vec<TextQuadInstance>| {
                text_engine.emit_text(
                    gpu,
                    atlas,
                    TextRun {
                        text,
                        font_size: size * s,
                        font,
                        color,
                        rect: scale_rect(rect, s),
                        clip: phys_clip,
                        align,
                        ellipsis: st.ellipsis,
                    },
                    tq,
                );
            };
            let explicit = st.text_align != TextAlign::Auto;
            let btn_size = if st.font_size > 0.0 { st.font_size } else { 12.0 };
            match &node.kind {
                WidgetKind::Label { text, font_size } => {
                    let rect = if explicit { inset } else { r };
                    run(text, st.font, *font_size, st.text_align, rect, st.text_color, target_text);
                }
                WidgetKind::Button { label, .. } => {
                    if explicit {
                        run(label, st.font, btn_size, st.text_align, inset, st.text_color, target_text);
                    } else if st.text_align_left {
                        let text_rect = UiRect {
                            x: r.x + 10.0,
                            y: r.y,
                            width: (r.width - 14.0).max(4.0),
                            height: r.height,
                        };
                        run(label, st.font, btn_size, TextAlign::Auto, text_rect, st.text_color, target_text);
                    } else {
                        run(label, st.font, btn_size, TextAlign::Center, r, st.text_color, target_text);
                    }
                }
                WidgetKind::Icon { glyph, size } => {
                    let mut buf = [0u8; 4];
                    let s: &str = glyph.encode_utf8(&mut buf);
                    run(s, FontKind::Icon, *size, TextAlign::Center, r, st.text_color, target_text);
                }
                WidgetKind::Toggle { label, checked } => {
                    scratch.clear();
                    scratch.reserve(label.len() + 4);
                    scratch.push_str(if *checked { "[x] " } else { "[ ] " });
                    scratch.push_str(label);
                    run(scratch.as_str(), st.font, 12.0, TextAlign::Auto, r, st.text_color, target_text);
                }
                WidgetKind::TextInput { value, placeholder, ime_preedit, focused } => {
                    let (shown, color) = if value.is_empty() && ime_preedit.is_empty() {
                        (placeholder.as_str(), [0.46, 0.50, 0.58, 1.0])
                    } else if *focused {
                        scratch.clear();
                        scratch.reserve(value.len() + ime_preedit.len() + 1);
                        scratch.push_str(value);
                        scratch.push_str(ime_preedit);
                        scratch.push('|');
                        (scratch.as_str(), st.text_color)
                    } else {
                        (value.as_str(), st.text_color)
                    };
                    let size = if st.font_size > 0.0 { st.font_size } else { 12.5 };
                    let rect = if explicit { inset } else { r };
                    let line_h = (size * 1.35).max(size + 2.0);
                    let single_line = st.ellipsis || rect.height <= line_h * 1.9;
                    let scroll_x = if single_line && *focused {
                        text_engine.emit_single_line_tail(
                            gpu,
                            atlas,
                            TextRun {
                                text: shown,
                                font_size: size * s,
                                font: st.font,
                                color,
                                rect: scale_rect(rect, s),
                                clip: phys_clip,
                                align: st.text_align,
                                ellipsis: false,
                            },
                            target_text,
                        )
                    } else if single_line {
                        text_engine.emit_text(
                            gpu,
                            atlas,
                            TextRun {
                                text: shown,
                                font_size: size * s,
                                font: st.font,
                                color,
                                rect: scale_rect(rect, s),
                                clip: phys_clip,
                                align: st.text_align,
                                ellipsis: true,
                            },
                            target_text,
                        );
                        0.0
                    } else {
                        run(shown, st.font, size, st.text_align, rect, color, target_text);
                        0.0
                    };
                    if *focused && !ime_preedit.is_empty() {
                        let phys_size = size * s;
                        let phys_rect = scale_rect(rect, s);
                        let (prefix_w, preedit_w) = if single_line {
                            (
                                text_engine.measure_single_line(value, phys_size, st.font),
                                text_engine.measure_single_line(ime_preedit, phys_size, st.font),
                            )
                        } else {
                            let max_w = (phys_rect.width - if explicit { 0.0 } else { 4.0 }).max(16.0);
                            (
                                if value.is_empty() { 0.0 } else { text_engine.measure_with(value, phys_size, st.font, max_w).width },
                                text_engine.measure_with(ime_preedit, phys_size, st.font, max_w).width,
                            )
                        };
                        let line_h = (phys_size * 1.35).max(phys_size + 2.0);
                        let start_x = phys_rect.x + if explicit { 0.0 } else { 6.0 } + prefix_w - scroll_x;
                        let underline_clip = if scroll_x > 0.0 && !explicit {
                            let left = phys_clip[0].max(phys_rect.x + 6.0);
                            let right = (phys_clip[0] + phys_clip[2]).min(phys_rect.x + phys_rect.width - 2.0);
                            [left, phys_clip[1], (right - left).max(0.0), phys_clip[3]]
                        } else {
                            phys_clip
                        };
                        let top_y = phys_rect.y + if explicit {
                            ((phys_rect.height - line_h) * 0.5).max(0.0)
                        } else {
                            ((phys_rect.height - line_h) * 0.5).clamp(2.0, 6.0)
                        };
                        let underline_y = (top_y + line_h - (1.5 * s)).min(phys_rect.y + phys_rect.height - 1.0);
                        if preedit_w > 0.5 {
                            target_sdf.push(SdfRectInstance {
                                bounds: [start_x, underline_y, preedit_w, (1.5 * s).max(1.0)],
                                corner_radii: [0.0; 4],
                                fill_color: st.text_color,
                                border_color: [0.0; 4],
                                clip_rect: underline_clip,
                                border_width: 0.0,
                                shadow_blur: 0.0,
                                shadow_offset_x: 0.0,
                                shadow_offset_y: 0.0,
                            });
                        }
                    }
                }
                _ => {}
            }
        }

        for &child in &node.children {
            Self::walk(tree, child, child_clip, layer, text_ctx.as_deref_mut(), out);
        }
    }

    pub fn build_accesskit_update(tree: &UiTree, focus: Option<UiNodeId>) -> TreeUpdate {
        let Some(root) = tree.root().filter(|&id| tree.get(id).is_some()) else {
            // AccessKit requires the initial update to contain its root and focus.
            let root = AkNodeId(1);
            return TreeUpdate {
                nodes: vec![(root, Node::new(Role::GenericContainer))],
                tree: Some(TreeInfo::new(root)),
                tree_id: TreeId::ROOT,
                focus: root,
            };
        };

        // The slot pool also owns unmounted widgets and detached subtrees (e.g.
        // overflowing Hierarchy badges). Publish only edges reachable from the
        // layout root, preserving sibling order and a single parent per node.
        let mut ak_nodes = Vec::with_capacity(tree.len());
        let mut reachable = HashSet::with_capacity(tree.len());
        reachable.insert(root);
        let mut pending = VecDeque::with_capacity(tree.len().min(64).max(1));
        pending.push_back(root);
        let scale = f64::from(tree.scale_factor);
        while let Some(id) = pending.pop_front() {
            let Some(node) = tree.get(id) else { continue; };
            let role = match &node.kind {
                WidgetKind::Panel => Role::GenericContainer,
                WidgetKind::Label { .. } => Role::Label,
                WidgetKind::Button { .. } => Role::Button,
                WidgetKind::Toggle { .. } => Role::CheckBox,
                WidgetKind::Slider { .. } => Role::Slider,
                WidgetKind::TextInput { .. } => Role::TextInput,
                WidgetKind::ViewportSlot { .. } => Role::Canvas,
                WidgetKind::Icon { .. } => Role::Image,
            };
            let mut ak = Node::new(role);
            ak.set_label(node.accessible_label.as_deref().unwrap_or(&node.name));
            ak.set_bounds(AkRect::new(
                node.computed_rect.x as f64 * scale,
                node.computed_rect.y as f64 * scale,
                (node.computed_rect.x + node.computed_rect.width) as f64 * scale,
                (node.computed_rect.y + node.computed_rect.height) as f64 * scale,
            ));
            for &child in &node.children {
                if tree.get(child).is_some() && reachable.insert(child) {
                    ak.push_child(AkNodeId(child.to_raw_u64()));
                    pending.push_back(child);
                }
            }
            ak_nodes.push((AkNodeId(id.to_raw_u64()), ak));
        }

        let focus = focus.filter(|id| reachable.contains(id)).unwrap_or(root);
        TreeUpdate {
            nodes: ak_nodes,
            tree: Some(TreeInfo::new(AkNodeId(root.to_raw_u64()))),
            tree_id: TreeId::ROOT,
            focus: AkNodeId(focus.to_raw_u64()),
        }
    }
}

fn emit_bands(bands: &[UiPaintBand], r: UiRect, clip: [f32; 4], scale: f32, out: &mut Vec<SdfRectInstance>) {
    let x0 = (r.x * scale).round();
    let x1 = ((r.x + r.width) * scale).round();
    let clip = scale_clip(clip, scale);
    let [cx, cy, cw, ch] = clip;
    let clipped = cw > 0.0 && ch > 0.0;
    // The shader tests clip bounds against pixel centers, including either boundary.
    if x1 <= x0 || (clipped && x1.min((cx + cw + 0.5).floor()) <= x0.max((cx - 0.5).ceil())) { return; }
    let (clip_top, clip_bottom) = if clipped { ((cy - 0.5).ceil(), (cy + ch + 0.5).floor()) } else { (f32::NEG_INFINITY, f32::INFINITY) };
    for band in bands {
        let y0 = ((r.y + band.top) * scale).round();
        let y1 = ((r.y + band.bottom) * scale).round();
        if !(y1.min(clip_bottom) > y0.max(clip_top) && y1 > y0 && band.color[3] > 0.001) { continue; }
        out.push(SdfRectInstance {
            bounds: [x0, y0, x1 - x0, y1 - y0],
            corner_radii: [0.0; 4],
            fill_color: band.color,
            border_color: [0.0; 4],
            clip_rect: clip,
            border_width: 0.0,
            shadow_blur: 0.0,
            shadow_offset_x: 0.0,
            shadow_offset_y: 0.0,
        });
    }
}

struct TextEmitCtx<'a> {
    gpu: &'a GpuDevice,
    atlas: &'a mut GlyphAtlas,
    text_engine: &'a mut TextEngine,
    scratch: String,
}

fn scale_rect(r: UiRect, s: f32) -> UiRect {
    UiRect { x: r.x * s, y: r.y * s, width: r.width * s, height: r.height * s }
}

fn scale_clip(clip: [f32; 4], s: f32) -> [f32; 4] {
    [clip[0] * s, clip[1] * s, clip[2] * s, clip[3] * s]
}

fn intersect_clip(parent: [f32; 4], child: [f32; 4]) -> [f32; 4] {
    if parent[2] <= 0.0 || parent[3] <= 0.0 {
        return child;
    }
    let x0 = parent[0].max(child[0]);
    let y0 = parent[1].max(child[1]);
    let x1 = (parent[0] + parent[2]).min(child[0] + child[2]);
    let y1 = (parent[1] + parent[3]).min(child[1] + child[3]);
    [x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::UiStyle;

    #[test]
    fn scale_factor_scales_sdf_viewports_clips_and_accesskit() {
        let mut tree = UiTree::new();
        tree.set_scale_factor(1.5);
        let root = tree.spawn("Root", WidgetKind::Panel, UiStyle {
            width: Some(200.0), height: Some(100.0), clip_children: true,
            fill_color: [0.2, 0.2, 0.2, 1.0], border_width: 1.0, corner_radius: 4.0,
            ..Default::default()
        });
        let slot = tree.spawn("Scene", WidgetKind::ViewportSlot { view_id: 0, title: "scene".into() }, UiStyle {
            width: Some(120.0), height: Some(80.0), ..Default::default()
        });
        tree.add_child(root, slot);
        tree.set_root(root);
        tree.compute_layout(200.0, 100.0);

        let paint = UiPainter::collect(&tree);
        assert_eq!(paint.sdf_rects.len(), 1);
        assert_eq!(paint.sdf_rects[0].bounds, [0.0, 0.0, 300.0, 150.0]);
        assert_eq!(paint.sdf_rects[0].border_width, 1.5);
        assert_eq!(paint.sdf_rects[0].corner_radii, [6.0; 4]);
        assert_eq!(paint.viewports.len(), 1);
        assert_eq!(paint.viewports[0].rect, UiRect { x: 0.0, y: 0.0, width: 180.0, height: 120.0 });

        let ak = UiPainter::build_accesskit_update(&tree, Some(slot));
        let root_node = ak.nodes.iter().find(|(id, _)| *id == AkNodeId(root.to_raw_u64())).unwrap();
        assert_eq!(root_node.1.bounds(), Some(AkRect::new(0.0, 0.0, 300.0, 150.0)));
    }

    #[test]
    fn paint_bands_follow_layer_order_and_skip_empty_physical_bounds() {
        let mut tree = UiTree::new();
        tree.set_scale_factor(1.5);
        let root = tree.spawn("Root", WidgetKind::Panel, UiStyle { width: Some(20.0), height: Some(16.0), ..Default::default() });
        let clip = tree.spawn("Clip", WidgetKind::Panel, UiStyle { absolute_pos: Some([2.0, 3.0]), width: Some(8.0), height: Some(6.0), overlay: true, clip_children: true, ..Default::default() });
        let color = [0.1, 0.3, 0.5, 1.0];
        let bands = [
            UiPaintBand { top: 0.0, bottom: 1.0, color },
            UiPaintBand { top: 3.0, bottom: 3.1, color },
            UiPaintBand { top: 1.0, bottom: 7.0, color },
            UiPaintBand { top: 8.5, bottom: 9.0, color },
        ];
        let bar = tree.spawn_with_paint_bands("Bar", WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
            absolute_pos: Some([-2.0, -2.0]), width: Some(12.0), height: Some(10.0), ..Default::default()
        }, &bands);
        let cursor = tree.spawn("Bar::cur", WidgetKind::Panel, UiStyle { absolute_pos: Some([3.0, 4.0]), width: Some(2.0), height: Some(1.0), fill_color: [1.0; 4], hit_test_transparent: true, ..Default::default() });
        let empty = tree.spawn_with_paint_bands("Empty", WidgetKind::Panel, UiStyle { absolute_pos: Some([4.0, 0.0]), width: Some(0.0), height: Some(8.0), ..Default::default() }, &bands);
        let popup = tree.spawn_with_paint_bands("Popup", WidgetKind::Panel, UiStyle { absolute_pos: Some([16.0, 1.0]), width: Some(2.0), height: Some(8.0), popup: true, ..Default::default() }, &bands[2..3]);
        tree.add_child(root, clip);
        tree.add_child(clip, bar);
        tree.add_child(bar, cursor);
        tree.add_child(clip, empty);
        tree.add_child(root, popup);
        tree.set_root(root);
        tree.compute_layout(20.0, 16.0);

        let paint = UiPainter::collect(&tree);
        assert!(paint.sdf_rects.is_empty());
        assert_eq!(paint.overlay_sdf_rects.len(), 2);
        assert_eq!(paint.popup_sdf_rects.len(), 1);
        let overlay = &paint.overlay_sdf_rects;
        assert_eq!(overlay[0].bounds, [0.0, 3.0, 18.0, 9.0]);
        assert_eq!(overlay[0].fill_color, color);
        assert_eq!(overlay[0].clip_rect, [3.0, 4.5, 12.0, 9.0]);
        assert_eq!(overlay[1].fill_color, [1.0; 4]);
        assert_eq!(overlay[1].clip_rect, overlay[0].clip_rect);
        assert_eq!(tree.hit_test(3.0, 6.0), Some(bar));
    }
}
