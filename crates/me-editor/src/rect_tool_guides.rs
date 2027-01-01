//! Smart alignment guides, edge snapping, and live dimension readout pills for Rect Tool drags.

use crate::canvas_scene_camera::CameraCanvasPlane;
use crate::kit;
use crate::rect_tool::RectHandle;
use crate::rect_tool_layout::named_stroke_segment;
use crate::rect_tool_projection::{plane_point, rect_point};
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_base::{Mat3, Vec2};
use me_ecs::{Entity, ParentEntity, World};
use me_scene::{RectTransform, TransientSceneEntity};
use me_ui::rect_layout::CanvasRect;
use me_ui::{FontKind, TextAlign, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use me_ui_bridge::{CanvasFrame, CanvasNode};

pub(crate) const SNAP_THRESHOLD_PX: f32 = 6.0;
const PARENT_GUIDE_COLOR: [f32; 4] = [0.22, 0.85, 0.98, 0.92];
const SIBLING_GUIDE_COLOR: [f32; 4] = [0.96, 0.34, 0.78, 0.92];
const READOUT_BG: [f32; 4] = [0.08, 0.09, 0.12, 0.90];
const READOUT_BORDER: [f32; 4] = [0.35, 0.70, 0.96, 0.72];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GuideSource { Parent, Sibling }

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SmartGuideLine { pub start: Vec2, pub end: Vec2, pub source: GuideSource }

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RectReadout { pub anchor: Vec2, pub text: String }

#[derive(Default, Debug)]
pub(crate) struct RectGuideOverlay {
    pub lines: Vec<SmartGuideLine>,
    pub readout: Option<RectReadout>,
    pub hovered_anchor: Option<crate::rect_tool::anchors::AnchorHandle>,
    pub active_anchor: Option<crate::rect_tool::anchors::AnchorHandle>,
}

impl RectGuideOverlay {
    pub(crate) fn clear(&mut self) {
        self.lines.clear();
        self.readout = None;
        self.active_anchor = None;
    }
}

#[derive(Clone, Copy, Debug)]
struct AxisTarget { value: f32, span: [f32; 2], source: GuideSource }

#[derive(Clone, Debug, Default)]
pub(crate) struct GuideTargets { x: Vec<AxisTarget>, y: Vec<AxisTarget> }

#[derive(Clone, Copy, Debug)]
pub(crate) struct ParentGuideLine { pub start: Vec2, pub end: Vec2, pub source: GuideSource }

pub(crate) fn collect_targets(
    world: &World, frame: &CanvasFrame, state: &EditorState, entity: Entity, parent: CanvasRect,
) -> GuideTargets {
    let mut targets = GuideTargets::default();
    let (x_span, y_span) = ([parent.min[0], parent.max[0]], [parent.min[1], parent.max[1]]);
    for value in [parent.min[0], (parent.min[0] + parent.max[0]) * 0.5, parent.max[0]] {
        targets.x.push(AxisTarget { value, span: y_span, source: GuideSource::Parent });
    }
    for value in [parent.min[1], (parent.min[1] + parent.max[1]) * 0.5, parent.max[1]] {
        targets.y.push(AxisTarget { value, span: x_span, source: GuideSource::Parent });
    }
    let Some(node) = frame.node(entity) else { return targets };
    let parent_entity = world.get::<ParentEntity>(entity).map(|p| p.0);
    for other in &frame.nodes {
        if other.entity == entity || other.canvas != node.canvas
            || world.get::<ParentEntity>(other.entity).map(|p| p.0) != parent_entity
            || world.get::<TransientSceneEntity>(other.entity).is_some()
            || !state.scene_pickable(other.entity)
        {
            continue;
        }
        let Some(rect) = node_rect_in_parent(node, other) else { continue };
        let (other_x, other_y) = ([rect.min[0], rect.max[0]], [rect.min[1], rect.max[1]]);
        for value in [rect.min[0], (rect.min[0] + rect.max[0]) * 0.5, rect.max[0]] {
            targets.x.push(AxisTarget { value, span: other_y, source: GuideSource::Sibling });
        }
        for value in [rect.min[1], (rect.min[1] + rect.max[1]) * 0.5, rect.max[1]] {
            targets.y.push(AxisTarget { value, span: other_x, source: GuideSource::Sibling });
        }
    }
    targets
}

fn node_rect_in_parent(target_node: &CanvasNode, other: &CanvasNode) -> Option<CanvasRect> {
    let inv = target_node.plane_from_parent.try_inverse()?;
    let (mut min, mut max) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
    for (x, y) in [(-1, -1), (1, -1), (1, 1), (-1, 1)] {
        let local = Vec2::from_array(rect_point(other.local_rect, x, y));
        let in_parent = inv.transform_point2(other.plane_from_local.transform_point2(local));
        if !in_parent.is_finite() { return None; }
        min = min.min(in_parent);
        max = max.max(in_parent);
    }
    Some(CanvasRect { min: min.to_array(), max: max.to_array() })
}

/// Snap `Move` or `Resize` delta against parent & sibling targets and emit alignment guide lines.
pub(crate) fn snap_rect(
    targets: &GuideTargets, area: CanvasRect, delta: Vec2, handle: RectHandle, enabled: bool,
) -> (Vec2, Vec<ParentGuideLine>) {
    if !enabled { return (delta, Vec::new()); }
    let (move_axes, resize_axes) = match handle {
        RectHandle::Move => ([true, true], [0, 0]),
        RectHandle::Resize(x, y) => ([false, false], [x, y]),
        _ => return (delta, Vec::new()),
    };
    let mut out_delta = delta;
    let mut candidate = CanvasRect {
        min: [0, 1].map(|i| area.min[i] + if move_axes[i] || resize_axes[i] < 0 { delta[i] } else { 0.0 }),
        max: [0, 1].map(|i| area.max[i] + if move_axes[i] || resize_axes[i] > 0 { delta[i] } else { 0.0 }),
    };
    let mut lines = Vec::new();
    for axis in 0..2 {
        let probes: Vec<f32> = if move_axes[axis] {
            vec![candidate.min[axis], (candidate.min[axis] + candidate.max[axis]) * 0.5, candidate.max[axis]]
        } else if resize_axes[axis] < 0 { vec![candidate.min[axis]] }
        else if resize_axes[axis] > 0 { vec![candidate.max[axis]] }
        else { continue; };
        let list = if axis == 0 { &targets.x } else { &targets.y };
        let mut best: Option<(f32, AxisTarget)> = None;
        for probe in probes {
            for &target in list {
                let gap = target.value - probe;
                if gap.abs() <= SNAP_THRESHOLD_PX && best.is_none_or(|(old, _)| gap.abs() < old.abs()) {
                    best = Some((gap, target));
                }
            }
        }
        if let Some((gap, target)) = best {
            out_delta[axis] += gap;
            if move_axes[axis] || resize_axes[axis] < 0 { candidate.min[axis] += gap; }
            if move_axes[axis] || resize_axes[axis] > 0 { candidate.max[axis] += gap; }
            let cross = 1 - axis;
            let (s0, s1) = (target.span[0].min(candidate.min[cross]), target.span[1].max(candidate.max[cross]));
            let (start, end) = if axis == 0 {
                (Vec2::new(target.value, s0), Vec2::new(target.value, s1))
            } else {
                (Vec2::new(s0, target.value), Vec2::new(s1, target.value))
            };
            lines.push(ParentGuideLine { start, end, source: target.source });
        }
    }
    (out_delta, lines)
}

pub(crate) fn project_guides(
    frame: &CanvasFrame, node: &CanvasNode, camera_plane: Option<CameraCanvasPlane>, guides: &[ParentGuideLine],
) -> Vec<SmartGuideLine> {
    guides.iter().filter_map(|line| {
        let p0 = node.plane_from_parent.transform_point2(line.start);
        let p1 = node.plane_from_parent.transform_point2(line.end);
        Some(SmartGuideLine {
            start: plane_point(frame, node.canvas, p0.to_array(), camera_plane)?,
            end: plane_point(frame, node.canvas, p1.to_array(), camera_plane)?,
            source: line.source,
        })
    }).collect()
}

pub(crate) fn rect_readout_text(handle: RectHandle, rect: &RectTransform, size: Vec2) -> String {
    match handle {
        RectHandle::Rotate => format!("{:.1}°", rect.rotation_degrees),
        RectHandle::Anchor(anchor) => crate::rect_tool::anchors::anchor_readout(rect, anchor),
        RectHandle::Pivot => format!("Pivot ({:.2}, {:.2})", rect.pivot[0], rect.pivot[1]),
        _ => format!("{:.0} × {:.0} px · ({:.0}, {:.0})", size.x, size.y, rect.anchored_position[0], rect.anchored_position[1]),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn update_drag_guides(
    state: &EditorState, frame: &CanvasFrame, node: &CanvasNode, camera_plane: Option<CameraCanvasPlane>,
    next: &RectTransform, area: CanvasRect, parent: CanvasRect, handle: RectHandle, parent_lines: &[ParentGuideLine],
) {
    let lines = project_guides(frame, node, camera_plane, parent_lines);
    let top_center = node.plane_from_parent.transform_point2(Vec2::new((area.min[0] + area.max[0]) * 0.5, area.max[1]));
    let anchor = plane_point(frame, node.canvas, top_center.to_array(), camera_plane).unwrap_or(Vec2::new(60.0, 40.0));
    let size = me_ui_bridge::rect_spec(next).solve(parent).size();
    let mut overlay = state.rect_guides.borrow_mut();
    overlay.lines = lines;
    overlay.readout = Some(RectReadout { anchor, text: rect_readout_text(handle, next, size) });
}

pub(crate) fn transform_snapped_delta(delta: Vec2, handle: RectHandle, inverse: Mat3) -> Vec2 {
    if handle == RectHandle::Move { delta } else { inverse.transform_vector2(delta) }
}

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, overlay: &RectGuideOverlay) {
    for line in &overlay.lines {
        let color = match line.source { GuideSource::Parent => PARENT_GUIDE_COLOR, GuideSource::Sibling => SIBLING_GUIDE_COLOR };
        named_stroke_segment(tree, parent, viewport, [line.start, line.end], color, 1.0, false, "scene_view::smart_guide");
    }
    let Some(readout) = &overlay.readout else { return };
    if !readout.anchor.is_finite() { return; }
    let height = 20.0;
    let width = (kit::measure(&readout.text, 11.0, FontKind::Mono) + 14.0).min((viewport.width - 8.0).max(24.0));
    let x = (readout.anchor.x - width * 0.5).clamp(4.0, (viewport.width - width - 4.0).max(4.0));
    let y = (readout.anchor.y - height - 10.0).clamp(4.0, (viewport.height - height - 4.0).max(4.0));
    let pill = tree.spawn("scene_view::rect_readout", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([x, y]), width: Some(width), height: Some(height), overlay: true, hit_test_transparent: true,
        fill_color: READOUT_BG, border_color: READOUT_BORDER, border_width: 1.0, corner_radius: 10.0, clip_children: true, ..Default::default()
    });
    let label = kit::text(tree, "scene_view::rect_readout::text", &readout.text, 11.0, pk::WHITE, FontKind::Mono, Some(width - 8.0));
    let style = tree.get(label).unwrap().style;
    tree.set_style(label, UiStyle {
        absolute_pos: Some([4.0, 0.0]), height: Some(height), text_align: TextAlign::Center,
        overlay: true, hit_test_transparent: true, ..style
    });
    tree.add_child(pill, label);
    tree.add_child(parent, pill);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snaps_to_parent_and_sibling_edges_and_respects_disable() {
        let parent = CanvasRect { min: [0.0, 0.0], max: [400.0, 300.0] };
        let sibling = CanvasRect { min: [120.0, 80.0], max: [200.0, 140.0] };
        let moving = CanvasRect { min: [10.0, 80.0], max: [50.0, 120.0] };
        let targets = GuideTargets {
            x: vec![
                AxisTarget { value: parent.min[0], span: [0.0, 300.0], source: GuideSource::Parent },
                AxisTarget { value: sibling.min[0], span: [80.0, 140.0], source: GuideSource::Sibling },
            ],
            y: vec![AxisTarget { value: sibling.max[1], span: [120.0, 200.0], source: GuideSource::Sibling }],
        };
        let (snapped, lines) = snap_rect(&targets, moving, Vec2::new(107.0, 18.0), RectHandle::Move, true);
        assert!((snapped.x - 110.0).abs() < 1e-4 && (snapped.y - 20.0).abs() < 1e-4);
        assert_eq!(lines.len(), 2);
        assert!(lines.iter().all(|line| line.source == GuideSource::Sibling));
        let (free, empty) = snap_rect(&targets, moving, Vec2::new(107.0, 18.0), RectHandle::Move, false);
        assert_eq!(free, Vec2::new(107.0, 18.0));
        assert!(empty.is_empty());
    }

    #[test]
    fn readout_formats_move_rotate_and_anchor() {
        let rect = RectTransform { anchored_position: [120.0, -40.0], rotation_degrees: 45.25, anchor_min: [0.5, 0.5], anchor_max: [0.5, 0.5], ..Default::default() };
        assert_eq!(rect_readout_text(RectHandle::Move, &rect, Vec2::new(240.0, 64.0)), "240 × 64 px · (120, -40)");
        assert_eq!(rect_readout_text(RectHandle::Rotate, &rect, Vec2::new(240.0, 64.0)), "45.2°");
        assert_eq!(rect_readout_text(RectHandle::Anchor(crate::rect_tool::anchors::AnchorHandle::CenterPin), &rect, Vec2::ZERO), "Anchors (0.50, 0.50)");
    }
}
