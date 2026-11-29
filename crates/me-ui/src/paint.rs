//! Translates `UiTree` into `me_gpu::SdfRectInstance` batches, `TextQuadInstance` glyph batches,
//! zero-copy `ViewportSlotRect`s, and an `accesskit::TreeUpdate` accessibility snapshot.

use crate::text::TextEngine;
use crate::tree::{UiNodeId, UiRect, UiTree, WidgetKind};
use accesskit::{Node, NodeId as AkNodeId, Rect as AkRect, Role, TreeId, TreeInfo, TreeUpdate};
use me_gpu::{GlyphAtlas, GpuDevice, SdfRectInstance, TextQuadInstance};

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
}

pub struct UiPainter;

impl UiPainter {
    /// Collect analytical SDF rects and viewport slots (headless / zero-GPU path).
    pub fn collect(tree: &UiTree) -> PaintOutput {
        let mut out = PaintOutput::default();
        if let Some(root) = tree.root() {
            Self::walk(tree, root, [0.0; 4], None, &mut out);
        }
        out
    }

    /// Collect SDF rects, viewport slots, AND rasterized `cosmic-text` GPU glyph quads!
    pub fn collect_with_text(
        tree: &UiTree,
        gpu: &GpuDevice,
        atlas: &mut GlyphAtlas,
        text_engine: &mut TextEngine,
    ) -> PaintOutput {
        let mut out = PaintOutput::default();
        if let Some(root) = tree.root() {
            let mut ctx = TextEmitCtx {
                gpu,
                atlas,
                text_engine,
            };
            Self::walk(tree, root, [0.0; 4], Some(&mut ctx), &mut out);
        }
        out
    }

    fn walk(
        tree: &UiTree,
        id: UiNodeId,
        clip: [f32; 4],
        mut text_ctx: Option<&mut TextEmitCtx<'_>>,
        out: &mut PaintOutput,
    ) {
        let Some(node) = tree.get(id) else {
            return;
        };
        let r = node.computed_rect;
        if let WidgetKind::ViewportSlot { view_id, .. } = &node.kind {
            out.viewports.push(ViewportSlotRect {
                view_id: *view_id,
                rect: r,
            });
        }
        if node.style.fill_color[3] > 0.001 || node.style.border_width > 0.0 {
            out.sdf_rects.push(SdfRectInstance {
                bounds: [r.x, r.y, r.width, r.height],
                corner_radii: [node.style.corner_radius; 4],
                fill_color: node.style.fill_color,
                border_color: node.style.border_color,
                clip_rect: clip,
                border_width: node.style.border_width,
                shadow_blur: node.style.shadow_blur,
                shadow_offset_x: 0.0,
                shadow_offset_y: if node.style.shadow_blur > 0.5 { 3.0 } else { 0.0 },
            });
        }

        let effective_clip = if r.width > 0.0 && r.height > 0.0 {
            intersect_clip(clip, [r.x, r.y, r.width, r.height])
        } else {
            clip
        };

        if let Some(ctx) = text_ctx.as_deref_mut() {
            match &node.kind {
                WidgetKind::Label { text, font_size } => {
                    ctx.text_engine.emit_text_quads(
                        ctx.gpu,
                        ctx.atlas,
                        text,
                        *font_size,
                        r,
                        node.style.text_color,
                        effective_clip,
                        false,
                        &mut out.text_quads,
                    );
                }
                WidgetKind::Button { label, .. } => {
                    ctx.text_engine.emit_text_quads(
                        ctx.gpu,
                        ctx.atlas,
                        label,
                        12.5,
                        r,
                        node.style.text_color,
                        effective_clip,
                        true,
                        &mut out.text_quads,
                    );
                }
                WidgetKind::Toggle { label, checked } => {
                    let display = if *checked {
                        format!("[x] {label}")
                    } else {
                        format!("[ ] {label}")
                    };
                    ctx.text_engine.emit_text_quads(
                        ctx.gpu,
                        ctx.atlas,
                        &display,
                        12.5,
                        r,
                        node.style.text_color,
                        effective_clip,
                        false,
                        &mut out.text_quads,
                    );
                }
                WidgetKind::TextInput {
                    value,
                    placeholder,
                    ime_preedit,
                    ..
                } => {
                    let (shown, color) = if value.is_empty() && ime_preedit.is_empty() {
                        (placeholder.as_str(), [0.52, 0.56, 0.64, 1.0])
                    } else {
                        (value.as_str(), node.style.text_color)
                    };
                    ctx.text_engine.emit_text_quads(
                        ctx.gpu,
                        ctx.atlas,
                        shown,
                        13.0,
                        r,
                        color,
                        effective_clip,
                        false,
                        &mut out.text_quads,
                    );
                }
                _ => {}
            }
        }

        let child_clip = if node.style.clip_children {
            effective_clip
        } else {
            clip
        };
        for &child in &node.children {
            Self::walk(tree, child, child_clip, text_ctx.as_deref_mut(), out);
        }
    }

    /// Build an `accesskit::TreeUpdate` snapshot for Windows UIA accessibility & `me-agent` `ui.*`.
    pub fn build_accesskit_update(tree: &UiTree, focus: Option<UiNodeId>) -> TreeUpdate {
        let mut ak_nodes = Vec::with_capacity(tree.len());
        let root_ak = tree
            .root()
            .map(|id| AkNodeId(id.to_raw_u64()))
            .unwrap_or(AkNodeId(1));

        for (id, node) in tree.iter() {
            let role = match &node.kind {
                WidgetKind::Panel => Role::GenericContainer,
                WidgetKind::Label { .. } => Role::Label,
                WidgetKind::Button { .. } => Role::Button,
                WidgetKind::Toggle { .. } => Role::CheckBox,
                WidgetKind::Slider { .. } => Role::Slider,
                WidgetKind::TextInput { .. } => Role::TextInput,
                WidgetKind::ViewportSlot { .. } => Role::Canvas,
            };
            let mut ak = Node::new(role);
            ak.set_label(node.name.clone());
            ak.set_bounds(AkRect::new(
                node.computed_rect.x as f64,
                node.computed_rect.y as f64,
                (node.computed_rect.x + node.computed_rect.width) as f64,
                (node.computed_rect.y + node.computed_rect.height) as f64,
            ));
            let child_ids: Vec<AkNodeId> = node
                .children
                .iter()
                .map(|c| AkNodeId(c.to_raw_u64()))
                .collect();
            if !child_ids.is_empty() {
                ak.set_children(child_ids);
            }
            ak_nodes.push((AkNodeId(id.to_raw_u64()), ak));
        }

        TreeUpdate {
            nodes: ak_nodes,
            tree: Some(TreeInfo::new(root_ak)),
            tree_id: TreeId::ROOT,
            focus: focus.map(|f| AkNodeId(f.to_raw_u64())).unwrap_or(root_ak),
        }
    }
}

struct TextEmitCtx<'a> {
    gpu: &'a GpuDevice,
    atlas: &'a mut GlyphAtlas,
    text_engine: &'a mut TextEngine,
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
