use super::{editable, transact};
use crate::state::EditorState;
use me_app::App;
use me_base::{Quat, Vec2, spline_shape_2d::{SplineControlPoint2D, SplineShapeError, SplineTangentMode, prepare_spline_shape_2d, spline_segment_2d}};
use me_ecs::{Entity, LocalTransform, WorldTransform};
use me_render::SpriteShape2D;
use me_scene::transaction::SceneOp;

fn geometry(shape: &SpriteShape2D) -> Result<usize, SplineShapeError> {
    shape.validate_params()?;
    prepare_spline_shape_2d(&shape.control_points, shape.spline_params()).map(|shape| shape.ring.len())
}

pub(crate) fn diagnose(app: &App, owner: Entity, shape: &SpriteShape2D) -> Result<usize, SplineShapeError> {
    let count = geometry(shape)?;
    if let Some(transform) = app.world.get::<WorldTransform>(owner) {
        let m = transform.matrix;
        let x = Vec2::new(m[0], m[1]).length();
        let y = Vec2::new(m[4], m[5]).length();
        if !m.iter().all(|v| v.is_finite()) || m[2].abs() > x * 1.0e-5 || m[6].abs() > y * 1.0e-5 || m[0] * m[5] == m[1] * m[4] {
            return Err(SplineShapeError::InvalidTransform);
        }
    }
    Ok(count)
}

fn remember(state: &EditorState, owner: Entity, shape: &SpriteShape2D) {
    if geometry(shape).is_ok() { state.canvas_controls.sprite_shape.last_valid.borrow_mut().insert(owner, shape.control_points.clone()); }
}

pub(crate) fn edit(state: &mut EditorState, app: &mut App, owner: Entity, label: &str, change: impl FnOnce(&mut SpriteShape2D)) {
    if !editable(state, owner) { return; }
    let Some(before) = app.world.get::<SpriteShape2D>(owner) else { return; };
    let mut next = before.clone();
    change(&mut next);
    if next == *before { return; }
    remember(state, owner, before);
    if transact(state, app, label, SceneOp::UpdateSpriteShape2D { entity_bits: owner.to_bits(), shape: Box::new(next) }).is_some()
        && let Some(shape) = app.world.get::<SpriteShape2D>(owner) { remember(state, owner, shape); }
}

pub(super) struct Preview { owner: Entity, before: SpriteShape2D }

pub(super) fn preview_is_stale(state: &EditorState, app: &App) -> bool {
    state.canvas_controls.sprite_shape.preview.as_ref().is_some_and(|p| {
        state.inspected_entity() != Some(p.owner) || !editable(state, p.owner) || app.world.get::<SpriteShape2D>(p.owner).is_none()
    })
}

pub(crate) fn begin(state: &mut EditorState, app: &App, owner: Entity) -> bool {
    if !editable(state, owner) || state.canvas_controls.sprite_shape.preview.is_some() { return false; }
    let Some(shape) = app.world.get::<SpriteShape2D>(owner) else { return false; };
    state.canvas_controls.sprite_shape.preview = Some(Preview { owner, before: shape.clone() });
    true
}

pub(crate) fn preview(state: &mut EditorState, app: &mut App, owner: Entity, change: impl FnOnce(&mut SpriteShape2D)) -> bool {
    if !editable(state, owner) || state.canvas_controls.sprite_shape.preview.as_ref().is_none_or(|p| p.owner != owner) { return false; }
    let Some(mut shape) = app.world.get_mut::<SpriteShape2D>(owner) else { return false; };
    let mut next = shape.clone();
    change(&mut next);
    if next.validate_params().is_err() { return false; }
    *shape = next;
    true
}

pub(crate) fn finish(state: &mut EditorState, app: &mut App, label: &str, save: bool) -> bool {
    let Some(Preview { owner, before }) = state.canvas_controls.sprite_shape.preview.take() else { return false; };
    if let Some(mut shape) = app.world.get_mut::<SpriteShape2D>(owner) {
        let after = std::mem::replace(&mut *shape, before);
        if save && state.inspected_entity() == Some(owner) { edit(state, app, owner, label, |shape| *shape = after); }
    }
    true
}

pub(super) fn set_mode(state: &mut EditorState, app: &mut App, owner: Entity, index: usize, mode: SplineTangentMode) {
    edit(state, app, owner, "Set Spline Tangent Mode", |shape| {
        let points = &mut shape.control_points;
        let n = points.len();
        if index >= n || n < 3 { return; }
        let previous = Vec2::from_array(points[(index + n - 1) % n].position);
        let next = Vec2::from_array(points[(index + 1) % n].position);
        let point = &mut points[index];
        if point.mode == SplineTangentMode::Linear && mode != SplineTangentMode::Linear
            && Vec2::from_array(point.left_tangent).length() <= 1.0e-5 && Vec2::from_array(point.right_tangent).length() <= 1.0e-5 {
            let position = Vec2::from_array(point.position);
            let axis = (next - previous).normalize_or_zero() / 3.0;
            point.left_tangent = (-axis * (position - previous).length()).to_array();
            point.right_tangent = (axis * (next - position).length()).to_array();
        }
        point.mode = mode;
    });
}

pub(super) fn insert_midpoint(state: &mut EditorState, app: &mut App, owner: Entity, index: usize) -> bool {
    let Some(shape) = app.world.get::<SpriteShape2D>(owner) else { return false; };
    let len = shape.control_points.len();
    if !(3..64).contains(&len) || index >= len { return false; }
    edit(state, app, owner, "Insert Spline Midpoint", |shape| {
        let points = &mut shape.control_points;
        let next = (index + 1) % len;
        let segment = spline_segment_2d(&points[index], &points[next]);
        let position = |p: [f64; 2]| p.map(|coordinate| coordinate as f32);
        let [left_half, right_half] = segment.split_at_midpoint();
        let [p0, a, inner_left, middle_pos] = left_half.control_points;
        let [_, inner_right, c, p3] = right_half.control_points;
        let mut middle = SplineControlPoint2D { position: position(middle_pos.to_array()), edge_scale: (points[index].edge_scale + points[next].edge_scale) * 0.5, ..Default::default() };
        if !segment.is_linear {
            let (left, _) = me_base::spline_shape_2d::effective_tangents_2d(&points[index]);
            let (_, right) = me_base::spline_shape_2d::effective_tangents_2d(&points[next]);
            for (point, tangent, opposite, outgoing) in [(index, a - p0, left, true), (next, c - p3, right, false)] {
                if points[point].mode == SplineTangentMode::Linear { continue; }
                let point = &mut points[point];
                if point.mode == SplineTangentMode::Continuous && tangent.length() <= 1.0e-5 { point.mode = SplineTangentMode::Broken; }
                (point.left_tangent, point.right_tangent) = if outgoing { (position(opposite.to_array()), position(tangent.to_array())) } else { (position(tangent.to_array()), position(opposite.to_array())) };
            }
            middle.mode = SplineTangentMode::Continuous;
            middle.left_tangent = position((inner_left - middle_pos).to_array());
            middle.right_tangent = position((inner_right - middle_pos).to_array());
        }
        points.insert(index + 1, middle);
    });
    app.world.get::<SpriteShape2D>(owner).is_some_and(|shape| shape.control_points.len() == len + 1)
}

pub(super) fn delete_point(state: &mut EditorState, app: &mut App, owner: Entity, index: usize) -> bool {
    let Some(shape) = app.world.get::<SpriteShape2D>(owner) else { return false; };
    let len = shape.control_points.len();
    if len <= 3 || index >= len {
        state.status_message = "SpriteShape2D requires at least 3 control points".into();
        return false;
    }
    edit(state, app, owner, "Delete Spline Control Point", |shape| { shape.control_points.remove(index); });
    app.world.get::<SpriteShape2D>(owner).is_some_and(|shape| shape.control_points.len() < len)
}

pub(super) fn untangled(shape: &SpriteShape2D) -> Option<Vec<SplineControlPoint2D>> {
    let Err(SplineShapeError::SelfIntersecting { first_segment, second_segment }) = geometry(shape) else { return None };
    let mut shape = shape.clone();
    let points = &mut shape.control_points;
    let a = first_segment.min(second_segment);
    let b = first_segment.max(second_segment);
    if a == b {
        let next = (a + 1) % points.len();
        let tangent = (Vec2::from_array(points[next].position) - Vec2::from_array(points[a].position)) / 3.0;
        points[a].right_tangent = tangent.to_array();
        points[next].left_tangent = (-tangent).to_array();
        for (index, left) in [(a, false), (next, true)] {
            if points[index].mode == SplineTangentMode::Continuous {
                let p = &mut points[index];
                let inactive = if left { &mut p.right_tangent } else { &mut p.left_tangent };
                *inactive = ((if left { tangent } else { -tangent }).normalize_or_zero() * Vec2::from_array(*inactive).length()).to_array();
            }
        }
    } else {
        points[a + 1..=b].reverse();
        for point in &mut points[a + 1..=b] { std::mem::swap(&mut point.left_tangent, &mut point.right_tangent); }
    }
    geometry(&shape).is_ok().then_some(shape.control_points)
}

pub(super) fn recover(id: &str, state: &mut EditorState, app: &mut App, owner: Entity) {
    match id {
        "Btn_ShapeRevertValid" => {
            let points = state.canvas_controls.sprite_shape.last_valid.borrow().get(&owner).cloned();
            if let Some(points) = points { edit(state, app, owner, "Revert Spline to Last Valid", |shape| shape.control_points = points); }
        }
        "Btn_ShapeUntangle" => {
            if let Some(points) = app.world.get::<SpriteShape2D>(owner).and_then(untangled) {
                edit(state, app, owner, "Untangle Spline", |shape| shape.control_points = points);
            }
        }
        "Btn_ShapeResetSquare" => edit(state, app, owner, "Reset Spline to Square", |shape| shape.control_points = SpriteShape2D::default().control_points),
        "Btn_ShapeTrimPoints" => edit(state, app, owner, "Trim Spline Control Points", |shape| shape.control_points.truncate(64)),
        "Btn_ShapeSanitizeParams" => edit(state, app, owner, "Sanitize Spline Parameters", sanitize),
        "Btn_ShapeFlatten" | "Btn_ShapeFixZeroScale" => {
            let Some(mut local) = app.world.get::<LocalTransform>(owner).copied() else { return; };
            if id == "Btn_ShapeFlatten" {
                let rotation = Quat::from_array(local.rotation);
                let x = rotation * me_base::Vec3::X;
                let angle = if x.is_finite() { x.y.atan2(x.x) } else { 0.0 };
                local.rotation = Quat::from_rotation_z(angle).to_array();
            } else {
                for scale in &mut local.scale[..2] { if !scale.is_finite() || *scale == 0.0 { *scale = 1.0; } }
            }
            transact(state, app, "Fix Sprite Shape Transform", SceneOp::SetTransform { entity_bits: owner.to_bits(), translation: local.translation, rotation: local.rotation, scale: local.scale });
        }
        _ => {}
    }
}

fn sanitize(shape: &mut SpriteShape2D) {
    let finite = |n: f32, fallback: f32| if n.is_finite() { n } else { fallback };
    let defaults = SpriteShape2D::default();
    shape.spline_detail_tolerance = finite(shape.spline_detail_tolerance, defaults.spline_detail_tolerance).clamp(0.001, 0.5);
    shape.fill_pixels_per_unit_scale = finite(shape.fill_pixels_per_unit_scale, 1.0).clamp(0.05, 64.0);
    shape.edge_width = finite(shape.edge_width, defaults.edge_width).clamp(0.001, 64.0);
    shape.edge_offset = finite(shape.edge_offset, 0.0).clamp(-1.0, 1.0);
    shape.miter_limit = finite(shape.miter_limit, 2.0).clamp(1.0, 8.0);
    for v in shape.fill_color.iter_mut().chain(&mut shape.edge_color) { *v = finite(*v, 1.0); }
    for v in &mut shape.fill_uv_offset { *v = finite(*v, 0.0); }
    for point in &mut shape.control_points {
        point.edge_scale = finite(point.edge_scale, 1.0).clamp(0.1, 8.0);
        for v in point.position.iter_mut().chain(&mut point.left_tangent).chain(&mut point.right_tangent) { *v = finite(*v, 0.0); }
    }
}
