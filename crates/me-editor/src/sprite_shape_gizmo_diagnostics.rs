//! Diagnosis and explicit authoring repairs. Invalid contours remain editable.

use glam::{EulerRot, Quat, Vec2};
use me_ecs::{LocalTransform, ParentEntity};
use me_render::sprite_shape_2d::default_square_control_points;

use super::*;

#[derive(Clone, Copy)]
pub(crate) enum Recovery { RevertLastValid, UntangleCrossing, ResetSquare, TrimTo64, SanitizeParameters, FlattenToXy, FixZeroScale }

pub(crate) fn diagnose(state: &EditorState, app: &App, entity: Entity) -> Option<SplineShapeError> {
    let shape = app.world.get::<SpriteShape2D>(entity)?;
    let Some(model) = model(app, entity) else { return Some(SplineShapeError::InvalidTransform); };
    match local_diagnosis(shape, model) {
        Ok(()) => {
            if !state.is_playing && !state.tools.sprite_shape.edit.as_ref().is_some_and(|edit| edit.entity == entity) {
                record_valid(state, entity, shape);
            }
            None
        }
        Err(error) => Some(error),
    }
}

/// Checks the same candidate that Recover will publish, including the post-repair geometry for Untangle.
pub(crate) fn can_untangle(state: &EditorState, app: &App, entity: Entity) -> bool {
    repair_crossing(state, app, entity).is_some()
}

pub(crate) fn recover(state: &mut EditorState, app: &mut App, entity: Entity, action: Recovery) -> bool {
    if !owned(state, entity) || dragging(state) { return false; }
    let Some(mut shape) = app.world.get::<SpriteShape2D>(entity).cloned() else { return false };
    match action {
        Recovery::RevertLastValid => {
            let Some(points) = state.tools.sprite_shape.last_valid_points.borrow().get(&entity).cloned() else { return false };
            shape.control_points = points;
        }
        Recovery::UntangleCrossing => {
            let Some(candidate) = repair_crossing(state, app, entity) else { return false };
            shape = candidate;
        }
        Recovery::ResetSquare => shape.control_points = default_square_control_points(),
        Recovery::TrimTo64 => shape.control_points.truncate(MAX_POINTS),
        Recovery::SanitizeParameters => sanitize(&mut shape),
        Recovery::FlattenToXy | Recovery::FixZeroScale => return repair_transform(state, app, entity, action),
    }
    commit(state, app, entity, shape)
}

fn repair_crossing(state: &EditorState, app: &App, entity: Entity) -> Option<SpriteShape2D> {
    let SplineShapeError::SelfIntersecting { first_segment, second_segment } = diagnose(state, app, entity)? else { return None };
    let mut shape = app.world.get::<SpriteShape2D>(entity)?.clone();
    let points = &mut shape.control_points;
    if first_segment == second_segment {
        let next = (first_segment + 1) % points.len();
        let chord = (Vec2::from_array(points[next].position) - Vec2::from_array(points[first_segment].position)) / 3.0;
        for i in [first_segment, next] {
            let point = &mut points[i];
            let (left, right) = effective_tangents_2d(point);
            point.left_tangent = left.as_vec2().to_array();
            point.right_tangent = right.as_vec2().to_array();
            point.mode = SplineTangentMode::Broken;
        }
        points[first_segment].right_tangent = chord.to_array();
        points[next].left_tangent = (-chord).to_array();
    } else {
        let reversed = &mut points[first_segment + 1..=second_segment];
        reversed.reverse();
        for point in reversed { std::mem::swap(&mut point.left_tangent, &mut point.right_tangent); }
    }
    local_diagnosis(&shape, model(app, entity)?).ok()?;
    Some(shape)
}

fn sanitize(shape: &mut SpriteShape2D) {
    let finite = |value: f32, fallback| if value.is_finite() { value } else { fallback };
    let clamp = |value, fallback, min, max| finite(value, fallback).clamp(min, max);
    let defaults = SpriteShape2D::default();
    for point in &mut shape.control_points {
        point.position = point.position.map(|value| finite(value, 0.0));
        point.left_tangent = point.left_tangent.map(|value| finite(value, 0.0));
        point.right_tangent = point.right_tangent.map(|value| finite(value, 0.0));
        point.edge_scale = clamp(point.edge_scale, 1.0, 0.1, 8.0);
    }
    shape.spline_detail_tolerance = clamp(shape.spline_detail_tolerance, defaults.spline_detail_tolerance, 0.001, 0.5);
    shape.fill_color = shape.fill_color.map(|value| finite(value, 1.0));
    shape.edge_color = shape.edge_color.map(|value| finite(value, 1.0));
    shape.fill_uv_offset = shape.fill_uv_offset.map(|value| finite(value, 0.0));
    shape.fill_pixels_per_unit_scale = clamp(shape.fill_pixels_per_unit_scale, defaults.fill_pixels_per_unit_scale, 0.05, 64.0);
    shape.edge_width = clamp(shape.edge_width, defaults.edge_width, 0.001, 64.0);
    shape.edge_offset = clamp(shape.edge_offset, defaults.edge_offset, -1.0, 1.0);
    shape.miter_limit = clamp(shape.miter_limit, defaults.miter_limit, 1.0, 8.0);
}

fn repair_transform(state: &mut EditorState, app: &mut App, entity: Entity, action: Recovery) -> bool {
    let Some(before) = app.world.get::<LocalTransform>(entity).copied() else { return false };
    let mut local = before;
    if matches!(action, Recovery::FlattenToXy) {
        let parent = app.world.get::<ParentEntity>(entity).and_then(|parent| model(app, parent.0)).unwrap_or(Mat4::IDENTITY);
        let scale = Mat2::from_cols(parent.x_axis.truncate().truncate(), parent.y_axis.truncate().truncate());
        let (_, _, yaw) = before.rotation_quat().to_euler(EulerRot::XYZ);
        if !yaw.is_finite() { return false; }
        // A tilted ancestor needs its own repair. Avoid storing a local edit that cannot flatten this plane.
        if scale.determinant() == 0.0 || parent.x_axis.z.abs() > parent.x_axis.length() * 1e-5
            || parent.y_axis.z.abs() > parent.y_axis.length() * 1e-5 {
            state.status_message = "Flatten the parent to 2D XY first".into();
            return false;
        }
        local.rotation = Quat::from_rotation_z(yaw).to_array();
    } else {
        local.scale = local.scale.map(|scale| if scale == 0.0 || !scale.is_finite() { 1.0 } else { scale });
    }
    local != before && state.commit_tx(app, TransactionBatch { label: "Repair SpriteShape2D Transform".into(),
        ops: vec![SceneOp::SetTransform { entity_bits: entity.to_bits(), translation: local.translation, rotation: local.rotation, scale: local.scale }] }).is_some()
}
