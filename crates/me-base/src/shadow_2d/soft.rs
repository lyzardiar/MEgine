//! Geometric umbra and penumbra fin projection for 2D disk lights.

use super::{MIN_EDGE, ShadowContours2D, ShadowPolygon2D, edges, in_bounds, inside_triangle, orient, subtract_triangle, triangle_bounds};
use glam::{DVec2, Vec2};

/// Vertex for geometric penumbra soft-shadow rendering.
///
/// For penumbra wedge triangles `(origin, outer_far, inner_far)`, `uv` is
/// `(0, 0)`, `(1, 0)`, and `(1, 1)` respectively. Along any ray from `origin`
/// at angular fraction `alpha` between outer and inner edges, `uv.y / uv.x == alpha`
/// exactly at all distances, yielding `transmission = 1.0 - smoothstep(0.0, 1.0, alpha)`.
/// Umbra triangles carry `uv = [1.0, 1.0]` (`transmission = 0.0`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SoftShadowVertex2D {
    pub position: [f32; 2],
    pub uv: [f32; 2],
}

impl SoftShadowVertex2D {
    pub const fn new(position: [f32; 2], uv: [f32; 2]) -> Self {
        Self { position, uv }
    }

    pub const fn umbra(position: [f32; 2]) -> Self {
        Self { position, uv: [1.0, 1.0] }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum SoftShadowProjection2D {
    None,
    FullyOccluded,
    Triangles(Vec<[SoftShadowVertex2D; 3]>),
}

impl ShadowPolygon2D {
    /// Projects geometric umbra and penumbra triangles for a disk light of radius `softness_radius`.
    pub fn project_soft_shadow(&self, light_pos: Vec2, light_radius: f32, softness_radius: f32, self_shadows: bool) -> SoftShadowProjection2D {
        if !light_pos.is_finite() || !light_radius.is_finite() || f64::from(light_radius) <= MIN_EDGE {
            return SoftShadowProjection2D::None;
        }
        let soft_r = if softness_radius.is_finite() { f64::from(softness_radius.max(0.0)) } else { 0.0 };
        let [min, max] = self.bounds().map(Vec2::as_dvec2);
        let light = light_pos.as_dvec2();
        let radius = f64::from(light_radius);
        if light.distance_squared(light.clamp(min, max)) >= (radius + soft_r) * (radius + soft_r) {
            return SoftShadowProjection2D::None;
        }

        let points: Vec<_> = self.vertices().iter().copied().map(Vec2::as_dvec2).collect();
        let interior: Vec<_> = self.triangles().iter().map(|indices| indices.map(|index| points[index])).collect();
        if self_shadows && interior.iter().any(|&t| inside_triangle(light, t))
            && !edges(&points).any(|(a, b)| orient(a, b, light) == 0.0 && in_bounds(a, b, light))
        {
            return SoftShadowProjection2D::FullyOccluded;
        }

        let extrusion = 2.5 * (radius + soft_r) + max.distance(min);
        let mut output = Vec::new();
        let clip = (!self_shadows).then_some(interior.as_slice());
        project_ring(&points, light, soft_r, extrusion, clip, &mut output);
        if self_shadows {
            for triangle in interior {
                push_umbra(&mut output, triangle);
            }
        }
        if output.is_empty() { SoftShadowProjection2D::None } else { SoftShadowProjection2D::Triangles(output) }
    }
}

impl ShadowContours2D {
    /// Projects geometric umbra and penumbra triangles for contour rings and holes.
    pub fn project_soft_shadow(&self, light_pos: Vec2, light_radius: f32, softness_radius: f32, self_shadows: bool) -> SoftShadowProjection2D {
        if !light_pos.is_finite() || !light_radius.is_finite() || f64::from(light_radius) <= MIN_EDGE {
            return SoftShadowProjection2D::None;
        }
        let soft_r = if softness_radius.is_finite() { f64::from(softness_radius.max(0.0)) } else { 0.0 };
        let light = light_pos.as_dvec2();
        let radius = f64::from(light_radius);
        let reach = radius + soft_r;
        let intersects = |[min, max]: [DVec2; 2]| light.distance_squared(light.clamp(min, max)) < reach * reach;
        let interior: Vec<_> = self.interior.iter().copied().filter(|&t| intersects(triangle_bounds(t))).collect();
        let boundary = || self.rings.iter().flat_map(|ring| edges(ring));
        if self_shadows && interior.iter().any(|&t| inside_triangle(light, t))
            && !boundary().any(|(a, b)| orient(a, b, light) == 0.0 && in_bounds(a, b, light))
        {
            return SoftShadowProjection2D::FullyOccluded;
        }

        let mut output = Vec::new();
        let clip = (!self_shadows && !interior.is_empty()).then_some(interior.as_slice());
        for ring in &self.rings {
            if ring.len() < 3 { continue; }
            let [min, max] = ring.iter().copied().fold([ring[0]; 2], |[mn, mx], p| [mn.min(p), mx.max(p)]);
            if !intersects([min, max]) { continue; }
            let extrusion = 2.5 * reach + max.distance(min);
            project_ring(ring, light, soft_r, extrusion, clip, &mut output);
        }
        if self_shadows {
            for triangle in interior {
                push_umbra(&mut output, triangle);
            }
        }
        if output.is_empty() { SoftShadowProjection2D::None } else { SoftShadowProjection2D::Triangles(output) }
    }
}

/// Returns `(d_ccw, d_cw, theta)` tangent unit directions from disk `(light, soft_r)` past `vertex`.
fn tangent_rays(vertex: DVec2, light: DVec2, soft_r: f64) -> Option<(DVec2, DVec2, f64)> {
    let ray = vertex - light;
    let dist = ray.length();
    if !dist.is_finite() || dist <= MIN_EDGE { return None; }
    let u = ray / dist;
    let p = DVec2::new(-u.y, u.x);
    let safe_r = soft_r.min(dist * 0.999);
    let sin_t = (safe_r / dist).clamp(0.0, 0.999999);
    let cos_t = (1.0 - sin_t * sin_t).sqrt();
    let theta = sin_t.asin();
    let d_ccw = (u * cos_t + p * sin_t).normalize();
    let d_cw = (u * cos_t - p * sin_t).normalize();
    Some((d_ccw, d_cw, theta))
}

fn intersect_rays(p0: DVec2, d0: DVec2, p1: DVec2, d1: DVec2) -> Option<(DVec2, f64, f64)> {
    let denom = d0.perp_dot(d1);
    if denom.abs() <= 1e-9 { return None; }
    let diff = p1 - p0;
    let s = diff.perp_dot(d1) / denom;
    let t = diff.perp_dot(d0) / denom;
    (s.is_finite() && t.is_finite()).then_some((p0 + d0 * s, s, t))
}

fn clip_half_plane(polygon: Vec<DVec2>, a: DVec2, b: DVec2) -> Option<Vec<DVec2>> {
    if polygon.len() < 3 { return None; }
    let mut out = Vec::with_capacity(polygon.len() + 1);
    for (p, q) in edges(&polygon) {
        let ps = orient(a, b, p);
        let qs = orient(a, b, q);
        if ps >= 0.0 { out.push(p); }
        if ps * qs < 0.0 { out.push(p.lerp(q, ps / (ps - qs))); }
    }
    (out.len() >= 3).then_some(out)
}

fn clamp_dir_to_sector(dir: DVec2, start_ccw: DVec2, end_cw: DVec2) -> DVec2 {
    if dir.length_squared() <= 1e-12 { return start_ccw; }
    if start_ccw.perp_dot(dir) < 0.0 { return start_ccw; }
    if dir.perp_dot(end_cw) < 0.0 { return end_cw; }
    dir
}

#[allow(clippy::too_many_arguments)]
fn diverging_ray_dir(v_start: DVec2, start_ccw: DVec2, v_end: DVec2, end_cw: DVec2, b: DVec2, light: DVec2, t: f64) -> DVec2 {
    let cross = start_ccw.perp_dot(end_cw);
    if cross.abs() <= 1e-9 {
        return start_ccw;
    }
    if cross > 0.0 {
        if let Some((v_apex, s, u)) = intersect_rays(v_start, start_ccw, v_end, end_cw)
            && s < 0.0 && u < 0.0
        {
            let dir = (b - v_apex).normalize_or_zero();
            if dir.length_squared() > 1e-12 && dir.dot(start_ccw + end_cw) > 0.0 {
                return clamp_dir_to_sector(dir, start_ccw, end_cw);
            }
        }
        let dir = (b - light).normalize_or_zero();
        return clamp_dir_to_sector(dir, start_ccw, end_cw);
    }
    // Rays converge only past extrusion: aim directly toward the far apex so rays never cross before extrusion.
    if let Some((apex, s, u)) = intersect_rays(v_start, start_ccw, v_end, end_cw)
        && s > 0.0 && u > 0.0
    {
        let dir = (apex - b).normalize_or_zero();
        if dir.length_squared() > 1e-12 { return dir; }
    }
    start_ccw.lerp(end_cw, t).normalize_or_zero()
}

fn project_ring(ring: &[DVec2], light: DVec2, soft_r: f64, extrusion: f64, clip: Option<&[[DVec2; 3]]>, out: &mut Vec<[SoftShadowVertex2D; 3]>) {
    let n = ring.len();
    if n < 3 { return; }
    let back: Vec<bool> = (0..n).map(|i| orient(ring[i], ring[(i + 1) % n], light) > 0.0).collect();

    // Collect contiguous runs of back-facing edges (start_edge .. end_vertex inclusive).
    let Some(first_front) = back.iter().position(|&b| !b) else {
        // Every edge is back-facing (light inside caster ring): emit pure umbra quads.
        for i in 0..n {
            let a = ring[i];
            let b = ring[(i + 1) % n];
            let (Some(ra), Some(rb)) = (tangent_rays(a, light, 0.0), tangent_rays(b, light, 0.0)) else { continue; };
            emit_umbra_quad(a, b, a + ra.0 * extrusion, b + rb.0 * extrusion, ra.0, rb.0, extrusion, clip, out);
        }
        return;
    };

    let mut offset = 0;
    while offset < n {
        let idx = (first_front + 1 + offset) % n;
        if !back[idx] { offset += 1; continue; }
        let start = idx;
        let mut count = 0;
        while count < n && back[(start + count) % n] { count += 1; }
        offset += count;

        let v_start = ring[start];
        let v_end = ring[(start + count) % n];
        let (Some((start_ccw, start_cw, _)), Some((end_ccw, end_cw, _))) =
            (tangent_rays(v_start, light, soft_r), tangent_rays(v_end, light, soft_r))
        else { continue; };

        if soft_r > 0.0 {
            // Start silhouette: solid is to CCW/left -> outer lit is d_cw, inner umbra is d_ccw.
            emit_clipped_soft(out, [v_start, v_start + start_cw * extrusion, v_start + start_ccw * extrusion],
                [DVec2::ZERO, DVec2::X, DVec2::ONE], clip);
            // End silhouette: solid is to CW/right -> outer lit is d_ccw, inner umbra is d_cw.
            emit_clipped_soft(out, [v_end, v_end + end_ccw * extrusion, v_end + end_cw * extrusion],
                [DVec2::ZERO, DVec2::X, DVec2::ONE], clip);
        }

        // If the start and end umbra rays converge ahead of extrusion, close the finite umbra fan at apex.
        let converged = soft_r > 0.0
            && start_ccw.perp_dot(end_cw) < -1e-9
            && intersect_rays(v_start, start_ccw, v_end, end_cw)
                .filter(|&(_, s, t)| s > 0.0 && t > 0.0 && s < extrusion && t < extrusion)
                .is_some_and(|(apex, _, _)| {
                    // For CCW rings, light/interior lies left of back-facing edges (orient > 0),
                    // so a forward shadowed apex lies right of the silhouette chord (orient <= 0).
                    if orient(v_start, v_end, apex) > 1e-6 { return false; }
                    for k in 0..count {
                        let a = ring[(start + k) % n];
                        let b = ring[(start + k + 1) % n];
                        if orient(a, b, apex) >= -1e-6 { continue; }
                        let mut pieces = vec![vec![b, a, apex]];
                        for (p0, p1) in [(v_start, apex), (apex, v_end)] {
                            pieces = pieces.into_iter().filter_map(|poly| clip_half_plane(poly, p0, p1)).collect();
                            if pieces.is_empty() { break; }
                        }
                        for piece in pieces {
                            for edge in piece[1..].windows(2) {
                                emit_clipped_soft(out, [piece[0], edge[0], edge[1]], [DVec2::ONE; 3], clip);
                            }
                        }
                    }
                    true
                });
        if converged { continue; }

        // Otherwise, keep intermediate umbra rays strictly inside the sector between start_ccw and end_cw.
        let mut prev_dir = start_ccw;
        for k in 0..count {
            let a = ring[(start + k) % n];
            let b = ring[(start + k + 1) % n];
            let next_dir = if k + 1 == count {
                end_cw
            } else {
                let t = (k + 1) as f64 / count as f64;
                diverging_ray_dir(v_start, start_ccw, v_end, end_cw, b, light, t)
            };
            emit_umbra_quad(a, b, a + prev_dir * extrusion, b + next_dir * extrusion, prev_dir, next_dir, extrusion, clip, out);
            prev_dir = next_dir;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_umbra_quad(a: DVec2, b: DVec2, far_a: DVec2, far_b: DVec2, dir_a: DVec2, dir_b: DVec2, extrusion: f64,
    clip: Option<&[[DVec2; 3]]>, out: &mut Vec<[SoftShadowVertex2D; 3]>,
) {
    let far_mid = (dir_a.dot(dir_b) < 0.0).then(|| {
        let mid = a.lerp(b, 0.5);
        mid + (dir_a - dir_b).perp().normalize_or_zero() * extrusion
    });
    if let Some(mid) = far_mid {
        emit_clipped_soft(out, [a, b, far_b], [DVec2::ONE; 3], clip);
        emit_clipped_soft(out, [a, far_b, mid], [DVec2::ONE; 3], clip);
        emit_clipped_soft(out, [a, mid, far_a], [DVec2::ONE; 3], clip);
    } else {
        emit_clipped_soft(out, [a, b, far_b], [DVec2::ONE; 3], clip);
        emit_clipped_soft(out, [a, far_b, far_a], [DVec2::ONE; 3], clip);
    }
}

fn push_umbra(out: &mut Vec<[SoftShadowVertex2D; 3]>, tri: [DVec2; 3]) {
    push_soft(out, tri, [DVec2::ONE; 3]);
}

fn push_soft(out: &mut Vec<[SoftShadowVertex2D; 3]>, [a, b, c]: [DVec2; 3], [ua, ub, uc]: [DVec2; 3]) {
    let (fa, fb, fc) = (a.as_vec2(), b.as_vec2(), c.as_vec2());
    if fa.is_finite() && fb.is_finite() && fc.is_finite() && orient(a, b, c).abs() > 0.0 {
        out.push([
            SoftShadowVertex2D::new(fa.to_array(), ua.as_vec2().to_array()),
            SoftShadowVertex2D::new(fb.to_array(), ub.as_vec2().to_array()),
            SoftShadowVertex2D::new(fc.to_array(), uc.as_vec2().to_array()),
        ]);
    }
}

fn emit_clipped_soft(out: &mut Vec<[SoftShadowVertex2D; 3]>, tri: [DVec2; 3], uvs: [DVec2; 3], clip: Option<&[[DVec2; 3]]>) {
    let Some(interior) = clip else {
        push_soft(out, tri, uvs);
        return;
    };
    let [min, max] = triangle_bounds(tri);
    let mut pieces = vec![tri.to_vec()];
    for &c in interior {
        let [cmin, cmax] = triangle_bounds(c);
        if min.cmpgt(cmax).any() || max.cmplt(cmin).any() { continue; }
        pieces = pieces.into_iter().flat_map(|piece| subtract_triangle(piece, c)).collect();
        if pieces.is_empty() { return; }
    }
    let denom = orient(tri[0], tri[1], tri[2]);
    let interp = |p: DVec2| {
        if uvs[0] == uvs[1] && uvs[1] == uvs[2] { return uvs[0]; }
        if denom.abs() <= 1e-12 { return DVec2::ONE; }
        let w0 = orient(tri[1], tri[2], p) / denom;
        let w1 = orient(tri[2], tri[0], p) / denom;
        let w2 = 1.0 - w0 - w1;
        uvs[0] * w0 + uvs[1] * w1 + uvs[2] * w2
    };
    for piece in pieces {
        for edge in piece[1..].windows(2) {
            let pts = [piece[0], edge[0], edge[1]];
            push_soft(out, pts, pts.map(interp));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn box_poly(min: [f32; 2], max: [f32; 2]) -> ShadowPolygon2D {
        ShadowPolygon2D::new(&[
            Vec2::new(min[0], min[1]), Vec2::new(max[0], min[1]),
            Vec2::new(max[0], max[1]), Vec2::new(min[0], max[1]),
        ]).unwrap()
    }

    #[test]
    fn soft_shadow_emits_umbra_and_valid_penumbra_uvs() {
        let wall = box_poly([0.0, 0.0], [1.0, 1.0]);
        let proj = wall.project_soft_shadow(Vec2::new(-2.0, 0.5), 10.0, 0.25, false);
        let SoftShadowProjection2D::Triangles(tris) = proj else { panic!("expected triangles"); };
        let mut umbra = 0;
        let mut penumbra = 0;
        for tri in &tris {
            for v in tri {
                assert!(v.position[0].is_finite() && v.position[1].is_finite());
                assert!(v.uv[0].is_finite() && v.uv[1].is_finite());
                if v.uv[0] > 1e-4 {
                    let t = v.uv[1] / v.uv[0];
                    assert!((-1e-4..=1.0001).contains(&t), "invalid penumbra ratio {t} for {:?}", v.uv);
                }
            }
            if tri.iter().all(|v| v.uv == [1.0, 1.0]) { umbra += 1; }
            else { penumbra += 1; }
        }
        assert!(umbra > 0 && penumbra >= 2, "umbra={umbra}, penumbra={penumbra}");
    }

    #[test]
    fn soft_shadow_penumbra_widens_with_softness_radius_and_distance() {
        let wall = box_poly([0.0, 0.0], [1.0, 1.0]);
        let light = Vec2::new(-2.0, 0.5);
        let span_at = |soft_r: f32, sample_x: f32| {
            let SoftShadowProjection2D::Triangles(tris) = wall.project_soft_shadow(light, 10.0, soft_r, false) else {
                panic!("expected triangles");
            };
            let mut min_y = f32::INFINITY;
            let mut max_y = f32::NEG_INFINITY;
            for step in -200..=200 {
                let y = 0.5 + step as f32 * 0.05;
                let p = Vec2::new(sample_x, y);
                let in_penumbra = tris.iter().any(|tri| {
                    !tri.iter().all(|v| v.uv == [1.0, 1.0])
                        && inside_triangle(p.as_dvec2(), tri.map(|v| Vec2::from_array(v.position).as_dvec2()))
                });
                if in_penumbra {
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
            assert!(max_y > min_y, "expected penumbra coverage at x={sample_x} for soft_r={soft_r}");
            max_y - min_y
        };
        assert!(span_at(0.6, 4.0) > span_at(0.2, 4.0));
        assert!(span_at(0.2, 4.0) > span_at(0.05, 4.0));
        assert!(span_at(0.2, 6.0) > span_at(0.2, 3.0));
    }

    #[test]
    fn soft_shadow_handles_fully_occluded_and_concave_without_nans() {
        let wall = box_poly([0.0, 0.0], [2.0, 2.0]);
        assert_eq!(wall.project_soft_shadow(Vec2::new(1.0, 1.0), 5.0, 0.3, true), SoftShadowProjection2D::FullyOccluded);
        assert_eq!(wall.project_soft_shadow(Vec2::new(-10.0, -10.0), 2.0, 0.3, true), SoftShadowProjection2D::None);

        let concave = ShadowPolygon2D::new(&[
            Vec2::new(0.0, 0.0), Vec2::new(4.0, 0.0), Vec2::new(4.0, 4.0), Vec2::new(3.0, 4.0),
            Vec2::new(3.0, 1.0), Vec2::new(1.0, 1.0), Vec2::new(1.0, 4.0), Vec2::new(0.0, 4.0),
        ]).unwrap();
        let SoftShadowProjection2D::Triangles(tris) = concave.project_soft_shadow(Vec2::new(-1.0, 2.0), 10.0, 0.35, false) else {
            panic!("expected triangles");
        };
        assert!(!tris.is_empty());
        assert!(tris.iter().flatten().all(|v| v.position[0].is_finite() && v.position[1].is_finite() && v.uv[0].is_finite() && v.uv[1].is_finite()));

        // Close large disk light where umbra rays converge.
        let SoftShadowProjection2D::Triangles(converged) = wall.project_soft_shadow(Vec2::new(-1.5, 1.0), 10.0, 1.2, false) else {
            panic!("expected triangles");
        };
        assert!(!converged.is_empty());
    }

    #[test]
    fn soft_shadow_contours_projects_ring_without_nans() {
        let contours = ShadowContours2D::new(
            vec![vec![Vec2::new(0.0, 0.0), Vec2::new(2.0, 0.0), Vec2::new(2.0, 2.0), Vec2::new(0.0, 2.0)]],
            vec![],
        );
        let SoftShadowProjection2D::Triangles(tris) = contours.project_soft_shadow(Vec2::new(-2.0, 1.0), 8.0, 0.25, false) else {
            panic!("expected triangles");
        };
        assert!(tris.len() >= 3);
        assert!(tris.iter().flatten().all(|v| v.position[0].is_finite() && v.uv[0].is_finite()));
    }

    fn point_in_soft_tri(p: DVec2, tri: [SoftShadowVertex2D; 3]) -> bool {
        let [a, b, c] = tri.map(|v| Vec2::from_array(v.position).as_dvec2());
        let ccw = if orient(a, b, c) >= 0.0 { [a, b, c] } else { [a, c, b] };
        orient(ccw[0], ccw[1], p) > 1e-6 && orient(ccw[1], ccw[2], p) > 1e-6 && orient(ccw[2], ccw[0], p) > 1e-6
    }

    #[test]
    fn soft_shadow_converging_umbra_terminates_at_apex() {
        let caster = box_poly([0.0, 0.0], [0.2, 0.5]);
        let light = DVec2::new(-2.0, 0.25);
        let soft_r = 0.45_f32;
        let (start_ccw, _, _) = tangent_rays(DVec2::new(0.0, 0.0), light, f64::from(soft_r)).unwrap();
        let (_, end_cw, _) = tangent_rays(DVec2::new(0.0, 0.5), light, f64::from(soft_r)).unwrap();
        let (apex, ..) = intersect_rays(DVec2::new(0.0, 0.0), start_ccw, DVec2::new(0.0, 0.5), end_cw).unwrap();
        let SoftShadowProjection2D::Triangles(tris) = caster.project_soft_shadow(light.as_vec2(), 15.0, soft_r, false) else {
            panic!("expected triangles");
        };
        let umbra: Vec<_> = tris.into_iter().filter(|t| t.iter().all(|v| v.uv == [1.0, 1.0])).collect();
        assert!(!umbra.is_empty(), "expected finite umbra behind small caster");
        for tri in &umbra {
            for v in tri {
                assert!(f64::from(v.position[0]) <= apex.x + 1e-4, "umbra vertex past apex: {:?} vs apex {:?}", v.position, apex);
                assert!(f64::from(v.position[0]) >= 0.2 - 1e-4, "umbra leaked inside caster: {:?}", v.position);
            }
        }
        assert!(!umbra.iter().any(|&t| point_in_soft_tri(DVec2::new(apex.x + 0.5, apex.y), t)));
    }

    #[test]
    fn soft_shadow_diverging_umbra_does_not_overlap_penumbra_wedges() {
        let wall = box_poly([0.0, 0.0], [1.0, 1.0]);
        let light = DVec2::new(-2.0, 0.5);
        let soft_r = 0.45_f32;
        let (start_ccw, _, _) = tangent_rays(DVec2::new(0.0, 0.0), light, f64::from(soft_r)).unwrap();
        let (_, end_cw, _) = tangent_rays(DVec2::new(0.0, 1.0), light, f64::from(soft_r)).unwrap();
        let SoftShadowProjection2D::Triangles(tris) = wall.project_soft_shadow(light.as_vec2(), 10.0, soft_r, false) else {
            panic!("expected triangles");
        };
        for tri in tris.iter().filter(|t| t.iter().all(|v| v.uv == [1.0, 1.0])) {
            for v in tri {
                let p = Vec2::from_array(v.position).as_dvec2();
                assert!(orient(DVec2::new(0.0, 0.0), DVec2::new(0.0, 0.0) + start_ccw, p) >= -1e-4,
                    "umbra crossed lower penumbra edge: {p:?}");
                assert!(orient(DVec2::new(0.0, 1.0), DVec2::new(0.0, 1.0) + end_cw, p) <= 1e-4,
                    "umbra crossed upper penumbra edge: {p:?}");
            }
        }
    }

    #[test]
    fn soft_shadow_convex_without_self_shadow_leaves_interior_clear() {
        let wall = box_poly([0.0, 0.0], [1.0, 1.0]);
        let SoftShadowProjection2D::Triangles(tris) = wall.project_soft_shadow(Vec2::new(-2.0, 0.5), 10.0, 0.6, false) else {
            panic!("expected triangles");
        };
        let center = DVec2::new(0.5, 0.5);
        assert!(tris.iter().all(|&t| !point_in_soft_tri(center, t)), "shadow covered convex caster center");
    }
}
