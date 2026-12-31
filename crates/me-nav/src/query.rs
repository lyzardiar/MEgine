use std::sync::Arc;

use crate::{BakedNavMesh3D, NAV_AREA_COUNT_3D, NavAreaFilter3D, NavMeshArchiveV1, NavPoly3D, NavSpatialGrid3D};
use me_base::Vec3;
#[path = "bvh.rs"]
mod bvh;
#[path = "flat_path.rs"]
mod flat_path;
#[path = "funnel.rs"]
mod funnel;
#[path = "query_geometry.rs"]
mod geometry;
#[path = "query_surface.rs"]
mod surface;
#[path = "route.rs"]
mod route;
#[path = "link_route.rs"]
mod link_route;
#[path = "obstacles.rs"]
mod obstacles;

use bvh::{Bounds, Bvh};
use geometry::distance_squared;
pub use link_route::{NavLinkDirection3D, NavLinkEdge3D, NavLinkSpan3D, NavProjection3D};
pub use obstacles::NavObstacle3D;
use obstacles::Obstacles;
pub const MAX_PATH_WAYPOINTS: usize = 256;
pub const DEFAULT_NAV_QUERY_EXTENTS: [f32; 3] = [2.0, 4.0, 2.0];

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

#[derive(Clone, Debug)]
pub struct NavMesh3D {
    baked: Arc<BakedNavMesh3D>,
    spatial_grid: Arc<NavSpatialGrid3D>,
    bvh: Arc<Bvh>,
    polygon_areas: Arc<[u8]>,
}

#[derive(Clone, Copy)]
pub(super) struct SurfacePoint {
    pub poly: u32,
    pub position: Vec3,
}

impl NavMesh3D {
    pub fn from_baked(baked: BakedNavMesh3D) -> Self {
        Self::from_shared_baked(Arc::new(baked))
    }

    pub(crate) fn from_shared_baked(baked: Arc<BakedNavMesh3D>) -> Self {
        let spatial_grid = NavSpatialGrid3D::build(&baked);
        Self::build(baked, spatial_grid)
    }

    /// Constructs the runtime mesh from a validated, decoded archive.
    pub fn from_archive(mut archive: NavMeshArchiveV1) -> Self {
        let spatial_grid = std::mem::take(&mut archive.spatial_grid);
        Self::build(Arc::new(archive.into_baked()), spatial_grid)
    }

    fn build(baked: Arc<BakedNavMesh3D>, spatial_grid: NavSpatialGrid3D) -> Self {
        let bvh = Arc::new(Bvh::new(&baked.polygons));
        let polygon_areas = vec![0; baked.polygons.len()].into();
        Self { baked, spatial_grid: Arc::new(spatial_grid), bvh, polygon_areas }
    }

    /// Area IDs are scoped to this mesh's polygon order. Legacy meshes start entirely in area 0.
    pub fn polygon_area(&self, poly_id: u32) -> Option<u8> { self.polygon_areas.get(poly_id as usize).copied() }

    /// Sets the runtime area of a polygon. Returns false for an invalid polygon or area ID.
    pub fn set_polygon_area(&mut self, poly_id: u32, area: u8) -> bool {
        let Some(previous) = self.polygon_area(poly_id) else { return false; };
        if usize::from(area) >= NAV_AREA_COUNT_3D { return false; }
        if previous != area { Arc::make_mut(&mut self.polygon_areas)[poly_id as usize] = area; }
        true
    }

    /// Applies an entire ordered area table atomically, for callers that store their own annotation data.
    pub fn set_polygon_areas(&mut self, areas: &[u8]) -> bool {
        if areas.len() != self.polygons().len() || areas.iter().any(|&area| usize::from(area) >= NAV_AREA_COUNT_3D) { return false; }
        self.polygon_areas = areas.into();
        true
    }

    pub fn polygon_areas(&self) -> &[u8] { &self.polygon_areas }

    fn allows_poly(&self, poly_id: u32, filter: &NavAreaFilter3D) -> bool {
        self.polygon_area(poly_id).is_some_and(|area| filter.allows_area(area))
    }

    fn area_cost(&self, poly_id: u32, filter: &NavAreaFilter3D) -> f64 {
        f64::from(filter.area_cost(self.polygon_areas[poly_id as usize]).expect("validated navigation area"))
    }

    pub fn baked(&self) -> &BakedNavMesh3D { &self.baked }
    /// Stable geometry identity for projection caches, independent of mutable area annotations.
    pub fn shared_baked(&self) -> &Arc<BakedNavMesh3D> { &self.baked }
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

    pub fn find_path_filtered(&self, start: Vec3, goal: Vec3, options: NavQueryOptions3D, filter: &NavAreaFilter3D) -> NavPathResult3D {
        self.find_path_with_obstacles_filtered(start, goal, options, &[], &[], filter)
    }

    pub fn find_path_with_links(&self, start: Vec3, goal: Vec3, options: NavQueryOptions3D, links: &[NavLinkEdge3D]) -> NavPathResult3D {
        self.find_path_with_obstacles(start, goal, options, links, &[])
    }

    pub fn find_path_with_obstacles(&self, start: Vec3, goal: Vec3, options: NavQueryOptions3D, links: &[NavLinkEdge3D], obstacles: &[NavObstacle3D]) -> NavPathResult3D {
        self.find_path_with_obstacles_filtered(start, goal, options, links, obstacles, &NavAreaFilter3D::DEFAULT)
    }

    pub fn find_path_with_obstacles_filtered(&self, start: Vec3, goal: Vec3, options: NavQueryOptions3D, links: &[NavLinkEdge3D], obstacles: &[NavObstacle3D], filter: &NavAreaFilter3D) -> NavPathResult3D {
        use NavPathStatus3D::*;
        if self.is_empty() {
            return NavPathResult3D::failure(NavMeshUnavailable, None);
        }
        let extent = Self::query_extent(options.query_extents);
        let Some(start) = self.project_filtered(start, extent, filter) else { return NavPathResult3D::failure(InvalidStart, None) };
        self.find_projected_path(start, goal, options, links, &Obstacles::new(obstacles, self.baked.settings), filter)
    }

    /// Queries from a known surface position, such as a link landing in this mesh.
    pub fn find_path_from_projection(&self, start: NavProjection3D, goal: Vec3, options: NavQueryOptions3D, links: &[NavLinkEdge3D]) -> NavPathResult3D {
        self.find_path_from_projection_with_obstacles(start, goal, options, links, &[])
    }

    pub fn find_path_from_projection_with_obstacles(&self, start: NavProjection3D, goal: Vec3, options: NavQueryOptions3D, links: &[NavLinkEdge3D], obstacles: &[NavObstacle3D]) -> NavPathResult3D {
        self.find_path_from_projection_with_obstacles_filtered(start, goal, options, links, obstacles, &NavAreaFilter3D::DEFAULT)
    }

    pub fn find_path_from_projection_with_obstacles_filtered(&self, start: NavProjection3D, goal: Vec3, options: NavQueryOptions3D, links: &[NavLinkEdge3D], obstacles: &[NavObstacle3D], filter: &NavAreaFilter3D) -> NavPathResult3D {
        if self.is_empty() { return NavPathResult3D::failure(NavPathStatus3D::NavMeshUnavailable, None); }
        if !self.valid_projection(start, filter) { return NavPathResult3D::failure(NavPathStatus3D::InvalidStart, None); }
        self.find_projected_path(start.into(), goal, options, links, &Obstacles::new(obstacles, self.baked.settings), filter)
    }

    fn find_projected_path(&self, start: SurfacePoint, goal: Vec3, options: NavQueryOptions3D, links: &[NavLinkEdge3D], obstacles: &Obstacles, filter: &NavAreaFilter3D) -> NavPathResult3D {
        use NavPathStatus3D::*;
        let start_poly = Some(start.poly);
        let Some(mut end) = self.project_filtered(goal, Self::query_extent(options.query_extents), filter) else { return NavPathResult3D::failure(InvalidTarget, start_poly) };
        if !obstacles.clear(start.position, start.position) { return NavPathResult3D::failure(Unreachable, start_poly); }
        let projected_goal = end.position;
        let island = self.polygons()[start.poly as usize].island_id;
        if links.iter().any(|edge| edge.entry.island_id == island) {
            return link_route::find(self, start, end, options.allow_partial, links, obstacles, filter);
        }
        if *filter != NavAreaFilter3D::DEFAULT {
            let Some(route) = obstacles.route_filtered(self, start, end, options.allow_partial, filter) else { return NavPathResult3D::failure(Unreachable, start_poly); };
            return Self::ground_result(start_poly, route.points, if route.complete { Complete } else { Partial });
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
        Self::ground_result(start_poly, points, status)
    }

    fn ground_result(start_poly: Option<u32>, mut points: Vec<SurfacePoint>, mut status: NavPathStatus3D) -> NavPathResult3D {
        if points.len() > MAX_PATH_WAYPOINTS {
            points.truncate(MAX_PATH_WAYPOINTS);
            status = NavPathStatus3D::Partial;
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
}

#[cfg(test)]
#[path = "query_tests.rs"]
mod tests;
