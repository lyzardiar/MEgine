//! Commercial Scene View overlays: Raycast Target wireframes and Canvas reference resolution frames.

use crate::kit;
use crate::rect_tool_layout::stroke_quad;
use crate::rect_tool_projection::{corners, node_point, scene_camera_plane};
use crate::state::EditorState;
use me_base::Vec2;
use me_ecs::World;
use me_scene::{CanvasScaleMode, CanvasScaler};
use me_ui::rect_layout::CanvasRect;
use me_ui::{FontKind, TextAlign, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use me_ui_bridge::CanvasFrame;

const RAY_STROKE: [f32; 4] = [0.98, 0.68, 0.18, 0.78];
const RAY_FILL: [f32; 4] = [0.98, 0.68, 0.18, 0.10];
const RAY_BADGE_BG: [f32; 4] = [0.85, 0.45, 0.08, 0.90];
const REF_RES_COLOR: [f32; 4] = [0.74, 0.58, 0.98, 0.85];

/// Draw semi-transparent wireframes and `RAY` corner badges on every raycast-eligible node.
pub(crate) fn draw_raycasts(
    tree: &mut UiTree,
    parent: UiNodeId,
    world: &World,
    frame: &CanvasFrame,
    state: &EditorState,
    viewport: UiRect,
) {
    if !state.scene_show_raycasts {
        return;
    }
    for node in &frame.nodes {
        if node.entity == node.canvas || !frame.raycast_eligible(node.entity) {
            continue;
        }
        let camera_plane = scene_camera_plane(world, frame, node.canvas, state.scene_is_2d);
        let quad = corners(node.local_rect).map(|p| node_point(frame, node.entity, p, camera_plane));
        if quad.iter().all(Option::is_none) {
            continue;
        }
        stroke_quad(tree, parent, viewport, quad, RAY_STROKE, 1.0, false);
        if let (Some(min), Some(max)) = (
            quad.into_iter().flatten().reduce(Vec2::min),
            quad.into_iter().flatten().reduce(Vec2::max),
        ) {
            let x = min.x.max(0.0);
            let y = min.y.max(0.0);
            let w = (max.x.min(viewport.width) - x).max(0.0);
            let h = (max.y.min(viewport.height) - y).max(0.0);
            if w >= 2.0 && h >= 2.0 {
                let fill = tree.spawn("scene_view::raycast_overlay", WidgetKind::Panel, UiStyle {
                    absolute_pos: Some([x, y]),
                    width: Some(w),
                    height: Some(h),
                    overlay: true,
                    hit_test_transparent: true,
                    fill_color: RAY_FILL,
                    ..Default::default()
                });
                tree.add_child(parent, fill);
            }
            if w >= 28.0 && h >= 14.0 {
                let badge = kit::text(tree, "scene_view::raycast_badge", "RAY", 9.0, [1.0, 1.0, 1.0, 1.0], FontKind::SansSemibold, Some(24.0));
                let style = tree.get(badge).unwrap().style;
                tree.set_style(badge, UiStyle {
                    absolute_pos: Some([x + 2.0, y + 2.0]),
                    height: Some(12.0),
                    overlay: true,
                    hit_test_transparent: true,
                    fill_color: RAY_BADGE_BG,
                    corner_radius: 2.0,
                    text_align: TextAlign::Center,
                    ..style
                });
                tree.add_child(parent, badge);
            }
        }
    }
}

/// Draw a pale purple dashed reference frame when a scaled Canvas logical size differs from its reference resolution.
pub(crate) fn draw_reference_resolutions(
    tree: &mut UiTree,
    parent: UiNodeId,
    world: &World,
    frame: &CanvasFrame,
    state: &EditorState,
    viewport: UiRect,
) {
    for root in &frame.roots {
        let Some(scaler) = world.get::<CanvasScaler>(root.entity) else { continue };
        if !matches!(scaler.scale_mode, CanvasScaleMode::ScaleWithScreenSize | CanvasScaleMode::Expand | CanvasScaleMode::Shrink) {
            continue;
        }
        let [rw, rh] = scaler.reference_resolution;
        if !rw.is_finite() || !rh.is_finite() || rw <= 0.0 || rh <= 0.0 {
            continue;
        }
        let [lw, lh] = root.layout.logical_size;
        if (lw - rw).abs() < 1.0 && (lh - rh).abs() < 1.0 {
            continue;
        }
        let Some(node) = frame.node(root.entity) else { continue };
        let center = [
            (node.local_rect.min[0] + node.local_rect.max[0]) * 0.5,
            (node.local_rect.min[1] + node.local_rect.max[1]) * 0.5,
        ];
        let ref_rect = CanvasRect {
            min: [center[0] - rw * 0.5, center[1] - rh * 0.5],
            max: [center[0] + rw * 0.5, center[1] + rh * 0.5],
        };
        let camera_plane = scene_camera_plane(world, frame, root.entity, state.scene_is_2d);
        let quad = corners(ref_rect).map(|p| node_point(frame, root.entity, p, camera_plane));
        if quad.iter().all(Option::is_none) {
            continue;
        }
        stroke_quad(tree, parent, viewport, quad, REF_RES_COLOR, 1.0, true);
        if let Some(p) = quad.into_iter().flatten().next() {
            let text = format!("Ref {rw:.0}×{rh:.0}");
            let w = (kit::measure(&text, 10.0, FontKind::Sans) + 8.0).min(viewport.width);
            let label = kit::text(tree, "scene_view::canvas_ref_res", &text, 10.0, REF_RES_COLOR, FontKind::Sans, Some(w));
            let style = tree.get(label).unwrap().style;
            tree.set_style(label, UiStyle {
                absolute_pos: Some([p.x.clamp(2.0, (viewport.width - w - 2.0).max(2.0)), (p.y + 4.0).clamp(2.0, (viewport.height - 16.0).max(2.0))]),
                height: Some(14.0),
                overlay: true,
                hit_test_transparent: true,
                ..style
            });
            tree.add_child(parent, label);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_scene::{RectTransform, UiCanvas, UiImage};
    use me_ui_bridge::{CanvasView, CanvasViewport};

    #[test]
    fn raycast_overlay_marks_eligible_nodes_only() {
        let mut world = World::new();
        let canvas = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() }, RectTransform::default())).id();
        let hit = world.spawn((me_ecs::ParentEntity(canvas), RectTransform { size_delta: [100.0, 40.0], ..Default::default() }, UiImage { raycast_target: true, ..Default::default() })).id();
        let _ignored = world.spawn((me_ecs::ParentEntity(canvas), RectTransform { size_delta: [100.0, 40.0], ..Default::default() }, UiImage { raycast_target: false, ..Default::default() })).id();
        let vp = UiRect { x: 0.0, y: 0.0, width: 400.0, height: 300.0 };
        let frame = me_ui_bridge::layout_frame(&mut world, CanvasView::new(0, CanvasViewport { window_slot: vp, target_size: [400, 300], dpi_scale: 1.0 }, None));
        assert!(frame.raycast_eligible(hit));

        let mut state = EditorState::default();
        state.scene_is_2d = true;
        state.scene_show_raycasts = true;
        let mut tree = UiTree::new();
        let root = tree.spawn("Scene", WidgetKind::Panel, UiStyle::default());
        draw_raycasts(&mut tree, root, &world, &frame, &state, vp);
        assert_eq!(tree.iter().filter(|(_, n)| n.name == "scene_view::raycast_overlay").count(), 1);
        assert_eq!(tree.iter().filter(|(_, n)| n.name == "scene_view::raycast_badge").count(), 1);
    }
}
