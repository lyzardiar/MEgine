use me_base::AssetGuid;
use me_ecs::Resource;
use me_project::ProjectError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SceneSwitchTarget {
    Index(u32),
    PathOrName(String),
    Guid(AssetGuid),
}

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
    pending: Option<SceneSwitchTarget>,
    tearing_down: bool,
    pub revision: u64,
}

impl SceneSwitchQueue {
    pub fn new(current: ActiveRuntimeScene) -> Self {
        Self { current, last_error: None, pending: None, tearing_down: false, revision: 1 }
    }

    pub fn request(&mut self, address: SceneSwitchTarget) -> bool {
        if self.tearing_down {
            tracing::warn!("SceneSwitchIgnoredDuringTeardown");
            return false;
        }
        if self.pending.replace(address).is_some() { tracing::debug!("SceneSwitchSuperseded"); }
        true
    }

    pub fn load_by_guid(&mut self, guid: AssetGuid) -> bool { self.request(SceneSwitchTarget::Guid(guid)) }

    pub fn take_request(&mut self) -> Option<SceneSwitchTarget> { self.pending.take() }

    pub fn set_tearing_down(&mut self, active: bool) { self.tearing_down = active; }

    pub fn set_current(&mut self, current: ActiveRuntimeScene) {
        self.current = current;
        self.last_error = None;
        self.revision += 1;
    }
}
