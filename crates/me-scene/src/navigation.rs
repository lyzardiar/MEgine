//! Navigation authoring, asset state and fixed-step agent integration.

mod agent;
mod agent_link;
mod bake;
#[cfg(any(test, feature = "devtools-probes"))]
pub mod evidence;
mod geometry;
mod links;
mod obstacles;
pub(crate) mod registry;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod link_tests;
#[cfg(test)]
mod dynamic_tests;
#[cfg(all(test, feature = "ron-format", not(target_arch = "wasm32")))]
mod area_asset_tests;
#[cfg(test)]
mod multi_agent_tests;

pub use agent::*;
pub use bake::{BakeSceneNavMeshError, bake_scene_navmesh_3d, bake_scene_navmesh_revision_3d,
    bake_scene_navmesh_revision_with_settings_3d, bake_scene_navmesh_with_settings_3d,
    repair_scene_navmesh_3d, resolve_surface_bake_settings_3d};
pub use geometry::{NavGeometryWarning, NavGeometryWarningKind, StaticNavGeometry3D, collect_static_nav_geometry_3d, collect_visible_nav_geometry_3d};
pub use links::{NAV_LINK_QUERY_EXTENTS_3D, NavMeshLink3D, NavMeshLinkDiagnostic3D, NavMeshLinkStatus3D, SerializedNavMeshLink3D,
    published_navmesh_link_diagnostic_3d, resolve_navmesh_link_3d};
pub use obstacles::{remove_nav_carve_obstacle_3d, remove_nav_obstacle_3d, set_nav_carve_obstacle_3d, set_nav_obstacle_3d};
pub use registry::*;
pub use me_base::nav_types::{DEFAULT_NAV_AGENT_TYPE_ID, MAX_NAV_AGENT_TYPES, NavMeshAgentType};
pub use me_nav::{NAV_AREA_COUNT_3D, NavAreaFilter3D, NavAvoidanceSettings3D, NavBakeSettings3D, NavCarveObstacle3D, NavCarveSettings3D, NavCarveShape3D, NavLinkDirection3D, NavLinkEdge3D, NavLinkSpan3D, NavMesh3D, NavObstacle3D, NavPathResult3D, NavPathStatus3D, NavProjection3D, NavQueryOptions3D};

use bevy_ecs::{prelude::Component, schedule::{IntoScheduleConfigs, common_conditions::any_with_component}};
use me_app::{App, PhysicsFixedUpdate, Plugin, Stage};
use me_base::AssetGuid;
use me_ecs::{LocalTransform, WorldTransform};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct NavMeshSurface3D {
    pub enabled: bool,
    pub settings: NavBakeSettings3D,
    pub asset_guid: Option<AssetGuid>,
    pub asset_path: String,
    #[serde(default)]
    pub agent_type_id: u32,
}

impl Default for NavMeshSurface3D {
    fn default() -> Self {
        Self {
            enabled: true,
            settings: NavBakeSettings3D::default(),
            asset_guid: None,
            asset_path: String::new(),
            agent_type_id: me_base::nav_types::DEFAULT_NAV_AGENT_TYPE_ID,
        }
    }
}

pub type SerializedNavMeshSurface3D = NavMeshSurface3D;

pub struct NavigationPlugin3D;

impl Plugin for NavigationPlugin3D {
    fn name(&self) -> &'static str { "me.navigation_3d" }

    fn build(&self, app: &mut App) {
        app.world.register_component::<NavMeshSurface3D>();
        app.world.register_component::<NavMeshLink3D>();
        app.world.register_component::<crate::NavMeshObstacle3D>();
        app.world.register_component::<NavAgent3D>();
        app.world.register_component::<NavAgentAvoidance3D>();
        app.register_type::<NavAgent3D>();
        app.add_systems(Stage::FixedUpdate, registry::refresh_play_navmesh.before(me_script::ScriptFixedUpdate).before(NavAgentFixedUpdate));
        app.add_systems(Stage::FixedUpdate, obstacles::refresh_authored_obstacles.after(me_script::ScriptFixedUpdate).before(NavAgentFixedUpdate).before(PhysicsFixedUpdate));
        app.add_systems(Stage::FixedUpdate, step_nav_agents_3d_system.in_set(NavAgentFixedUpdate)
            .after(me_script::ScriptFixedUpdate).before(PhysicsFixedUpdate).run_if(any_with_component::<NavAgent3D>));
    }
}
