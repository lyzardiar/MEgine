//! Surface sampling and mesh projections used by path and link queries.
use super::{Bounds, DEFAULT_NAV_QUERY_EXTENTS, NavAreaFilter3D, NavMesh3D, NavProjection3D, SurfacePoint, Vec3};
use super::geometry::{closest_on_triangle, distance_squared, triangle_height};

const DISTANCE_TIE_SQUARED: f64 = 1e-10;

impl NavMesh3D {
    /// Returns (polygon ID, height) without moving the sample horizontally.
    pub fn sample_surface_height(&self, foot: Vec3, current_poly: Option<u32>) -> Option<(u32, f32)> {
        self.sample_surface_height_filtered(foot, current_poly, &NavAreaFilter3D::DEFAULT)
    }

    pub fn sample_surface_height_filtered(&self, foot: Vec3, current_poly: Option<u32>, filter: &NavAreaFilter3D) -> Option<(u32, f32)> {
        if !foot.is_finite() { return None; }
        let extent = Vec3::new(0.5, DEFAULT_NAV_QUERY_EXTENTS[1], 0.5);
        let min = foot - extent;
        let max = foot + extent;
        let sample = |id| {
            if !self.allows_poly(id, filter) { return None; }
            self.triangles_of(id).filter_map(|[a, b, c]| triangle_height(foot, a, b, c))
                .find(|y| (y - foot.y).abs() <= extent.y)
        };
        if let Some(id) = current_poly {
            if let Some(y) = sample(id) {
                return Some((id, y));
            }
        }
        self.spatial_grid.overlapping_cells(min.to_array(), max.to_array()).flatten().copied()
            .filter_map(|id| sample(id).map(|y| (id, y)))
            .min_by(|(a_id, a_y), (b_id, b_y)| (a_y - foot.y).abs().total_cmp(&(b_y - foot.y).abs()).then(a_id.cmp(b_id)))
    }

    pub(super) fn vertex(&self, id: u32) -> Vec3 {
        Vec3::from_array(self.vertices()[id as usize])
    }

    fn triangles_of(&self, id: u32) -> impl Iterator<Item = [Vec3; 3]> + '_ {
        let poly = &self.polygons()[id as usize];
        let anchor = self.vertex(poly.vertex_indices[0]);
        poly.vertex_indices[1..].windows(2).map(move |edge| [anchor, self.vertex(edge[0]), self.vertex(edge[1])])
    }

    pub(super) fn closest(&self, point: Vec3, poly: u32) -> Option<(f64, SurfacePoint)> {
        self.triangles_of(poly).map(|[a, b, c]| closest_on_triangle(point, a, b, c))
            .map(|position| (distance_squared(point, position), SurfacePoint { poly, position }))
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }

    pub(super) fn valid_projection(&self, hit: NavProjection3D, filter: &NavAreaFilter3D) -> bool {
        hit.position.is_finite() && self.allows_poly(hit.poly_id, filter) && self.polygons()[hit.poly_id as usize].island_id == hit.island_id
            && self.closest(hit.position, hit.poly_id).is_some_and(|(distance, _)| distance <= 1e-8)
    }

    #[cfg(test)]
    pub(super) fn project(&self, point: Vec3, extent: Vec3) -> Option<SurfacePoint> {
        self.project_filtered(point, extent, &NavAreaFilter3D::DEFAULT)
    }

    pub(super) fn project_filtered(&self, point: Vec3, extent: Vec3, filter: &NavAreaFilter3D) -> Option<SurfacePoint> {
        if !point.is_finite() { return None; }
        let bounds = Bounds { min: point - extent, max: point + extent };
        let candidate = |poly| {
            if !self.allows_poly(poly, filter) { return None; }
            let p = &self.polygons()[poly as usize];
            if !bounds.overlaps(Bounds { min: Vec3::from_array(p.aabb_min), max: Vec3::from_array(p.aabb_max) }) {
                return None;
            }
            let (distance, nearest) = self.closest(point, poly)?;
            (0..3).all(|i| (f64::from(nearest.position[i]) - f64::from(point[i])).abs() <= f64::from(extent[i]))
                .then_some((distance, nearest))
        };
        let mut best = f64::INFINITY;
        self.bvh.visit_overlapping(bounds, |poly| {
            if let Some((distance, _)) = candidate(poly) {
                best = best.min(distance);
            }
        });
        let mut winner = None;
        self.bvh.visit_overlapping(bounds, |poly| choose(&mut winner, best, candidate(poly)));
        winner
    }

    pub(super) fn nearest_on_islands(&self, point: Vec3, includes: impl Fn(u32) -> bool) -> Option<SurfacePoint> {
        let candidate = |poly| {
            includes(self.polygons()[poly as usize].island_id).then(|| self.closest(point, poly)).flatten()
        };
        let best = self.bvh.visit_nearest(point, f64::INFINITY, |poly, limit| {
            if let Some((distance, _)) = candidate(poly) {
                *limit = limit.min(distance);
            }
        });
        let mut winner = None;
        self.bvh.visit_nearest(point, best + DISTANCE_TIE_SQUARED, |poly, _| choose(&mut winner, best, candidate(poly)));
        winner
    }
}

fn choose(winner: &mut Option<SurfacePoint>, best: f64, candidate: Option<(f64, SurfacePoint)>) {
    if let Some((distance, point)) = candidate {
        if distance <= best + DISTANCE_TIE_SQUARED && winner.is_none_or(|w| point.poly < w.poly) {
            *winner = Some(point);
        }
    }
}
