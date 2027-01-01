//! Exact signed distance, cubic/quadratic root solvers, and ray-crossing winding math.

use super::contour::{SignedDistance, Vec2};

pub(super) fn signed_dist_linear(p0: Vec2, p1: Vec2, origin: Vec2) -> (SignedDistance, f64) {
    let ab = p1.sub(p0);
    let aq = origin.sub(p0);
    let ab_len_sq = ab.len_sq();
    let param = if ab_len_sq > 1e-12 { aq.dot(ab) / ab_len_sq } else { 0.0 };
    let eq = if param > 0.5 { p1.sub(origin) } else { p0.sub(origin) };
    let endpoint_dist = eq.len();
    if param > 0.0 && param < 1.0 {
        let dir = ab.normalized();
        let ortho_dist = dir.cross(aq);
        if ortho_dist.abs() < endpoint_dist {
            return (SignedDistance { distance: ortho_dist, dot: 0.0 }, param);
        }
    }
    let sign = if ab.cross(aq) >= 0.0 { 1.0 } else { -1.0 };
    let dir = ab.normalized();
    let dot = dir.dot(eq.normalized()).abs();
    (SignedDistance { distance: sign * endpoint_dist, dot }, param)
}

pub(super) fn signed_dist_quadratic(p0: Vec2, p1: Vec2, p2: Vec2, origin: Vec2) -> (SignedDistance, f64) {
    let qa = p0.sub(origin);
    let ab = p1.sub(p0);
    let br = p0.sub(p1.scale(2.0)).add(p2);
    let a = br.dot(br);
    let b = 3.0 * ab.dot(br);
    let c = 2.0 * ab.dot(ab) + qa.dot(br);
    let d = qa.dot(ab);

    let mut roots = [0.0f64; 3];
    let root_count = solve_cubic(&mut roots, a, b, c, d);

    let ep_dir_0 = if ab.len_sq() > 1e-12 { ab } else { p2.sub(p0) }.normalized();
    let mut min_dist = qa.len();
    let mut sign = if ep_dir_0.cross(qa.scale(-1.0)) >= 0.0 { 1.0 } else { -1.0 };
    let mut best_t = if ab.len_sq() > 1e-12 { -qa.dot(ab) / ab.len_sq() } else { 0.0 };

    let ep_dir_1_raw = p2.sub(p1);
    let ep_dir_1 = if ep_dir_1_raw.len_sq() > 1e-12 { ep_dir_1_raw } else { p2.sub(p0) }.normalized();
    let p2_origin = p2.sub(origin);
    let end_dist = p2_origin.len();
    if end_dist < min_dist {
        min_dist = end_dist;
        sign = if ep_dir_1.cross(p2_origin.scale(-1.0)) >= 0.0 { 1.0 } else { -1.0 };
        let l1 = ep_dir_1_raw.len_sq();
        best_t = if l1 > 1e-12 { 1.0 + p2_origin.scale(-1.0).dot(ep_dir_1_raw) / l1 } else { 1.0 };
    }

    for &t in &roots[..root_count] {
        if t > 0.0 && t < 1.0 {
            let qe = qa.add(ab.scale(2.0 * t)).add(br.scale(t * t));
            let dist = qe.len();
            if dist <= min_dist {
                min_dist = dist;
                let tang = ab.add(br.scale(t));
                sign = if tang.cross(qe.scale(-1.0)) >= 0.0 { 1.0 } else { -1.0 };
                best_t = t;
            }
        }
    }

    let dot = if best_t <= 0.0 {
        ep_dir_0.dot(qa.normalized()).abs()
    } else if best_t >= 1.0 {
        ep_dir_1.dot(p2_origin.normalized()).abs()
    } else {
        0.0
    };
    (SignedDistance { distance: sign * min_dist, dot }, best_t)
}

/// Solve `a*x^3 + b*x^2 + c*x + d = 0` for real roots in `out`.
fn solve_cubic(out: &mut [f64; 3], a: f64, b: f64, c: f64, d: f64) -> usize {
    if a.abs() < 1e-12 {
        return solve_quadratic(out, b, c, d);
    }
    let bn = b / a;
    let cn = c / a;
    let dn = d / a;
    let q = (bn * bn - 3.0 * cn) / 9.0;
    let r = (bn * (2.0 * bn * bn - 9.0 * cn) + 27.0 * dn) / 54.0;
    let q3 = q * q * q;
    let r2 = r * r;
    let shift = bn / 3.0;
    if r2 < q3 {
        let ratio = (r / q3.sqrt()).clamp(-1.0, 1.0);
        let theta = ratio.acos();
        let amp = -2.0 * q.sqrt();
        out[0] = amp * (theta / 3.0).cos() - shift;
        out[1] = amp * ((theta + std::f64::consts::TAU) / 3.0).cos() - shift;
        out[2] = amp * ((theta - std::f64::consts::TAU) / 3.0).cos() - shift;
        3
    } else {
        let s = -r.signum() * (r.abs() + (r2 - q3).max(0.0).sqrt()).cbrt();
        let u = if s.abs() > 1e-15 { q / s } else { 0.0 };
        out[0] = (s + u) - shift;
        if (s - u).abs() < 1e-12 {
            out[1] = -0.5 * (s + u) - shift;
            2
        } else {
            1
        }
    }
}

pub(super) fn solve_quadratic(out: &mut [f64; 3], a: f64, b: f64, c: f64) -> usize {
    if a.abs() < 1e-12 {
        if b.abs() < 1e-12 {
            return 0;
        }
        out[0] = -c / b;
        return 1;
    }
    let mut disc = b * b - 4.0 * a * c;
    if disc < 0.0 && disc >= -1e-12 {
        disc = 0.0;
    }
    if disc < 0.0 {
        0
    } else if disc == 0.0 {
        out[0] = -0.5 * b / a;
        1
    } else {
        let sq = disc.sqrt();
        out[0] = (-b + sq) / (2.0 * a);
        out[1] = (-b - sq) / (2.0 * a);
        2
    }
}

#[cfg(test)]
pub(super) fn linear_crossing(p0: Vec2, p1: Vec2, origin: Vec2) -> i32 {
    if p0.y <= origin.y && p1.y > origin.y {
        if p1.sub(p0).cross(origin.sub(p0)) > 0.0 {
            return 1;
        }
    } else if p0.y > origin.y && p1.y <= origin.y
        && p1.sub(p0).cross(origin.sub(p0)) < 0.0
    {
        return -1;
    }
    0
}

#[cfg(test)]
pub(super) fn quadratic_crossing(p0: Vec2, p1: Vec2, p2: Vec2, origin: Vec2) -> i32 {
    let min_y = p0.y.min(p1.y).min(p2.y);
    let max_y = p0.y.max(p1.y).max(p2.y);
    if origin.y < min_y || origin.y > max_y {
        return 0;
    }
    // Evaluate monotonic halves by subdividing at the Y extremum if present.
    let denom = p0.y - 2.0 * p1.y + p2.y;
    if denom.abs() > 1e-12 {
        let t_ext = (p0.y - p1.y) / denom;
        if t_ext > 0.0 && t_ext < 1.0 {
            let a = p0.lerp(p1, t_ext);
            let b = p1.lerp(p2, t_ext);
            let m = a.lerp(b, t_ext);
            return monotonic_quad_crossing(p0, a, m, origin)
                + monotonic_quad_crossing(m, b, p2, origin);
        }
    }
    monotonic_quad_crossing(p0, p1, p2, origin)
}

#[cfg(test)]
fn monotonic_quad_crossing(p0: Vec2, p1: Vec2, p2: Vec2, origin: Vec2) -> i32 {
    let (up, lo, hi) = if p2.y > p0.y {
        (true, p0.y, p2.y)
    } else if p0.y > p2.y {
        (false, p2.y, p0.y)
    } else {
        return 0;
    };
    if origin.y < lo || origin.y >= hi {
        return 0;
    }
    let a = p0.y - 2.0 * p1.y + p2.y;
    let b = 2.0 * (p1.y - p0.y);
    let c = p0.y - origin.y;
    let mut roots = [0.0f64; 3];
    let n = solve_quadratic(&mut roots, a, b, c);
    for &t in &roots[..n] {
        if (-1e-9..=1.0 + 1e-9).contains(&t) {
            let t = t.clamp(0.0, 1.0);
            let x = (1.0 - t) * (1.0 - t) * p0.x + 2.0 * t * (1.0 - t) * p1.x + t * t * p2.x;
            if x > origin.x {
                return if up { 1 } else { -1 };
            }
            return 0;
        }
    }
    0
}
