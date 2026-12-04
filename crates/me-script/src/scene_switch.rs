use me_base::AssetGuid;
use me_ecs::Resource;
use me_project::{ProjectError, RuntimeSceneCatalog, SceneAddress, scene_short_name};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveRuntimeScene {
    pub name: String,
    pub path: String,
    pub build_index: Option<u32>,
    pub enabled_count: u32,
}

#[derive(Resource)]
pub struct SceneSwitchQueue {
    pub current: ActiveRuntimeScene,
    pub last_error: Option<ProjectError>,
    pending: Option<SceneAddress>,
    tearing_down: bool,
    pub revision: u64,
}

impl SceneSwitchQueue {
    pub fn new(catalog: &RuntimeSceneCatalog, path: &str) -> Self {
        let mut queue = Self {
            current: ActiveRuntimeScene { name: String::new(), path: String::new(), build_index: None, enabled_count: 0 },
            last_error: None, pending: None, tearing_down: false, revision: 0,
        };
        queue.set_current(catalog, path);
        queue
    }

    pub fn request(&mut self, address: SceneAddress) -> bool {
        if self.tearing_down {
            tracing::warn!("SceneSwitchIgnoredDuringTeardown");
            return false;
        }
        if self.pending.replace(address).is_some() { tracing::debug!("SceneSwitchSuperseded"); }
        true
    }

    pub fn load_by_guid(&mut self, guid: AssetGuid) -> bool { self.request(SceneAddress::Guid(guid)) }

    pub fn take_request(&mut self) -> Option<SceneAddress> { self.pending.take() }

    pub fn set_tearing_down(&mut self, active: bool) { self.tearing_down = active; }

    pub fn set_current(&mut self, catalog: &RuntimeSceneCatalog, path: &str) {
        self.current = ActiveRuntimeScene {
            name: scene_short_name(path).into(), path: path.into(),
            build_index: catalog.active_entry(path).and_then(|entry| entry.build_index),
            enabled_count: catalog.enabled().len() as u32,
        };
        self.last_error = None;
        self.revision += 1;
    }
}
