//! 3D navigation baking, archives, runtime obstacles, path queries and agent motion.

mod agent_math;
mod areas;
mod avoidance;
mod binary;
mod carve;
mod contour;
mod distance_field;
mod heightfield;
mod polymesh;
mod query;
mod regions;
mod settings;
mod solid_volume;
mod source_hash;
mod spatial;
mod voxel;

pub use agent_math::{AgentState, NavAgentMotionSettings3D, NavAgentStep3D, steer_nav_agent_link_3d, step_nav_agent_3d, step_nav_ground_3d, step_nav_ground_with_avoidance_3d, step_nav_ground_with_configured_avoidance_3d, step_nav_ground_with_crowd_index_3d};
pub use areas::{NAV_AREA_COUNT_3D, NavAreaFilter3D};
pub use avoidance::{NavAvoidanceAgent3D, NavAvoidanceParticipant3D, NavAvoidanceSettings3D, NavCrowdIndex3D};
pub use binary::*;
pub use carve::{NavCarveObstacle3D, NavCarveSettings3D, NavCarveShape3D, NavMeshCarver3D, carve_baked_navmesh_3d};
pub use polymesh::{BakedNavMesh3D, NavPoly3D};
pub use query::{DEFAULT_NAV_QUERY_EXTENTS, MAX_PATH_WAYPOINTS, NavMesh3D, NavPathResult3D, NavPathStatus3D, NavQueryOptions3D};
pub use query::{NavLinkDirection3D, NavLinkEdge3D, NavLinkSpan3D, NavObstacle3D, NavProjection3D};
pub use settings::{MAX_VERTS_PER_POLY, MAX_VOXEL_AXIS_DIM, NavBakeError, NavBakeSettings3D, NavBakeWarning};
pub use source_hash::*;
pub use spatial::{MAX_SPATIAL_GRID_AXIS, NavSpatialGrid3D};

/// A world-space triangle with outward winding.
pub type NavTriangle3D = [[f32; 3]; 3];

pub fn bake_navmesh_3d(triangles: &[NavTriangle3D], settings: NavBakeSettings3D) -> Result<BakedNavMesh3D, NavBakeError> {
    let (settings, warnings) = settings.sanitize();
    for warning in warnings {
        tracing::warn!(?warning, "navigation bake setting adjusted");
    }
    let Some(field) = voxel::rasterize(triangles, settings)? else { return Ok(BakedNavMesh3D::empty(settings)) };
    let mut baked = BakedNavMesh3D::empty(settings);
    baked.bounds_min = field.bounds_min;
    baked.bounds_max = field.bounds_max;
    let mut spans = heightfield::build(field, settings);
    distance_field::erode(&mut spans, settings);
    let regions = regions::partition(&mut spans, settings);
    polymesh::build(&mut baked, contour::trace(&spans, &regions, settings.cell_size));
    Ok(baked)
}
