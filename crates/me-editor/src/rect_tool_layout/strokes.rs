//! Shared pixel-precise Scene guide strokes.

use super::{UiNodeId, UiRect, UiStyle, UiTree, Vec2, WidgetKind};
use me_ui::UiNode;

pub(crate) fn outline(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, quad: [Option<Vec2>; 4], color: [f32; 4], dashed: bool) {
    stroke_quad(tree, parent, viewport, quad, color, if dashed { 1.0 } else { 1.5 }, dashed);
}

pub(crate) fn stroke_quad(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, quad: [Option<Vec2>; 4], color: [f32; 4], thickness: f32, dashed: bool) {
    for i in 0..4 {
        if let (Some(a), Some(b)) = (quad[i], quad[(i + 1) % 4]) {
            stroke_segment(tree, parent, viewport, [a, b], color, thickness, dashed);
        }
    }
}

pub(crate) fn segment(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, a: Vec2, b: Vec2, color: [f32; 4], dashed: bool) {
    stroke_segment(tree, parent, viewport, [a, b], color, if dashed { 1.0 } else { 1.5 }, dashed);
}

pub(crate) fn stroke_segment(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, [a, b]: [Vec2; 2], color: [f32; 4], thickness: f32, dashed: bool) {
    named_stroke_segment(tree, parent, viewport, [a, b], color, thickness, dashed, STROKE);
}

pub(crate) fn named_stroke_segment(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, [a, b]: [Vec2; 2], color: [f32; 4], thickness: f32, dashed: bool, name: &str) {
    patterned_stroke_segment(tree, parent, viewport, [a, b], color, thickness, dashed.then_some([6.0, 6.0]), name);
}

pub(crate) fn patterned_stroke_segment(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, [a, b]: [Vec2; 2], color: [f32; 4], thickness: f32, pattern: Option<[f32; 2]>, name: &str) {
    phased_stroke_segment(tree, parent, viewport, [a, b], color, thickness, pattern, 0.0, name);
}

pub(crate) fn phased_stroke_segment(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, [a, b]: [Vec2; 2], color: [f32; 4], thickness: f32, pattern: Option<[f32; 2]>, phase: f32, name: &str) {
    let delta = b - a;
    let length = delta.length();
    if !length.is_finite() || length <= f32::EPSILON { return; }
    let min = Vec2::new(viewport.x, viewport.y);
    let max = min + Vec2::new(viewport.width, viewport.height);
    let mut enter: f32 = 0.0;
    let mut exit: f32 = 1.0;
    for i in 0..2 {
        if delta[i].abs() < 1e-6 {
            if a[i] < min[i] || a[i] > max[i] { return; }
        } else {
            let lo = (min[i] - a[i]) / delta[i];
            let hi = (max[i] - a[i]) / delta[i];
            enter = enter.max(lo.min(hi));
            exit = exit.min(lo.max(hi));
        }
    }
    if enter >= exit { return; }
    let axis = usize::from(delta.y.abs() > delta.x.abs());
    let cross = 1 - axis;
    let direction = delta / length;
    let axis_aligned = direction[cross].abs() < 1e-6;
    let depth = thickness / direction[axis].abs();
    let end = exit * length;
    let mut step = enter * length;
    while step < end {
        let mut dash_end = end;
        if let Some([dash, gap]) = pattern {
            let period = dash + gap;
            let cycle = ((step + phase) / period).floor() * period - phase;
            let dash_stop = cycle + dash;
            if step >= dash_stop {
                let next = (cycle + period).min(end);
                if next <= step { break; }
                step = next;
                continue;
            }
            dash_end = end.min(dash_stop);
        }
        let next = if axis_aligned { dash_end } else { (step + 1.0 / direction[axis].abs()).min(dash_end) };
        if next <= step { break; }
        let center = a + direction * ((step + next) * 0.5);
        let mut size = Vec2::splat(depth);
        size[axis] = (next - step) * direction[axis].abs();
        let pos = center - size * 0.5;
        let id = tree.spawn(name, WidgetKind::Panel, UiStyle {
            absolute_pos: Some(pos.to_array()), width: Some(size.x), height: Some(size.y), overlay: true,
            fill_color: color, corner_radius: 0.0, hit_test_transparent: name.starts_with("scene_view::polygon_") || name.starts_with(crate::composite_scene::STROKE_PREFIX)
                || name.starts_with(crate::canvas_clip_gizmos::STROKE_PREFIX) || name.starts_with(crate::sprite_shape_gizmo::STROKE_PREFIX)
                || matches!(name, "scene_view::aspect_parent_stroke" | crate::scene_ik2d_overlay::STROKE
                    | "MoveGroup2DX" | "MoveGroup2DY"), ..Default::default()
        });
        tree.add_child(parent, id);
        step = next;
    }
}

const STROKE: &str = "scene_view::layout_stroke";

pub(crate) fn stroke_rect(tree: &UiTree, node: &UiNode) -> Option<UiRect> {
    // Keep projected strokes at subpixel precision after Taffy rounds the dock layout.
    if !node.name.starts_with("scene_view::") { return None; }
    let polygon = node.name.starts_with("scene_view::polygon_") && node.name != "scene_view::polygon_label";
    if !polygon && !matches!(node.name.as_str(), STROKE | "scene_view::nav_stroke" | "scene_view::aspect_parent_stroke" | crate::scene_sprite_mask_overlay::STROKE | crate::scene_ik2d_overlay::STROKE) && !node.name.starts_with(crate::camera_follow_gizmos::STROKE) && !node.name.starts_with("scene_view::skin_") && !node.name.starts_with("scene_view::fill_guide::") && !node.name.starts_with("scene_view::cge::") && !node.name.starts_with("scene_view::im_")
        && !node.name.starts_with(crate::composite_scene::STROKE_PREFIX) && !node.name.starts_with(crate::canvas_clip_gizmos::STROKE_PREFIX)
        && !node.name.starts_with(crate::sprite_shape_gizmo::STROKE_PREFIX) { return None; }
    let bounds = tree.get(node.parent?)?.computed_rect;
    let [x, y] = node.style.absolute_pos?;
    Some(UiRect { x: bounds.x + x, y: bounds.y + y, width: node.style.width?, height: node.style.height? })
}

pub(crate) fn apply_stroke_rects(tree: &mut UiTree, strokes: Vec<(UiNodeId, UiRect)>) {
    for (id, rect) in strokes {
        if let Some(node) = tree.get_mut(id) { node.computed_rect = rect; }
    }
}

#[cfg(test)]
pub(crate) fn finalize_strokes(tree: &mut UiTree) {
    let strokes = tree.iter().filter_map(|(id, node)| stroke_rect(tree, node).map(|rect| (id, rect))).collect();
    apply_stroke_rects(tree, strokes);
}
