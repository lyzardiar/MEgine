//! Serializable navigation observations shared by offscreen verification entry points.

use super::{AgentState, NavAgentRuntime3D, NavMeshAssetStatus3D, NavMeshRegistry3D, NavPathStatus3D, NavQueryOptions3D, agent::world_pose, unavailable_path};
use me_base::{AssetGuid, Vec3};
use me_ecs::{Entity, SceneRecordId, World};
use serde::{Deserialize, Serialize};

pub const SAMPLE_STEPS: [u64; 7] = [0, 30, 60, 90, 150, 183, 190];

#[derive(Serialize, Deserialize)]
pub struct Query {
    pub id: String,
    pub start: [f32; 3],
    pub goal: [f32; 3],
    #[serde(default)]
    pub options: NavQueryOptions3D,
}

#[derive(Serialize, Deserialize)]
pub struct Report {
    pub schema_version: u32,
    pub scene: String,
    pub fixed_dt: f32,
    pub queries: Vec<QueryResult>,
    pub frames: Vec<Frame>,
}

impl Report {
    pub fn begin(world: &mut World, scene: String, fixed_dt: f32, queries: Vec<Query>) -> Result<Self, String> {
        Ok(Self { schema_version: 1, scene, fixed_dt, queries: run_queries(world, queries), frames: vec![sample(world, 0)?] })
    }
}

#[derive(Serialize, Deserialize)]
pub struct QueryResult {
    pub id: String,
    pub status: NavPathStatus3D,
    pub start_poly: Option<u32>,
    pub end_poly: Option<u32>,
    pub waypoints: Vec<[f32; 3]>,
}

pub fn run_queries(world: &World, queries: Vec<Query>) -> Vec<QueryResult> {
    let registry = world.get_resource::<NavMeshRegistry3D>();
    queries.into_iter().map(|query| {
        let result = registry.map_or_else(unavailable_path, |registry| registry.find_path(Vec3::from_array(query.start), Vec3::from_array(query.goal), query.options));
        QueryResult { id: query.id, status: result.status, start_poly: result.start_poly, end_poly: result.end_poly,
            waypoints: result.waypoints.iter().map(Vec3::to_array).collect() }
    }).collect()
}

#[derive(Serialize, Deserialize)]
pub struct AgentSample {
    pub stable_id: u64,
    pub state: AgentState,
    pub path_status: Option<NavPathStatus3D>,
    pub start_poly: Option<u32>,
    pub end_poly: Option<u32>,
    pub waypoints: Vec<[f32; 3]>,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub velocity: [f32; 3],
    pub remaining_distance: f32,
}

#[derive(Serialize, Deserialize)]
pub struct Frame {
    pub fixed_step: u64,
    pub asset_status: NavMeshAssetStatus3D,
    pub asset_guid: Option<AssetGuid>,
    pub asset_path: String,
    pub agents: Vec<AgentSample>,
}

pub fn sample(world: &mut World, fixed_step: u64) -> Result<Frame, String> {
    let mut query = world.query::<(Entity, &SceneRecordId, &NavAgentRuntime3D)>();
    let mut agents = Vec::new();
    for (entity, id, runtime) in query.iter(world) {
        let pose = world_pose(world, entity).ok_or_else(|| format!("agent {} has an invalid world pose at F{fixed_step}", id.0))?;
        agents.push(AgentSample { stable_id: id.0, state: runtime.state, path_status: runtime.last_path_status,
            start_poly: runtime.last_path_polys[0], end_poly: runtime.last_path_polys[1], waypoints: runtime.waypoints.iter().map(Vec3::to_array).collect(),
            position: pose.position.to_array(), rotation: pose.rotation.to_array(), velocity: runtime.velocity.to_array(), remaining_distance: runtime.remaining_distance });
    }
    agents.sort_by_key(|agent| agent.stable_id);
    let (asset_status, asset_guid, asset_path) = world.get_resource::<NavMeshRegistry3D>()
        .map_or_else(Default::default, |registry| (registry.status, registry.active_guid, registry.active_path.clone()));
    Ok(Frame { fixed_step, asset_status, asset_guid, asset_path, agents })
}
