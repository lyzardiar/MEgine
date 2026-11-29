//! Translates `UiTree` into `me_gpu::SdfRectInstance` batches, zero-copy `ViewportSlotRect`s,
//! and an `accesskit::TreeUpdate` accessibility/automation snapshot.

use crate::tree::{UiNodeId, UiRect, UiTree, WidgetKind};
use accesskit::{Node, NodeId as AkNodeId, Rect as AkRect, Role, TreeId, TreeInfo, TreeUpdate};
use me_gpu::SdfRectInstance;

#[derive(Clone, Copy, Debug)]
pub struct ViewportSlotRect {
    pub view_id: u32,
    pub rect: UiRect,
}

#[derive(Default)]
pub struct PaintOutput {
    pub sdf_rects: Vec<SdfRectInstance>,
    pub viewports: Vec<ViewportSlotRect>,
}

pub struct UiPainter;

impl UiPainter {
    pub fn collect(tree: &UiTree) -> PaintOutput {
        let mut out = PaintOutput::default();
        if let Some(root) = tree.root() {
            Self::walk(tree, root, [0.0; 4], &mut out);
        }
        out
    }

    fn walk(tree: &UiTree, id: UiNodeId, clip: [f32; 4], out: &mut PaintOutput) {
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
        let child_clip = if node.style.clip_children {
            [r.x, r.y, r.width, r.height]
        } else {
            clip
        };
        for &child in &node.children {
            Self::walk(tree, child, child_clip, out);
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
