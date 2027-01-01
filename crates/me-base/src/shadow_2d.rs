//! World XY geometry shared by 2D lighting and the editor's caster tools.

mod contours;
mod freeform;
mod soft;
pub use contours::ShadowContours2D;
pub use freeform::{FreeformLightMesh2D, FreeformLightVertex2D};
pub use soft::{SoftShadowProjection2D, SoftShadowVertex2D};

use glam::{DVec2, Mat4, Vec2};

const MIN_EDGE: f64 = 1.0e-5;
const MIN_AREA: f64 = 1.0e-6;
pub const MAX_POLYGON_VERTICES: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ShadowPolygonError {
    #[error("expected 3 to 64 polygon vertices, got {0}")]
    VertexCount(usize),
    #[error("polygon vertex {0} is not finite")]
    NonFiniteVertex(usize),
    #[error("polygon has degenerate area or edges")]
    Degenerate,
    #[error("polygon edge {first} intersects edge {second}")]
    IntersectingEdges { first: usize, second: usize },
    #[error("polygon transform must be finite, invertible, and keep the local XY plane parallel to world XY")]
    InvalidTransform,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShadowPolygon2D {
    vertices: Vec<Vec2>,
    triangles: Vec<[usize; 3]>,
    bounds: [Vec2; 2],
    concave: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ShadowProjection2D {
    None,
    FullyOccluded,
    Triangles(Vec<[Vec2; 3]>),
}

impl ShadowPolygon2D {
    pub fn new(vertices: &[Vec2]) -> Result<Self, ShadowPolygonError> {
        if !(3..=MAX_POLYGON_VERTICES).contains(&vertices.len()) {
            return Err(ShadowPolygonError::VertexCount(vertices.len()));
        }
        Self::prepare(vertices, MIN_EDGE)
    }

    pub fn vertices(&self) -> &[Vec2] { &self.vertices }
    pub fn triangles(&self) -> &[[usize; 3]] { &self.triangles }
    pub fn bounds(&self) -> [Vec2; 2] { self.bounds }

    pub fn transformed(&self, world: Mat4) -> Result<Self, ShadowPolygonError> {
        let x = world.x_axis.truncate().as_dvec3();
        let y = world.y_axis.truncate().as_dvec3();
        let z = world.z_axis.truncate().as_dvec3();
        if !world.is_finite() || world.row(3) != glam::Vec4::W || x.x * y.y == x.y * y.x || x.cross(y).dot(z) == 0.0
            || x.z.abs() > x.length() * MIN_EDGE || y.z.abs() > y.length() * MIN_EDGE
        {
            return Err(ShadowPolygonError::InvalidTransform);
        }
        let vertices: Vec<_> = self.vertices.iter().map(|&v| world.transform_point3(v.extend(0.0)).truncate()).collect();
        Self::prepare(&vertices, 0.0)
    }

    fn prepare(vertices: &[Vec2], min_edge: f64) -> Result<Self, ShadowPolygonError> {
        // Keep the original outgoing edge index alongside the retained position for diagnostics.
        let mut ring: Vec<(usize, DVec2)> = Vec::with_capacity(vertices.len());
        for (index, point) in vertices.iter().copied().enumerate() {
            if !point.is_finite() { return Err(ShadowPolygonError::NonFiniteVertex(index)); }
            let point = point.as_dvec2();
            if let Some((source_edge, previous)) = ring.last_mut()
                && previous.distance_squared(point) <= min_edge * min_edge
            {
                *source_edge = index;
                continue;
            }
            ring.push((index, point));
        }
        while ring.len() > 1 && ring[0].1.distance_squared(ring[ring.len() - 1].1) <= min_edge * min_edge { ring.pop(); }
        if ring.len() < 3 { return Err(ShadowPolygonError::Degenerate); }
        let count = ring.len();
        for i in 0..count {
            let (first, a) = ring[i];
            let (next, b) = ring[(i + 1) % count];
            let c = ring[(i + 2) % count].1;
            if orient(a, b, c) == 0.0 && (a - b).dot(c - b) > 0.0 {
                return Err(ShadowPolygonError::IntersectingEdges { first, second: next });
            }
            for j in i + 2..count {
                if i == 0 && j + 1 == count { continue; }
                let (second, c) = ring[j];
                if edges_intersect(a, b, c, ring[(j + 1) % count].1) {
                    return Err(ShadowPolygonError::IntersectingEdges { first, second });
                }
            }
        }
        let mut points: Vec<_> = ring.into_iter().map(|(_, point)| point).collect();
        let twice_area = area2(&points);
        if twice_area.abs() <= 2.0 * MIN_AREA { return Err(ShadowPolygonError::Degenerate); }
        if twice_area < 0.0 { points.reverse(); }
        let concave = (0..count).any(|i| orient(points[i], points[(i + 1) % count], points[(i + 2) % count]) < 0.0);
        let triangles = triangulate(&points).ok_or(ShadowPolygonError::Degenerate)?;
        let vertices: Vec<_> = points.into_iter().map(|point| point.as_vec2()).collect();
        let bounds = vertices.iter().copied().fold([vertices[0]; 2], |[min, max], point| [min.min(point), max.max(point)]);
        Ok(Self { vertices, triangles, bounds, concave })
    }

    pub(crate) fn is_concave(&self) -> bool { self.concave }

    /// Projects the hard-shadow geometry for one caster, independently of other casters' stencil writes.
    pub fn project(&self, light: Vec2, outer_radius: f32, self_shadows: bool) -> ShadowProjection2D {
        if !light.is_finite() || !outer_radius.is_finite() || f64::from(outer_radius) <= MIN_EDGE {
            return ShadowProjection2D::None;
        }
        let [min, max] = self.bounds.map(Vec2::as_dvec2);
        let light = light.as_dvec2();
        let radius = f64::from(outer_radius);
        if light.distance_squared(light.clamp(min, max)) >= radius * radius { return ShadowProjection2D::None; }

        let points: Vec<_> = self.vertices.iter().copied().map(Vec2::as_dvec2).collect();
        let interior: Vec<_> = self.triangles.iter().map(|indices| indices.map(|index| points[index])).collect();
        if self_shadows && interior.iter().any(|&t| inside_triangle(light, t))
            && !edges(&points).any(|(a, b)| orient(a, b, light) == 0.0 && in_bounds(a, b, light))
        {
            return ShadowProjection2D::FullyOccluded;
        }

        let extrusion = 2.5 * radius + max.distance(min);
        let mut output = Vec::new();
        for (a, b) in edges(&points) {
            for triangle in extruded_edge(a, b, light, extrusion).into_iter().flatten() {
                if self.concave && !self_shadows {
                    // Keep a concave caster's own silhouette lit without clearing another caster's shadow.
                    append_clipped(&mut output, triangle, &interior);
                } else {
                    push_triangle(&mut output, triangle);
                }
            }
        }
        if self_shadows {
            for triangle in interior { push_triangle(&mut output, triangle); }
        }
        if output.is_empty() { ShadowProjection2D::None } else { ShadowProjection2D::Triangles(output) }
    }
}

fn extruded_edge(a: DVec2, b: DVec2, light: DVec2, extrusion: f64) -> [Option<[DVec2; 3]>; 3] {
    let ray_a = a - light;
    let ray_b = b - light;
    // A light just inside an edge can cover almost a half-disk. Its signed
    // area can be arbitrarily small even when the projected shadow is large.
    // Strict orientation also excludes either endpoint before normalization.
    if orient(a, b, light) <= 0.0 {
        return [None; 3];
    }
    let length_a = ray_a.length();
    let length_b = ray_b.length();
    let direction_a = ray_a / length_a;
    let direction_b = ray_b / length_b;
    let far_a = a + direction_a * extrusion;
    let far_b = b + direction_b * extrusion;
    // Split an obtuse wedge at its angular bisector so the far cap clears the light disk.
    let far_mid = (ray_a.dot(ray_b) < 0.0).then(|| {
        let mid = a.lerp(b, length_a / (length_a + length_b));
        mid + (direction_a - direction_b).perp().normalize() * extrusion
    });
    [Some([a, b, far_b]), Some([a, far_mid.unwrap_or(far_b), far_a]), far_mid.map(|mid| [a, far_b, mid])]
}

fn append_clipped(out: &mut Vec<[Vec2; 3]>, triangle: [DVec2; 3], interior: &[[DVec2; 3]]) {
    let [min, max] = triangle_bounds(triangle);
    let mut pieces = vec![triangle.to_vec()];
    for &clip in interior {
        let [clip_min, clip_max] = triangle_bounds(clip);
        if min.cmpgt(clip_max).any() || max.cmplt(clip_min).any() { continue; }
        pieces = pieces.into_iter().flat_map(|piece| subtract_triangle(piece, clip)).collect();
        if pieces.is_empty() { break; }
    }
    for piece in pieces {
        for edge in piece[1..].windows(2) { push_triangle(out, [piece[0], edge[0], edge[1]]); }
    }
}

pub(crate) fn triangle_bounds([a, b, c]: [DVec2; 3]) -> [DVec2; 2] { [a.min(b).min(c), a.max(b).max(c)] }

pub(crate) fn orient(a: DVec2, b: DVec2, c: DVec2) -> f64 { (b - a).perp_dot(c - a) }

pub(crate) fn edges(points: &[DVec2]) -> impl Iterator<Item = (DVec2, DVec2)> + '_ {
    points.iter().copied().zip(points.iter().copied().cycle().skip(1))
}

fn area2(points: &[DVec2]) -> f64 {
    edges(points).map(|(a, b)| orient(points[0], a, b)).sum()
}

pub(crate) fn in_bounds(a: DVec2, b: DVec2, p: DVec2) -> bool { p.cmpge(a.min(b)).all() && p.cmple(a.max(b)).all() }

fn edges_intersect(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let [ac, ad, ca, cb] = [orient(a, b, c), orient(a, b, d), orient(c, d, a), orient(c, d, b)];
    ac * ad < 0.0 && ca * cb < 0.0 || (ac == 0.0 && in_bounds(a, b, c)) || (ad == 0.0 && in_bounds(a, b, d))
        || (ca == 0.0 && in_bounds(c, d, a)) || (cb == 0.0 && in_bounds(c, d, b))
}

pub(crate) fn inside_triangle(point: DVec2, [a, b, c]: [DVec2; 3]) -> bool {
    orient(a, b, point) >= 0.0 && orient(b, c, point) >= 0.0 && orient(c, a, point) >= 0.0
}

fn triangulate(points: &[DVec2]) -> Option<Vec<[usize; 3]>> {
    let count = points.len();
    let mut ring: Vec<_> = (0..count).filter(|&i| orient(points[(i + count - 1) % count], points[i], points[(i + 1) % count]) != 0.0).collect();
    let mut triangles = Vec::with_capacity(count - 2);
    while ring.len() > 3 {
        let ear = (0..ring.len()).find_map(|i| {
            let indices = [ring[(i + ring.len() - 1) % ring.len()], ring[i], ring[(i + 1) % ring.len()]];
            let [a, b, c] = indices.map(|index| points[index]);
            (orient(a, b, c) > 0.0 && !ring.iter().any(|v| !indices.contains(v) && inside_triangle(points[*v], [a, b, c]))).then_some((i, indices))
        })?;
        triangles.push(ear.1);
        ring.remove(ear.0);
    }
    let last: [usize; 3] = ring.try_into().ok()?;
    let [a, b, c] = last.map(|index| points[index]);
    if orient(a, b, c) > 0.0 { triangles.push(last); }
    Some(triangles)
}

fn push_triangle(out: &mut Vec<[Vec2; 3]>, [a, b, c]: [DVec2; 3]) {
    let (a, b, c) = (a.as_vec2(), b.as_vec2(), c.as_vec2());
    if a.is_finite() && b.is_finite() && c.is_finite() && (b.as_dvec2() - a.as_dvec2()).perp_dot(c.as_dvec2() - a.as_dvec2()) != 0.0 {
        out.push([a, b, c]);
    }
}

pub(crate) fn subtract_triangle(polygon: Vec<DVec2>, clip: [DVec2; 3]) -> Vec<Vec<DVec2>> {
    let mut interior = polygon.clone();
    let mut output = Vec::new();
    for (a, b) in edges(&clip) {
        let mut inside = Vec::new();
        let mut outside = Vec::new();
        for (p, q) in edges(&interior) {
            let p_side = orient(a, b, p);
            let q_side = orient(a, b, q);
            if p_side >= 0.0 { inside.push(p); }
            if p_side <= 0.0 { outside.push(p); }
            if p_side * q_side < 0.0 {
                let split = p.lerp(q, p_side / (p_side - q_side));
                inside.push(split);
                outside.push(split);
            }
        }
        if inside.len() < 3 || area2(&inside) == 0.0 { return vec![polygon]; }
        if outside.len() >= 3 && area2(&outside) != 0.0 { output.push(outside); }
        interior = inside;
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Vec3, Vec4};

    fn polygon(points: &[[f32; 2]]) -> ShadowPolygon2D {
        ShadowPolygon2D::new(&points.iter().copied().map(Vec2::from_array).collect::<Vec<_>>()).unwrap()
    }

    fn covers(projection: &ShadowProjection2D, point: [f32; 2]) -> bool {
        let sample = Vec2::from_array(point).as_dvec2();
        match projection {
            ShadowProjection2D::FullyOccluded => true,
            ShadowProjection2D::None => false,
            ShadowProjection2D::Triangles(triangles) => triangles.iter().any(|triangle| {
                let [a, b, c] = triangle.map(|v| v.as_dvec2());
                inside_triangle(sample, if orient(a, b, c) > 0.0 { [a, b, c] } else { [a, c, b] })
            }),
        }
    }

    #[test]
    fn shadow_2d_validates_geometry_and_normalizes_mirrored_winding() {
        let shape = polygon(&[[0.0, 0.0], [0.0, 0.000001], [0.0, 2.0], [2.0, 2.0], [2.0, 0.0], [0.0, 0.0]]);
        assert_eq!(shape.vertices().len(), 4);
        let mirrored = shape.transformed(Mat4::from_scale(Vec3::new(-2.0, 1.0, 1.0))).unwrap();
        assert_eq!(mirrored.bounds(), [Vec2::new(-4.0, 0.0), Vec2::new(0.0, 2.0)]);
        for triangle in mirrored.triangles() {
            let [a, b, c] = triangle.map(|i| mirrored.vertices()[i].as_dvec2());
            assert!(orient(a, b, c) > 0.0);
        }
        let projection = mirrored.project(Vec2::new(-6.0, 1.0), 8.0, false);
        assert!(covers(&projection, [1.0, 1.0]));
        assert!(!covers(&projection, [-2.0, 1.0]));
        assert_eq!(shape.transformed(Mat4::from_rotation_x(0.5)), Err(ShadowPolygonError::InvalidTransform));
        assert_eq!(shape.transformed(Mat4::from_scale(Vec3::new(0.0, 1.0, 1.0))), Err(ShadowPolygonError::InvalidTransform));
        assert_eq!(shape.transformed(Mat4::from_cols(Vec4::X, Vec4::Y, Vec4::Z, Vec4::new(0.0, 0.0, 0.0, 2.0))), Err(ShadowPolygonError::InvalidTransform));
        let crossed = [[0.0, 0.0], [2.0, 2.0], [0.0, 2.0], [2.0, 0.0]].map(Vec2::from_array);
        assert_eq!(ShadowPolygon2D::new(&crossed), Err(ShadowPolygonError::IntersectingEdges { first: 0, second: 2 }));
    }

    #[test]
    fn shadow_2d_wall_projects_behind_and_self_shadow_is_optional() {
        let wall = polygon(&[[-2.0, -1.0], [-1.0, -1.0], [-1.0, 1.0], [-2.0, 1.0]]);
        let torch = Vec2::new(-4.0, 0.0);
        let projection = wall.project(torch, 7.0, false);
        assert!(covers(&projection, [0.0, 0.0]));
        assert!(!covers(&projection, [-1.5, 0.0]));
        assert!(!covers(&projection, [0.0, 2.2]));
        assert!(covers(&wall.project(torch, 7.0, true), [-1.5, 0.0]));
        assert_eq!(wall.project(torch, 1.0, true), ShadowProjection2D::None);
        assert_eq!(wall.project(Vec2::new(-1.5, 0.0), 7.0, true), ShadowProjection2D::FullyOccluded);
    }

    #[test]
    fn shadow_2d_concave_caster_keeps_its_whole_silhouette_lit() {
        let shape = polygon(&[[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [3.0, 4.0], [3.0, 1.0], [1.0, 1.0], [1.0, 4.0], [0.0, 4.0]]);
        let light = Vec2::new(-1.0, 2.0);
        let projection = shape.project(light, 8.0, false);
        assert!(covers(&projection, [2.0, 2.1]));
        assert!(!covers(&projection, [3.5, 2.15]));
        assert!(covers(&projection, [4.5, 2.2]));
        assert!(covers(&shape.project(light, 8.0, true), [3.5, 2.15]));
        let notch = shape.project(Vec2::new(2.0, 3.0), 8.0, true);
        assert!(matches!(notch, ShadowProjection2D::Triangles(_)));
        assert!(!covers(&notch, [2.0, 3.0]));
        assert_eq!(shape.project(Vec2::new(0.5, 3.0), 8.0, true), ShadowProjection2D::FullyOccluded);
    }

    #[test]
    fn shadow_2d_merges_duplicate_runs_at_the_seam() {
        let shape = polygon(&[[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0], [-0.000009, 0.0], [0.000009, 0.0]]);
        assert_eq!(shape.vertices(), &[[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]].map(Vec2::from_array));
        assert_eq!(ShadowPolygon2D::new(&[Vec2::ZERO, Vec2::ZERO, Vec2::X]), Err(ShadowPolygonError::Degenerate));
    }

    #[test]
    fn shadow_2d_reports_original_outgoing_edges_after_merging() {
        let crossed = [[0.0, 0.0], [0.0, 0.0], [2.0, 2.0], [0.0, 2.0], [0.0, 2.000001], [2.0, 0.0], [0.0, 0.0]].map(Vec2::from_array);
        assert_eq!(ShadowPolygon2D::new(&crossed), Err(ShadowPolygonError::IntersectingEdges { first: 1, second: 4 }));
        let backtrack = [[0.0, 0.0], [0.0, 0.0], [2.0, 0.0], [2.0, 0.0], [1.0, 0.0], [2.0, 2.0]].map(Vec2::from_array);
        assert_eq!(ShadowPolygon2D::new(&backtrack), Err(ShadowPolygonError::IntersectingEdges { first: 1, second: 3 }));
    }

    #[test]
    fn shadow_2d_ear_clips_a_concave_ring_with_a_collinear_vertex() {
        let mut points = [[0.0, 0.0], [2.0, 0.0], [4.0, 0.0], [4.0, 4.0], [3.0, 4.0], [3.0, 1.0], [1.0, 1.0], [1.0, 4.0], [0.0, 4.0]];
        for _ in 0..2 {
            let shape = polygon(&points);
            let mut twice_area = 0.0;
            assert_eq!(shape.vertices().len(), 9);
            assert_eq!(shape.triangles().len(), 6);
            for &indices in shape.triangles() {
                let [a, b, c] = indices.map(|i| shape.vertices()[i].as_dvec2());
                let area = orient(a, b, c);
                assert!(area > 0.0);
                assert!(!inside_triangle(DVec2::new(2.0, 3.0), [a, b, c]));
                twice_area += area;
            }
            assert_eq!(twice_area, 20.0);
            points.reverse();
        }
    }

    #[test]
    fn shadow_2d_skips_singular_or_collapsed_world_geometry() {
        let shape = polygon(&[[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]]);
        let singular = Mat4::from_cols(Vec4::X, Vec4::Y, Vec4::X + Vec4::Y, Vec4::W);
        assert_eq!(shape.transformed(singular), Err(ShadowPolygonError::InvalidTransform));
        assert_eq!(shape.transformed(Mat4::from_translation(Vec3::splat(f32::INFINITY))), Err(ShadowPolygonError::InvalidTransform));
        assert_eq!(shape.transformed(Mat4::from_scale(Vec3::new(1.0e-5, 1.0e-5, 1.0))), Err(ShadowPolygonError::Degenerate));
        assert_eq!(shape.transformed(Mat4::from_translation(Vec3::splat(1.0e10))), Err(ShadowPolygonError::Degenerate));
    }

    #[test]
    fn shadow_2d_near_edge_keeps_the_wide_wedge_shadowed_to_the_radius() {
        let wall = polygon(&[[-1.0, 0.0], [1.0, 0.0], [1.0, 2.0], [-1.0, 2.0]]);
        for light in [Vec2::new(0.0, 0.00001), Vec2::new(0.7, 0.00001), Vec2::new(0.0, 1.0e-7)] {
            let projection = wall.project(light, 8.0, false);
            assert!(!covers(&projection, [0.0, 1.0]));
            for sample in [[-2.0, -5.0], [0.0, -7.9], [2.0, -5.0]] {
                assert!(covers(&projection, sample), "light {light}, sample {sample:?}");
            }
            assert_eq!(wall.project(light, 8.0, true), ShadowProjection2D::FullyOccluded);
        }
    }

    #[test]
    fn shadow_2d_handles_light_on_an_edge_or_vertex() {
        let wall = polygon(&[[-1.0, 0.0], [1.0, 0.0], [1.0, 2.0], [-1.0, 2.0]]);
        for light in [Vec2::ZERO, Vec2::new(-1.0, 0.0), Vec2::new(0.0, -0.00001)] {
            let projection = wall.project(light, 8.0, false);
            assert!(covers(&projection, [0.0, 3.0]));
            assert!(!covers(&projection, [0.0, -1.0]));
            assert!(!covers(&projection, [0.0, 1.0]));
            let self_shadow = wall.project(light, 8.0, true);
            assert!(matches!(self_shadow, ShadowProjection2D::Triangles(_)));
            assert!(covers(&self_shadow, [0.0, 1.0]));
            assert!(!covers(&self_shadow, [0.0, -1.0]));
        }
    }

    #[test]
    fn shadow_2d_culls_circle_outside_the_bounds_even_when_light_aabbs_overlap() {
        let wall = polygon(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
        let light = Vec2::new(-3.0, -4.0);
        for (position, radius) in [(light, 4.5), (light, 5.0), (light, f32::INFINITY), (Vec2::NAN, 8.0), (Vec2::ZERO, 0.0)] {
            assert_eq!(wall.project(position, radius, true), ShadowProjection2D::None);
        }
        assert!(matches!(wall.project(light, 5.1, true), ShadowProjection2D::Triangles(_)));
    }
}
