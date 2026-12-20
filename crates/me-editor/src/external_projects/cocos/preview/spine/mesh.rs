mod bake;
pub(super) use bake::{Baker, Budget};

use glam::Mat2;

use super::{Mat4, Value, Vec2, affine};

pub(super) fn points(attachment: &Value, bone: Mat4, bones: &[Mat4]) -> Option<Vec<(Vec2, Vec2)>> {
    let uvs = attachment["uvs"].as_array()?;
    if !(6..=2048).contains(&uvs.len()) || uvs.len() % 2 != 0 {
        return None;
    }
    let transformed = positions(attachment, bone, bones, uvs.len() / 2)?;
    uvs.chunks_exact(2).zip(transformed).map(|(pair, position)| {
        let uv = Vec2::new(scalar(&pair[0])?, 1.0 - scalar(&pair[1])?);
        Some((uv, position))
    }).collect()
}

// Clipping polygons and meshes share the same weighted Spine vertex stream.
pub(super) fn positions(attachment: &Value, bone: Mat4, bones: &[Mat4], count: usize) -> Option<Vec<Vec2>> {
    let vertices = attachment["vertices"].as_array()?;
    if !(3..=1024).contains(&count) { return None; }
    let weighted = vertices.len() != count * 2;
    let mut values = vertices.iter();
    let mut points = Vec::with_capacity(count);
    for _ in 0..count {
        let position = if weighted {
            let count = values.next()?.as_u64()?;
            if !(1..=32).contains(&count) {
                return None;
            }
            let mut total = 0.0;
            let mut sum = Vec2::ZERO;
            for _ in 0..count {
                let index = usize::try_from(values.next()?.as_u64()?).ok()?;
                let p = Vec2::new(scalar(values.next()?)?, scalar(values.next()?)?);
                let weight = scalar(values.next()?)?;
                if !(0.0..=1.0).contains(&weight) {
                    return None;
                }
                sum += bones.get(index)?.transform_point3(p.extend(0.0)).truncate() * weight;
                total += weight;
            }
            if (total - 1.0).abs() > 0.01 {
                return None;
            }
            sum
        } else {
            let p = Vec2::new(scalar(values.next()?)?, scalar(values.next()?)?);
            bone.transform_point3(p.extend(0.0)).truncate()
        };
        if !position.is_finite() {
            return None;
        }
        points.push(position);
    }
    if values.next().is_some() {
        return None;
    }
    Some(points)
}

// Keep the original atlas for meshes whose setup vertices agree on a
// single UV-to-position transform. This faster path does not mask the hull.
pub(super) fn setup_quad(points: &[(Vec2, Vec2)]) -> Option<Mat4> {
    // Pick a wide UV triangle in two linear scans to limit rounding error.
    let &(a, p) = points.first()?;
    let farthest = |score: &dyn Fn(Vec2) -> f32| {
        points
            .iter()
            .copied()
            .max_by(|x, y| score(x.0 - a).total_cmp(&score(y.0 - a)))
    };
    let (b, q) = farthest(&Vec2::length_squared)?;
    let (c, r) = farthest(&|v| (b - a).perp_dot(v).abs())?;
    let uv = Mat2::from_cols(b - a, c - a);
    let area = uv.determinant();
    if !area.is_finite() || area.abs() < 1e-5 {
        return None;
    }
    let axes = Mat2::from_cols(q - p, r - p) * uv.inverse();
    let offset = p - axes * a;
    if !points
        .iter()
        .all(|(uv, pos)| (axes * *uv + offset).distance(*pos) <= 0.1)
    {
        return None;
    }
    Some(affine(axes.x_axis, axes.y_axis, offset))
}

fn scalar(value: &Value) -> Option<f32> {
    let n = value.as_f64()? as f32;
    n.is_finite().then_some(n)
}
