//! Scene spline authoring and the shared SpriteShape2D edit transaction.

use std::{cell::{Cell, RefCell}, collections::HashMap};

use me_app::App;
use me_base::{Mat2, Mat4, Vec2};
use me_base::spline_shape_2d::{MAX_SPLINE_CONTROL_POINTS as MAX_POINTS, MIN_OPEN_SPLINE_CONTROL_POINTS, SplineControlPoint2D, SplineShapeError, SplineTangentMode,
    TANGENT_LINEAR_EPSILON, effective_tangents_2d, prepare_spline_shape_2d, spline_segment_2d};
use me_ecs::{Entity, WorldTransform};
use me_physics::Collider2D;
use me_render::{SpriteShape2D, SpriteShapeColliderSync, validate_sprite_shape_transform};
use me_scene::{SceneOp, TransactionBatch, transaction::CanvasComponentEdit};
use me_ui::UiRect;

use crate::{rect_tool::{screen_at, world_at}, state::{EditorState, FocusPanel}};

#[path = "sprite_shape_gizmo_diagnostics.rs"]
mod diagnostics;
#[path = "sprite_shape_gizmo_draw.rs"]
mod paint;
#[cfg(test)]
#[path = "sprite_shape_gizmo_tests.rs"]
mod tests;
pub(crate) use diagnostics::{Recovery, can_untangle, diagnose, recover};
pub(crate) use paint::{STROKE_PREFIX, draw};

#[derive(Default)]
pub(crate) struct State {
    selection: Option<(Entity, Option<usize>)>,
    edit_owner: Option<Entity>,
    last_valid_points: RefCell<HashMap<Entity, Vec<SplineControlPoint2D>>>,
    edit: Option<Edit>,
    pub(super) cursor: Cell<[f32; 2]>,
}

struct Edit { entity: Entity, before: SpriteShape2D, dirty: bool, changed: bool, drag: Option<Drag> }
struct Drag { handle: Handle, viewport: UiRect, inverse_xy: Mat2, cursor: [f32; 2], broken_opposite: Option<[f32; 2]> }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Handle { Left(usize), Right(usize), Point(usize), Mid(usize) }

struct Handles { tangents: Vec<(Handle, Vec2)>, points: Vec<(Handle, Vec2)>, midpoints: Vec<(Handle, Vec2)> }

impl State {
    pub(crate) fn remap(&mut self, ids: &HashMap<u64, Entity>) {
        self.selection = self.selection.and_then(|(owner, point)| Some((*ids.get(&owner.to_bits())?, point)));
        self.edit_owner = self.edit_owner.and_then(|owner| ids.get(&owner.to_bits()).copied());
        let cache = self.last_valid_points.get_mut();
        *cache = cache.drain().filter_map(|(owner, points)| Some((*ids.get(&owner.to_bits())?, points))).collect();
    }
}

fn owned(state: &EditorState, entity: Entity) -> bool {
    !state.is_playing && !state.locked_entities.contains(&entity.to_bits())
        && (state.selected == Some(entity) || state.inspected_entity() == Some(entity))
}

pub(crate) fn select(state: &mut EditorState, app: &App, entity: Entity, point: Option<usize>) -> bool {
    if !owned(state, entity) || app.world.get::<SpriteShape2D>(entity).is_none_or(|shape| point.is_some_and(|i| i >= shape.control_points.len().min(MAX_POINTS))) { return false; }
    state.tools.sprite_shape.selection = Some((entity, point));
    true
}

pub(crate) fn selected_point(state: &EditorState, app: &App, entity: Entity) -> Option<usize> {
    if state.selected != Some(entity) && state.inspected_entity() != Some(entity) { return None; }
    let count = app.world.get::<SpriteShape2D>(entity)?.control_points.len().min(MAX_POINTS);
    let index = state.tools.sprite_shape.selection.filter(|(owner, _)| *owner == entity).map_or(Some(0), |(_, index)| index)?;
    (count > 0).then(|| index.min(count - 1))
}

pub(crate) fn set_editing(state: &mut EditorState, app: &App, entity: Entity, active: bool) -> bool {
    if !owned(state, entity) || app.world.get::<SpriteShape2D>(entity).is_none() { return false; }
    if active { state.tools.sprite_shape.edit_owner = Some(entity); }
    else if state.tools.sprite_shape.edit_owner == Some(entity) { state.tools.sprite_shape.edit_owner = None; }
    true
}

pub(crate) fn is_editing(state: &EditorState, entity: Entity) -> bool { state.tools.sprite_shape.edit_owner == Some(entity) }

pub(crate) fn can_revert(state: &EditorState, entity: Entity) -> bool { state.tools.sprite_shape.last_valid_points.borrow().contains_key(&entity) }

pub(super) fn leave_editing(state: &mut EditorState) -> bool {
    let owner = state.tools.sprite_shape.edit_owner;
    if state.is_playing || owner.is_none() || (owner != state.selected && owner != state.inspected_entity()) { return false; }
    state.tools.sprite_shape.edit_owner = None;
    true
}

fn model(app: &App, entity: Entity) -> Option<Mat4> {
    app.world.get::<WorldTransform>(entity).map(WorldTransform::to_mat4)
}

fn local_diagnosis(shape: &SpriteShape2D, model: Mat4) -> Result<(), SplineShapeError> {
    shape.validate_params()?;
    let area = prepare_spline_shape_2d(&shape.control_points, shape.spline_params())?.area;
    validate_sprite_shape_transform(model, shape.is_closed.then_some(area))
}

fn record_valid(state: &EditorState, entity: Entity, shape: &SpriteShape2D) {
    let mut cache = state.tools.sprite_shape.last_valid_points.borrow_mut();
    if cache.get(&entity) != Some(&shape.control_points) { cache.insert(entity, shape.control_points.clone()); }
}

fn min_points(shape: &SpriteShape2D) -> usize {
    if shape.is_closed { 3 } else { MIN_OPEN_SPLINE_CONTROL_POINTS }
}

fn synced_collider_op(app: &App, entity: Entity, shape: &SpriteShape2D) -> Option<SceneOp> {
    if shape.collider_sync == SpriteShapeColliderSync::None { return None; }
    let next_shape = me_scene::sprite_shape_collider::build_sprite_shape_collider_shape(shape)?;
    let existing = app.world.get::<Collider2D>(entity);
    if existing.is_some_and(|c| c.shape == next_shape) { return None; }
    let mut collider = existing.cloned().unwrap_or_default();
    collider.shape = next_shape;
    Some(crate::canvas_ops::edit_op(entity, CanvasComponentEdit::Collider2D(Some(collider))))
}

pub(crate) fn rebuild_collider(state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    if !owned(state, entity) || dragging(state) { return false; }
    let Some(shape) = app.world.get::<SpriteShape2D>(entity).cloned() else { return false };
    let Some(op) = synced_collider_op(app, entity, &shape) else {
        state.status_message = if shape.collider_sync == SpriteShapeColliderSync::None {
            "Set Collider Sync mode to Edge or Polygon first".into()
        } else {
            "Collider already matches SpriteShape2D".into()
        };
        return false;
    };
    state.commit_tx(app, TransactionBatch { label: "Rebuild SpriteShape2D Collider".into(), ops: vec![op] }).is_some()
}

pub(crate) fn commit(state: &mut EditorState, app: &mut App, entity: Entity, shape: SpriteShape2D) -> bool {
    if !owned(state, entity) || dragging(state) { return false; }
    let Some(before) = app.world.get::<SpriteShape2D>(entity) else { return false };
    if before == &shape { return false; }
    if let Err(error) = shape.validate_params() { state.status_message = error.to_string(); return false; }
    diagnose(state, app, entity);
    let mut ops = Vec::with_capacity(2);
    if let Some(collider_op) = synced_collider_op(app, entity, &shape) {
        ops.push(collider_op);
    }
    ops.insert(0, SceneOp::UpdateSpriteShape2D { entity_bits: entity.to_bits(), shape: Box::new(shape) });
    let committed = state.commit_tx(app, TransactionBatch { label: "Edit SpriteShape2D".into(), ops }).is_some();
    if committed { diagnose(state, app, entity); }
    committed
}

pub(crate) fn dragging(state: &EditorState) -> bool { state.tools.sprite_shape.edit.is_some() }

pub(super) fn pointer_dragging(state: &EditorState) -> bool { state.tools.sprite_shape.edit.as_ref().is_some_and(|edit| edit.drag.is_some()) }

pub(crate) fn inspector_preview_owner(state: &EditorState) -> Option<Entity> {
    state.tools.sprite_shape.edit.as_ref().filter(|edit| edit.drag.is_none()).map(|edit| edit.entity)
}

pub(crate) fn begin(state: &mut EditorState, app: &App, entity: Entity) -> bool {
    if !owned(state, entity) || dragging(state) { return false; }
    let Some(before) = app.world.get::<SpriteShape2D>(entity) else { return false };
    diagnose(state, app, entity);
    state.tools.sprite_shape.edit = Some(Edit { entity, before: before.clone(), dirty: state.scene_dirty, changed: false, drag: None });
    true
}

pub(crate) fn preview(state: &mut EditorState, app: &mut App, entity: Entity, shape: SpriteShape2D) -> bool {
    if !owned(state, entity) || shape.validate_params().is_err() { return false; }
    let Some(edit) = state.tools.sprite_shape.edit.as_mut().filter(|edit| edit.entity == entity) else { return false };
    let Some(mut current) = app.world.get_mut::<SpriteShape2D>(entity) else { return false };
    if *current != shape { *current = shape; edit.changed = true; }
    true
}

/// Restores the captured authoring state before publishing at most one transaction.
pub(crate) fn finish(state: &mut EditorState, app: &mut App, publish: bool) -> bool {
    let Some(edit) = state.tools.sprite_shape.edit.take() else { return false };
    let can_publish = publish && owned(state, edit.entity);
    state.scene_dirty = edit.dirty;
    if edit.changed && let Some(mut current) = app.world.get_mut::<SpriteShape2D>(edit.entity) {
        let after = std::mem::replace(&mut *current, edit.before);
        if can_publish { commit(state, app, edit.entity, after); }
    }
    true
}

pub(crate) fn set_mode(state: &mut EditorState, app: &mut App, entity: Entity, index: usize, mode: SplineTangentMode) -> bool {
    let Some(mut shape) = app.world.get::<SpriteShape2D>(entity).cloned() else { return false };
    let closed = shape.is_closed;
    let points = &mut shape.control_points;
    let count = points.len();
    let Some(before) = points.get(index).copied() else { return false };
    let new_tangents = before.mode == SplineTangentMode::Linear && mode != SplineTangentMode::Linear
        && [before.left_tangent, before.right_tangent].iter().all(|&t| Vec2::from_array(t).length() <= TANGENT_LINEAR_EPSILON as f32);
    if new_tangents && count >= 2 {
        let prev_idx = if closed { (index + count - 1) % count } else { index.saturating_sub(1) };
        let next_idx = if closed { (index + 1) % count } else { (index + 1).min(count - 1) };
        let [prev, at, next] = [points[prev_idx].position, before.position, points[next_idx].position].map(Vec2::from_array);
        let direction = (next - prev).normalize_or_zero() / 3.0;
        points[index].left_tangent = (-direction * at.distance(prev)).to_array();
        points[index].right_tangent = (direction * at.distance(next)).to_array();
    }
    points[index].mode = mode;
    commit(state, app, entity, shape)
}

pub(crate) fn insert_midpoint(state: &mut EditorState, app: &mut App, entity: Entity, segment: usize) -> bool {
    let Some(mut shape) = app.world.get::<SpriteShape2D>(entity).cloned() else { return false };
    let count = shape.control_points.len();
    let min = min_points(&shape);
    if count >= MAX_POINTS { state.status_message = "Max 64 control points reached".into(); return false; }
    let seg_count = if shape.is_closed { count } else { count.saturating_sub(1) };
    if count < min || segment >= seg_count { return false; }
    split_midpoint(&mut shape.control_points, segment);
    commit(state, app, entity, shape) && select(state, app, entity, Some(segment + 1))
}

fn split_midpoint(points: &mut Vec<SplineControlPoint2D>, start: usize) {
    let end = (start + 1) % points.len();
    let curve = spline_segment_2d(&points[start], &points[end]);
    let [left, right] = curve.split_at_midpoint().map(|part| part.control_points);
    let mid = left[3];
    let mut added = SplineControlPoint2D { position: mid.as_vec2().to_array(),
        edge_scale: (points[start].edge_scale + points[end].edge_scale) * 0.5, ..Default::default() };
    if !curve.is_linear {
        // Keep adjacent segments in place when resolving previously non-collinear Continuous storage.
        for index in [start, end] {
            let point = &mut points[index];
            if point.mode == SplineTangentMode::Continuous {
                let (incoming, outgoing) = effective_tangents_2d(point);
                point.left_tangent = incoming.as_vec2().to_array();
                point.right_tangent = outgoing.as_vec2().to_array();
            }
        }
        if points[start].mode != SplineTangentMode::Linear { points[start].right_tangent = (left[1] - left[0]).as_vec2().to_array(); }
        if points[end].mode != SplineTangentMode::Linear { points[end].left_tangent = (right[2] - right[3]).as_vec2().to_array(); }
        added.mode = SplineTangentMode::Continuous;
        added.left_tangent = (left[2] - mid).as_vec2().to_array();
        added.right_tangent = (right[1] - mid).as_vec2().to_array();
    }
    points.insert(start + 1, added);
}

pub(crate) fn delete_point(state: &mut EditorState, app: &mut App, entity: Entity, index: usize) -> bool {
    let Some(mut shape) = app.world.get::<SpriteShape2D>(entity).cloned() else { return false };
    let count = shape.control_points.len();
    let min = min_points(&shape);
    if count <= min { state.status_message = format!("SpriteShape2D requires at least {min} control points"); return false; }
    if index >= count { return false; }
    shape.control_points.remove(index);
    commit(state, app, entity, shape) && select(state, app, entity, Some(index.min(count - 2)))
}

pub(super) fn delete_key(state: &mut EditorState, app: &mut App) -> bool {
    let entity = match state.focus_panel {
        FocusPanel::Scene => state.selected,
        FocusPanel::Inspector => state.inspected_entity(),
        _ => None,
    };
    let Some(entity) = entity.filter(|&entity| !state.is_playing && app.world.get::<SpriteShape2D>(entity).is_some()) else { return false };
    let Some(index) = selected_point(state, app, entity) else {
        let shape = app.world.get::<SpriteShape2D>(entity).unwrap();
        let count = shape.control_points.len();
        let min = min_points(shape);
        if count == 0 || state.tools.sprite_shape.edit_owner == Some(entity) {
            if count <= min { state.status_message = format!("SpriteShape2D requires at least {min} control points"); }
            return true;
        }
        return false;
    };
    if !dragging(state) && owned(state, entity) { delete_point(state, app, entity, index); }
    true
}

fn chosen<'a>(state: &EditorState, app: &'a App) -> Option<(Entity, &'a SpriteShape2D, Mat4)> {
    let entity = state.selected?;
    if !state.scene_is_2d || !state.show_gizmos || state.is_playing || state.tools.frame_dbg.frozen(0)
        || state.tile_brush.mode().is_some() || state.hidden_entities.contains(&entity.to_bits())
        || state.locked_entities.contains(&entity.to_bits()) { return None; }
    Some((entity, app.world.get::<SpriteShape2D>(entity)?, model(app, entity)?))
}

fn handles(state: &EditorState, app: &App, entity: Entity, shape: &SpriteShape2D, model: Mat4, viewport: UiRect) -> Handles {
    let project = |p: Vec2| screen_at(state, model.transform_point3(p.extend(0.0)), viewport);
    let points = &shape.control_points;
    let tangents = selected_point(state, app, entity).and_then(|index| {
        let point = points.get(index).filter(|point| point.mode != SplineTangentMode::Linear)?;
        let at = Vec2::from_array(point.position);
        Some(vec![(Handle::Left(index), project(at + Vec2::from_array(point.left_tangent))),
            (Handle::Right(index), project(at + Vec2::from_array(point.right_tangent)))])
    }).unwrap_or_default();
    let anchors = points.iter().take(MAX_POINTS).enumerate().map(|(i, point)| (Handle::Point(i), project(point.position.into()))).collect();
    let min = min_points(shape);
    let midpoints = if (min..MAX_POINTS).contains(&points.len()) {
        let seg_count = if shape.is_closed { points.len() } else { points.len().saturating_sub(1) };
        (0..seg_count).map(|i| {
            let [left, _] = spline_segment_2d(&points[i], &points[(i + 1) % points.len()]).split_at_midpoint();
            (Handle::Mid(i), project(left.control_points[3].as_vec2()))
        }).collect()
    } else { Vec::new() };
    Handles { tangents, points: anchors, midpoints }
}

fn nearest(handles: &[(Handle, Vec2)], cursor: Vec2, radius: f32) -> Option<Handle> {
    handles.iter().filter_map(|&(handle, center)| {
        let distance = center.distance_squared(cursor);
        (distance <= radius * radius).then_some((handle, distance))
    }).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(handle, _)| handle)
}

impl Handles {
    fn hit(&self, cursor: Vec2) -> Option<Handle> {
        nearest(&self.tangents, cursor, 6.0).or_else(|| nearest(&self.points, cursor, 6.5)).or_else(|| nearest(&self.midpoints, cursor, 6.0))
    }
}

pub(super) fn press(state: &mut EditorState, app: &mut App, cursor: [f32; 2], viewport: UiRect, delete: bool) -> bool {
    let Some((entity, shape, model)) = chosen(state, app) else { return false };
    if validate_sprite_shape_transform(model, None).is_err() { return false; }
    let hit = handles(state, app, entity, shape, model, viewport);
    let cursor_point = Vec2::from_array(cursor);
    if delete {
        let Some(Handle::Point(index)) = nearest(&hit.points, cursor_point, 6.5) else { return false };
        state.focus_panel = FocusPanel::Scene;
        select(state, app, entity, Some(index));
        delete_point(state, app, entity, index);
        return true;
    }
    let Some(handle) = hit.hit(cursor_point) else { return false };
    state.focus_panel = FocusPanel::Scene;
    set_editing(state, app, entity, true);
    if let Handle::Mid(segment) = handle { insert_midpoint(state, app, entity, segment); return true; }
    if let Handle::Point(index) = handle { select(state, app, entity, Some(index)); }
    if begin(state, app, entity) {
        let xy = Mat2::from_cols(model.x_axis.truncate().truncate(), model.y_axis.truncate().truncate());
        state.tools.sprite_shape.edit.as_mut().unwrap().drag = Some(Drag { handle, viewport, inverse_xy: xy.inverse(), cursor, broken_opposite: None });
    }
    true
}

pub(super) fn motion(state: &mut EditorState, app: &mut App, cursor: [f32; 2], shift: bool, ctrl: bool, alt: bool) -> bool {
    let Some(edit) = state.tools.sprite_shape.edit.as_ref().filter(|edit| edit.drag.is_some()) else { return false };
    let entity = edit.entity;
    if chosen(state, app).is_none_or(|(owner, _, _)| owner != entity) { return finish(state, app, false); }
    let drag = edit.drag.as_ref().unwrap();
    let mut delta = (world_at(state, cursor, drag.viewport) - world_at(state, drag.cursor, drag.viewport)).truncate();
    if shift && matches!(drag.handle, Handle::Point(_)) {
        if delta.x.abs() >= delta.y.abs() { delta.y = 0.0; } else { delta.x = 0.0; }
    }
    let local = drag.inverse_xy * delta;
    let mut shape = edit.before.clone();
    let mut broken_opposite = drag.broken_opposite;
    match drag.handle {
        Handle::Point(i) if cursor != drag.cursor => {
            let point = &mut shape.control_points[i];
            let original = Vec2::from_array(point.position);
            let mut position = original + local;
            if (ctrl || state.snap_enabled) && state.snap_increment.is_finite() && state.snap_increment > 0.0 {
                let step = state.snap_increment;
                if shift {
                    // Snap the moving world axis, keeping the locked world coordinate exact.
                    let axis = if delta.y == 0.0 { 0 } else { 1 };
                    if let Some(world) = model(app, entity) {
                        let at = world.transform_point3(original.extend(0.0))[axis];
                        delta[axis] = ((at + delta[axis]) / step).round() * step - at;
                        position = original + drag.inverse_xy * delta;
                    }
                } else { position = (position / step).round() * step; }
            }
            point.position = position.to_array();
        }
        Handle::Left(i) | Handle::Right(i) if cursor != drag.cursor || broken_opposite.is_some() || alt && edit.changed => {
            let left = matches!(drag.handle, Handle::Left(_));
            let point = &mut shape.control_points[i];
            if alt && broken_opposite.is_none() && point.mode == SplineTangentMode::Continuous
                && let Some(current) = app.world.get::<SpriteShape2D>(entity).and_then(|shape| shape.control_points.get(i)) {
                broken_opposite = Some(if left { current.right_tangent } else { current.left_tangent });
            }
            move_tangent(point, left, local, broken_opposite);
        }
        _ => {}
    }
    state.tools.sprite_shape.edit.as_mut().unwrap().drag.as_mut().unwrap().broken_opposite = broken_opposite;
    preview(state, app, entity, shape);
    true
}

fn move_tangent(point: &mut SplineControlPoint2D, left: bool, delta: Vec2, broken_opposite: Option<[f32; 2]>) {
    let (active, opposite) = if left { (&mut point.left_tangent, &mut point.right_tangent) } else { (&mut point.right_tangent, &mut point.left_tangent) };
    let moved = Vec2::from_array(*active) + delta;
    *active = moved.to_array();
    let length = moved.length();
    if let Some(saved) = broken_opposite {
        point.mode = SplineTangentMode::Broken;
        *opposite = saved;
    } else if point.mode == SplineTangentMode::Continuous && length > TANGENT_LINEAR_EPSILON as f32 {
        *opposite = (-moved / length * Vec2::from_array(*opposite).length()).to_array();
    }
}
