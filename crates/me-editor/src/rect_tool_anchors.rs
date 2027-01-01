//! Draggable four-corner triangular anchor handles and zero-jump rebase math for the Rect Tool.

use crate::canvas_layout_actions::rect_for_slot;
use crate::canvas_scene_camera::CameraCanvasPlane;
use crate::rect_tool_layout::aspect::RectAccess;
use crate::rect_tool_layout::{GuideProjection, patterned_stroke_segment};
use crate::rect_tool_projection::plane_point;
use crate::theme_ext::pk;
use me_base::Vec2;
use me_scene::RectTransform;
use me_ui::rect_layout::{CanvasRect, contains_pixel};
use me_ui::{UiNodeId, UiStyle, UiTree, WidgetKind};
use me_ui_bridge::{CanvasFrame, CanvasNode};

pub(crate) const ANCHOR_HIT_RADIUS: f32 = 8.0;
const MERGE_EPS: f32 = 1e-4;
const SHIFT_SNAP_STOPS: [f32; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];
const AMBER_HIGHLIGHT: [f32; 4] = [1.0, 0.75, 0.20, 1.0];
const CYAN_BRIGHT: [f32; 4] = [0.40, 0.92, 1.0, 1.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AnchorHandle { MinMin, MaxMin, MinMax, MaxMax, CenterPin }

impl AnchorHandle {
    pub(crate) const CORNERS: [Self; 4] = [Self::MinMin, Self::MaxMin, Self::MinMax, Self::MaxMax];

    #[inline]
    pub(crate) fn unit(self) -> [f32; 2] {
        match self {
            Self::MinMin | Self::CenterPin => [0.0, 0.0],
            Self::MaxMin => [1.0, 0.0],
            Self::MinMax => [0.0, 1.0],
            Self::MaxMax => [1.0, 1.0],
        }
    }

    #[inline]
    fn outward_dir(self) -> Vec2 {
        match self {
            Self::MinMin | Self::CenterPin => Vec2::new(-1.0, 1.0),
            Self::MaxMin => Vec2::new(1.0, 1.0),
            Self::MinMax => Vec2::new(-1.0, -1.0),
            Self::MaxMax => Vec2::new(1.0, -1.0),
        }
    }
}

#[inline]
pub(crate) fn anchors_merged(rect: &RectTransform) -> bool {
    (rect.anchor_max[0] - rect.anchor_min[0]).abs() <= MERGE_EPS
        && (rect.anchor_max[1] - rect.anchor_min[1]).abs() <= MERGE_EPS
}

pub(crate) fn anchor_positions(
    node: &CanvasNode, rect: &RectTransform, frame: &CanvasFrame, camera_plane: Option<CameraCanvasPlane>,
) -> [(AnchorHandle, Vec2); 4] {
    let min = Vec2::from_array(node.parent_local_rect.min);
    let size = node.parent_local_rect.size();
    let project = |ax: f32, ay: f32| {
        let plane = node.plane_from_parent.transform_point2(min + size * Vec2::new(ax, ay));
        plane_point(frame, node.canvas, plane.to_array(), camera_plane).unwrap_or(Vec2::NAN)
    };
    let merged = anchors_merged(rect);
    AnchorHandle::CORNERS.map(|corner| {
        let ax = if corner.unit()[0] == 0.0 { rect.anchor_min[0] } else { rect.anchor_max[0] };
        let ay = if corner.unit()[1] == 0.0 { rect.anchor_min[1] } else { rect.anchor_max[1] };
        (if merged { AnchorHandle::CenterPin } else { corner }, project(ax, ay))
    })
}

pub(crate) fn hit_test(
    projected: GuideProjection<'_>, rect: &RectTransform, cursor: Vec2, access: RectAccess,
) -> Option<AnchorHandle> {
    if access.world_root || !access.position.contains(&true) || projected.frame.layout_driver(projected.node.entity).is_some() {
        return None;
    }
    let merged = anchors_merged(rect);
    anchor_positions(projected.node, rect, projected.frame, projected.camera_plane)
        .into_iter()
        .filter_map(|(handle, point)| {
            if !point.is_finite() || !contains_pixel(projected.viewport, point.to_array()) { return None; }
            let distance = point.distance(cursor);
            (distance <= ANCHOR_HIT_RADIUS).then_some((if merged { AnchorHandle::CenterPin } else { handle }, distance))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(handle, _)| handle)
}

#[inline]
pub(crate) fn snap_anchor_axis(value: f32) -> f32 {
    let clamped = value.clamp(0.0, 1.0);
    SHIFT_SNAP_STOPS.into_iter().min_by(|a, b| (a - clamped).abs().total_cmp(&(b - clamped).abs())).unwrap_or(clamped)
}

pub(crate) fn parent_point_to_uv(parent: CanvasRect, point: Vec2) -> Vec2 {
    let size = parent.size();
    let x = if size.x.abs() > 1e-5 { (point.x - parent.min[0]) / size.x } else { 0.5 };
    let y = if size.y.abs() > 1e-5 { (point.y - parent.min[1]) / size.y } else { 0.5 };
    Vec2::new(x.clamp(0.0, 1.0), y.clamp(0.0, 1.0))
}

/// Update `anchor_min`/`anchor_max` and rebase `anchored_position`/`size_delta` so the visual rect does not jump.
pub(crate) fn rebase_anchor(
    original: RectTransform, area: CanvasRect, parent: CanvasRect, handle: AnchorHandle, normalized: Vec2, snap_shift: bool,
) -> RectTransform {
    let uv = [0, 1].map(|axis| {
        let raw = normalized[axis].clamp(0.0, 1.0);
        if snap_shift { snap_anchor_axis(raw) } else { raw }
    });
    let mut next = original;
    match handle {
        AnchorHandle::CenterPin => { next.anchor_min = uv; next.anchor_max = uv; }
        AnchorHandle::MinMin => { next.anchor_min[0] = uv[0].min(original.anchor_max[0]); next.anchor_min[1] = uv[1].min(original.anchor_max[1]); }
        AnchorHandle::MaxMin => { next.anchor_max[0] = uv[0].max(original.anchor_min[0]); next.anchor_min[1] = uv[1].min(original.anchor_max[1]); }
        AnchorHandle::MinMax => { next.anchor_min[0] = uv[0].min(original.anchor_max[0]); next.anchor_max[1] = uv[1].max(original.anchor_min[1]); }
        AnchorHandle::MaxMax => { next.anchor_max[0] = uv[0].max(original.anchor_min[0]); next.anchor_max[1] = uv[1].max(original.anchor_min[1]); }
    }
    let rebased = rect_for_slot(next, area, parent);
    for axis in 0..2 {
        if (next.anchor_min[axis], next.anchor_max[axis]) != (original.anchor_min[axis], original.anchor_max[axis]) {
            next.anchored_position[axis] = rebased.anchored_position[axis];
            next.size_delta[axis] = rebased.size_delta[axis];
        }
    }
    if next.anchor_min.into_iter().chain(next.anchor_max).chain(next.anchored_position).chain(next.size_delta).all(f32::is_finite) {
        next
    } else {
        original
    }
}

/// Restore anchor values that still match the preview, preserving intervening edits.
pub(crate) fn restore_anchors(live: &mut RectTransform, initial: RectTransform, preview: RectTransform) {
    for axis in 0..2 {
        if initial.anchor_min[axis].to_bits() != preview.anchor_min[axis].to_bits()
            && live.anchor_min[axis].to_bits() == preview.anchor_min[axis].to_bits() { live.anchor_min[axis] = initial.anchor_min[axis]; }
        if initial.anchor_max[axis].to_bits() != preview.anchor_max[axis].to_bits()
            && live.anchor_max[axis].to_bits() == preview.anchor_max[axis].to_bits() { live.anchor_max[axis] = initial.anchor_max[axis]; }
    }
}

pub(crate) fn anchor_readout(rect: &RectTransform, handle: AnchorHandle) -> String {
    match handle {
        AnchorHandle::CenterPin => format!("Anchors ({:.2}, {:.2})", rect.anchor_min[0], rect.anchor_min[1]),
        AnchorHandle::MinMin => format!("Anchor Min ({:.2}, {:.2})", rect.anchor_min[0], rect.anchor_min[1]),
        AnchorHandle::MaxMax => format!("Anchor Max ({:.2}, {:.2})", rect.anchor_max[0], rect.anchor_max[1]),
        AnchorHandle::MaxMin => format!("Anchor ({:.2}, {:.2})", rect.anchor_max[0], rect.anchor_min[1]),
        AnchorHandle::MinMax => format!("Anchor ({:.2}, {:.2})", rect.anchor_min[0], rect.anchor_max[1]),
    }
}

/// Draw dashed anchor boundary lines (when split) and 4 layered triangular pointing markers.
pub(crate) fn draw(
    tree: &mut UiTree, parent: UiNodeId, projected: GuideProjection<'_>, rect: &RectTransform,
    active: Option<AnchorHandle>, hovered: Option<AnchorHandle>,
) {
    let GuideProjection { frame, node, viewport, camera_plane } = projected;
    let positions = anchor_positions(node, rect, frame, camera_plane);
    let merged = anchors_merged(rect);
    if !merged {
        let [bl, br, tl, tr] = positions.map(|(_, p)| p);
        let border_color = [pk::IC_CANVAS[0], pk::IC_CANVAS[1], pk::IC_CANVAS[2], 0.72];
        for (a, b) in [(bl, br), (br, tr), (tr, tl), (tl, bl)] {
            if a.is_finite() && b.is_finite() {
                patterned_stroke_segment(tree, parent, viewport, [a, b], border_color, 1.0, Some([4.0, 3.0]), "scene_view::rect_anchor_bounds");
            }
        }
    }
    for (idx, (corner, point)) in positions.into_iter().enumerate() {
        if !point.is_finite() || !contains_pixel(viewport, point.to_array()) { continue; }
        let is_active = active == Some(corner) || (merged && active == Some(AnchorHandle::CenterPin));
        let is_hover = hovered == Some(corner) || (merged && hovered == Some(AnchorHandle::CenterPin));
        let fill = if is_active { AMBER_HIGHLIGHT } else if is_hover { CYAN_BRIGHT } else { pk::IC_CANVAS };
        let border = if is_active || is_hover { pk::WHITE } else { [0.92, 0.96, 1.0, 0.95] };
        let dir = AnchorHandle::CORNERS[idx].outward_dir();
        let container = tree.spawn(format!("scene_view::rect_anchor_{idx}"), WidgetKind::Panel, UiStyle {
            absolute_pos: Some([point.x - 10.0, point.y - 10.0]), width: Some(20.0), height: Some(20.0),
            overlay: true, hit_test_transparent: true, ..Default::default()
        });
        // Stepped triangular chevron pointing straight into the anchor tip (10, 10).
        for (step, width, thickness) in [(0.0, 2.5, 2.5), (2.2, 5.0, 2.2), (4.4, 7.6, 2.2), (6.6, 9.8, 2.0)] {
            let cx = 10.0 + dir.x * (step + 0.5);
            let cy = 10.0 + dir.y * (step + 0.5);
            let edged = step == 0.0 || step == 6.6;
            let bar = tree.spawn("scene_view::rect_anchor_wedge", WidgetKind::Panel, UiStyle {
                absolute_pos: Some([cx - width * 0.5, cy - thickness * 0.5]), width: Some(width), height: Some(thickness),
                overlay: true, hit_test_transparent: true, fill_color: fill,
                border_color: if edged { border } else { pk::CLEAR }, border_width: if edged { 0.8 } else { 0.0 }, ..Default::default()
            });
            tree.add_child(container, bar);
        }
        tree.add_child(parent, container);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_rect_close(a: CanvasRect, b: CanvasRect) {
        for axis in 0..2 {
            assert!((a.min[axis] - b.min[axis]).abs() < 1e-3, "min[{axis}] {} != {}", a.min[axis], b.min[axis]);
            assert!((a.max[axis] - b.max[axis]).abs() < 1e-3, "max[{axis}] {} != {}", a.max[axis], b.max[axis]);
        }
    }

    #[test]
    fn dragging_any_anchor_corner_rebases_without_visual_jump() {
        let parent = CanvasRect { min: [0.0, 0.0], max: [400.0, 300.0] };
        let initial = RectTransform {
            anchor_min: [0.2, 0.2], anchor_max: [0.8, 0.7], pivot: [0.5, 0.5],
            anchored_position: [15.0, -10.0], size_delta: [-20.0, 12.0], ..Default::default()
        };
        let initial_rect = me_ui_bridge::rect_spec(&initial).solve(parent);
        for (handle, target_uv) in [
            (AnchorHandle::MinMin, Vec2::new(0.1, 0.1)), (AnchorHandle::MaxMin, Vec2::new(0.95, 0.3)),
            (AnchorHandle::MinMax, Vec2::new(0.4, 0.9)), (AnchorHandle::MaxMax, Vec2::new(1.0, 1.0)),
            (AnchorHandle::CenterPin, Vec2::new(0.5, 0.5)),
        ] {
            let rebased = rebase_anchor(initial, initial_rect, parent, handle, target_uv, false);
            assert!(rebased.anchor_min[0] <= rebased.anchor_max[0] && rebased.anchor_min[1] <= rebased.anchor_max[1]);
            assert_rect_close(me_ui_bridge::rect_spec(&rebased).solve(parent), initial_rect);
        }
    }

    #[test]
    fn shift_snaps_anchor_to_quarter_stops_and_clamps_order() {
        let parent = CanvasRect { min: [0.0, 0.0], max: [200.0, 200.0] };
        let initial = RectTransform { anchor_min: [0.25, 0.25], anchor_max: [0.75, 0.75], size_delta: [10.0, 10.0], ..Default::default() };
        let area = me_ui_bridge::rect_spec(&initial).solve(parent);
        let snapped = rebase_anchor(initial, area, parent, AnchorHandle::MinMin, Vec2::new(0.9, 0.62), true);
        assert_eq!((snapped.anchor_min, snapped.anchor_max), ([0.75, 0.5], [0.75, 0.75]));
        let pin = rebase_anchor(initial, area, parent, AnchorHandle::CenterPin, Vec2::new(0.12, 0.89), true);
        assert_eq!((pin.anchor_min, pin.anchor_max), ([0.0, 1.0], [0.0, 1.0]));
        assert_eq!(anchor_readout(&pin, AnchorHandle::CenterPin), "Anchors (0.00, 1.00)");
    }

    #[test]
    fn restore_anchors_only_reverts_unmodified_preview_values() {
        let initial = RectTransform { anchor_min: [0.2, 0.3], anchor_max: [0.8, 0.7], ..Default::default() };
        let preview = RectTransform { anchor_min: [0.4, 0.3], anchor_max: [0.9, 0.6], ..Default::default() };
        let mut live = preview;
        live.anchor_max[0] = 0.95;
        restore_anchors(&mut live, initial, preview);
        assert_eq!((live.anchor_min, live.anchor_max), ([0.2, 0.3], [0.95, 0.7]));
    }
}
