//! Scene guides and editable handles for the shared Canvas auto-layout frame.

use crate::canvas_scene_camera::CameraCanvasPlane;
use crate::kit;
use crate::rect_tool::{HANDLES, RectHandle, snap_delta};
use crate::rect_tool_projection::{corners, node_point, plane_point, rect_point};
use crate::state::EditorState;
use crate::theme_ext::pk;
use crate::viewport_tabs::SCENE_COMPACT_W;
use me_base::Vec2;
use me_ecs::{Entity, World};
use me_scene::{LayoutGroupKind, RectTransform, SceneName, UiImage, UiLayoutGroup};
use me_ui::rect_layout::CanvasRect;
use me_ui::{FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use me_ui_bridge::{CanvasFrame, CanvasLayoutAxisSource, CanvasNode, LayoutGroupInfo};

#[path = "rect_tool_layout/content_fit.rs"]
mod content_fit;

#[derive(Clone, Copy)]
pub(crate) struct GuideProjection<'a> {
    pub frame: &'a CanvasFrame,
    pub node: &'a CanvasNode,
    pub viewport: UiRect,
    pub camera_plane: Option<CameraCanvasPlane>,
}

impl GuideProjection<'_> {
    pub fn point(self, local: [f32; 2]) -> Option<Vec2> { node_point(self.frame, self.node.entity, local, self.camera_plane) }

    pub fn quad(self, rect: CanvasRect) -> [Option<Vec2>; 4] { corners(rect).map(|p| self.point(p)) }

    pub fn resize_points(self, control: Option<[bool; 2]>, collapsed: [bool; 2]) -> impl Iterator<Item = (i8, i8, Vec2)> {
        let fitted = self.fitted_axes();
        HANDLES.into_iter().filter_map(move |(x, y)| {
            let locked = control.unwrap_or(if fitted.contains(&true) { [false; 2] } else { collapsed });
            let locked = [0, 1].map(|axis| locked[axis] || fitted[axis]);
            if (x != 0 && locked[0]) || (y != 0 && locked[1]) { return None; }
            let local = rect_point(self.node.local_rect, x, y);
            let mut point = self.point(local)?;
            // Keep editable edges reachable when an axis collapses or the pivot sits on a grip.
            let near_pivot = (control.is_some() || fitted.contains(&true)) && self.point([0.0; 2]).is_some_and(|p| p.distance(point) < 8.0);
            let offset = Vec2::new(if near_pivot || collapsed[0] { f32::from(x) } else { 0.0 }, if near_pivot || collapsed[1] { f32::from(y) } else { 0.0 });
            if offset != Vec2::ZERO {
                let projected_step = self.point((Vec2::from_array(local) + offset).to_array())?;
                point += (projected_step - point).try_normalize()? * 12.0;
            }
            Some((x, y, point))
        })
    }

    pub fn draw_group(self, tree: &mut UiTree, parent: UiNodeId, world: &World, info: LayoutGroupInfo, occupied: &mut Vec<UiRect>) {
        let Some(group) = world.get::<UiLayoutGroup>(self.node.entity) else { return };
        let stroke = [pk::IC_CANVAS[0], pk::IC_CANVAS[1], pk::IC_CANVAS[2], 0.35];
        for node in &self.frame.nodes {
            if self.frame.layout_driver(node.entity).is_some_and(|driver| driver.parent == self.node.entity)
                && let Some(slot) = self.frame.layout_slot(node.entity)
            {
                stroke_quad(tree, parent, self.viewport, self.quad(slot), stroke, 1.0, false);
            }
        }
        let pad = group.padding;
        if [pad.left, pad.right, pad.top, pad.bottom].into_iter().any(|v| v.is_finite() && v > 0.0) {
            outline(tree, parent, self.viewport, self.quad(info.inner), pk::IC_CANVAS, true);
        }
        let label = match group.kind {
            LayoutGroupKind::Horizontal(_) => format!("Horizontal · {} items", info.participating),
            LayoutGroupKind::Vertical(_) => format!("Vertical · {} items", info.participating),
            LayoutGroupKind::Grid(_) => {
                let [cols, rows] = info.grid.unwrap_or([0, 0]);
                format!("Grid · {cols}×{rows}")
            }
        };
        if let Some(p) = self.point(rect_point(self.node.local_rect, -1, 1)) {
            let name = format!("scene_view::layout::{}", self.node.entity.to_bits());
            place_label(tree, parent, self.viewport, occupied, p, (&name, &label), (pk::IC_CANVAS, true, true));
        }
    }

    pub fn draw_clips(self, tree: &mut UiTree, parent: UiNodeId, world: &World) {
        for clip in self.frame.clips().chain(self.node.clip_chain) {
            let Some(to_plane) = clip.plane_to_local.and_then(|matrix| matrix.try_inverse()) else { continue };
            let quad = corners(clip.rect).map(|p| plane_point(self.frame, self.node.canvas, to_plane.transform_point2(p.into()).to_array(), self.camera_plane));
            outline(tree, parent, self.viewport, quad, pk::IC_CANVAS, true);
        }
        if world.get::<UiImage>(self.node.entity).is_some_and(|image| image.clip_children) {
            outline(tree, parent, self.viewport, self.quad(self.node.local_rect), pk::IC_CANVAS, true);
        }
    }
}

pub(crate) fn edit_driven_rect(rect: &mut RectTransform, area: CanvasRect, parent: CanvasRect, mut delta: Vec2, handle: RectHandle, shift: bool, snap: Option<Vec2>) {
    let size = area.size();
    let RectHandle::Resize(x, y) = handle else {
        if handle == RectHandle::Pivot {
            rect.pivot = (Vec2::from_array(rect.pivot) + delta / size.max(Vec2::splat(0.001))).clamp(Vec2::ZERO, Vec2::ONE).to_array();
        }
        return;
    };
    let axes = Vec2::new(f32::from(x), f32::from(y));
    if let Some(radius) = snap { delta = snap_delta(area, parent, delta, axes, radius); }
    let mut change = delta * axes;
    if shift && x != 0 && y != 0 && size.x > 0.0 && size.y > 0.0 {
        let ratio = change / size;
        change = size * if ratio.x.abs() >= ratio.y.abs() { ratio.x } else { ratio.y };
    }
    let raw = me_ui_bridge::rect_spec(rect).unclamped_size(parent);
    for axis in 0..2 {
        if change[axis] != 0.0 {
            // A stretched authoring size may start below the solver's zero clamp.
            let recovery = if change[axis] > 0.0 { -raw[axis].min(0.0) } else { 0.0 };
            rect.size_delta[axis] += change[axis].max(-size[axis]) + recovery;
        }
    }
}

pub(crate) fn draw_locked_corner(tree: &mut UiTree, parent: UiNodeId, point: Vec2) {
    let id = tree.spawn("scene_view::layout::locked", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([point.x - 3.0, point.y - 3.0]), width: Some(6.0), height: Some(6.0), overlay: true,
        fill_color: [0.0, 0.0, 0.0, 1.0], border_color: pk::WARN, border_width: 1.0, corner_radius: 0.0, ..Default::default()
    });
    tree.add_child(parent, id);
}

pub(crate) fn draw_pivot(tree: &mut UiTree, parent: UiNodeId, point: Vec2) {
    let id = tree.spawn("scene_view::rect_pivot", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([point.x - 4.0, point.y - 4.0]), width: Some(8.0), height: Some(8.0), overlay: true,
        border_color: pk::IC_CANVAS, border_width: 1.2, corner_radius: 4.0, ..Default::default()
    });
    tree.add_child(parent, id);
}

pub(crate) fn draw_position_hint(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, world: &World, driver: Entity, state: &EditorState, occupied: &mut Vec<UiRect>) {
    if !state.rect_tool || !state.show_gizmos || state.is_playing { return; }
    let Some(entity) = state.selected else { return };
    if state.hidden_entities.contains(&entity.to_bits()) || state.locked_entities.contains(&entity.to_bits()) { return; }
    let name = world.get::<SceneName>(driver).map_or("Layout Group", |name| name.0.as_str());
    let mut top_safe_y: f32 = if viewport.width >= SCENE_COMPACT_W { 44.0 } else { 6.0 };
    if state.anim2d.preview.is_some() { top_safe_y = top_safe_y.max(38.0); }
    if top_safe_y > 6.0 {
        occupied.push(UiRect { x: 0.0, y: 0.0, width: viewport.width, height: top_safe_y });
    }
    let available_h = viewport.height - top_safe_y;
    let Some((first, second)) = position_hint_lines(name, viewport.width, viewport.height, available_h) else {
        crate::workspace::show_layout_status(tree, full_position_hint(name));
        return;
    };
    let (width, height) = if second.is_some() { (viewport.width - 16.0, 34.0) } else { (hint_width(&first) + 16.0, 20.0) };
    let drop_offset = if state.sprite_drop_hint { 24.0 } else { 0.0 };
    let rect = UiRect { x: 8.0, y: viewport.height - height - 6.0 - drop_offset, width, height };
    occupied.push(rect);
    let bar = tree.spawn("scene_view::layout::position_hint_bar", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([rect.x, rect.y]), width: Some(width), height: Some(height), overlay: true,
        fill_color: [0.09, 0.10, 0.13, 0.88], border_color: [0.96, 0.65, 0.14, 0.45], border_width: 1.0,
        corner_radius: 4.0, pad: Some([8.0, 3.0, 8.0, 3.0]), gap: 0.0, ..Default::default()
    });
    tree.add_child(parent, bar);
    for (id, text) in [("scene_view::layout::position_hint", Some(first)), ("scene_view::layout::position_hint::line_1", second)] {
        let Some(text) = text else { continue };
        let line = kit::text(tree, id, &text, 11.0, pk::WARN, FontKind::Sans, Some(width - 16.0));
        tree.set_style(line, UiStyle { height: Some(14.0), flex_shrink: 0.0, ellipsis: false, ..tree.get(line).unwrap().style });
        tree.add_child(bar, line);
    }
}

fn full_position_hint(name: &str) -> String {
    format!("Position driven by '{name}' — Reorder in Hierarchy or enable Ignore Layout")
}

fn hint_width(line: &str) -> f32 { kit::measure(line, 11.0, FontKind::Sans) }

fn position_hint_lines(name: &str, width: f32, height: f32, available_h: f32) -> Option<(String, Option<String>)> {
    if width < 160.0 || available_h < 56.0 { return None; }
    let max_width = width - 32.0;
    let compact = |name: &str| format!("Position driven by '{name}' (Hierarchy / Ignore Layout)");
    let fits = |line: String| (hint_width(&line) <= max_width).then_some(line);
    if width >= 460.0 {
        let line = fits(full_position_hint(name)).or_else(|| fit_parent_name(name, |name| fits(full_position_hint(name))));
        return line.map(|line| (line, None));
    }
    if width >= 180.0 && height >= 132.0 && available_h >= 70.0 {
        let lines = fit_parent_name(name, |name| wrap_position_hint(&full_position_hint(name), max_width))
            .or_else(|| fit_parent_name(name, |name| wrap_position_hint(&format!("Driven by '{name}' · Reorder in Hierarchy / Ignore Layout"), max_width)));
        if let Some((first, second)) = lines { return Some((first, Some(second))); }
    }
    let line = fits(compact(name)).or_else(|| fit_parent_name(name, |name| fits(format!("Driven by '{name}'"))))?;
    Some((line, None))
}

fn fit_parent_name<T>(name: &str, fit: impl Fn(&str) -> Option<T>) -> Option<T> {
    let chars: Vec<_> = name.chars().collect();
    if chars.len() <= 18 && let Some(result) = fit(name) { return Some(result); }
    for len in (3..=18.min(chars.len().saturating_sub(1))).rev() {
        let head = len / 2;
        let tail = (len - 1) / 2;
        let short: String = chars[..head].iter().copied().chain(['…']).chain(chars[chars.len() - tail..].iter().copied()).collect();
        if let Some(result) = fit(&short) { return Some(result); }
    }
    None
}

fn wrap_position_hint(text: &str, width: f32) -> Option<(String, String)> {
    text.match_indices(' ').filter_map(|(split, _)| {
        let (first, second) = (text[..split].trim_end(), text[split + 1..].trim_start());
        let left = hint_width(first);
        if left > width { return None; }
        let right = hint_width(second);
        (right <= width).then_some(((left - right).abs(), first, second))
    }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, first, second)| (first.to_owned(), second.to_owned()))
}

pub(crate) fn guide_label(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, occupied: &mut Vec<UiRect>, position: Vec2, (entity, label): (Entity, &str), (color, selected): ([f32; 4], bool)) {
    let name = format!("scene_view::canvas::{}", entity.to_bits());
    place_label(tree, parent, viewport, occupied, position, (&name, label), (color, selected, false));
}

fn place_label(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, occupied: &mut Vec<UiRect>, position: Vec2, (name, label): (&str, &str), (color, selected, pill): ([f32; 4], bool, bool)) {
    let height = if pill { 18.0 } else { 14.0 };
    let pad = if pill { 6.0 } else { 2.0 };
    let font = if selected { FontKind::SansSemibold } else { FontKind::Sans };
    let width = (kit::measure(label, 11.0, font).max(24.0) + pad * 2.0).min(viewport.width - 8.0);
    let bottom = viewport.height - 4.0 - height;
    if width <= 0.0 || bottom < 4.0 || !position.is_finite() { return; }
    let x = (position.x + 6.0).clamp(4.0, (viewport.width - 4.0 - width).max(4.0));
    let above = (position.y - height - 1.0).min(bottom);
    let below = (position.y + 4.0).clamp(4.0, bottom);
    let free = |y: &f32| occupied.iter().all(|r| x >= r.x + r.width || x + width <= r.x || *y + height <= r.y || *y >= r.y + r.height);
    let limit = (viewport.height / height).ceil() as usize;
    let y = (0..limit).map(|i| above - i as f32 * height).take_while(|y| *y >= 4.0).find(free)
        .or_else(|| (0..limit).map(|i| below + i as f32 * height).take_while(|y| *y <= bottom).find(free));
    let Some(y) = y else { return };
    occupied.push(UiRect { x, y, width, height });
    let (parent, pos, text_width) = if pill {
        let panel = tree.spawn(name, WidgetKind::Panel, UiStyle {
            absolute_pos: Some([x, y]), width: Some(width), height: Some(height), overlay: true,
            fill_color: pk::CANVAS, border_color: color, border_width: 1.0, corner_radius: height * 0.5, ..Default::default()
        });
        tree.add_child(parent, panel);
        (panel, [pad, 0.0], (width - pad * 2.0).max(0.0))
    } else {
        (parent, [x, y], width)
    };
    let text_name = if pill { format!("{name}::text") } else { name.to_owned() };
    let title = kit::text(tree, text_name, label, 11.0, color, font, Some(text_width));
    let style = tree.get(title).unwrap().style;
    tree.set_style(title, UiStyle { absolute_pos: Some(pos), height: Some(height), overlay: true, ..style });
    tree.add_child(parent, title);
}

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
        let dash = if dashed { (step / 6.0).floor() as u32 } else { 0 };
        let dash_end = if dashed { end.min((dash + 1) as f32 * 6.0) } else { end };
        if dash % 2 == 1 { step = dash_end; continue; }
        let next = if axis_aligned { dash_end } else { (step + 1.0 / direction[axis].abs()).min(dash_end) };
        if next <= step { break; }
        let center = a + direction * ((step + next) * 0.5);
        let mut size = Vec2::splat(depth);
        size[axis] = (next - step) * direction[axis].abs();
        let pos = center - size * 0.5;
        let id = tree.spawn(name, WidgetKind::Panel, UiStyle {
            absolute_pos: Some(pos.to_array()), width: Some(size.x), height: Some(size.y), overlay: true,
            fill_color: color, corner_radius: 0.0, ..Default::default()
        });
        tree.add_child(parent, id);
        step = next;
    }
}

const STROKE: &str = "scene_view::layout_stroke";

pub(crate) fn finalize_strokes(tree: &mut UiTree) {
    // Keep projected strokes at subpixel precision after Taffy rounds the dock layout.
    let strokes: Vec<_> = tree.iter().filter_map(|(id, node)| {
        if !matches!(node.name.as_str(), STROKE | "scene_view::nav_stroke") { return None; }
        let bounds = tree.get(node.parent?)?.computed_rect;
        let [x, y] = node.style.absolute_pos?;
        Some((id, UiRect { x: bounds.x + x, y: bounds.y + y, width: node.style.width?, height: node.style.height? }))
    }).collect();
    for (id, rect) in strokes {
        if let Some(node) = tree.get_mut(id) { node.computed_rect = rect; }
    }
}
