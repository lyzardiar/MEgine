//! Fitted-axis handles share the Scene's projected edge positions.

use super::{CanvasLayoutAxisSource, GuideProjection, UiNodeId, UiStyle, UiTree, Vec2, WidgetKind, pk, rect_point, stroke_segment};

impl GuideProjection<'_> {
    pub(crate) fn fitted_axes(self) -> [bool; 2] {
        [0, 1].map(|axis| self.frame.layout_axis(self.node.entity, axis).is_some_and(|info| info.source == CanvasLayoutAxisSource::SelfFitter))
    }

    pub(crate) fn fitted_edges(self) -> impl Iterator<Item = (usize, i8, Vec2, Option<Vec2>)> {
        let fitted = self.fitted_axes();
        [(0, -1), (0, 1), (1, -1), (1, 1)].into_iter().filter_map(move |(axis, side)| {
            if !fitted[axis] { return None; }
            let (x, y) = if axis == 0 { (side, 0) } else { (0, side) };
            let local = rect_point(self.node.local_rect, x, y);
            let point = self.point(local)?;
            let outward = Vec2::new(f32::from(x), f32::from(y));
            let direction = self.point((Vec2::from_array(local) + outward).to_array()).and_then(|p| (p - point).try_normalize());
            let near_pivot = self.node.entity != self.node.canvas && self.point([0.0; 2]).is_some_and(|pivot| pivot.distance(point) < 7.0);
            let point = if near_pivot { point + direction.unwrap_or(Vec2::ZERO) * 9.0 } else { point };
            Some((axis, side, point, direction))
        })
    }

    pub(crate) fn draw_fit(self, tree: &mut UiTree, parent: UiNodeId, pivot: [f32; 2]) {
        for (axis, side, point, direction) in self.fitted_edges() {
            if point.x >= 0.0 && point.y >= 0.0 && point.x <= self.viewport.width && point.y <= self.viewport.height {
                diamond(tree, parent, point);
            }
            let growth = if side < 0 { pivot[axis] } else { 1.0 - pivot[axis] };
            if growth <= f32::EPSILON { continue; }
            let Some(direction) = direction else { continue; };
            let base = point + direction * 4.0;
            let tip = base + direction * (5.0 + growth * 5.0);
            let back = tip - direction * 3.0;
            let wing = direction.perp() * 2.5;
            let arrow = tree.spawn("scene_view::fit_arrow", WidgetKind::Panel, UiStyle {
                absolute_pos: Some([0.0; 2]), width: Some(0.0), height: Some(0.0), overlay: true, corner_radius: 0.0, ..Default::default()
            });
            tree.add_child(parent, arrow);
            for line in [[base, tip], [back + wing, tip], [back - wing, tip]] {
                stroke_segment(tree, arrow, self.viewport, line, pk::IC_CANVAS, 1.0, false);
            }
        }
    }
}

fn diamond(tree: &mut UiTree, parent: UiNodeId, point: Vec2) {
    let marker = tree.spawn("scene_view::fit_locked", WidgetKind::Panel, UiStyle {
        absolute_pos: Some((point - Vec2::splat(3.0)).to_array()), width: Some(6.0), height: Some(6.0), overlay: true, corner_radius: 0.0, ..Default::default()
    });
    // One-pixel rows keep the diagonal outline square at native UI scale.
    for (y, width) in [2.0, 4.0, 6.0, 6.0, 4.0, 2.0].into_iter().enumerate() {
        let row = tree.spawn("scene_view::fit_locked::outline", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([(6.0 - width) * 0.5, y as f32]), width: Some(width), height: Some(1.0),
            overlay: true, fill_color: pk::IC_CANVAS, corner_radius: 0.0, ..Default::default()
        });
        tree.add_child(marker, row);
        if (1..5).contains(&y) {
            let fill = tree.spawn("scene_view::fit_locked::fill", WidgetKind::Panel, UiStyle {
                absolute_pos: Some([1.0, 0.0]), width: Some(width - 2.0), height: Some(1.0),
                overlay: true, fill_color: [0.0, 0.0, 0.0, 1.0], corner_radius: 0.0, ..Default::default()
            });
            tree.add_child(row, fill);
        }
    }
    tree.add_child(parent, marker);
}
