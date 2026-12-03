//! Scene RectMask2D geometry and paint from each mask's own production clip.

use super::{rgba, selected_masks};
use crate::canvas_scene_camera::CameraCanvasPlane;
use crate::rect_tool_layout::patterned_stroke_segment;
use crate::rect_tool_projection::{corners, node_point, plane_point, scene_camera_plane};
use crate::state::EditorState;
use me_base::{Mat4, Vec2};
use me_ecs::World;
use me_gpu::{OrderedPrimitive, OrderedQuad, ProjectedQuad};
use me_scene::{RectMask2D, SceneName};
use me_ui::rect_layout::CanvasRect;
use me_ui::{FontKind, UiNodeId, UiRect, UiStyle, UiTree};
use me_ui_bridge::{CanvasFrame, CanvasNode};

pub(crate) const STROKE_PREFIX: &str = "scene_view::mask_clip::";
const HOST: [f32; 4] = rgba(0x528BFF80);
const HARD: [f32; 4] = rgba(0x3FB950FF);
const END: [f32; 4] = rgba(0x87E4B7FF);
const BAND_STEPS: u32 = 12;

#[derive(Clone, Copy)]
struct SoftAxis { width: f32, ends: [f32; 2] }

fn soft_axis(rect: CanvasRect, axis: usize, value: u32) -> Option<SoftAxis> {
    let [min, max] = [rect.min[axis], rect.max[axis]];
    let half = (max - min) * 0.5;
    let width = (value.min(1024) as f32).min(half);
    if width <= 0.0 { return None; }
    let ends = if width == half { [min + half; 2] } else { [min + width, max - width] };
    Some(SoftAxis { width, ends })
}

fn own_rect(frame: &CanvasFrame, node: &CanvasNode, mask: &RectMask2D) -> Option<CanvasRect> {
    if !mask.enabled || node.local_from_plane.is_none() { return None; }
    // An enabled RectMask2D inserts its own Canvas-plane AABB, including same-node Image clipping.
    let clip = frame.own_rect_clip(node.entity)?;
    (clip.plane_to_local.is_some() && clip.rect.size().cmpgt(Vec2::ZERO).all()).then_some(clip.rect)
}

pub(crate) fn append_bands(frame: &CanvasFrame, world: &World, state: &EditorState, out: &mut Vec<OrderedPrimitive>) {
    if state.tools.frame_dbg.frozen(0) { return; }
    for (node, mask) in selected_masks(frame, world, state) {
        let Some(rect) = own_rect(frame, node, mask) else { continue; };
        let camera_plane = scene_camera_plane(world, frame, node.canvas, state.scene_is_2d);
        let projection = camera_plane.map(|plane| { let (matrix, clip) = plane.render_projection(); (matrix, Some(clip)) })
            .or_else(|| frame.plane_to_clip(node.canvas).map(|matrix| (matrix, None)));
        let Some((projection, clip)) = projection else { continue; };
        for (axis, value) in mask.softness.into_iter().enumerate() {
            let Some(soft) = soft_axis(rect, axis, value) else { continue; };
            for (edge, end) in [rect.min[axis], rect.max[axis]].into_iter().zip(soft.ends) {
                append_band(out, rect, axis, edge, end, projection, clip);
            }
        }
    }
}

fn append_band(out: &mut Vec<OrderedPrimitive>, rect: CanvasRect, axis: usize, edge: f32, end: f32, projection: Mat4, clip: Option<[f32; 4]>) {
    // Project the strips through the same homogeneous transform as Canvas paint. Each strip
    // is bounded by the projected edges, including when the two sides converge in perspective.
    let step = |index| edge + (end - edge) * (index as f32 / BAND_STEPS as f32);
    for i in 0..BAND_STEPS {
        let mut strip = rect;
        let [a, b] = [step(i), if i + 1 == BAND_STEPS { end } else { step(i + 1) }];
        strip.min[axis] = a.min(b);
        strip.max[axis] = a.max(b);
        let mut color = HARD;
        color[3] = 0.23 * (1.0 - (i as f32 + 0.5) / BAND_STEPS as f32);
        let size = strip.size();
        let quad = OrderedQuad::solid([strip.min[0], strip.min[1], size.x, size.y], color, 0.0, None);
        if let Some(quad) = ProjectedQuad::new(quad, Mat4::IDENTITY, projection, &[], clip) { out.push(OrderedPrimitive::Projected(quad)); }
    }
}

pub(super) fn draw_guides(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, frame: &CanvasFrame, node: &CanvasNode, mask: &RectMask2D, world: &World, camera_plane: Option<CameraCanvasPlane>, legend_y: &mut f32) {
    let project = |p| plane_point(frame, node.canvas, p, camera_plane);
    let host = corners(node.local_rect).map(|p| node_point(frame, node.entity, p, camera_plane));
    let rect = own_rect(frame, node, mask);
    let hard = rect.map_or([None; 4], |rect| corners(rect).map(project));
    let hard_edges = edges(hard);
    let mut show_host = false;
    for host_edge in edges(host).into_iter().flatten() {
        for edge in uncovered(host_edge, hard_edges).into_iter().flatten() {
            show_host = true;
            patterned_stroke_segment(tree, parent, viewport, edge, HOST, 1.0, Some([4.0, 4.0]), "scene_view::mask_clip::host");
        }
    }
    for edge in hard_edges.into_iter().flatten() {
        patterned_stroke_segment(tree, parent, viewport, edge, HARD, 1.5, Some([10.0, 5.0]), "scene_view::mask_clip::hard");
    }
    let axes = [0, 1].map(|axis| rect.and_then(|rect| soft_axis(rect, axis, mask.softness[axis])));
    if let Some(rect) = rect {
        for (axis, soft) in axes.into_iter().enumerate() {
            let Some(soft) = soft else { continue; };
            for end in endpoints(soft) {
                let edge = [rect.min, rect.max].map(|mut p| { p[axis] = end; project(p) });
                if let [Some(a), Some(b)] = edge {
                    patterned_stroke_segment(tree, parent, viewport, [a, b], END, 1.0, Some([1.0, 3.0]), "scene_view::mask_clip::end");
                }
            }
        }
    }
    if show_host || rect.is_some() {
        let name = world.get::<SceneName>(node.entity).map_or_else(|| format!("RectMask2D #{}", node.entity.index()), |name| name.0.clone());
        let widths = ["X Left/Right", "Y Top/Bottom"].into_iter().zip(axes).filter_map(|(label, soft)| Some(format!("{label} {:.1} px", soft?.width)));
        let items = [show_host.then_some("Host"), rect.map(|_| "Hard edge")].into_iter().flatten().map(str::to_owned).chain(widths);
        legend(tree, parent, viewport, legend_y, name, items);
    }
}

fn endpoints(soft: SoftAxis) -> impl Iterator<Item = f32> {
    let [a, b] = soft.ends;
    std::iter::once(a).chain((a != b).then_some(b))
}

fn edges(quad: [Option<Vec2>; 4]) -> [Option<[Vec2; 2]>; 4] {
    std::array::from_fn(|i| quad[i].zip(quad[(i + 1) % 4]).map(|(a, b)| [a, b]))
}

fn uncovered([a, b]: [Vec2; 2], hard: [Option<[Vec2; 2]>; 4]) -> [Option<[Vec2; 2]>; 2] {
    let delta = b - a;
    let Some(direction) = delta.try_normalize() else { return [None; 2]; };
    let len = delta.length();
    for [c, d] in hard.into_iter().flatten() {
        if [c, d].into_iter().any(|p| (p - a).perp_dot(direction).abs() > 0.01) { continue; }
        let [u, v] = [c, d].map(|p| (p - a).dot(direction));
        let lo = u.min(v).max(0.0);
        let hi = u.max(v).min(len);
        if lo < hi { return [(lo > 0.01).then_some([a, a + direction * lo]), (hi < len - 0.01).then_some([a + direction * hi, b])]; }
    }
    [Some([a, b]), None]
}

fn legend(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, y: &mut f32, name: String, items: impl Iterator<Item = String>) {
    let max_width = viewport.width - 16.0;
    if max_width <= 0.0 { return; }
    let measure = |text: &str| crate::kit::measure(text, 11.0, FontKind::Sans) + 12.0;
    let mut rows = Vec::new();
    let mut row = name;
    for item in items {
        let joined = format!("{row} · {item}");
        if measure(joined.as_str()) <= max_width { row = joined; }
        else { rows.push(row); row = item; }
    }
    rows.push(row);
    if *y - 19.0 * (rows.len() as f32) < 4.0 { return; }
    for row in rows.iter().rev() {
        *y -= 19.0;
        let label = crate::kit::text(tree, "scene_view::mask_clip_legend", row, 11.0, END, FontKind::Sans, Some(measure(row.as_str()).min(max_width)));
        tree.set_style(label, UiStyle { absolute_pos: Some([8.0, *y]), height: Some(17.0), overlay: true, corner_radius: 0.0,
            fill_color: rgba(0x14171CF2), hit_test_transparent: true, pad: Some([6.0, 0.0, 6.0, 0.0]), ..tree.get(label).unwrap().style });
        tree.add_child(parent, label);
    }
}

#[cfg(test)]
mod tests;
