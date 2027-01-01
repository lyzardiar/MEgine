//! Freeform 2D polygon light mesh builder with outer feather ribbon and beveled convex corners.

use super::{ShadowPolygon2D, orient, subtract_triangle, triangle_bounds};
use glam::{DVec2, Vec2};
use std::f32::consts::FRAC_PI_6;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FreeformLightVertex2D {
    pub position: [f32; 2],
    pub falloff: f32,
    pub dir_hint: [f32; 2],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FreeformLightMesh2D {
    /// Triangle list (`vertices.len() % 3 == 0`).
    pub vertices: Vec<FreeformLightVertex2D>,
    pub bounds: [Vec2; 2],
    pub centroid: Vec2,
}

impl FreeformLightMesh2D {
    /// Builds an interior-filled triangle mesh plus an outer feather ribbon of width `falloff_distance`.
    pub fn build(polygon: &ShadowPolygon2D, falloff_distance: f32) -> Self {
        let verts = polygon.vertices();
        let count = verts.len();
        let falloff = if falloff_distance.is_finite() { falloff_distance.max(0.0) } else { 0.0 };
        let centroid = polygon_centroid(verts);

        let mut vertices = Vec::with_capacity(polygon.triangles().len() * 3 + count * 12);
        let interior_v = |p: Vec2| FreeformLightVertex2D {
            position: p.to_array(),
            falloff: 1.0,
            dir_hint: (p - centroid).to_array(),
        };
        let interior_tris: Vec<[DVec2; 3]> = polygon.triangles().iter()
            .map(|indices| indices.map(|idx| verts[idx].as_dvec2()))
            .collect();

        for &[i0, i1, i2] in polygon.triangles() {
            vertices.push(interior_v(verts[i0]));
            vertices.push(interior_v(verts[i1]));
            vertices.push(interior_v(verts[i2]));
        }

        if falloff > 1.0e-5 && count >= 3 {
            let normals: Vec<Vec2> = (0..count).map(|i| {
                let d = verts[(i + 1) % count] - verts[i];
                // Outward normal for CCW polygon edge (right-hand side of directed edge).
                Vec2::new(d.y, -d.x).normalize_or_zero()
            }).collect();
            let edge_lens: Vec<f32> = (0..count).map(|i| (verts[(i + 1) % count] - verts[i]).length()).collect();
            // Precompute mitered outer corner points for concave (reflex) vertices so adjacent ribbons never overlap.
            let miters: Vec<Option<(Vec2, f32)>> = (0..count).map(|i| {
                let prev_i = (i + count - 1) % count;
                let prev_n = normals[prev_i];
                let next_n = normals[i];
                if prev_n.length_squared() == 0.0 || next_n.length_squared() == 0.0 { return None; }
                if prev_n.perp_dot(next_n) >= -1.0e-5 { return None; }
                let dir = (prev_n + next_n).normalize_or_zero();
                if dir.length_squared() <= 1.0e-6 { return None; }
                let denom = prev_n.dot(dir).max(0.25);
                let max_d = (edge_lens[prev_i] * 0.5).min(edge_lens[i] * 0.5);
                let d_miter = (falloff / denom).min(max_d);
                let outer = verts[i] + dir * d_miter;
                let f_val = (1.0 - (d_miter * prev_n.dot(dir).max(0.0) / falloff)).clamp(0.0, 1.0);
                Some((outer, f_val))
            }).collect();

            let clip = polygon.is_concave().then_some(interior_tris.as_slice());
            let mut emit = |tri: [FreeformLightVertex2D; 3]| emit_feather_tri(&mut vertices, tri, clip);

            for i in 0..count {
                let next_i = (i + 1) % count;
                let a = verts[i];
                let b = verts[next_i];
                let n = normals[i];
                if n.length_squared() == 0.0 { continue; }
                let (a_out, a_f) = miters[i].unwrap_or((a + n * falloff, 0.0));
                let (b_out, b_f) = miters[next_i].unwrap_or((b + n * falloff, 0.0));
                let va = interior_v(a);
                let vb = interior_v(b);
                let va_out = FreeformLightVertex2D { position: a_out.to_array(), falloff: a_f, dir_hint: (a_out - a).to_array() };
                let vb_out = FreeformLightVertex2D { position: b_out.to_array(), falloff: b_f, dir_hint: (b_out - b).to_array() };
                emit([va, vb, vb_out]);
                emit([va, vb_out, va_out]);

                // Rounded/beveled wedge at convex vertex `b`.
                let n_next = normals[next_i];
                if n_next.length_squared() == 0.0 { continue; }
                let cross = n.perp_dot(n_next);
                if cross > 1.0e-5 {
                    let dot = n.dot(n_next).clamp(-1.0, 1.0);
                    let angle = cross.atan2(dot);
                    let segments = ((angle / FRAC_PI_6).ceil() as usize).clamp(1, 8);
                    let base_angle = n.y.atan2(n.x);
                    let mut prev_dir = n;
                    for s in 1..=segments {
                        let a_s = base_angle + angle * (s as f32 / segments as f32);
                        let next_dir = if s == segments { n_next } else { Vec2::new(a_s.cos(), a_s.sin()) };
                        let p0 = FreeformLightVertex2D {
                            position: (b + prev_dir * falloff).to_array(),
                            falloff: 0.0,
                            dir_hint: (prev_dir * falloff).to_array(),
                        };
                        let p1 = FreeformLightVertex2D {
                            position: (b + next_dir * falloff).to_array(),
                            falloff: 0.0,
                            dir_hint: (next_dir * falloff).to_array(),
                        };
                        emit([vb, p0, p1]);
                        prev_dir = next_dir;
                    }
                }
            }
        }

        let bounds = vertices.iter().fold(polygon.bounds(), |[min, max], v| {
            let p = Vec2::from_array(v.position);
            [min.min(p), max.max(p)]
        });
        Self { vertices, bounds, centroid }
    }
}

fn emit_feather_tri(out: &mut Vec<FreeformLightVertex2D>, tri: [FreeformLightVertex2D; 3], clip: Option<&[[DVec2; 3]]>) {
    let pts = tri.map(|v| Vec2::from_array(v.position).as_dvec2());
    let Some(interior) = clip else {
        if orient(pts[0], pts[1], pts[2]).abs() > 1e-10 { out.extend_from_slice(&tri); }
        return;
    };
    let [min, max] = triangle_bounds(pts);
    let mut pieces = vec![pts.to_vec()];
    for &c in interior {
        let [cmin, cmax] = triangle_bounds(c);
        if min.cmpgt(cmax).any() || max.cmplt(cmin).any() { continue; }
        pieces = pieces.into_iter().flat_map(|piece| subtract_triangle(piece, c)).collect();
        if pieces.is_empty() { return; }
    }
    let denom = orient(pts[0], pts[1], pts[2]);
    if denom.abs() <= 1e-12 { return; }
    let interp = |p: DVec2| {
        let w0 = (orient(pts[1], pts[2], p) / denom) as f32;
        let w1 = (orient(pts[2], pts[0], p) / denom) as f32;
        let w2 = 1.0 - w0 - w1;
        FreeformLightVertex2D {
            position: p.as_vec2().to_array(),
            falloff: (tri[0].falloff * w0 + tri[1].falloff * w1 + tri[2].falloff * w2).clamp(0.0, 1.0),
            dir_hint: [
                tri[0].dir_hint[0] * w0 + tri[1].dir_hint[0] * w1 + tri[2].dir_hint[0] * w2,
                tri[0].dir_hint[1] * w0 + tri[1].dir_hint[1] * w1 + tri[2].dir_hint[1] * w2,
            ],
        }
    };
    for piece in pieces {
        for edge in piece[1..].windows(2) {
            let sub = [piece[0], edge[0], edge[1]];
            if orient(sub[0], sub[1], sub[2]).abs() > 1e-10 {
                out.extend_from_slice(&sub.map(interp));
            }
        }
    }
}

fn polygon_centroid(verts: &[Vec2]) -> Vec2 {
    if verts.is_empty() { return Vec2::ZERO; }
    let mut area2 = 0.0_f64;
    let mut cx = 0.0_f64;
    let mut cy = 0.0_f64;
    let origin = verts[0].as_dvec2();
    for i in 0..verts.len() {
        let a = verts[i].as_dvec2() - origin;
        let b = verts[(i + 1) % verts.len()].as_dvec2() - origin;
        let cross = a.perp_dot(b);
        area2 += cross;
        cx += (a.x + b.x) * cross;
        cy += (a.y + b.y) * cross;
    }
    if area2.abs() > 1.0e-9 {
        (origin + DVec2::new(cx, cy) / (3.0 * area2)).as_vec2()
    } else {
        verts.iter().copied().sum::<Vec2>() / verts.len() as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tri_overlap_area(a: [DVec2; 3], b: [DVec2; 3]) -> f64 {
        let mut poly = if orient(a[0], a[1], a[2]) >= 0.0 { a.to_vec() } else { vec![a[0], a[2], a[1]] };
        let clip = if orient(b[0], b[1], b[2]) >= 0.0 { b } else { [b[0], b[2], b[1]] };
        for (p0, p1) in super::super::edges(&clip) {
            let mut next = Vec::new();
            for (p, q) in super::super::edges(&poly) {
                let ps = orient(p0, p1, p);
                let qs = orient(p0, p1, q);
                if ps >= 0.0 { next.push(p); }
                if ps * qs < 0.0 { next.push(p.lerp(q, ps / (ps - qs))); }
            }
            if next.len() < 3 { return 0.0; }
            poly = next;
        }
        let area2: f64 = super::super::edges(&poly).map(|(p, q)| orient(poly[0], p, q)).sum();
        area2.abs() * 0.5
    }

    #[test]
    fn freeform_mesh_builds_interior_feather_and_bounds() {
        let square = ShadowPolygon2D::new(&[
            Vec2::new(-1.0, -1.0), Vec2::new(1.0, -1.0),
            Vec2::new(1.0, 1.0), Vec2::new(-1.0, 1.0),
        ]).unwrap();
        let mesh = FreeformLightMesh2D::build(&square, 1.5);
        assert_eq!(mesh.vertices.len() % 3, 0);
        // 2 interior tris + 4*2 ribbon tris + 4*3 convex corner wedge tris = 22 tris (66 verts).
        assert!(mesh.vertices.len() >= 66);
        assert!((mesh.centroid - Vec2::ZERO).length() < 1e-5);
        assert!(mesh.vertices.iter().all(|v| v.position[0].is_finite() && v.position[1].is_finite() && v.falloff.is_finite() && v.dir_hint[0].is_finite()));
        assert!(mesh.vertices.iter().any(|v| v.falloff == 1.0));
        assert!(mesh.vertices.iter().any(|v| v.falloff == 0.0));
        assert!((mesh.bounds[0].x + 2.5).abs() < 1e-4 && (mesh.bounds[1].x - 2.5).abs() < 1e-4);
        assert!((mesh.bounds[0].y + 2.5).abs() < 1e-4 && (mesh.bounds[1].y - 2.5).abs() < 1e-4);
    }

    #[test]
    fn freeform_mesh_zero_falloff_has_only_interior() {
        let tri = ShadowPolygon2D::new(&[Vec2::new(0.0, 0.0), Vec2::new(2.0, 0.0), Vec2::new(0.0, 2.0)]).unwrap();
        let mesh = FreeformLightMesh2D::build(&tri, 0.0);
        assert_eq!(mesh.vertices.len(), 3);
        assert!(mesh.vertices.iter().all(|v| v.falloff == 1.0));
        assert_eq!(mesh.bounds, tri.bounds());
    }

    #[test]
    fn freeform_mesh_handles_concave_polygon_cleanly() {
        let l_shape = ShadowPolygon2D::new(&[
            Vec2::new(0.0, 0.0), Vec2::new(3.0, 0.0), Vec2::new(3.0, 1.0),
            Vec2::new(1.0, 1.0), Vec2::new(1.0, 3.0), Vec2::new(0.0, 3.0),
        ]).unwrap();
        let mesh = FreeformLightMesh2D::build(&l_shape, 0.5);
        assert_eq!(mesh.vertices.len() % 3, 0);
        assert!(mesh.vertices.len() > 12);
        assert!(mesh.vertices.iter().all(|v| v.position[0].is_finite() && v.position[1].is_finite()));
        assert!(mesh.bounds[0].x <= -0.49 && mesh.bounds[1].y >= 3.49);
    }

    #[test]
    fn freeform_concave_feather_does_not_self_overlap_or_enter_interior() {
        let l_shape = ShadowPolygon2D::new(&[
            Vec2::new(0.0, 0.0), Vec2::new(3.0, 0.0), Vec2::new(3.0, 1.0),
            Vec2::new(1.0, 1.0), Vec2::new(1.0, 3.0), Vec2::new(0.0, 3.0),
        ]).unwrap();
        let mesh = FreeformLightMesh2D::build(&l_shape, 0.5);
        let interior: Vec<_> = l_shape.triangles().iter().map(|idx| idx.map(|i| l_shape.vertices()[i].as_dvec2())).collect();
        let feather: Vec<[DVec2; 3]> = mesh.vertices.chunks_exact(3)
            .filter(|t| t.iter().any(|v| v.falloff < 1.0))
            .map(|t| [0, 1, 2].map(|i| Vec2::from_array(t[i].position).as_dvec2()))
            .collect();
        assert!(!feather.is_empty());
        for &ft in &feather {
            for &it in &interior {
                assert!(tri_overlap_area(ft, it) < 1e-6, "feather {ft:?} overlapped interior {it:?}");
            }
        }
        for i in 0..feather.len() {
            for j in i + 1..feather.len() {
                assert!(tri_overlap_area(feather[i], feather[j]) < 1e-6, "feather overlap: {:?} vs {:?}", feather[i], feather[j]);
            }
        }
    }

    #[test]
    fn freeform_narrow_u_notch_feather_clips_against_interior() {
        let u_shape = ShadowPolygon2D::new(&[
            Vec2::new(0.0, 0.0), Vec2::new(2.4, 0.0), Vec2::new(2.4, 3.0), Vec2::new(1.4, 3.0),
            Vec2::new(1.4, 1.0), Vec2::new(1.0, 1.0), Vec2::new(1.0, 3.0), Vec2::new(0.0, 3.0),
        ]).unwrap();
        let mesh = FreeformLightMesh2D::build(&u_shape, 0.8);
        let interior: Vec<_> = u_shape.triangles().iter().map(|idx| idx.map(|i| u_shape.vertices()[i].as_dvec2())).collect();
        for t in mesh.vertices.chunks_exact(3).filter(|t| t.iter().any(|v| v.falloff < 1.0)) {
            let ft = [0, 1, 2].map(|i| Vec2::from_array(t[i].position).as_dvec2());
            for &it in &interior {
                assert!(tri_overlap_area(ft, it) < 1e-6, "u-notch feather {ft:?} leaked into interior {it:?}");
            }
        }
    }
}
