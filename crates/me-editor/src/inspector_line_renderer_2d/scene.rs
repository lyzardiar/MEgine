use super::*;
use crate::{controls_ctx::{find_named_rect, hover_name}, gizmo_drag::scene_ray, kit, rect_tool_layout::named_stroke_segment, theme_ext::pk};
use me_base::{Mat4, Vec2, Vec3};
use me_ui::{FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

const POINT_RADIUS: f32 = 8.0;
const EDGE_RADIUS: f32 = 6.0;
pub(super) const INSERT_COLOR: [f32; 4] = crate::theme_ext::hex(0xFFF09A);
const INSERT_RADIUS: f32 = 10.0;

#[derive(Default)]
pub(super) struct Interaction {
    drag: Option<Drag>,
    pub(super) pending_release: bool,
    cursor: Option<[f32; 2]>,
    shift: bool,
}

struct Drag {
    entity: Entity,
    before: LineRenderer2D,
    index: usize,
    viewport: UiRect,
    z: f32,
    pressed: [f32; 2],
    offset: Vec2,
    point: [f32; 2],
}

pub(super) fn editable(state: &EditorState, app: &App, entity: Entity) -> bool {
    !state.hidden_entities.contains(&entity.to_bits()) && EditorState::is_entity_active(app, entity)
        && state.tile_brush.mode().is_none() && !state.tools.frame_dbg.frozen(0)
}

pub(super) fn target<'a>(state: &EditorState, app: &'a App) -> Option<(Entity, &'a LineRenderer2D, f32)> {
    let entity = owner(state, app)?;
    if !state.line_renderer_2d.edit_points || state.line_renderer_2d.owner != Some(entity) || !editable(state, app, entity) { return None; }
    let (transform, active) = me_physics::live_physics_transform_2d(&app.world, entity);
    let z = transform.w_axis.z;
    (active && z.is_finite()).then_some((entity, app.world.get::<LineRenderer2D>(entity)?, z))
}

fn drag_current(state: &EditorState, app: &App, drag: &Drag) -> bool {
    state.focus_panel == FocusPanel::Scene && target(state, app).is_some_and(|(entity, value, z)| {
        entity == drag.entity && value == &drag.before && z == drag.z
    })
}

pub(crate) fn reconcile(state: &mut EditorState, app: &App) {
    if state.line_renderer_2d.owner.is_some() && state.line_renderer_2d.owner != owner(state, app) { reset(state); }
    if state.line_renderer_2d.scene.drag.as_ref().is_some_and(|drag| !drag_current(state, app, drag)) { cancel(state); }
    if let Some(entity) = state.line_renderer_2d.owner {
        let count = app.world.get::<LineRenderer2D>(entity).map_or(0, |value| value.points.len());
        state.line_renderer_2d.selected = selection(state, entity, count);
        if count == 0 && app.world.get::<LineRenderer2D>(entity).is_none() { reset(state); }
    }
}

pub(crate) fn cancel(state: &mut EditorState) -> bool { state.line_renderer_2d.scene.drag.take().is_some() }

pub(crate) fn blur(state: &mut EditorState) {
    cancel(state);
    state.line_renderer_2d.scene.cursor = None;
    state.line_renderer_2d.scene.shift = false;
}

pub(crate) fn begin_pointer_press(state: &mut EditorState) { state.line_renderer_2d.scene.pending_release = false; }

pub(crate) fn shift(state: &mut EditorState, pressed: bool) { state.line_renderer_2d.scene.shift = pressed; }

fn plane(state: &EditorState, cursor: [f32; 2], view: UiRect, z: f32) -> Option<Vec2> {
    if !Vec2::from_array(cursor).is_finite() || view.width <= 0.0 || view.height <= 0.0 { return None; }
    let ray = scene_ray(state, cursor, view);
    let direction = ray.direction;
    if direction.z.abs() < 1e-6 { return None; }
    let t = (z - ray.origin.z) / direction.z;
    let point = (ray.origin + direction * t).truncate();
    (t >= 0.0 && point.is_finite()).then_some(point)
}

fn projection(state: &EditorState, view: UiRect) -> Mat4 {
    let camera = state.build_scene_camera((view.width / view.height.max(1.0)).max(0.25));
    camera.proj * camera.view
}

fn screen(matrix: Mat4, view: UiRect, point: [f32; 2], z: f32) -> Option<Vec2> {
    let clip = matrix * Vec3::new(point[0], point[1], z).extend(1.0);
    if !clip.is_finite() || clip.w <= 0.0 || clip.z < 0.0 || clip.z > clip.w { return None; }
    Some(Vec2::new(view.x + (1.0 + clip.x / clip.w) * view.width * 0.5, view.y + (1.0 - clip.y / clip.w) * view.height * 0.5))
}

fn edge_count(len: usize, closed: bool) -> usize {
    if closed && len > 1 { len } else { len.saturating_sub(1) }
}

fn nearest_point(points: &[Option<Vec2>], view: UiRect, cursor: Vec2) -> Option<usize> {
    points.iter().enumerate().filter_map(|(i, &p)| {
        let p = p?;
        let distance = p.distance_squared(cursor);
        (view.contains(p.x, p.y) && distance <= POINT_RADIUS * POINT_RADIUS).then_some((i, distance))
    }).min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0))).map(|(i, _)| i)
}

fn nearest_edge(points: &[Option<Vec2>], closed: bool, view: UiRect, cursor: Vec2) -> Option<(usize, Vec2)> {
    (0..edge_count(points.len(), closed)).filter_map(|i| {
        let a = points[i]?;
        let b = points[(i + 1) % points.len()]?;
        let delta = b - a;
        let len = delta.length_squared();
        if len <= f32::EPSILON { return None; }
        let near = a + delta * ((cursor - a).dot(delta) / len).clamp(0.0, 1.0);
        let distance = near.distance_squared(cursor);
        (view.contains(near.x, near.y) && distance <= EDGE_RADIUS * EDGE_RADIUS).then_some((i, near, distance))
    }).min_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0))).map(|(i, near, _)| (i, near))
}

pub(crate) fn press(state: &mut EditorState, app: &mut App, cursor: [f32; 2], view: UiRect, shift: bool) -> bool {
    let Some((entity, line, z)) = target(state, app) else { return false; };
    let matrix = projection(state, view);
    let points: Vec<_> = line.points.iter().map(|&p| screen(matrix, view, p, z)).collect();
    let position = Vec2::from_array(cursor);
    if let Some(index) = nearest_point(&points, view, position) {
        state.focus_panel = FocusPanel::Scene;
        state.line_renderer_2d.selected = Some(index);
        state.line_renderer_2d.point_error = false;
        if !shift && let Some(grab) = plane(state, cursor, view, z) {
            let point = line.points[index];
            state.line_renderer_2d.scene.pending_release = true;
            state.line_renderer_2d.scene.drag = Some(Drag { entity, before: line.clone(), index, viewport: view, z, pressed: cursor, offset: Vec2::from_array(point) - grab, point });
        }
        return true;
    }
    if shift && let Some((edge, nearest)) = nearest_edge(&points, line.closed, view, position) {
        state.focus_panel = FocusPanel::Scene;
        if let Some(point) = plane(state, nearest.to_array(), view, z) {
            insert_point(state, app, entity, line.clone(), edge + 1, point.to_array());
        }
        return true;
    }
    false
}

pub(crate) fn reveal_selection(state: &mut EditorState, tree: &UiTree) {
    let Some(index) = state.line_renderer_2d.selected else { return; };
    let Some(body) = find_named_rect(tree, "InspectorBody") else { return; };
    let Some(row) = find_named_rect(tree, &format!("Line2DRow{index}")).or_else(|| index.checked_sub(1).and_then(|i| find_named_rect(tree, &format!("Line2DRow{i}")))) else { return; };
    let offset = if row.y < body.y { row.y - body.y - 4.0 } else { (row.y + row.height + 4.0 - body.y - body.height).max(0.0) };
    state.insp_scroll = (state.insp_scroll + offset).max(0.0);
}

fn move_drag(state: &mut EditorState, app: &App, cursor: [f32; 2]) -> bool {
    let Some(drag) = state.line_renderer_2d.scene.drag.as_ref() else { return false; };
    if !drag_current(state, app, drag) { cancel(state); return false; }
    let point = if cursor == drag.pressed { Some(drag.before.points[drag.index]) }
        else { plane(state, cursor, drag.viewport, drag.z).map(|hit| (hit + drag.offset).to_array()) };
    if let Some(point) = point { state.line_renderer_2d.scene.drag.as_mut().unwrap().point = point; }
    true
}

pub(crate) fn motion(state: &mut EditorState, app: &App, tree: Option<&UiTree>, cursor: [f32; 2], eligible: bool, shift_held: bool) -> bool {
    let captured = move_drag(state, app, cursor);
    if state.line_renderer_2d.edit_points {
        state.line_renderer_2d.scene.cursor = tree.filter(|tree| eligible && hover_name(tree, cursor[0], cursor[1]) == "scene_view")
            .and_then(|tree| find_named_rect(tree, "scene_view")).map(|view| [cursor[0] - view.x, cursor[1] - view.y]);
        shift(state, shift_held);
    }
    captured
}

pub(crate) fn release(state: &mut EditorState, app: &mut App, cursor: [f32; 2]) -> bool {
    if !std::mem::take(&mut state.line_renderer_2d.scene.pending_release) { return false; }
    move_drag(state, app, cursor);
    if let Some(drag) = state.line_renderer_2d.scene.drag.take() {
        let mut value = drag.before;
        value.points[drag.index] = drag.point;
        state.line_renderer_2d.point_error = value.validate().is_err();
        commit(state, app, drag.entity, "Move Line Point", Some(value));
    }
    true
}

pub(super) fn preview_point(state: &EditorState, app: &App, entity: Entity, index: usize) -> Option<[f32; 2]> {
    state.line_renderer_2d.scene.drag.as_ref().filter(|drag| drag.entity == entity && drag.index == index && drag_current(state, app, drag)).map(|drag| drag.point)
}

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, [width, height]: [f32; 2]) {
    let Some((entity, value, z)) = target(state, app) else { return; };
    let view = UiRect { x: 0.0, y: 0.0, width, height };
    let matrix = projection(state, view);
    let drag = state.line_renderer_2d.scene.drag.as_ref().filter(|drag| drag_current(state, app, drag));
    let points: Vec<_> = value.points.iter().enumerate().map(|(i, &point)| {
        let preview = drag.filter(|drag| drag.index == i).map_or(point, |drag| drag.point);
        screen(matrix, view, preview, z)
    }).collect();
    let selected = selection(state, entity, points.len());
    let cursor = state.line_renderer_2d.scene.cursor.map(Vec2::from_array).filter(|_| state.focus_panel == FocusPanel::Scene);
    let hovered = cursor.and_then(|cursor| nearest_point(&points, view, cursor));
    let insertion = cursor.filter(|_| hovered.is_none() && drag.is_none() && state.line_renderer_2d.scene.shift && points.len() < MAX_POINTS)
        .and_then(|cursor| nearest_edge(&points, value.closed, view, cursor));
    for i in 0..edge_count(points.len(), value.closed) {
        let Some((a, b)) = points[i].zip(points[(i + 1) % points.len()]) else { continue; };
        if let Some((_, p)) = insertion.filter(|(edge, _)| *edge == i) {
            let direction = (b - a).normalize();
            let gap = INSERT_RADIUS + 2.0;
            let segments = [(a, direction), (b, -direction)].map(|(end, toward_center)| {
                let length = end.distance(p);
                let take = (length - gap).max(length.min(3.0));
                [end, end + toward_center * take]
            });
            insert_strokes(tree, parent, view, &segments, "scene_view::line_insert_edge");
            continue;
        }
        let highlighted = drag.is_some_and(|drag| drag.index == i || drag.index == (i + 1) % points.len());
        named_stroke_segment(tree, parent, view, [a, b], if highlighted { pk::PINK } else { pk::TEXT }, if highlighted { 2.0 } else { 1.0 }, false, "scene_view::line_edge");
    }
    let visible: Vec<_> = points.iter().enumerate().filter_map(|(i, point)| point.filter(|p| view.contains(p.x, p.y)).map(|p| (i, p))).collect();
    for &(i, point) in &visible {
        let name = if selected == Some(i) { "line_selected" } else if hovered == Some(i) { "line_hover" } else { "line_point" };
        let active = selected == Some(i) || hovered == Some(i);
        marker(tree, parent, point, if active { 12.0 } else { 8.0 }, if active { pk::PINK } else { pk::HI }, name, selected == Some(i));
    }
    draw_indices(tree, parent, view, &visible, selected, hovered, insertion.map(|(_, point)| point));
    if let Some((_, point)) = insertion {
        let corners = [Vec2::NEG_Y, Vec2::X, Vec2::Y, Vec2::NEG_X].map(|axis| point + axis * INSERT_RADIUS);
        let diamond = [0, 1, 2, 3].map(|i| [corners[i], corners[(i + 1) % 4]]);
        let plus = [Vec2::X, Vec2::Y].map(|axis| [point - axis * 4.0, point + axis * 4.0]);
        insert_strokes(tree, parent, view, &diamond, "scene_view::line_insert");
        insert_strokes(tree, parent, view, &plus, "scene_view::line_insert_plus");
    }
}

fn insert_strokes(tree: &mut UiTree, parent: UiNodeId, view: UiRect, segments: &[[Vec2; 2]], name: &str) {
    for &ends in segments { named_stroke_segment(tree, parent, view, ends, pk::TITLE, 5.0, false, "scene_view::line_insert_outline"); }
    for &ends in segments { named_stroke_segment(tree, parent, view, ends, INSERT_COLOR, 2.0, false, name); }
}

fn draw_indices(tree: &mut UiTree, parent: UiNodeId, view: UiRect, visible: &[(usize, Vec2)], selected: Option<usize>, hovered: Option<usize>, insertion: Option<Vec2>) {
    const FONT_SIZE: f32 = 11.0;
    const HEIGHT: f32 = 17.0;
    const GAP: f32 = 9.0;
    let priority = |i| if selected == Some(i) { 0 } else if hovered == Some(i) { 1 } else { 2 };
    let mut occupied: Vec<_> = visible.iter().map(|&(i, p)| {
        let radius = if priority(i) < 2 { 7.0 } else { 5.0 };
        (p - Vec2::splat(radius), p + Vec2::splat(radius))
    }).collect();
    if let Some(p) = insertion {
        let radius = Vec2::splat(INSERT_RADIUS + 3.0);
        occupied.push((p - radius, p + radius));
    }
    for rank in 0..3 {
        for &(i, p) in visible.iter().filter(|(i, _)| priority(*i) == rank) {
            let text = format!("#{i}");
            let width = kit::measure(&text, FONT_SIZE, FontKind::Mono) + 4.0;
            let size = Vec2::new(width, HEIGHT);
            let x = (p.x - width * 0.5).clamp(0.0, (view.width - width).max(0.0));
            let y = (p.y + 5.0).clamp(0.0, (view.height - HEIGHT).max(0.0));
            let candidates = [Vec2::new(p.x + GAP, y), Vec2::new(p.x - GAP - width, y), Vec2::new(x, p.y - GAP - HEIGHT), Vec2::new(x, p.y + GAP)];
            let Some(min) = candidates.into_iter().find(|&min| {
                let max = min + size;
                view.contains(min.x, min.y) && view.contains(max.x, max.y)
                    && !occupied.iter().any(|&(a, b)| min.cmplt(b).all() && a.cmplt(max).all())
            }) else { continue; };
            occupied.push((min, min + size));
            let tag = kit::text(tree, "scene_view::line_index", &text, FONT_SIZE, pk::HI, FontKind::Mono, Some(width));
            tree.set_style(tag, UiStyle { absolute_pos: Some(min.to_array()), overlay: true, ..tree.get(tag).unwrap().style });
            tree.add_child(parent, tag);
        }
    }
}

fn marker(tree: &mut UiTree, parent: UiNodeId, p: Vec2, size: f32, color: [f32; 4], name: &str, selected: bool) {
    let node = tree.spawn(format!("scene_view::{name}"), WidgetKind::Panel, UiStyle {
        absolute_pos: Some([p.x - size * 0.5, p.y - size * 0.5]), width: Some(size), height: Some(size),
        fill_color: pk::CANVAS, border_width: 1.25, border_color: color, corner_radius: size * 0.5, overlay: true, ..Default::default()
    });
    if selected {
        let dot = tree.spawn("scene_view::line_dot", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([2.5, 2.5]), width: Some(5.0), height: Some(5.0), fill_color: color, corner_radius: 2.5, ..Default::default()
        });
        tree.add_child(node, dot);
    }
    tree.add_child(parent, node);
}
