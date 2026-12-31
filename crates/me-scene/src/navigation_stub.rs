//! Schema-preserving navigation stubs compiled when feature `navigation` is disabled.

pub use me_base::nav_types::{
    DEFAULT_NAV_AGENT_TYPE_ID, MAX_NAV_AGENT_TYPES, NavBakeError, NavBakeSettings3D,
    NavBakeWarning, NavLinkDirection3D, NavMeshAgentType,
};

use bevy_ecs::prelude::Component;
use me_app::{App, Plugin};
use me_base::AssetGuid;
use me_ecs::{LocalTransform, World, WorldTransform};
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
            agent_type_id: DEFAULT_NAV_AGENT_TYPE_ID,
        }
    }
}

pub type SerializedNavMeshSurface3D = NavMeshSurface3D;

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct NavMeshLink3D {
    pub enabled: bool,
    pub start: [f32; 3],
    pub end: [f32; 3],
    pub bidirectional: bool,
    pub cost_multiplier: f32,
}

impl Default for NavMeshLink3D {
    fn default() -> Self {
        Self { enabled: true, start: [0.0; 3], end: [0.0, 0.0, -1.0], bidirectional: true, cost_multiplier: 1.0 }
    }
}

pub type SerializedNavMeshLink3D = NavMeshLink3D;

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct NavAgent3D {
    pub enabled: bool,
    pub speed: f32,
    pub acceleration: f32,
    pub angular_speed_deg: f32,
    pub stopping_distance: f32,
    pub auto_braking: bool,
    pub base_offset: f32,
    #[serde(default)]
    pub agent_type_id: u32,
}

pub type SerializedNavAgent3D = NavAgent3D;

impl Default for NavAgent3D {
    fn default() -> Self {
        Self {
            enabled: true,
            speed: 3.5,
            acceleration: 8.0,
            angular_speed_deg: 120.0,
            stopping_distance: 0.1,
            auto_braking: true,
            base_offset: 0.0,
            agent_type_id: DEFAULT_NAV_AGENT_TYPE_ID,
        }
    }
}

impl NavAgent3D {
    pub(crate) fn invalid_edit(self, _previous: Option<Self>) -> Option<&'static str> {
        None
    }
}

#[derive(Component, Clone, Debug, Default)]
pub struct NavAgentRuntime3D;

pub struct NavigationPlugin3D;

impl Plugin for NavigationPlugin3D {
    fn name(&self) -> &'static str { "me.navigation_3d" }
    fn build(&self, app: &mut App) {
        app.world.register_component::<NavMeshSurface3D>();
        app.world.register_component::<NavMeshLink3D>();
        app.world.register_component::<crate::NavMeshObstacle3D>();
        app.world.register_component::<NavAgent3D>();
    }
}

pub mod registry {
    use super::*;
    pub fn prepare_play_navigation(_world: &mut World, _project: &std::path::Path, _editor: bool) {}
    pub fn teardown_play_navigation(_world: &mut World) {}
}

pub fn set_agent_destination_3d(_world: &mut World, _entity: me_ecs::Entity, _goal: [f32; 3]) -> bool { false }
pub fn stop_agent_3d(_world: &mut World, _entity: me_ecs::Entity) {}
pub fn stop_nav_agent_3d(_world: &mut World, _entity: me_ecs::Entity) {}
pub fn set_navmesh_runtime_vfs(_world: &mut World, _vfs: std::sync::Arc<me_platform::Vfs>) {}
pub fn begin_navigation_play(_world: &mut World, _project: &std::path::Path, _editor: bool) {}
pub fn end_navigation_play(_world: &mut World) {}
