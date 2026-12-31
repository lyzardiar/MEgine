//! Convex XZ footprint construction and half-plane subtraction for obstacle carving.

use std::f64::consts::PI;

use crate::{NavBakeSettings3D, carve::NavCarveShape3D};

pub(super) type Point3 = [f64; 3];
pub(super) type Point2 = [f64; 2];

pub(super) const MIN_POLY_AREA: f64 = 1e-6;
pub(super) const MIN_POLY_THICKNESS: f64 = 5e-4;
const LINE_EPS: f64 = 1e-9;

pub(super) struct Footprint {
    pub verts: Vec<Point2>,
    pub min_xz: Point2,
    pub max_xz: Point2,
    pub min_y: f64,
    pub max_y: f64,
}

impl Footprint {
    pub fn overlaps_aabb(&self, min: [f32; 3], max: [f32; 3]) -> bool {
        f64::from(min[0]) <= self.max_xz[0]
            && f64::from(max[0]) >= self.min_xz[0]
            && f64::from(min[2]) <= self.max_xz[1]
            && f64::from(max[2]) >= self.min_xz[1]
            && f64::from(min[1]) <= self.max_y
            && f64::from(max[1]) >= self.min_y
    }
}

pub(super) fn build_footprint(shape: NavCarveShape3D, settings: NavBakeSettings3D) -> Option<Footprint> {
    if !shape.is_valid() {
        return None;
    }
    let radius = f64::from(settings.agent_radius.max(0.0));
    let height = f64::from(settings.agent_height.max(0.0));
    let (verts, min_y, max_y) = match shape {
        NavCarveShape3D::Box { center, half_extents, yaw_radians } => {
            let [cx, cy, cz] = center.map(f64::from);
            let [hx, hy, hz] = [
                f64::from(half_extents[0]) + radius,
                f64::from(half_extents[1]),
                f64::from(half_extents[2]) + radius,
            ];
            let (sin_y, cos_y) = f64::from(yaw_radians).sin_cos();
            let ax = [cos_y, -sin_y];
            let az = [sin_y, cos_y];
            // Positive cross_xz_y (+Y CCW) winding matches NavPoly3D.
            let corners = [(hx, -hz), (-hx, -hz), (-hx, hz), (hx, hz)];
            let verts: Vec<Point2> = corners
                .into_iter()
                .map(|(x, z)| [cx + ax[0] * x + az[0] * z, cz + ax[1] * x + az[1] * z])
                .collect();
            (verts, cy - hy - height, cy + hy)
        }
        NavCarveShape3D::Cylinder { center, radius: r, half_height, segments } => {
            let [cx, cy, cz] = center.map(f64::from);
            let segs = if segments == 0 { 12 } else { segments.clamp(6, 32) } as usize;
            let hh = f64::from(half_height);
            // Circumscribe so the entire circle + agent_radius sits inside the carved N-gon.
            let circum = (f64::from(r) + radius) / (PI / segs as f64).cos();
            let verts: Vec<Point2> = (0..segs)
                .map(|k| {
                    let angle = 2.0 * PI * (k as f64) / (segs as f64);
                    [cx + circum * angle.cos(), cz - circum * angle.sin()]
                })
                .collect();
            (verts, cy - hh - height, cy + hh)
        }
    };
    let mut min_xz = [f64::INFINITY; 2];
    let mut max_xz = [f64::NEG_INFINITY; 2];
    for p in &verts {
        for a in 0..2 {
            min_xz[a] = min_xz[a].min(p[a]);
            max_xz[a] = max_xz[a].max(p[a]);
        }
    }
    Some(Footprint { verts, min_xz, max_xz, min_y, max_y })
}

pub(super) fn cross_xz(a: Point2, b: Point2, c: Point2) -> f64 {
    (b[1] - a[1]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[1] - a[1])
}

pub(super) fn signed_area_xz(poly: &[Point3]) -> f64 {
    if poly.len() < 3 {
        return 0.0;
    }
    let origin = [poly[0][0], poly[0][2]];
    let mut twice = 0.0;
    for pair in poly[1..].windows(2) {
        let a = [pair[0][0], pair[0][2]];
        let b = [pair[1][0], pair[1][2]];
        twice += cross_xz(origin, a, b);
    }
    0.5 * twice
}

pub(super) fn min_thickness_xz(poly: &[Point3]) -> f64 {
    let area = signed_area_xz(poly);
    if area <= 0.0 {
        return 0.0;
    }
    let mut longest = 0.0_f64;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        let len = (b[0] - a[0]).hypot(b[2] - a[2]);
        longest = longest.max(len);
    }
    if longest <= 0.0 { 0.0 } else { 2.0 * area / longest }
}

pub(super) fn is_valid_piece(poly: &[Point3]) -> bool {
    poly.len() >= 3 && signed_area_xz(poly) > MIN_POLY_AREA && min_thickness_xz(poly) > MIN_POLY_THICKNESS
}

pub(super) fn overlaps_convex_xz(poly: &[Point3], fp: &[Point2]) -> bool {
    let p2: Vec<Point2> = poly.iter().map(|p| [p[0], p[2]]).collect();
    !has_separating_axis(&p2, fp) && !has_separating_axis(fp, &p2)
}

fn has_separating_axis(a: &[Point2], b: &[Point2]) -> bool {
    for i in 0..a.len() {
        let u = a[i];
        let v = a[(i + 1) % a.len()];
        let len = (v[0] - u[0]).hypot(v[1] - u[1]);
        if len <= 0.0 {
            continue;
        }
        // Strict interior is positive; if all vertices of `b` are on or outside this edge, they separate.
        if b.iter().all(|&p| cross_xz(u, v, p) <= LINE_EPS * len) {
            return true;
        }
    }
    false
}

/// Computes `poly \ footprint` as pairwise interior-disjoint convex pieces preserving slopes.
/// Returns `None` if `poly` does not overlap the interior of `footprint`.
pub(super) fn subtract_convex(poly: &[Point3], fp: &Footprint) -> Option<Vec<Vec<Point3>>> {
    if !overlaps_convex_xz(poly, &fp.verts) {
        return None;
    }
    let mut pieces = Vec::new();
    let mut rem = poly.to_vec();
    for i in 0..fp.verts.len() {
        let a = fp.verts[i];
        let b = fp.verts[(i + 1) % fp.verts.len()];
        let (outside, inside) = split_by_edge(&rem, a, b);
        if is_valid_piece(&outside) {
            pieces.push(outside);
        }
        rem = inside;
        if rem.len() < 3 || signed_area_xz(&rem) <= MIN_POLY_AREA {
            break;
        }
    }
    Some(pieces)
}

fn split_by_edge(poly: &[Point3], a: Point2, b: Point2) -> (Vec<Point3>, Vec<Point3>) {
    let edge_len = (b[0] - a[0]).hypot(b[1] - a[1]);
    if edge_len <= 0.0 || poly.is_empty() {
        return (Vec::new(), poly.to_vec());
    }
    let eps = LINE_EPS * edge_len;
    let dists: Vec<f64> = poly.iter().map(|p| cross_xz(a, b, [p[0], p[2]])).collect();
    let has_in = dists.iter().any(|&d| d > eps);
    let has_out = dists.iter().any(|&d| d < -eps);
    if !has_out {
        return (Vec::new(), poly.to_vec());
    }
    if !has_in {
        return (poly.to_vec(), Vec::new());
    }
    let mut inside = Vec::with_capacity(poly.len() + 1);
    let mut outside = Vec::with_capacity(poly.len() + 1);
    let len = poly.len();
    for i in 0..len {
        let j = (i + 1) % len;
        let (p, q) = (poly[i], poly[j]);
        let (dp, dq) = (dists[i], dists[j]);
        let p_in = dp >= -eps;
        let p_out = dp <= eps;
        if p_in {
            push_distinct(&mut inside, p);
        }
        if p_out {
            push_distinct(&mut outside, p);
        }
        let crosses = (dp > eps && dq < -eps) || (dp < -eps && dq > eps);
        if crosses {
            let hit = canonical_intersect(p, q, dp, dq);
            push_distinct(&mut inside, hit);
            push_distinct(&mut outside, hit);
        }
    }
    dedup_wrap(&mut inside);
    dedup_wrap(&mut outside);
    (outside, inside)
}

fn canonical_intersect(p: Point3, q: Point3, dp: f64, dq: f64) -> Point3 {
    // Canonicalize endpoint ordering so shared edges between neighbors yield bit-identical points.
    let key = |v: Point3| v.map(f64::to_bits);
    let (u, v, du, dv) = if key(p) <= key(q) { (p, q, dp, dq) } else { (q, p, dq, dp) };
    let t = (du / (du - dv)).clamp(0.0, 1.0);
    [
        u[0] + (v[0] - u[0]) * t,
        u[1] + (v[1] - u[1]) * t,
        u[2] + (v[2] - u[2]) * t,
    ]
}

fn push_distinct(out: &mut Vec<Point3>, p: Point3) {
    if out.last().is_none_or(|last| dist3_sq(*last, p) > 1e-18) {
        out.push(p);
    }
}

fn dedup_wrap(out: &mut Vec<Point3>) {
    while out.len() >= 2 && dist3_sq(out[0], *out.last().unwrap()) <= 1e-18 {
        out.pop();
    }
}

pub(super) fn dist3_sq(a: Point3, b: Point3) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}
