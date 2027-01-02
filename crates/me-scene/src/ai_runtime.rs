//! Authored AI, Behavior Tree, and Perception components, runtime state, registry, and plugin.

mod systems;

pub use systems::{step_ai_perception_3d_system, step_behavior_trees_3d_system};

use bevy_ecs::prelude::{Component, Resource, SystemSet};
use bevy_ecs::schedule::IntoScheduleConfigs;
use me_ai::{
    AiPerceptionState, AiSenseConfig, BehaviorTreeAsset, Blackboard, BlackboardEntry,
    BtRunnerState, NodeStatus, NoiseEvent,
};
#[cfg(not(feature = "navigation"))]
use me_app::PhysicsFixedUpdate;
use me_app::{App, Plugin, Stage};
#[cfg(feature = "ron-format")]
use me_asset::BehaviorTreeAssetIndex;
use me_base::AssetGuid;
use me_ecs::{LocalTransform, WorldTransform};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const MAX_AI_NOISE_QUEUE: usize = 128;
pub const MAX_PENDING_BT_ACTIONS: usize = 64;
pub const MAX_BT_ASSET_BYTES: u64 = 1024 * 1024;

/// Authored Behavior Tree agent component serialized inside `EntityRecord`.
#[derive(
    Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct BehaviorTreeAgent3D {
    pub enabled: bool,
    pub tick_interval_secs: f32,
    pub asset_guid: Option<AssetGuid>,
    pub asset_path: String,
    pub inline_tree: Option<BehaviorTreeAsset>,
    pub blackboard_overrides: Vec<BlackboardEntry>,
}

impl Default for BehaviorTreeAgent3D {
    fn default() -> Self {
        Self {
            enabled: true,
            tick_interval_secs: 0.05,
            asset_guid: None,
            asset_path: String::new(),
            inline_tree: None,
            blackboard_overrides: Vec::new(),
        }
    }
}

/// Authored AI Perception sensor component serialized inside `EntityRecord`.
#[derive(
    Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct AiPerception3D {
    pub enabled: bool,
    pub config: AiSenseConfig,
    pub los_layer_mask: u32,
}

impl Default for AiPerception3D {
    fn default() -> Self {
        Self {
            enabled: true,
            config: AiSenseConfig::default(),
            los_layer_mask: u32::MAX,
        }
    }
}

/// Authored AI stimulus source component serialized inside `EntityRecord`.
#[derive(
    Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct AiStimulusSource3D {
    pub enabled: bool,
    pub team_id: u32,
    pub visible: bool,
    pub visibility_multiplier: f32,
    pub noise_radius: f32,
    pub noise_loudness: f32,
    pub target_offset: [f32; 3],
}

impl Default for AiStimulusSource3D {
    fn default() -> Self {
        Self {
            enabled: true,
            team_id: 0,
            visible: true,
            visibility_multiplier: 1.0,
            noise_radius: 0.0,
            noise_loudness: 0.0,
            target_offset: [0.0, 1.0, 0.0],
        }
    }
}

/// Transient queued action emitted by a Behavior Tree `EmitAction` node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmittedBtAction {
    pub name: String,
    pub payload: String,
}

/// Transient runtime state for an executing [`BehaviorTreeAgent3D`].
#[derive(Component, Clone, Debug)]
pub struct BehaviorTreeRuntime3D {
    pub loaded_asset: Option<Arc<BehaviorTreeAsset>>,
    pub loaded_key: String,
    pub loaded_registry_rev: u64,
    pub runner: BtRunnerState,
    pub blackboard: Blackboard,
    pub initialized: bool,
    pub tick_accumulator: f32,
    pub elapsed: f32,
    pub last_status: NodeStatus,
    pub pending_actions: Vec<EmittedBtAction>,
}

impl Default for BehaviorTreeRuntime3D {
    fn default() -> Self {
        Self {
            loaded_asset: None,
            loaded_key: String::new(),
            loaded_registry_rev: 0,
            runner: BtRunnerState::new(),
            blackboard: Blackboard::new(),
            initialized: false,
            tick_accumulator: 0.0,
            elapsed: 0.0,
            last_status: NodeStatus::Failure,
            pending_actions: Vec::new(),
        }
    }
}

/// Transient runtime memory for an active [`AiPerception3D`] sensor.
#[derive(Component, Clone, Debug, Default)]
pub struct AiPerceptionRuntime3D {
    pub state: AiPerceptionState,
    pub elapsed: f32,
}

/// Bounded transient queue for auditory [`NoiseEvent`]s emitted by gameplay or scripts.
#[derive(Resource, Clone, Debug, Default)]
pub struct AiNoiseQueue3D {
    pub events: Vec<NoiseEvent>,
}

impl AiNoiseQueue3D {
    /// Enqueue a noise event, dropping the oldest entry if the queue is at capacity.
    pub fn push(&mut self, event: NoiseEvent) {
        if self.events.len() >= MAX_AI_NOISE_QUEUE {
            self.events.remove(0);
        }
        self.events.push(event);
    }

    /// Drain all queued noise events for the current simulation step.
    pub fn drain_all(&mut self) -> Vec<NoiseEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn clear(&mut self) {
        self.events.clear();
    }
}

/// Caches parsed `.mbt.ron` behavior tree assets resolved by GUID or project-relative path.
#[derive(Resource, Clone, Default)]
pub struct BehaviorTreeRegistry3D {
    project_root: Option<PathBuf>,
    vfs: Option<Arc<me_platform::Vfs>>,
    cache: HashMap<String, Arc<BehaviorTreeAsset>>,
    failed_keys: HashSet<String>,
    revision: u64,
    #[cfg(feature = "ron-format")]
    disk_index: Option<Arc<BehaviorTreeAssetIndex>>,
    #[cfg(feature = "ron-format")]
    disk_index_scanned: bool,
    #[cfg(feature = "ron-format")]
    vfs_index: Option<Arc<BehaviorTreeAssetIndex>>,
}

impl BehaviorTreeRegistry3D {
    /// Monotonic cache revision bumped whenever cached entries are invalidated or replaced.
    #[inline]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn set_project_root(&mut self, root: PathBuf) {
        if self.project_root.as_ref() != Some(&root) {
            self.project_root = Some(root);
            self.clear();
        }
    }

    pub fn set_vfs(&mut self, vfs: Option<Arc<me_platform::Vfs>>) {
        self.vfs = vfs;
        #[cfg(feature = "ron-format")]
        {
            self.vfs_index = None;
        }
        self.clear();
    }

    /// Build a cached VFS GUID index from the mounted virtual paths without filesystem access.
    pub fn set_vfs_mounted_paths(&mut self, mounted_paths: &[String]) {
        #[cfg(feature = "ron-format")]
        {
            self.vfs_index = self
                .vfs
                .as_deref()
                .and_then(|vfs| BehaviorTreeAssetIndex::from_vfs(vfs, mounted_paths).ok())
                .map(Arc::new);
            self.cache.clear();
            self.failed_keys.clear();
            self.revision = self.revision.wrapping_add(1);
        }
        #[cfg(not(feature = "ron-format"))]
        {
            let _ = mounted_paths;
        }
    }

    pub fn clear(&mut self) {
        self.cache.clear();
        self.failed_keys.clear();
        self.revision = self.revision.wrapping_add(1);
        #[cfg(feature = "ron-format")]
        {
            self.disk_index = None;
            self.disk_index_scanned = false;
        }
    }

    /// Resolve and cache a behavior tree asset from GUID or path via project root or VFS.
    pub fn resolve_asset(
        &mut self,
        guid: Option<AssetGuid>,
        path: &str,
    ) -> Option<Arc<BehaviorTreeAsset>> {
        let key = asset_cache_key(guid, path);
        if key.is_empty() {
            return None;
        }
        if let Some(cached) = self.cache.get(&key) {
            return Some(Arc::clone(cached));
        }
        if self.failed_keys.contains(&key) {
            return None;
        }

        #[cfg(feature = "ron-format")]
        {
            let Some(bytes) = self.load_bytes(guid, path) else {
                self.failed_keys.insert(key);
                return None;
            };
            let asset = match BehaviorTreeAsset::from_ron_bytes(&bytes) {
                Ok(asset) => Arc::new(asset),
                Err(error) => {
                    tracing::warn!(%key, %error, "failed to parse behavior tree asset");
                    self.failed_keys.insert(key);
                    return None;
                }
            };
            self.cache.insert(key, Arc::clone(&asset));
            Some(asset)
        }

        #[cfg(not(feature = "ron-format"))]
        {
            let _ = key;
            None
        }
    }

    #[cfg(feature = "ron-format")]
    fn load_bytes(&mut self, guid: Option<AssetGuid>, path: &str) -> Option<Vec<u8>> {
        if let Some(root) = self.project_root.clone() {
            if let Some(guid) = guid.filter(|g| !g.is_zero()) {
                if !self.disk_index_scanned {
                    self.disk_index_scanned = true;
                    self.disk_index = BehaviorTreeAssetIndex::scan(&root).ok().map(Arc::new);
                }
                if let Some(index) = &self.disk_index
                    && let Ok(resolved) = index.resolve(guid)
                    && let Some(bytes) = read_plain_bt_bytes(resolved)
                {
                    return Some(bytes);
                }
            }
            if !path.is_empty()
                && let Ok(rel) = me_project::relative_path(Path::new(path))
                && me_asset::is_behavior_tree_path(&rel.to_string_lossy())
                && let Some(bytes) = read_plain_bt_bytes(&root.join(rel))
            {
                return Some(bytes);
            }
        }
        if let Some(vfs) = &self.vfs {
            if let Some(guid) = guid.filter(|g| !g.is_zero())
                && let Some(index) = &self.vfs_index
                && let Ok(resolved) = index.resolve(guid)
                && let Some(rel) = resolved.to_str()
                && me_asset::is_behavior_tree_path(rel)
                && let Ok(bytes) = vfs.read_shared_bytes(rel)
                && bytes.len() as u64 <= MAX_BT_ASSET_BYTES
            {
                return Some(bytes.to_vec());
            }
            if !path.is_empty()
                && let Ok(rel) = me_project::relative_path(Path::new(path))
                && let Some(rel_str) = rel.to_str()
                && me_asset::is_behavior_tree_path(rel_str)
                && let Ok(bytes) = vfs.read_shared_bytes(path)
                && bytes.len() as u64 <= MAX_BT_ASSET_BYTES
            {
                return Some(bytes.to_vec());
            }
        }
        None
    }
}

#[cfg(feature = "ron-format")]
fn read_plain_bt_bytes(path: &Path) -> Option<Vec<u8>> {
    #[cfg(any(windows, unix))]
    {
        use std::io::Read;
        let file = me_project::open_plain_file(path, false, false).ok()?;
        if file.metadata().ok()?.len() > MAX_BT_ASSET_BYTES {
            return None;
        }
        let mut bytes = Vec::new();
        file.take(MAX_BT_ASSET_BYTES + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64 > MAX_BT_ASSET_BYTES {
            return None;
        }
        Some(bytes)
    }
    #[cfg(not(any(windows, unix)))]
    {
        let _ = path;
        None
    }
}

pub(super) fn asset_cache_key(guid: Option<AssetGuid>, path: &str) -> String {
    if let Some(guid) = guid.filter(|g| !g.is_zero()) {
        format!("guid:{guid}")
    } else if !path.is_empty() {
        format!("path:{path}")
    } else {
        String::new()
    }
}

/// System set enclosing Behavior Tree fixed-step evaluation.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AiBehaviorFixedUpdate;

fn should_step_ai_perception(
    perceptions: bevy_ecs::prelude::Query<(), bevy_ecs::prelude::With<AiPerception3D>>,
    queue: Option<bevy_ecs::prelude::Res<AiNoiseQueue3D>>,
) -> bool {
    !perceptions.is_empty() || queue.is_some_and(|q| !q.events.is_empty())
}

/// Plugin registering AI perception, stimulus sources, behavior tree agents, and fixed-step systems.
pub struct AiPlugin3D;

impl Plugin for AiPlugin3D {
    fn name(&self) -> &'static str {
        "me.ai_3d"
    }

    fn build(&self, app: &mut App) {
        app.insert_resource(AiNoiseQueue3D::default());
        app.insert_resource(BehaviorTreeRegistry3D::default());
        app.world.register_component::<BehaviorTreeAgent3D>();
        app.world.register_component::<BehaviorTreeRuntime3D>();
        app.world.register_component::<AiPerception3D>();
        app.world.register_component::<AiPerceptionRuntime3D>();
        app.world.register_component::<AiStimulusSource3D>();

        app.add_systems(
            Stage::FixedUpdate,
            step_ai_perception_3d_system
                .after(me_script::ScriptFixedUpdate)
                .before(AiBehaviorFixedUpdate)
                .run_if(should_step_ai_perception),
        );
        #[cfg(feature = "navigation")]
        app.add_systems(
            Stage::FixedUpdate,
            step_behavior_trees_3d_system
                .in_set(AiBehaviorFixedUpdate)
                .before(crate::navigation::NavAgentFixedUpdate)
                .run_if(bevy_ecs::schedule::common_conditions::any_with_component::<BehaviorTreeAgent3D>),
        );
        #[cfg(not(feature = "navigation"))]
        app.add_systems(
            Stage::FixedUpdate,
            step_behavior_trees_3d_system
                .in_set(AiBehaviorFixedUpdate)
                .before(PhysicsFixedUpdate)
                .run_if(bevy_ecs::schedule::common_conditions::any_with_component::<BehaviorTreeAgent3D>),
        );
    }
}

/// Clear transient AI runtime components, noise queue, and cached BT registry (used on scene/play restore).
pub(crate) fn clear_ai_runtime(world: &mut me_ecs::World) {
    if let Some(mut queue) = world.get_resource_mut::<AiNoiseQueue3D>() {
        queue.clear();
    }
    if let Some(mut registry) = world.get_resource_mut::<BehaviorTreeRegistry3D>() {
        registry.clear();
    }
    let bt_entities: Vec<me_ecs::Entity> = world
        .try_query_filtered::<me_ecs::Entity, me_ecs::With<BehaviorTreeRuntime3D>>()
        .map(|mut q| q.iter(world).collect())
        .unwrap_or_default();
    for entity in bt_entities {
        if let Ok(mut em) = world.get_entity_mut(entity) {
            em.remove::<BehaviorTreeRuntime3D>();
        }
    }
    let p_entities: Vec<me_ecs::Entity> = world
        .try_query_filtered::<me_ecs::Entity, me_ecs::With<AiPerceptionRuntime3D>>()
        .map(|mut q| q.iter(world).collect())
        .unwrap_or_default();
    for entity in p_entities {
        if let Ok(mut em) = world.get_entity_mut(entity) {
            em.remove::<AiPerceptionRuntime3D>();
        }
    }
}
