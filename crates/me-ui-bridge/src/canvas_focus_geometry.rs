//! Clipped physical-pixel bounds shared by focus search and IME placement.

use crate::{CanvasFrame, CanvasNode};
use bevy_ecs::prelude::Entity;
use me_base::{Vec2, Vec4};
use me_ui::{UiRect, focus_nav::is_focus_rect};
use me_ui::rect_layout::{CanvasRect, intersect_rect};

impl CanvasFrame {
    pub fn clipped_screen_rect(&self, entity: Entity) -> Option<UiRect> {
        let node = self.node(entity)?;
        let visible = self.clipped_node_rect(node)?;
        self.mask_visible(node, visible).then_some(visible)
    }

    pub(crate) fn clipped_node_rect(&self, node: &CanvasNode) -> Option<UiRect> {
        let rect = if node.legacy { node.target_rect } else { node.local_rect.top_down() };
        self.clipped_paint_rect(node, rect)
    }

    /// The input uses the same paint space as its draw command.
    pub(crate) fn clipped_paint_rect(&self, node: &CanvasNode, rect: UiRect) -> Option<UiRect> {
        if node.clipped_out || node.local_from_plane.is_none() || !is_focus_rect(rect) { return None; }
        let clip = node.clip?;
        let viewport = self.view()?.viewport;
        let target = if node.legacy {
            intersect_rect(rect, clip)?
        } else {
            let root = self.roots[node.root_index];
            let right = rect.x + rect.width;
            let bottom = -rect.y - rect.height;
            let mut polygon: Vec<_> = [[rect.x, bottom], [right, bottom], [right, -rect.y], [rect.x, -rect.y]]
                .map(|p| node.paint_to_plane.transform_point2(p.into())).into();
            let mut scratch = Vec::new();
            for mask in self.clips().chain(node.clip_chain) {
                let to_local = mask.plane_to_local?;
                if !clip_rect(&mut polygon, &mut scratch, mask.rect, |p| to_local.transform_point2(p)) { return None; }
            }
            let project = |p: Vec2| root.projection.plane_to_clip * Vec4::new(p.x, p.y, 0.0, 1.0);
            // Clip in homogeneous space before perspective division, including near/far planes.
            for plane in [Vec4::W + Vec4::X, Vec4::W - Vec4::X, Vec4::W + Vec4::Y, Vec4::W - Vec4::Y, Vec4::Z, Vec4::W - Vec4::Z] {
                if !clip_edge(&mut polygon, &mut scratch, |p| plane.dot(project(p))) { return None; }
            }
            let mut target: Vec<_> = polygon.into_iter().map(|p| root.projection.project(p)).collect::<Option<_>>()?;
            let visible = CanvasRect { min: [clip.x, clip.y], max: [clip.x + clip.width, clip.y + clip.height] };
            if !clip_rect(&mut target, &mut scratch, visible, |p| p) { return None; }
            polygon_bounds(&target)?
        };
        let [x, y] = viewport.target_to_window([target.x, target.y])?;
        let [right, bottom] = viewport.target_to_window([target.x + target.width, target.y + target.height])?;
        let rect = UiRect { x, y, width: right - x, height: bottom - y };
        is_focus_rect(rect).then_some(rect)
    }
}

fn clip_rect(polygon: &mut Vec<Vec2>, scratch: &mut Vec<Vec2>, rect: CanvasRect, map: impl Fn(Vec2) -> Vec2) -> bool {
    for axis in 0..2 {
        if !clip_edge(polygon, scratch, |p| map(p)[axis] - rect.min[axis])
            || !clip_edge(polygon, scratch, |p| rect.max[axis] - map(p)[axis]) { return false; }
    }
    true
}

fn clip_edge(polygon: &mut Vec<Vec2>, scratch: &mut Vec<Vec2>, distance: impl Fn(Vec2) -> f32) -> bool {
    let Some(&last) = polygon.last() else { return false; };
    scratch.clear();
    let mut prev = last;
    let mut previous = distance(prev);
    for &point in polygon.iter() {
        let current = distance(point);
        if !current.is_finite() || !previous.is_finite() { return false; }
        if (previous >= 0.0) != (current >= 0.0) {
            scratch.push(prev.lerp(point, previous / (previous - current)));
        }
        if current >= 0.0 { scratch.push(point); }
        prev = point;
        previous = current;
    }
    std::mem::swap(polygon, scratch);
    polygon.len() >= 3
}

fn polygon_bounds(points: &[Vec2]) -> Option<UiRect> {
    let &origin = points.first()?;
    if !points[1..].windows(2).any(|edge| (edge[0] - origin).perp_dot(edge[1] - origin) != 0.0) { return None; }
    let min = points.iter().copied().fold(origin, Vec2::min);
    let max = points.iter().copied().fold(origin, Vec2::max);
    Some(UiRect { x: min.x, y: min.y, width: max.x - min.x, height: max.y - min.y })
}
