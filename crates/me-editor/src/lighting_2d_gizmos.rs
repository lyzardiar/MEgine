//! Scene-only 2D light and caster handles. Preview writes are exchanged for a single scene transaction on release.

use crate::canvas_ops::edit_components;
use crate::lighting_2d_actions as actions;
use crate::rect_tool::{screen_at, world_at};
use crate::rect_tool_layout::stroke_segment;
use crate::state::{EditorState, FocusPanel};
use crate::{kit, theme_ext::pk};
use me_app::App;
use crate::lighting_2d_geometry::{polygon_world, tilemap_outlines};
use me_base::shadow_2d::ShadowPolygonError;
use me_base::{Mat4, Vec2};
use me_ecs::Entity;
use me_render::{Light2D, Light2DKind, ShadowCaster2D, ShadowShape2D};
use me_scene::transaction::CanvasComponentEdit as Edit;
use me_ui::{FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use std::f32::consts::TAU;

const OUTLINE: [f32; 4] = [34.0 / 255.0, 188.0 / 255.0, 232.0 / 255.0, 1.0];
const SELECTED: [f32; 4] = [240.0 / 255.0, 80.0 / 255.0, 122.0 / 255.0, 1.0];
const INVALID: [f32; 4] = [240.0 / 255.0, 77.0 / 255.0, 88.0 / 255.0, 1.0];
const INNER: [f32; 4] = [90.0 / 255.0, 169.0 / 255.0, 1.0, 1.0];
const AXES: [Vec2; 4] = [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y];

#[derive(Default)]
pub(crate) struct State {
    pub(crate) polygon: Option<Entity>,
    pub(crate) vertex: Option<usize>,
    drag: Option<Drag>,
}

struct Drag {
    entity: Entity,
    before: Edit,
    handle: Handle,
    viewport: UiRect,
    cursor_offset: Vec2,
    collider_inverse: Mat4,
    light_center: Vec2,
    light_scale: f32,
}

#[derive(Clone, Copy)]
enum Handle { Radius(bool), Rect(usize), Offset, Vertex(usize), Mid(usize) }

fn polygon_editing(state: &EditorState, entity: Entity) -> bool {
    state.lighting_gizmo.polygon == Some(entity)
}

fn chosen(state: &EditorState, app: &App) -> Option<(Entity, Mat4)> {
    let entity = state.selected?;
    if !state.scene_is_2d || !state.show_gizmos || state.hidden_entities.contains(&entity.to_bits()) { return None; }
    let world = actions::transform(&app.world, entity)?;
    world.is_finite().then_some((entity, world))
}

fn point(world: Mat4, xy: [f32; 2]) -> Vec2 {
    world.transform_point3(Vec2::from_array(xy).extend(0.0)).truncate()
}

fn project(state: &EditorState, p: Vec2, viewport: UiRect) -> Vec2 {
    screen_at(state, p.extend(0.0), viewport)
}

fn radius_handles(world: Mat4, light: &Light2D) -> impl Iterator<Item = (Handle, Vec2, f32)> {
    let center = world.w_axis.truncate().truncate();
    let scale = actions::xy_scale(world);
    [(false, light.outer_radius, 8.0), (true, light.inner_radius, 7.0)].into_iter().flat_map(move |(inner, radius, size)| {
        AXES.into_iter().map(move |axis| (Handle::Radius(inner), center + axis * (radius * scale), size))
    })
}

fn caster_handles(state: &EditorState, entity: Entity, world: Mat4, caster: &ShadowCaster2D) -> Vec<(Handle, Vec2, f32)> {
    match &caster.shape {
        ShadowShape2D::Rect { size, offset } => AXES.into_iter().enumerate().map(|(i, axis)| {
            let p = Vec2::from_array(*offset) + axis * Vec2::from_array(*size) * 0.5;
            (Handle::Rect(i), point(world, p.to_array()), 8.0)
        }).chain([(Handle::Offset, point(world, *offset), 6.0)]).collect(),
        ShadowShape2D::Polygon { vertices } if polygon_editing(state, entity) => {
            let mut handles: Vec<_> = vertices.iter().take(64).enumerate().map(|(i, &p)| (Handle::Vertex(i), point(world, p), 8.0)).collect();
            if vertices.len() < 64 {
                for i in 0..vertices.len() {
                    let p = point(world, vertices[i]).lerp(point(world, vertices[(i + 1) % vertices.len()]), 0.5);
                    handles.push((Handle::Mid(i), p, 8.0));
                }
            }
            handles
        }
        _ => Vec::new(),
    }
}

/// Called after toolbar and popup hit routing. Returns true for a handled click or drag.
pub(crate) fn press(state: &mut EditorState, app: &mut App, cursor: [f32; 2], viewport: UiRect, ctrl: bool) -> bool {
    let Some((entity, world)) = chosen(state, app) else { return false };
    if state.locked_entities.contains(&entity.to_bits()) { return false; }
    let light = app.world.get::<Light2D>(entity).filter(|l| light_gizmos_visible(state) && matches!(l.kind, Light2DKind::Point | Light2DKind::Spot) && actions::xy_scale(world) > 1e-5);
    let caster = app.world.get::<ShadowCaster2D>(entity);
    let cursor = Vec2::from_array(cursor);
    let handles = caster.into_iter().flat_map(|caster| caster_handles(state, entity, world, caster)).chain(light.into_iter().flat_map(|light| radius_handles(world, light)));
    let hit = handles.filter_map(|(handle, p, size)| {
        let d = (project(state, p, viewport) - cursor).abs();
        (d.max_element() <= size * 0.5 + 2.0).then_some((d.length_squared(), handle, p))
    }).min_by(|a, b| a.0.total_cmp(&b.0));
    let Some((_, handle, p)) = hit else { return false };
    state.focus_panel = FocusPanel::Scene;
    match handle {
        Handle::Mid(index) => { actions::change_vertex(state, app, entity, index, true); return true; }
        Handle::Vertex(index) if ctrl => { actions::change_vertex(state, app, entity, index, false); return true; }
        Handle::Vertex(index) => state.lighting_gizmo.vertex = Some(index),
        _ => {}
    }
    let before = match handle {
        Handle::Radius(_) => Edit::Light2D(light.cloned()),
        _ => Edit::ShadowCaster2D(caster.cloned()),
    };
    let x = world.x_axis.truncate().truncate();
    let y = world.y_axis.truncate().truncate();
    let origin = world.w_axis.truncate().truncate();
    let xy = Mat4::from_cols(x.extend(0.0).extend(0.0), y.extend(0.0).extend(0.0), me_base::Vec4::Z, origin.extend(0.0).extend(1.0));
    let inverse = xy.inverse();
    if !matches!(handle, Handle::Radius(_)) && !inverse.is_finite() { return true; }
    state.lighting_gizmo.drag = Some(Drag { entity, before, handle, viewport, cursor_offset: p - world_at(state, cursor.to_array(), viewport).truncate(),
        collider_inverse: inverse, light_center: origin, light_scale: actions::xy_scale(world) });
    true
}

pub(crate) fn motion(state: &EditorState, app: &mut App, cursor: [f32; 2]) {
    let Some(drag) = &state.lighting_gizmo.drag else { return };
    let pos = world_at(state, cursor, drag.viewport).truncate() + drag.cursor_offset;
    if !pos.is_finite() { return; }
    if let Handle::Radius(inner) = drag.handle {
        if let Edit::Light2D(Some(before)) = &drag.before && let Some(mut light) = app.world.get_mut::<Light2D>(drag.entity) {
            let radius = pos.distance(drag.light_center) / drag.light_scale;
            if radius.is_finite() {
                *light = before.clone();
                actions::set_radius(&mut light, inner, radius);
            }
        }
    } else if let Edit::ShadowCaster2D(Some(before)) = &drag.before && let Some(mut caster) = app.world.get_mut::<ShadowCaster2D>(drag.entity) {
        let point = drag.collider_inverse.transform_point3(pos.extend(0.0)).truncate();
        if !point.is_finite() { return; }
        *caster = before.clone();
        match (&mut caster.shape, drag.handle) {
            (ShadowShape2D::Rect { offset, .. }, Handle::Offset) => *offset = point.to_array(),
            (ShadowShape2D::Rect { size, offset }, Handle::Rect(i)) => {
                let axis = i % 2;
                size[axis] = actions::clamp_rect_size(2.0 * (point - Vec2::from_array(*offset)).dot(AXES[i]));
            }
            (ShadowShape2D::Polygon { vertices }, Handle::Vertex(i)) => vertices[i] = point.to_array(),
            _ => {}
        }
    }
}

pub(crate) fn dragging(state: &EditorState) -> bool { state.lighting_gizmo.drag.is_some() }

pub(crate) fn finish(state: &mut EditorState, app: &mut App, commit: bool) -> bool {
    let Some(drag) = state.lighting_gizmo.drag.take() else { return false };
    commit_preview(state, app, drag.entity, drag.before, commit);
    true
}

pub(crate) fn commit_preview(state: &mut EditorState, app: &mut App, entity: Entity, before: Edit, commit: bool) {
    let changed = match before {
        Edit::Light2D(Some(before)) => app.world.get_mut::<Light2D>(entity).and_then(|mut light| {
            let after = std::mem::replace(&mut *light, before.clone());
            (after != before).then_some(Edit::Light2D(Some(after)))
        }),
        Edit::Sprite(Some(before)) => app.world.get_mut::<me_render::SpriteRenderer>(entity).and_then(|mut sprite| {
            let after = std::mem::replace(&mut *sprite, before);
            (after.normal_scale.to_bits() != sprite.normal_scale.to_bits()).then_some(Edit::Sprite(Some(after)))
        }),
        Edit::ShadowCaster2D(Some(before)) => app.world.get_mut::<ShadowCaster2D>(entity).and_then(|mut caster| {
            let after = std::mem::replace(&mut *caster, before.clone());
            (after != before).then_some(Edit::ShadowCaster2D(Some(after)))
        }),
        _ => None,
    };
    if commit && let Some(edit) = changed { edit_components(state, app, entity, "Adjust 2D Lighting", [edit]); }
}

pub(crate) fn delete_vertex(state: &mut EditorState, app: &mut App) -> bool {
    if !matches!(state.focus_panel, FocusPanel::Scene | FocusPanel::Inspector) { return false; }
    let Some(entity) = state.selected.filter(|e| polygon_editing(state, *e)) else { return false };
    if dragging(state) { return true; }
    if let Some(i) = state.lighting_gizmo.vertex { actions::change_vertex(state, app, entity, i, false); }
    true
}

const MARKER_SIZE: f32 = 14.0;

fn light_gizmos_visible(state: &EditorState) -> bool {
    state.scene_is_2d && state.show_gizmos && state.scene_gizmo_types.lights_2d && !state.is_playing
        && !state.tools.frame_dbg.frozen(0) && state.tile_brush.mode().is_none()
}

fn markers<'a>(state: &'a EditorState, app: &'a App, viewport: UiRect) -> impl Iterator<Item = (Entity, &'a Light2D, Vec2)> {
    let visible = light_gizmos_visible(state);
    let overlays = state.scene_gizmo_types.overlay_bounds();
    let origin = Vec2::new(viewport.x, viewport.y);
    actions::lights(&app.world).filter_map(move |(entity, light)| {
        if !visible || light.kind == Light2DKind::Global || !actions::active(app, entity, light) || !state.scene_pickable(entity) {
            return None;
        }
        let world = actions::transform(&app.world, entity)?;
        let center = project(state, world.w_axis.truncate().truncate(), viewport);
        let margin = MARKER_SIZE * 0.5;
        (viewport.contains(center.x - margin, center.y - margin) && viewport.contains(center.x + margin, center.y + margin)
            && overlays.allows(center - origin, MARKER_SIZE))
            .then_some((entity, light, center))
    })
}

pub(crate) fn pick_marker(state: &EditorState, app: &App, cursor: [f32; 2], viewport: UiRect) -> Option<Entity> {
    let cursor = Vec2::from_array(cursor);
    markers(state, app, viewport)
        .filter(|(_, _, center)| (*center - cursor).abs().max_element() <= MARKER_SIZE * 0.5)
        .last().map(|(entity, _, _)| entity)
}

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, [width, height]: [f32; 2]) {
    if !state.scene_is_2d || !state.show_gizmos { return; }
    let viewport = UiRect { x: 0.0, y: 0.0, width, height };
    for (entity, light, pos) in markers(state, app, viewport) {
        let [r, g, b] = light.color;
        let widget = kit::icon(tree, "scene_view::light2d_icon", me_ui::icons::lucide::LIGHTBULB, MARKER_SIZE, [r, g, b, 1.0]);
        tree.set_style(widget, UiStyle { absolute_pos: Some((pos - Vec2::splat(MARKER_SIZE * 0.5)).to_array()),
            width: Some(MARKER_SIZE), height: Some(MARKER_SIZE), overlay: true, hit_test_transparent: true, ..tree.get(widget).unwrap().style });
        tree.add_child(parent, widget);
        if state.selected == Some(entity) {
            let at = (pos + Vec2::new(12.0, -9.0)).clamp(Vec2::ZERO, Vec2::new((width - 76.0).max(0.0), (height - 18.0).max(0.0)));
            tag(tree, parent, at, &format!("H: {:.2}", light.height), pk::IC_LIGHT, 76.0);
        }
    }
    let Some((entity, world)) = chosen(state, app) else { return };
    if let Some(light) = app.world.get::<Light2D>(entity).filter(|light| light_gizmos_visible(state) && light.kind != Light2DKind::Global) {
        match light.kind {
            Light2DKind::Point => draw_radii(tree, parent, state, viewport, world, light),
            Light2DKind::Spot => {
                draw_radii(tree, parent, state, viewport, world, light);
                draw_spot_cone(tree, parent, state, viewport, world, light);
            }
            Light2DKind::Freeform => draw_freeform(tree, parent, state, viewport, world, light),
            Light2DKind::Global => {}
        }
    }
    if let Some(caster) = app.world.get::<ShadowCaster2D>(entity) {
        draw_caster(tree, parent, app, state, viewport, entity, world, caster);
    }
    if state.scene_gizmo_types.lights_2d && let Some(drag) = &state.lighting_gizmo.drag && drag.entity == entity && let Handle::Radius(inner) = drag.handle
        && let Some(light) = app.world.get::<Light2D>(entity)
    {
        let cursor = local_cursor(state);
        let pos = Vec2::new((cursor.x + 10.0).clamp(0.0, (width - 91.0).max(0.0)), (cursor.y - 22.0).clamp(0.0, (height - 20.0).max(0.0)));
        let label = format!("{}: {:.2}", if inner { "R_in" } else { "R_out" }, if inner { light.inner_radius } else { light.outer_radius });
        tag(tree, parent, pos, &label, if inner { INNER } else { pk::IC_LIGHT }, 90.0);
    }
}

fn local_cursor(state: &EditorState) -> Vec2 {
    let cursor = Vec2::from_array(state.lighting_gizmo_cursor);
    let origin = state.lighting_view_origin.get();
    cursor - Vec2::from_array(origin)
}

fn draw_spot_cone(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, viewport: UiRect, world: Mat4, light: &Light2D) {
    let origin_w = world.w_axis.truncate().truncate();
    let dir_w = world.y_axis.truncate().truncate().normalize_or(Vec2::Y);
    let radius = light.outer_radius * actions::xy_scale(world);
    if !radius.is_finite() || radius <= 1e-4 { return; }
    let origin = project(state, origin_w, viewport);
    let tip = project(state, origin_w + dir_w * radius, viewport);
    stroke_segment(tree, parent, viewport, [origin, tip], pk::IC_LIGHT, 2.0, false);

    for (half_deg, color, dashed) in [
        (light.outer_angle_deg.clamp(1.0, 360.0) * 0.5, pk::IC_LIGHT, false),
        (light.inner_angle_deg.clamp(0.0, light.outer_angle_deg) * 0.5, INNER, true),
    ] {
        let half_rad = half_deg.to_radians();
        for sign in [-1.0_f32, 1.0_f32] {
            let ray = Vec2::from_angle(sign * half_rad).rotate(dir_w);
            stroke_segment(tree, parent, viewport, [origin, project(state, origin_w + ray * radius, viewport)], color, 1.5, dashed);
        }
        let steps = ((half_deg * 0.35).ceil() as usize).clamp(8, 64);
        for i in 0..steps {
            if dashed && i % 2 == 1 { continue; }
            let a0 = -half_rad + (2.0 * half_rad) * (i as f32 / steps as f32);
            let a1 = -half_rad + (2.0 * half_rad) * ((i + 1) as f32 / steps as f32);
            let p0 = project(state, origin_w + Vec2::from_angle(a0).rotate(dir_w) * radius, viewport);
            let p1 = project(state, origin_w + Vec2::from_angle(a1).rotate(dir_w) * radius, viewport);
            stroke_segment(tree, parent, viewport, [p0, p1], color, 1.25, dashed);
        }
    }
}

fn draw_freeform(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, viewport: UiRect, world: Mat4, light: &Light2D) {
    if light.shape_vertices.len() < 3 { return; }
    let world_pts: Vec<Vec2> = light.shape_vertices.iter().take(64).map(|&p| point(world, p)).collect();
    let screen_pts: Vec<Vec2> = world_pts.iter().map(|&p| project(state, p, viewport)).collect();
    for i in 0..screen_pts.len() {
        stroke_segment(tree, parent, viewport, [screen_pts[i], screen_pts[(i + 1) % screen_pts.len()]], crate::theme_ext::hex(0xA78BFA), 2.0, false);
    }
    let feather = light.falloff_distance.max(0.0);
    if feather > 1e-4 {
        let centroid = world_pts.iter().copied().sum::<Vec2>() / world_pts.len() as f32;
        let feather_scale = actions::xy_scale(world) * feather;
        let outer_pts: Vec<Vec2> = world_pts.iter().map(|&p| {
            let dir = (p - centroid).normalize_or(Vec2::Y);
            project(state, p + dir * feather_scale, viewport)
        }).collect();
        for i in 0..outer_pts.len() {
            stroke_segment(tree, parent, viewport, [outer_pts[i], outer_pts[(i + 1) % outer_pts.len()]], INNER, 1.0, true);
        }
    }
}

fn draw_radii(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, viewport: UiRect, world: Mat4, light: &Light2D) {
    let center = project(state, world.w_axis.truncate().truncate(), viewport);
    for (value, color, dashed, width) in [(light.outer_radius, pk::IC_LIGHT, false, 1.5), (light.inner_radius, INNER, true, 1.0)] {
        let world_radius = value * actions::xy_scale(world);
        let radius = center.distance(project(state, world.w_axis.truncate().truncate() + Vec2::X * world_radius, viewport));
        if !radius.is_finite() || radius <= 0.0 { continue; }
        let segments = ((TAU * radius / 5.0).ceil() as usize).clamp(24, 256);
        for i in 0..segments {
            let from = Vec2::from_angle(TAU * i as f32 / segments as f32);
            let to = Vec2::from_angle(TAU * (i + 1) as f32 / segments as f32);
            if !dashed || i % 2 == 0 { stroke_segment(tree, parent, viewport, [center + from * radius, center + to * radius], color, width, false); }
        }
    }
    for (handle, p, size) in radius_handles(world, light) {
        let color = if matches!(handle, Handle::Radius(true)) { INNER } else { pk::IC_LIGHT };
        handle_quad(tree, parent, viewport, project(state, p, viewport), size, color, false);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_caster(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, viewport: UiRect, entity: Entity, world: Mat4, caster: &ShadowCaster2D) {
    let (vertices, polygon) = match &caster.shape {
        ShadowShape2D::Rect { size, offset } => (
            actions::corners(*size, *offset).to_vec(),
            crate::lighting_2d_geometry::rect_world(*size, *offset, world),
        ),
        ShadowShape2D::SpriteBounds => {
            let Ok([min, max]) = crate::lighting_2d_geometry::sprite_local_bounds(state, &app.world, entity) else { return };
            let corners = vec![min.to_array(), [max.x, min.y], max.to_array(), [min.x, max.y]];
            (corners, me_render::lighting_2d::shadow_rect_world([min, max], world))
        }
        ShadowShape2D::Polygon { vertices } => (vertices.iter().take(65).copied().collect(), polygon_world(vertices, world)),
        ShadowShape2D::TilemapSolidCells => {
            if let Some(outlines) = tilemap_outlines(&app.world, entity) {
                for ring in outlines.chunks().values().flat_map(|chunk| &chunk.rings) {
                    let points = outlines.world_ring(ring).into_iter().map(|p| project(state, Vec2::from_array(p), viewport)).collect::<Vec<_>>();
                    for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
                        stroke_segment(tree, parent, viewport, [a, b], OUTLINE, 2.0, false);
                    }
                }
            }
            return;
        }
    };
    let project = |p| project(state, p, viewport);
    let points: Vec<_> = vertices.iter().map(|&p| project(point(world, p))).collect();
    let invalid = polygon.is_err() || caster.validate().is_err();
    for (index, &p) in points.iter().enumerate() {
        stroke_segment(tree, parent, viewport, [p, points[(index + 1) % points.len()]], if invalid { INVALID } else { OUTLINE }, 2.0, invalid);
    }
    if let Err(ShadowPolygonError::IntersectingEdges { first, second }) = &polygon
        && let Some(p) = intersection(&points, *first, *second).filter(|p| viewport.contains(p.x, p.y))
    {
        let mark = kit::icon(tree, "scene_view::light2d_intersection", me_ui::icons::lucide::CIRCLE_X, 14.0, INVALID);
        tree.set_style(mark, UiStyle { absolute_pos: Some((p - Vec2::splat(7.0)).to_array()), width: Some(14.0), height: Some(14.0),
            overlay: true, corner_radius: 0.0, ..tree.get(mark).unwrap().style });
        tree.add_child(parent, mark);
    }
    if let Ok(polygon) = polygon && caster.enabled && EditorState::is_entity_active(app, entity) {
        for (e, light) in actions::lights(&app.world).filter(|(e, l)| matches!(l.kind, Light2DKind::Point | Light2DKind::Spot) && l.intensity > 0.0 && l.shadows_enabled && l.shadow_strength > 0.0
            && l.target_sorting_layers.bits() & caster.target_sorting_layers.bits() != 0 && actions::active(app, *e, l))
        {
            let Some(world) = actions::transform(&app.world, e) else { continue };
            let center = world.w_axis.truncate().truncate();
            let radius = light.outer_radius * actions::xy_scale(world);
            let [min, max] = polygon.bounds();
            if center.distance_squared(center.clamp(min, max)) >= radius * radius { continue; }
            for ray in tangents(polygon.vertices(), center) {
                stroke_segment(tree, parent, viewport, [project(center), project(center + ray * radius)], [OUTLINE[0], OUTLINE[1], OUTLINE[2], 0.35], 1.0, true);
            }
        }
    }
    let cursor = local_cursor(state);
    for (handle, p, size) in caster_handles(state, entity, world, caster) {
        let p = project(p);
        let hovered = state.hovered == "scene_view" && (cursor - p).abs().max_element() <= 6.0;
        match handle {
            Handle::Mid(_) if hovered && state.lighting_gizmo.drag.is_none() && viewport.contains(p.x, p.y) => tag(tree, parent, p - Vec2::splat(6.0), "+", INNER, 12.0),
            Handle::Mid(_) => {}
            Handle::Vertex(i) => handle_quad(tree, parent, viewport, p, size, if state.lighting_gizmo.vertex == Some(i) { SELECTED } else { pk::WHITE }, false),
            _ => handle_quad(tree, parent, viewport, p, size, OUTLINE, matches!(handle, Handle::Offset)),
        }
    }
}

fn tangents(points: &[Vec2], center: Vec2) -> Vec<Vec2> {
    let mut angles: Vec<_> = points.iter().map(|&p| p - center).filter(|d| d.length_squared() > 1e-10).map(|d| d.y.atan2(d.x)).collect();
    angles.sort_by(f32::total_cmp);
    let Some((index, gap)) = (0..angles.len()).map(|i| {
        let next = (i + 1) % angles.len();
        (i, if next == 0 { angles[0] + TAU } else { angles[next] } - angles[i])
    }).max_by(|a, b| a.1.total_cmp(&b.1)) else { return Vec::new() };
    if gap < std::f32::consts::PI { return Vec::new(); }
    vec![Vec2::from_angle(angles[index]), Vec2::from_angle(angles[(index + 1) % angles.len()])]
}

fn intersection(points: &[Vec2], i: usize, j: usize) -> Option<Vec2> {
    let a = *points.get(i)?;
    let c = *points.get(j)?;
    let b = points[(i + 1) % points.len()] - a;
    let d = points[(j + 1) % points.len()] - c;
    let det = b.perp_dot(d);
    (det.abs() > 1e-5).then(|| a + b * (c - a).perp_dot(d) / det)
}

fn handle_quad(tree: &mut UiTree, parent: UiNodeId, viewport: UiRect, p: Vec2, size: f32, color: [f32; 4], round: bool) {
    if !viewport.contains(p.x, p.y) { return; }
    let kind = if round { WidgetKind::Icon { glyph: me_ui::icons::lucide::CIRCLE, size } } else { WidgetKind::Panel };
    let handle = tree.spawn("scene_view::light2d_handle", kind, UiStyle {
        absolute_pos: Some((p - Vec2::splat(size * 0.5)).to_array()), overlay: true, width: Some(size), height: Some(size),
        fill_color: if round { pk::CLEAR } else { color }, text_color: color, border_color: [0.08, 0.08, 0.09, 1.0],
        border_width: if round { 0.0 } else { 1.0 }, corner_radius: 0.0, ..Default::default()
    });
    tree.add_child(parent, handle);
}

fn tag(tree: &mut UiTree, parent: UiNodeId, pos: Vec2, value: &str, color: [f32; 4], width: f32) {
    let text = kit::text(tree, "scene_view::light2d_tag", value, 11.0, color, FontKind::Mono, Some(width));
    tree.set_style(text, UiStyle { absolute_pos: Some(pos.to_array()), overlay: true, height: Some(18.0),
        fill_color: pk::POPOVER, corner_radius: 3.0, border_color: color, border_width: 1.0, ..tree.get(text).unwrap().style });
    tree.add_child(parent, text);
}
