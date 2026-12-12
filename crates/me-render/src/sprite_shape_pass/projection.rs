use glam::{Mat4, Vec4};
use me_base::spline_shape_2d::{MIN_SPLINE_AREA, SplineShapeError};
use me_gpu::{OrderedPrimitive, OrderedQuad, WorldProjectedTriangle};

use crate::sprite_shape_mesh::Triangle;

/// Validates the SpriteShape2D world plane and, when known, its projected area.
pub fn validate_sprite_shape_transform(model: Mat4, area: Option<f64>) -> Result<(), SplineShapeError> {
    let [x, y, z, w] = [model.x_axis, model.y_axis, model.z_axis, model.w_axis];
    if !model.is_finite() || [x.w, y.w, z.w, w.w] != [0.0, 0.0, 0.0, 1.0] { return Err(SplineShapeError::InvalidTransform); }
    let [x, y, z] = [x, y, z].map(|v| v.truncate().as_dvec3());
    let jacobian = x.x * y.y - x.y * y.x;
    if x.z.abs() > x.length() * 1.0e-5 || y.z.abs() > y.length() * 1.0e-5 || jacobian == 0.0 || x.cross(y).dot(z) == 0.0 {
        return Err(SplineShapeError::InvalidTransform);
    }
    if area.is_some_and(|area| jacobian.abs() * area <= MIN_SPLINE_AREA) { return Err(SplineShapeError::DegenerateContour); }
    Ok(())
}

#[derive(Clone, Copy)]
struct ClipVertex {
    position: Vec4,
    uv: glam::Vec2,
}

pub(super) fn append_triangle(out: &mut Vec<OrderedPrimitive>, triangle: Triangle, matrix: Mat4, material: OrderedQuad) {
    let clip = triangle.map(|v| ClipVertex { position: matrix * v.position.as_vec2().extend(0.0).extend(1.0), uv: v.corner.into() });
    if clip.iter().any(|v| !v.position.is_finite()) { return; }
    let distances = |v: Vec4| [v.w + v.x, v.w - v.x, v.w + v.y, v.w - v.y, v.z, v.w - v.z];
    let masks = clip.map(|v| distances(v.position).iter().enumerate().fold(0_u8, |mask, (i, d)| mask | (u8::from(*d < 0.0) << i)));
    if masks[0] & masks[1] & masks[2] != 0 { return; }
    let mut emit = |tri: [ClipVertex; 3]| {
        if let Some(triangle) = WorldProjectedTriangle::new(material, tri.map(|v| v.position), tri.map(|v| v.uv.to_array())) {
            out.push(OrderedPrimitive::WorldProjected(triangle));
        }
    };
    if masks[0] | masks[1] | masks[2] == 0 { emit(clip); return; }
    let mut polygon = clip.to_vec();
    let mut next = Vec::with_capacity(9);
    for plane in 0..6 {
        let Some(&last) = polygon.last() else { return; };
        let mut a = last;
        let mut da = distances(a.position)[plane];
        for &b in &polygon {
            let db = distances(b.position)[plane];
            if (da < 0.0) != (db < 0.0) && da != 0.0 && db != 0.0 {
                // Always interpolate from the outside endpoint so shared edges agree.
                let (outside, inside, d0, d1) = if da < 0.0 { (a, b, da, db) } else { (b, a, db, da) };
                let t = (f64::from(d0) / (f64::from(d0) - f64::from(d1))) as f32;
                next.push(ClipVertex { position: outside.position * (1.0 - t) + inside.position * t, uv: outside.uv.lerp(inside.uv, t) });
            }
            if db >= 0.0 { next.push(b); }
            (a, da) = (b, db);
        }
        polygon.clear();
        std::mem::swap(&mut polygon, &mut next);
    }
    polygon.retain(|v| v.position.w > 0.0);
    for edge in polygon.get(1..).unwrap_or_default().windows(2) { emit([polygon[0], edge[0], edge[1]]); }
}
