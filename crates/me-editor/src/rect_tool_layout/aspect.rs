//! Rect Tool ownership and authoring feedback from the solved Canvas frame.

use super::{GuideProjection, hint_width, named_stroke_segment, wrap_position_hint};
use crate::canvas_layout_ui::aspect::{diagnostic_lines, parent_relationship, source_name};
use crate::{kit, theme_ext::pk, viewport_tabs::SCENE_COMPACT_W};
use me_base::Vec2;
use me_ecs::World;
use me_ui::{FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind, rect_layout::contains_pixel};
use me_ui_bridge::CanvasLayoutAxisSource as Source;

#[derive(Clone, Copy, Debug)]
pub(crate) struct RectAccess {
    pub size: [bool; 2],
    pub position: [bool; 2],
    pub grouped: bool,
    pub world_root: bool,
    pub aspect: [bool; 2],
    fitted: bool,
}

impl RectAccess {
    pub fn aspect_active(self) -> bool { self.aspect.contains(&true) }
    pub fn fitted(self) -> bool { self.fitted }
    pub fn use_recovery(self) -> bool { self.aspect_active() || (!self.grouped && !self.fitted) }
    pub fn recovery_axes(self, collapsed: [bool; 2]) -> [bool; 2] {
        [0, 1].map(|axis| self.use_recovery() && (!self.world_root || self.aspect_active()) && collapsed[axis] && self.size[axis])
    }
}

impl GuideProjection<'_> {
    pub(crate) fn access(self) -> RectAccess {
        let entity = self.node.entity;
        let group = self.frame.layout_driver(entity);
        let fitted = self.fitted_axes();
        let mut access = RectAccess {
            size: [0, 1].map(|axis| !fitted[axis] && !group.is_some_and(|driver| driver.control_axes[axis])),
            position: [group.is_none(); 2],
            grouped: group.is_some(),
            world_root: entity == self.node.canvas,
            aspect: [false; 2],
            fitted: fitted.contains(&true),
        };
        if let Some(status) = self.frame.aspect_fit_status(entity) {
            access.size = status.size_sources.map(|source| source == Source::AuthoredRect);
            access.position = status.position_sources.map(|source| source == Source::AuthoredRect);
            access.aspect = status.size_sources.map(|source| source == Source::AspectRatioFitter);
        }
        access
    }

    pub(crate) fn aspect_locks(self, access: RectAccess, collapsed: [bool; 2]) -> impl Iterator<Item = Vec2> {
        [(0, -1), (0, 1), (1, -1), (1, 1)].into_iter().filter_map(move |(axis, side)| {
            if !access.aspect[axis] || (side < 0 && collapsed[axis]) || (axis == 1 && access.aspect[0] && collapsed == [true; 2]) { return None; }
            let (x, y) = if axis == 0 { (side, 0) } else { (0, side) };
            let local = super::rect_point(self.node.local_rect, x, y);
            let point = self.point(local)?;
            // Separate the lock from a coincident pivot or zero-size recovery grip.
            let point = if (!access.world_root || access.recovery_axes(collapsed).contains(&true)) && self.point([0.0; 2]).is_some_and(|pivot| pivot.distance(point) < 8.0) {
                let step = self.point((Vec2::from_array(local) + Vec2::new(f32::from(x), f32::from(y))).to_array())?;
                point + (step - point).try_normalize()? * 10.0
            } else { point };
            contains_pixel(self.viewport, point.to_array()).then_some(point)
        })
    }

    pub(crate) fn draw_aspect_feedback(self, tree: &mut UiTree, parent: UiNodeId, world: &World, occupied: &mut Vec<UiRect>, top: f32, safe_viewport: UiRect) {
        let Some(status) = self.frame.aspect_fit_status(self.node.entity) else { return };
        if status.issue.is_some() {
            let diagnostic = diagnostic_lines(world, status);
            let mut rows: Vec<_> = diagnostic.iter().map(String::as_str).collect();
            if let Some(first) = rows.first_mut() && let Some(reason) = first.strip_prefix("Aspect inactive · ") {
                *first = reason;
                rows.insert(0, "Aspect inactive");
            }
            draw_hint(tree, parent, safe_viewport, occupied, top, &rows, pk::WARN);
            return;
        }
        if !status.size_sources.contains(&Source::AspectRatioFitter) { return; }
        let parent_fit = status.position_sources == [Source::AspectRatioFitter; 2];
        if parent_fit && let Some(node) = status.parent.and_then(|entity| self.frame.node(entity)) {
            let parent_projection = Self { node, ..self };
            let quad = parent_projection.quad(node.local_rect);
            for i in 0..quad.len() {
                if let (Some(a), Some(b)) = (quad[i], quad[(i + 1) % quad.len()]) {
                    named_stroke_segment(tree, parent, self.viewport, [a, b], pk::IC_CANVAS, 1.0, true, "scene_view::aspect_parent_stroke");
                }
            }
        }
        let size = status.unscrolled_rect.size();
        let zero = if size.x <= 0.0 || size.y <= 0.0 { "Zero size" } else { "" };
        let source = status.position_sources[0];
        let position = if source == Source::AuthoredRect { String::new() } else { format!("Position driven by {}", source_name(source)) };
        let relation = parent_relationship(status.mode).unwrap_or("");
        draw_hint(tree, parent, safe_viewport, occupied, top, &[relation, &position, zero], pk::IC_CANVAS);
    }
}

pub(crate) fn draw_aspect_lock(tree: &mut UiTree, parent: UiNodeId, point: Vec2) {
    let marker = tree.spawn("scene_view::aspect_locked", WidgetKind::Panel, UiStyle {
        absolute_pos: Some((point - Vec2::splat(3.0)).to_array()), width: Some(6.0), height: Some(6.0), overlay: true,
        corner_radius: 0.0, hit_test_transparent: true, ..Default::default()
    });
    tree.add_child(parent, marker);
    for [x, y, width] in [[2.0, 0.0, 2.0], [1.0, 1.0, 1.0], [4.0, 1.0, 1.0], [0.0, 2.0, 1.0], [5.0, 2.0, 1.0],
        [0.0, 3.0, 1.0], [5.0, 3.0, 1.0], [1.0, 4.0, 1.0], [4.0, 4.0, 1.0], [2.0, 5.0, 2.0]] {
        let edge = tree.spawn("scene_view::aspect_locked::outline", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([x, y]), width: Some(width), height: Some(1.0), fill_color: pk::IC_CANVAS, overlay: true,
            corner_radius: 0.0, hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(marker, edge);
    }
}

fn draw_hint(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, occupied: &mut Vec<UiRect>, top: f32, text: &[&str], color: [f32; 4]) {
    let available_w = viewport.width - 32.0;
    let safe_y = top.max(if viewport.width >= SCENE_COMPACT_W { 44.0 } else { 6.0 });
    let mut lines = Vec::new();
    for line in text.iter().flat_map(|text| text.lines()).filter(|line| !line.is_empty()) {
        if hint_width(line) <= available_w { lines.push(line.to_owned()); }
        else if let Some((first, second)) = wrap_position_hint(line, available_w) { lines.extend([first, second]); }
    }
    if lines.is_empty() { return; }
    let width = lines.iter().map(|line| hint_width(line)).fold(0.0, f32::max) + 16.0;
    let height = lines.len() as f32 * 14.0 + 6.0;
    let mut y = viewport.height - height - 6.0;
    for rect in occupied.iter().filter(|rect| rect.x < 8.0 + width && rect.x + rect.width > 8.0) {
        if y < rect.y + rect.height && y + height > rect.y { y = rect.y - height - 4.0; }
    }
    if y < safe_y { return; }
    let bar = tree.spawn("scene_view::aspect_hint", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([8.0, y]), width: Some(width), height: Some(height), overlay: true,
        fill_color: pk::CANVAS, border_color: color, border_width: 1.0, corner_radius: 4.0,
        pad: Some([8.0, 3.0, 8.0, 3.0]), gap: 0.0, hit_test_transparent: true, ..Default::default()
    });
    tree.add_child(parent, bar);
    occupied.push(UiRect { x: 8.0, y, width, height });
    for text in lines {
        let line = kit::text(tree, "scene_view::aspect_hint::text", &text, 11.0, color, FontKind::Sans, Some(width - 16.0));
        tree.set_style(line, UiStyle { height: Some(14.0), flex_shrink: 0.0, hit_test_transparent: true, ..tree.get(line).unwrap().style });
        tree.add_child(bar, line);
    }
}
