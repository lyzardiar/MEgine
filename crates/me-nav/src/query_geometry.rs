use me_base::Vec3;

type Point = [f64; 3];

pub(super) fn distance_squared(a: Vec3, b: Vec3) -> f64 {
    let delta = sub(a.to_array().map(f64::from), b.to_array().map(f64::from));
    dot(delta, delta)
}

pub(super) fn cross_xz_y(a: Vec3, b: Vec3, c: Vec3) -> f64 {
    let [ax, _, az] = a.to_array().map(f64::from);
    let [bx, _, bz] = b.to_array().map(f64::from);
    let [cx, _, cz] = c.to_array().map(f64::from);
    (bz - az) * (cx - ax) - (bx - ax) * (cz - az)
}

pub(super) fn triangle_height(point: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    let area = cross_xz_y(a, b, c);
    if area == 0.0 {
        return None;
    }
    let weights = [cross_xz_y(b, c, point) / area, cross_xz_y(c, a, point) / area, cross_xz_y(a, b, point) / area];
    (weights.iter().all(|&w| w >= -1e-5)).then(|| {
        (weights[0] * f64::from(a.y) + weights[1] * f64::from(b.y) + weights[2] * f64::from(c.y)) as f32
    })
}

pub(super) fn closest_on_triangle(point: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let [q, a, b, c] = [point, a, b, c].map(|v| v.to_array().map(f64::from));
    let ab = sub(b, a);
    let ac = sub(c, a);
    let ap = sub(q, a);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return to_vec(a);
    }

    let bp = sub(q, b);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return to_vec(b);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return to_vec(offset(a, ab, d1 / (d1 - d3)));
    }

    let cp = sub(q, c);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return to_vec(c);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return to_vec(offset(a, ac, d2 / (d2 - d6)));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 >= d3 && d5 >= d6 {
        return to_vec(offset(b, sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6))));
    }

    let inverse = 1.0 / (va + vb + vc);
    to_vec(offset(offset(a, ab, vb * inverse), ac, vc * inverse))
}

fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}

fn offset(origin: Point, direction: Point, t: f64) -> Point {
    std::array::from_fn(|i| origin[i] + direction[i] * t)
}

fn to_vec(point: Point) -> Vec3 {
    Vec3::from_array(point.map(|component| component as f32))
}
