//! Scene-only camera follow guides and one-transaction handle previews.

use crate::{inspector_camera_follow_2d::{CENTER_LOCK, DEAD, actions, geometry::{self, Target, View}, input, polygon}, kit,
    rect_tool::{screen_at, world_at}, rect_tool_layout::named_stroke_segment, state::EditorState, theme_ext::pk};
use me_app::{App, Time};
use me_base::{Vec2, camera_polygon_2d::{ConvexPolygon2D, PolygonError}};
use me_ecs::Entity;
use me_render::{CameraFollow2D, CameraFollowBoundsShape};
use me_ui::{Align, FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use std::{cell::RefCell, collections::VecDeque};

pub(crate) const STROKE: &str = "scene_view::cam_follow_stroke";
pub(crate) const POLYGON_BOUNDS_STROKE: &str = "scene_view::cam_follow_stroke::polygon_bounds";
pub(crate) const POLYGON_VIEW_STROKE: &str = "scene_view::cam_follow_stroke::polygon_view";
pub(crate) const POLYGON_DRAFT_STROKE: &str = "scene_view::cam_follow_stroke::polygon_draft";
pub(crate) const POLYGON_PREVIEW_STROKE: &str = "scene_view::cam_follow_stroke::polygon_preview";
const CORNERS: [[i8; 2]; 4] = [[-1, -1], [1, -1], [1, 1], [-1, 1]];
const EDGES: [[i8; 2]; 4] = [[-1, 0], [1, 0], [0, -1], [0, 1]];

#[derive(Default)]
pub(crate) struct State {
    drag: Option<Drag>,
    pub(crate) cursor: [f32; 2],
    trace: RefCell<Trace>,
}

#[derive(Default)]
struct Trace { camera: Option<Entity>, frame: u64, points: VecDeque<Vec2> }

#[derive(Clone, Copy, Eq, PartialEq)]
enum Handle { Offset, DeadZone([i8; 2]), Bounds([i8; 2]) }

#[derive(Clone, Copy)]
struct Point { handle: Handle, screen: Vec2, size: f32 }

struct Drag {
    camera: Entity,
    handle: Handle,
    before: CameraFollow2D,
    after: CameraFollow2D,
    viewport: UiRect,
    start: Vec2,
    axis_lock: Option<usize>,
}

pub(crate) fn preview(state: &EditorState, camera: Entity) -> Option<CameraFollow2D> {
    state.camera_follow_gizmo.drag.as_ref().filter(|drag| drag.camera == camera).map(|drag| drag.after.clone())
        .or_else(|| input::preview(state, camera))
}

fn chosen(state: &EditorState, app: &App) -> Option<(Entity, CameraFollow2D)> {
    if !state.scene_is_2d || !crate::viewport_scene::gizmo_types::cameras(state) || state.tile_brush.mode().is_some() || state.tools.frame_dbg.frozen(0) { return None; }
    for camera in [state.selected, state.camera_follow.pinned].into_iter().flatten() {
        if state.hidden_entities.contains(&camera.to_bits()) { continue; }
        if let Some(value) = preview(state, camera).or_else(|| app.world.get::<CameraFollow2D>(camera).cloned()) {
            return Some((camera, value));
        }
    }
    None
}

fn editable(state: &EditorState, camera: Entity, active: bool) -> bool {
    state.selected == Some(camera) && active && !state.is_playing && !state.locked_entities.contains(&camera.to_bits())
}

fn project(state: &EditorState, viewport: UiRect, point: Vec2) -> Vec2 { screen_at(state, point.extend(0.0), viewport) }

fn corner(lo: Vec2, hi: Vec2, axes: [i8; 2]) -> Vec2 {
    Vec2::from_array([0, 1].map(|i| match axes[i] { -1 => lo[i], 1 => hi[i], _ => (lo[i] + hi[i]) * 0.5 }))
}

fn handles(state: &EditorState, viewport: UiRect, view: View, follow: &CameraFollow2D, target: Target) -> Vec<Point> {
    let mut handles = Vec::with_capacity(17);
    if let Target::Live(_, _, point, _) = target {
        handles.push(Point { handle: Handle::Offset, screen: project(state, viewport, point + geometry::finite(follow.offset, 0.0)), size: 10.0 });
    }
    let half = geometry::finite(follow.dead_zone, 0.0).max(Vec2::ZERO) * 0.5;
    let [min, max] = [view.center - half, view.center + half];
    let center = project(state, viewport, view.center);
    let dimensions = (project(state, viewport, max) - center).abs();
    if dimensions.min_element() >= 8.0 {
        handles.extend(CORNERS.map(|axes| Point { handle: Handle::DeadZone(axes), screen: project(state, viewport, corner(min, max, axes)), size: 8.0 }));
    }
    handles.extend(EDGES.map(|axes| {
        let i = usize::from(axes[1] != 0);
        let mut screen = project(state, viewport, corner(min, max, axes));
        if dimensions[i] < 8.0 { screen[i] = center[i] + if i == 0 { 12.0 } else { -12.0 } * f32::from(axes[i]); }
        Point { handle: Handle::DeadZone(axes), screen, size: 7.0 }
    }));
    if follow.bounds_enabled && follow.bounds_shape == me_render::CameraFollowBoundsShape::Rectangle {
        let [min, max] = geometry::bounds(follow);
        handles.extend(CORNERS.map(|axes| Point { handle: Handle::Bounds(axes), screen: project(state, viewport, corner(min, max, axes)), size: 8.0 }));
        handles.extend(EDGES.map(|axes| Point { handle: Handle::Bounds(axes), screen: project(state, viewport, corner(min, max, axes)), size: 7.0 }));
    }
    handles
}

fn hit(points: &[Point], cursor: Vec2) -> Option<Handle> {
    points.iter().find_map(|point| {
        let delta = point.screen - cursor;
        let distance = if point.handle == Handle::Offset { delta.length() } else { delta.abs().max_element() };
        (distance <= if point.size == 7.0 { 9.0 } else { 10.0 }).then_some(point.handle)
    })
}

pub(crate) fn press(state: &mut EditorState, app: &App, cursor: [f32; 2], viewport: UiRect) -> bool {
    let Some((camera, before)) = chosen(state, app) else { return false; };
    let active = before.enabled && EditorState::is_entity_active(app, camera) && app.world.get::<me_render::Camera3D>(camera).is_some_and(|camera| camera.active);
    if !editable(state, camera, active) { return false; }
    let Some(view) = geometry::framing(app, camera) else { return false; };
    let target = geometry::target(app, camera, before.target);
    let Some(handle) = hit(&handles(state, viewport, view, &before, target), Vec2::from_array(cursor)) else { return false; };
    let start = world_at(state, cursor, viewport).truncate();
    state.camera_follow_gizmo.drag = Some(Drag { camera, handle, after: before.clone(), before, viewport, start, axis_lock: None });
    true
}

pub(crate) fn dragging(state: &EditorState) -> bool { state.camera_follow_gizmo.drag.is_some() }

pub(crate) fn motion(state: &mut EditorState, cursor: [f32; 2], shift: bool, alt: bool) -> bool {
    let Some(mut drag) = state.camera_follow_gizmo.drag.take() else { return false; };
    if state.is_playing || state.selected != Some(drag.camera) { return true; }
    let delta = world_at(state, cursor, drag.viewport).truncate() - drag.start;
    if delta.is_finite() {
        let diagonal = match drag.handle { Handle::Offset => true, Handle::DeadZone([x, y]) | Handle::Bounds([x, y]) => x != 0 && y != 0 };
        drag.axis_lock = (shift && diagonal).then_some(usize::from(delta.y.abs() > delta.x.abs()));
        drag.after = adjust(&drag.before, drag.handle, delta, drag.axis_lock, alt);
    }
    state.camera_follow_gizmo.drag = Some(drag);
    true
}

fn adjust(before: &CameraFollow2D, handle: Handle, delta: Vec2, axis_lock: Option<usize>, alt: bool) -> CameraFollow2D {
    let mut next = before.clone();
    for axis in 0..2 {
        if axis_lock.is_some_and(|locked| locked != axis) || delta[axis] == 0.0 { continue; }
        match handle {
            Handle::Offset => next.offset[axis] = geometry::finite(before.offset, 0.0)[axis] + delta[axis],
            Handle::DeadZone(axes) if axes[axis] != 0 => {
                let size = geometry::finite(before.dead_zone, 0.0)[axis].max(0.0);
                next.dead_zone[axis] = (size + 2.0 * delta[axis] * f32::from(axes[axis])).max(0.0);
            }
            Handle::Bounds(axes) if axes[axis] != 0 => {
                let [lo, hi] = geometry::bounds(before).map(|point| point[axis]);
                let midpoint = 0.5 * lo + 0.5 * hi;
                let moving_high = axes[axis] > 0;
                let point = if moving_high { hi } else { lo } + delta[axis];
                let (a, b) = if alt {
                    let half = (point - midpoint).abs();
                    (midpoint - half, midpoint + half)
                } else { (if moving_high { lo } else { point }, if moving_high { point } else { hi }) };
                next.bounds_min[axis] = a.min(b);
                next.bounds_max[axis] = a.max(b);
            }
            _ => {}
        }
    }
    next
}

pub(crate) fn finish(state: &mut EditorState, app: &mut App, commit: bool) -> bool {
    let Some(drag) = state.camera_follow_gizmo.drag.take() else { return false; };
    if commit && !state.is_playing && state.selected == Some(drag.camera)
        && app.world.get::<CameraFollow2D>(drag.camera).is_some_and(|value| *value == drag.before)
    {
        actions::write(state, app, drag.camera, drag.after, "Adjust Camera Follow 2D");
    }
    true
}

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, [width, height]: [f32; 2]) {
    if !state.is_playing { *state.camera_follow_gizmo.trace.borrow_mut() = Trace::default(); }
    let Some((entity, follow)) = chosen(state, app) else { return; };
    let Some(host) = app.world.get::<me_render::Camera3D>(entity) else { return; };
    let viewport = UiRect { x: 0.0, y: 0.0, width, height };
    let active = follow.enabled && host.active && EditorState::is_entity_active(app, entity);
    if !active && state.selected != Some(entity) { return; }
    let draft = state.camera_follow.polygon.as_ref().filter(|draft| draft.camera == entity);
    let mut guide = Guide { tree, parent, viewport, state, faded: !active };
    if follow.bounds_shape == CameraFollowBoundsShape::ConvexPolygon || draft.is_some_and(|draft| draft.shape == CameraFollowBoundsShape::ConvexPolygon) {
        guide.polygon(app, entity, &follow, draft);
    }
    let Some(view) = geometry::framing(app, entity) else {
        if let Some(pose) = geometry::pose(&app.world, entity, 128) {
            let pixel = project(state, viewport, me_base::Vec3::from(pose.translation).truncate());
            tag(tree, parent, viewport, pixel + Vec2::new(10.0, -20.0), "2D Follow Inactive (Perspective)", pk::WARN);
        }
        return;
    };
    let center = guide.project(view.center);
    if follow.bounds_enabled && follow.bounds_shape == me_render::CameraFollowBoundsShape::Rectangle { guide.bounds(&follow, view); }
    let continuous = [view.center - view.half, view.center + view.half];
    let mut view_color = pk::HI; view_color[3] = 0.92;
    if !follow.bounds_enabled || follow.bounds_shape == CameraFollowBoundsShape::Rectangle {
        if let Some(frame) = geometry::pixel_frame(view, &follow) {
            guide.rect(continuous, [view_color[0], view_color[1], view_color[2], 0.45], 1.0, true);
            guide.rect(frame, view_color, 1.5, false);
        } else { guide.rect(continuous, view_color, 1.5, false); }
    }
    let half = geometry::finite(follow.dead_zone, 0.0).max(Vec2::ZERO) * 0.5;
    guide.dead_zone(view.center, half);
    let target = geometry::target(app, entity, follow.target);
    match target {
        Target::Live(_, _, point, living) => {
            let anchor = point + geometry::finite(follow.offset, 0.0);
            if living { guide.square(guide.project(point), 6.0, pk::OK, "scene_view::cam_follow_target"); }
            guide.line([guide.project(point), guide.project(anchor)], if living { pk::IC_CANVAS } else { pk::MUTED }, 1.5, true);
            guide.diamond(guide.project(anchor), if living { pk::PINK } else { pk::MUTED }, 1.5);
            if !living {
                let tag_position = guide.project(anchor) + Vec2::new(10.0, -20.0);
                tag(guide.tree, parent, viewport, tag_position, "Target Inactive", pk::MUTED);
            }
            if state.is_playing && living {
                let edge = anchor.clamp(view.center - half, view.center + half);
                guide.world_line([edge, anchor], pk::PINK, 1.5, false);
            }
        }
        Target::Missing(id) => tag(guide.tree, parent, viewport, center + Vec2::new(10.0, -20.0), &format!("Missing(#{id})"), pk::ERR),
        Target::Invalid(_) => tag(guide.tree, parent, viewport, center + Vec2::new(10.0, -20.0), "Invalid Target", pk::ERR),
        Target::None => {}
    }
    if state.is_playing { guide.trace(app, entity, view.center); }
    if editable(state, entity, active) {
        let points = handles(state, viewport, view, &follow, target);
        let cursor = Vec2::from_array(state.camera_follow_gizmo.cursor) - Vec2::from_array(state.lighting_view_origin.get());
        let hovered = hit(&points, cursor);
        for point in points {
            let hover = hovered == Some(point.handle) && (point.screen - cursor).abs().max_element() <= 10.0;
            let size = point.size + if hover { 2.0 } else { 0.0 };
            match point.handle {
                Handle::Offset if hover => guide.diamond(point.screen, [1.0; 4], 2.0),
                Handle::Offset => {}
                _ => {
                    let color = if hover { [1.0; 4] } else if matches!(point.handle, Handle::Bounds(_)) { pk::WARN } else { DEAD };
                    guide.square(point.screen, size, color, "scene_view::cam_follow_handle");
                }
            }
        }
        if let Some(drag) = state.camera_follow_gizmo.drag.as_ref().filter(|drag| drag.camera == entity) {
            if let Some(axis) = drag.axis_lock {
                let start = guide.project(drag.start);
                let [a, b] = if axis == 0 { [Vec2::new(0.0, start.y), Vec2::new(width, start.y)] } else { [Vec2::new(start.x, 0.0), Vec2::new(start.x, height)] };
                guide.line([a, b], pk::HI, 1.0, true);
            }
            let text = match drag.handle {
                Handle::Offset => format!("Offset: ({:+.2}, {:+.2})", follow.offset[0], follow.offset[1]),
                Handle::DeadZone(_) => format!("Dead Zone: {:.2} × {:.2}", follow.dead_zone[0], follow.dead_zone[1]),
                Handle::Bounds(_) => {
                    let [min, max] = geometry::bounds(&follow);
                    let lock = if (max - min).cmplt(view.half * 2.0).any() { " [Center Locked]" } else { "" };
                    format!("Bounds: [{:.2}, {:.2}]..[{:.2}, {:.2}]{lock}", min.x, min.y, max.x, max.y)
                }
            };
            tag(guide.tree, parent, viewport, cursor + Vec2::new(12.0, -24.0), &text, pk::HI);
        }
    }
}

struct Guide<'a> { tree: &'a mut UiTree, parent: UiNodeId, viewport: UiRect, state: &'a EditorState, faded: bool }

impl Guide<'_> {
    fn polygon(&mut self, app: &App, entity: Entity, follow: &CameraFollow2D, draft: Option<&polygon::Draft>) {
        let present = polygon::presentation(app, entity);
        let draft = draft.filter(|draft| draft.shape == CameraFollowBoundsShape::ConvexPolygon);
        let committed = follow.bounds_enabled && follow.bounds_shape == CameraFollowBoundsShape::ConvexPolygon;
        let view = committed.then(|| present.frame.and_then(polygon::corners)).flatten();
        if committed {
            let error = ConvexPolygon2D::new(&follow.bounds_vertices).err();
            let mut color = pk::WARN;
            if draft.is_some() { color[3] *= 0.45; }
            self.contour(POLYGON_BOUNDS_STROKE, &follow.bounds_vertices, color, 2.0, false, error);
            if let Some(corners) = view {
                self.contour(POLYGON_VIEW_STROKE, &corners, pk::HI, 1.0, false, None);
                let kind = if error.is_some() { "Held View" } else { "Resolved View" };
                self.polygon_tag(Vec2::from_array(corners[3]), 0.0, kind, pk::HI);
            }
            let status = polygon::status_text(present).or_else(|| error.map(|error| (format!("InvalidPolygon · {error}"), pk::ERR)));
            if let Some((text, color)) = status {
                let origin = view.map(|points| points[3]).or_else(|| follow.bounds_vertices.iter().copied().find(|v| v.iter().all(|v| v.is_finite())));
                if let Some(origin) = origin { self.polygon_tag(Vec2::from_array(origin), 20.0, &text, color); }
            }
        }
        let Some(draft) = draft else { return; };
        let points = draft.points(self.state);
        let err = ConvexPolygon2D::new(&points).err();
        let rows = err.map_or_else(Vec::new, |error| error.vertices(points.len()));
        self.contour(POLYGON_DRAFT_STROKE, &points, pk::WARN, 2.0, true, err);
        let origin = points.iter().copied().map(Vec2::from_array).find(|point| point.is_finite());
        if let Some(origin) = origin {
            let text = err.map_or_else(|| "Draft".into(), |err| format!("Draft · {err}"));
            self.polygon_tag(origin, -20.0, &text, if err.is_some() { pk::ERR } else { pk::WARN });
        }
        if err.is_none() && let Some((corners, overflow)) = polygon::preview(draft, self.state, present) {
            self.contour(POLYGON_PREVIEW_STROKE, &corners, pk::HI, 1.0, true, None);
            let label = if overflow > 0.0 { format!("Preview · Max overflow {overflow:.6} u") } else { "Preview".into() };
            self.polygon_tag(Vec2::from_array(corners[3]), 38.0, &label, if overflow > 0.0 { pk::WARN } else { pk::HI });
        }
        let handles = draft.scene && polygon::can_edit_scene(self.state, app, entity);
        let mut labels = Vec::new();
        for (i, edge, point) in polygon::handle_points(&points, handles) {
            let screen = self.project(point);
            let color = if !edge && rows.contains(&i) { pk::ERR } else if !edge && draft.selected == Some(i) { pk::PINK } else { pk::WARN };
            if edge {
                for axis in [Vec2::X, Vec2::Y] { self.line([screen - axis * 3.5, screen + axis * 3.5], color, 1.0, false); }
            } else if handles || rows.contains(&i) {
                self.square(screen, 8.0, color, "scene_view::cam_follow_polygon_vertex");
                let priority = if draft.selected == Some(i) { 0 } else if rows.contains(&i) { 1 } else if i == 0 { 2 } else { 3 };
                labels.push((priority, i, screen, color));
            }
        }
        labels.sort_by_key(|(priority, i, ..)| (*priority, *i));
        let mut placed = Vec::<Vec2>::new();
        for (_, i, screen, color) in labels {
            if placed.iter().any(|p| (screen.x - p.x).abs() < 33.0 && (screen.y - p.y).abs() < 18.0) { continue; }
            placed.push(screen);
            tag(self.tree, self.parent, self.viewport, screen + Vec2::new(7.0, -9.0), &format!("#{}", i + 1), color);
        }
    }

    fn polygon_tag(&mut self, point: Vec2, offset: f32, text: &str, color: [f32; 4]) {
        let p = self.project(point) + Vec2::new(8.0, offset);
        if p.is_finite() { tag(self.tree, self.parent, self.viewport, p, text, color); }
    }

    fn contour(&mut self, name: &str, points: &[[f32; 2]], color: [f32; 4], width: f32, dashed: bool, error: Option<PolygonError>) {
        let rows = error.map_or_else(Vec::new, |error| error.vertices(points.len()));
        for (i, &point) in points.iter().enumerate() {
            let next = (i + 1) % points.len();
            let edge = [Vec2::from_array(point), Vec2::from_array(points[next])];
            let error_edge = match error {
                Some(PolygonError::ShortEdge(edge)) => i == edge,
                Some(PolygonError::IntersectingEdges { first, second, .. }) => i == first || i == second,
                Some(PolygonError::Collinear(vertex) | PolygonError::Backtracking(vertex) | PolygonError::Concave(vertex)) => i == vertex || next == vertex,
                _ => false,
            };
            if edge.iter().all(|p| p.is_finite()) {
                self.named_line(name, edge.map(|point| self.project(point)), if error_edge { pk::ERR } else { color }, width, dashed);
            }
            if !dashed && rows.contains(&i) && edge[0].is_finite() {
                self.square(self.project(edge[0]), 8.0, pk::ERR, "scene_view::cam_follow_polygon_error_vertex");
            }
        }
    }

    fn project(&self, point: Vec2) -> Vec2 { project(self.state, self.viewport, point) }

    fn line(&mut self, points: [Vec2; 2], color: [f32; 4], thickness: f32, dashed: bool) {
        self.named_line(STROKE, points, color, thickness, dashed);
    }

    fn named_line(&mut self, name: &str, points: [Vec2; 2], mut color: [f32; 4], thickness: f32, dashed: bool) {
        if self.faded { color[3] *= 0.40; }
        named_stroke_segment(self.tree, self.parent, self.viewport, points, color, thickness, dashed || self.faded, name);
    }

    fn world_line(&mut self, points: [Vec2; 2], color: [f32; 4], thickness: f32, dashed: bool) {
        self.line(points.map(|point| self.project(point)), color, thickness, dashed);
    }

    fn rect(&mut self, [lo, hi]: [Vec2; 2], color: [f32; 4], thickness: f32, dashed: bool) {
        let points = CORNERS.map(|axes| self.project(corner(lo, hi, axes)));
        for index in 0..4 { self.line([points[index], points[(index + 1) % 4]], color, thickness, dashed); }
    }

    fn diamond(&mut self, center: Vec2, color: [f32; 4], thickness: f32) {
        let points = [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y].map(|axis| center + axis * 5.0);
        for index in 0..4 { self.line([points[index], points[(index + 1) % 4]], color, thickness, false); }
    }

    fn square(&mut self, center: Vec2, size: f32, mut color: [f32; 4], name: &str) {
        if !center.is_finite() { return; }
        if self.faded { color[3] *= 0.40; }
        let id = self.tree.spawn(name, WidgetKind::Panel, UiStyle {
            absolute_pos: Some((center - Vec2::splat(size * 0.5)).to_array()), width: Some(size), height: Some(size), overlay: true,
            hit_test_transparent: true, fill_color: color, corner_radius: 0.0, ..Default::default()
        });
        self.tree.add_child(self.parent, id);
    }

    fn bounds(&mut self, follow: &CameraFollow2D, view: View) {
        let [lo, hi] = geometry::bounds(follow);
        let [xmin, ymin] = (lo + view.half).into();
        let [xmax, ymax] = (hi - view.half).into();
        let mid = lo * 0.5 + hi * 0.5;
        self.rect([lo, hi], [pk::WARN[0], pk::WARN[1], pk::WARN[2], 0.92], 2.0, false);
        let locks = [xmin > xmax, ymin > ymax];
        if !locks[0] && !locks[1] { self.rect([Vec2::new(xmin, ymin), Vec2::new(xmax, ymax)], pk::WARN, 1.0, true); }
        for axis in 0..2 {
            let [a, b] = if locks[axis] { [mid[axis]; 2] } else if locks[1 - axis] { [(lo + view.half)[axis], (hi - view.half)[axis]] } else { continue; };
            for (i, value) in [a, b].into_iter().enumerate() {
                if i == 1 && a == b { continue; }
                let [mut start, mut end] = [lo, hi];
                start[axis] = value; end[axis] = value;
                self.world_line([start, end], if locks[axis] { CENTER_LOCK } else { pk::WARN }, if locks[axis] { 2.0 } else { 1.0 }, !locks[axis]);
            }
        }
        let lock = match locks { [true, true] => "Center Locked XY", [true, false] => "Center Locked X", [false, true] => "Center Locked Y", _ => return };
        let position = self.project(mid) + Vec2::new(8.0, -22.0);
        tag(self.tree, self.parent, self.viewport, position, lock, CENTER_LOCK);
    }

    fn dead_zone(&mut self, center: Vec2, half: Vec2) {
        let screen = self.project(center);
        let extents = half.cmpgt(Vec2::splat(5e-5));
        if extents.all() {
            let a = self.project(center - half);
            let b = self.project(center + half);
            let low = a.min(b);
            let size = a.max(b) - low;
            if !self.faded && size.is_finite() {
                let id = self.tree.spawn("scene_view::cam_follow_fill", WidgetKind::Panel, UiStyle {
                    absolute_pos: Some(low.to_array()), width: Some(size.x), height: Some(size.y), overlay: true, hit_test_transparent: true,
                    fill_color: [DEAD[0], DEAD[1], DEAD[2], 0.08], corner_radius: 0.0, ..Default::default()
                });
                self.tree.add_child(self.parent, id);
            }
            self.rect([center - half, center + half], DEAD, 1.5, false);
        } else if extents.any() {
            let [a, b] = [self.project(center - half), self.project(center + half)];
            self.line([a, b], DEAD, 2.0, false);
            let cap = if extents.x { Vec2::Y } else { Vec2::X } * 4.0;
            for end in [a, b] { self.line([end - cap, end + cap], DEAD, 2.0, false); }
            return;
        }
        for axis in [Vec2::X, Vec2::Y] { self.line([screen - axis * 6.0, screen + axis * 6.0], DEAD, 1.5, false); }
    }

    fn trace(&mut self, app: &App, entity: Entity, position: Vec2) {
        let Some(time) = app.world.get_resource::<Time>() else { return; };
        let mut trace = self.state.camera_follow_gizmo.trace.borrow_mut();
        if trace.camera != Some(entity) { *trace = Trace { camera: Some(entity), frame: time.frame_count, points: VecDeque::from([position]) }; }
        if time.frame_count != trace.frame && time.fixed_steps_this_frame > 0 {
            trace.frame = time.frame_count;
            if trace.points.len() == 90 { trace.points.pop_front(); }
            trace.points.push_back(position);
        }
        let len = trace.points.len().max(1) as f32;
        for (index, (&a, &b)) in trace.points.iter().zip(trace.points.iter().skip(1)).enumerate() {
            self.world_line([a, b], [DEAD[0], DEAD[1], DEAD[2], 0.45 * (index + 1) as f32 / len], 1.0, false);
        }
    }
}

fn tag(tree: &mut UiTree, parent: UiNodeId, rect: UiRect, p: Vec2, text: &str, color: [f32; 4]) {
    let width = (kit::measure(text, 10.0, FontKind::Mono) + 12.0).min(rect.width);
    let p = p.clamp(Vec2::ZERO, Vec2::new((rect.width - width).max(0.0), (rect.height - 18.0).max(0.0)));
    let tag = tree.spawn("scene_view::cam_follow_tag", WidgetKind::Panel, UiStyle { absolute_pos: Some(p.to_array()), width: Some(width), height: Some(18.0),
        overlay: true, hit_test_transparent: true, corner_radius: 0.0, align_items: Some(Align::Center), justify: Some(Align::Center),
        fill_color: pk::SIDE, border_color: color, border_width: 1.0, ..Default::default() });
    let label = kit::text(tree, "scene_view::cam_follow_tag::lbl", text, 10.0, color, FontKind::Mono, Some((width - 8.0).max(1.0)));
    tree.add_child(tag, label);
    tree.add_child(parent, tag);
}
