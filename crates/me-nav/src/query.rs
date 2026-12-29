use crate::{BakedNavMesh3D, NavMeshArchiveV1, NavPoly3D, NavSpatialGrid3D};
use me_base::Vec3;
#[path = "bvh.rs"]
mod bvh;
#[path = "flat_path.rs"]
mod flat_path;
#[path = "funnel.rs"]
mod funnel;
#[path = "query_geometry.rs"]
mod geometry;
#[path = "route.rs"]
mod route;
#[path = "link_route.rs"]
mod link_route;
#[path = "obstacles.rs"]
mod obstacles;

use bvh::{Bounds, Bvh};
use geometry::{closest_on_triangle, distance_squared, triangle_height};
pub use link_route::{NavLinkDirection3D, NavLinkEdge3D, NavLinkSpan3D, NavProjection3D};
pub use obstacles::NavObstacle3D;
use obstacles::Obstacles;
pub const MAX_PATH_WAYPOINTS: usize = 256;
pub const DEFAULT_NAV_QUERY_EXTENTS: [f32; 3] = [2.0, 4.0, 2.0];
const DISTANCE_TIE_SQUARED: f64 = 1e-10;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct NavQueryOptions3D {
    pub query_extents: [f32; 3],
    pub allow_partial: bool,
}

impl Default for NavQueryOptions3D {
    fn default() -> Self {
        Self { query_extents: DEFAULT_NAV_QUERY_EXTENTS, allow_partial: false }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub enum NavPathStatus3D {
    Complete,
    Partial,
    Unreachable,
    InvalidStart,
    InvalidTarget,
    NavMeshUnavailable,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NavPathResult3D {
    pub status: NavPathStatus3D,
    pub waypoints: Vec<Vec3>,
    pub start_poly: Option<u32>,
    pub end_poly: Option<u32>,
    pub link_spans: Vec<NavLinkSpan3D>,
}

impl NavPathResult3D {
    fn failure(status: NavPathStatus3D, start_poly: Option<u32>) -> Self {
        Self { status, waypoints: Vec::new(), start_poly, end_poly: None, link_spans: Vec::new() }
    }
}

#[derive(Debug)]
pub struct NavMesh3D {
    baked: BakedNavMesh3D,
    spatial_grid: NavSpatialGrid3D,
    bvh: Bvh,
}

#[derive(Clone, Copy)]
pub(super) struct SurfacePoint {
    pub poly: u32,
    pub position: Vec3,
}

impl NavMesh3D {
    pub fn from_baked(baked: BakedNavMesh3D) -> Self {
        let spatial_grid = NavSpatialGrid3D::build(&baked);
        Self::build(baked, spatial_grid)
    }

    /// Constructs the runtime mesh from a validated, decoded archive.
    pub fn from_archive(mut archive: NavMeshArchiveV1) -> Self {
        let spatial_grid = std::mem::take(&mut archive.spatial_grid);
        Self::build(archive.into_baked(), spatial_grid)
    }

    fn build(baked: BakedNavMesh3D, spatial_grid: NavSpatialGrid3D) -> Self {
        let bvh = Bvh::new(&baked.polygons);
        Self { baked, spatial_grid, bvh }
    }

    pub fn baked(&self) -> &BakedNavMesh3D { &self.baked }
    pub fn is_empty(&self) -> bool { self.baked.polygons.is_empty() }
    pub fn polygons(&self) -> &[NavPoly3D] { &self.baked.polygons }
    pub fn vertices(&self) -> &[[f32; 3]] { &self.baked.vertices }
    pub fn spatial_grid(&self) -> &NavSpatialGrid3D { &self.spatial_grid }

    fn query_extent(extents: [f32; 3]) -> Vec3 {
        Vec3::from_array(std::array::from_fn(|i| {
            let value = extents[i];
            if value.is_finite() { value.max(0.0) } else { DEFAULT_NAV_QUERY_EXTENTS[i] }
        }))
    }

    /// Returns the island of the point's projection under the same rules as a path query.
    pub fn project_island(&self, point: Vec3, extents: [f32; 3]) -> Option<u32> {
        self.project_point(point, extents).map(|hit| hit.island_id)
    }

    pub fn find_path(&self, start: Vec3, goal: Vec3, options: NavQueryOptions3D) -> NavPathResult3D {
        self.find_path_with_links(start, goal, options, &[])
    }

    pub fn find_path_with_links(&self, start: Vec3, goal: Vec3, options: NavQueryOptions3D, links: &[NavLinkEdge3D]) -> NavPathResult3D {
        self.find_path_with_obstacles(start, goal, options, links, &[])
    }

    pub fn find_path_with_obstacles(&self, start: Vec3, goal: Vec3, options: NavQueryOptions3D, links: &[NavLinkEdge3D], obstacles: &[NavObstacle3D]) -> NavPathResult3D {
        use NavPathStatus3D::*;
        if self.is_empty() {
            return NavPathResult3D::failure(NavMeshUnavailable, None);
        }
        let extent = Self::query_extent(options.query_extents);
        let Some(start) = self.project(start, extent) else { return NavPathResult3D::failure(InvalidStart, None) };
        self.find_projected_path(start, goal, options, links, &Obstacles::new(obstacles, self.baked.settings))
    }

    /// Queries from a known surface position, such as a link landing in this mesh.
    pub fn find_path_from_projection(&self, start: NavProjection3D, goal: Vec3, options: NavQueryOptions3D, links: &[NavLinkEdge3D]) -> NavPathResult3D {
        self.find_path_from_projection_with_obstacles(start, goal, options, links, &[])
    }

    pub fn find_path_from_projection_with_obstacles(&self, start: NavProjection3D, goal: Vec3, options: NavQueryOptions3D, links: &[NavLinkEdge3D], obstacles: &[NavObstacle3D]) -> NavPathResult3D {
        if self.is_empty() { return NavPathResult3D::failure(NavPathStatus3D::NavMeshUnavailable, None); }
        if self.polygons().get(start.poly_id as usize).is_none_or(|poly| poly.island_id != start.island_id) || !start.position.is_finite() {
            return NavPathResult3D::failure(NavPathStatus3D::InvalidStart, None);
        }
        self.find_projected_path(start.into(), goal, options, links, &Obstacles::new(obstacles, self.baked.settings))
    }

    fn find_projected_path(&self, start: SurfacePoint, goal: Vec3, options: NavQueryOptions3D, links: &[NavLinkEdge3D], obstacles: &Obstacles) -> NavPathResult3D {
        use NavPathStatus3D::*;
        let start_poly = Some(start.poly);
        let Some(mut end) = self.project(goal, Self::query_extent(options.query_extents)) else { return NavPathResult3D::failure(InvalidTarget, start_poly) };
        if !obstacles.clear(start.position, start.position) { return NavPathResult3D::failure(Unreachable, start_poly); }
        let projected_goal = end.position;
        let island = self.polygons()[start.poly as usize].island_id;
        if links.iter().any(|edge| edge.entry.island_id == island) {
            return link_route::find(self, start, end, options.allow_partial, links, obstacles);
        }
        let mut status = Complete;
        if self.polygons()[end.poly as usize].island_id != island {
            if !options.allow_partial {
                return NavPathResult3D::failure(Unreachable, start_poly);
            }
            let Some(best) = self.nearest_on_islands(end.position, |id| id == island) else { return NavPathResult3D::failure(Unreachable, start_poly) };
            end = best;
            status = Partial;
        }
        let Some(mut points) = self.ground_path(start, end, obstacles).or_else(|| {
            if !options.allow_partial || obstacles.is_empty() { return None; }
            status = Partial;
            obstacles.route(self, start, end, true)
        }) else { return NavPathResult3D::failure(Unreachable, start_poly); };
        if start.poly != end.poly && status == Partial && points.len() < MAX_PATH_WAYPOINTS {
            flat_path::align_boundary_approach(self, &mut points, projected_goal, |a, b| obstacles.clear(a, b));
        }
        if points.len() > MAX_PATH_WAYPOINTS {
            points.truncate(MAX_PATH_WAYPOINTS);
            status = Partial;
        }
        NavPathResult3D {
            status, start_poly, end_poly: points.last().map(|p| p.poly),
            waypoints: points.into_iter().map(|p| p.position).collect(), link_spans: Vec::new(),
        }
    }

    fn ground_path(&self, start: SurfacePoint, end: SurfacePoint, obstacles: &Obstacles) -> Option<Vec<SurfacePoint>> {
        let points = if start.poly == end.poly {
            vec![start, end]
        } else {
            let portals = route::search(self, start, end)?;
            let mut points = funnel::pull(&portals, start, end);
            flat_path::straighten(self, &mut points, |_, _| true);
            points
        };
        if points.windows(2).all(|pair| obstacles.clear(pair[0].position, pair[1].position)) { return Some(points); }
        let mut points = obstacles.route(self, start, end, false)?;
        flat_path::straighten(self, &mut points, |a, b| obstacles.clear(a, b));
        Some(points)
    }

    /// Returns (polygon ID, height) without moving the sample horizontally.
    pub fn sample_surface_height(&self, foot: Vec3, current_poly: Option<u32>) -> Option<(u32, f32)> {
        if !foot.is_finite() { return None; }
        let extent = Vec3::new(0.5, DEFAULT_NAV_QUERY_EXTENTS[1], 0.5);
        let min = foot - extent;
        let max = foot + extent;
        let sample = |id| {
            self.polygons().get(id as usize)?;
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

    fn vertex(&self, id: u32) -> Vec3 {
        Vec3::from_array(self.vertices()[id as usize])
    }

    fn triangles_of(&self, id: u32) -> impl Iterator<Item = [Vec3; 3]> + '_ {
        let poly = &self.polygons()[id as usize];
        let anchor = self.vertex(poly.vertex_indices[0]);
        poly.vertex_indices[1..].windows(2).map(move |edge| [anchor, self.vertex(edge[0]), self.vertex(edge[1])])
    }

    fn closest(&self, point: Vec3, poly: u32) -> Option<(f64, SurfacePoint)> {
        self.triangles_of(poly).map(|[a, b, c]| closest_on_triangle(point, a, b, c))
            .map(|position| (distance_squared(point, position), SurfacePoint { poly, position }))
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }

    fn project(&self, point: Vec3, extent: Vec3) -> Option<SurfacePoint> {
        if !point.is_finite() { return None; }
        let bounds = Bounds { min: point - extent, max: point + extent };
        let candidate = |poly| {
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

    fn nearest_on_islands(&self, point: Vec3, includes: impl Fn(u32) -> bool) -> Option<SurfacePoint> {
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

#[cfg(test)]
#[path = "query_tests.rs"]
mod tests;
