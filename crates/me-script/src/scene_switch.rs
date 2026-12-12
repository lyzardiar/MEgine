use me_base::AssetGuid;
use me_ecs::Resource;
use me_project::ProjectError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SceneSwitchTarget {
    Index(u32),
    PathOrName(String),
    Guid(AssetGuid),
    AdditivePathOrName(String),
    AdditiveIndex(u32),
    UnloadAdditive,
}

impl SceneSwitchTarget {
    pub(crate) fn script_path(path: String, additive: bool) -> Option<Self> {
        if path.trim().is_empty() || path.len() > crate::host_api::MAX_TEXT_BYTES || me_project::relative_path(std::path::Path::new(&path)).is_err() { return None; }
        let path = crate::loader::validate_project_path(&path).ok()?;
        Some(if additive { Self::AdditivePathOrName(path) } else { Self::PathOrName(path) })
    }

    pub(crate) fn script_index(index: f64, additive: bool) -> Option<Self> {
        if !(0.0..=f64::from(u32::MAX)).contains(&index) || index.fract() != 0.0 { return None; }
        Some(if additive { Self::AdditiveIndex(index as u32) } else { Self::Index(index as u32) })
    }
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
    pub additive: Option<ActiveRuntimeScene>,
    pub last_error: Option<ProjectError>,
    pending: Option<SceneSwitchTarget>,
    superseded: bool,
    tearing_down: bool,
    /// Single replacement revision, consumed by presentation reset paths.
    pub revision: u64,
}

impl SceneSwitchQueue {
    pub fn new(current: ActiveRuntimeScene) -> Self {
        Self { current, additive: None, last_error: None, pending: None, superseded: false, tearing_down: false, revision: 1 }
    }

    pub fn request(&mut self, address: SceneSwitchTarget) -> bool {
        if self.tearing_down {
            tracing::warn!("SceneSwitchIgnoredDuringTeardown");
            return false;
        }
        if self.pending.replace(address).is_some() && !self.superseded {
            self.superseded = true;
            tracing::debug!(code = "SceneSwitchSuperseded", "SceneSwitchSuperseded");
        }
        true
    }

    pub fn load_by_guid(&mut self, guid: AssetGuid) -> bool { self.request(SceneSwitchTarget::Guid(guid)) }

    pub fn pending(&self) -> Option<&SceneSwitchTarget> { self.pending.as_ref() }

    pub fn take_request(&mut self) -> Option<SceneSwitchTarget> {
        self.superseded = false;
        self.pending.take()
    }

    pub fn set_tearing_down(&mut self, active: bool) { self.tearing_down = active; }

    pub(crate) fn is_tearing_down(&self) -> bool { self.tearing_down }

    pub fn set_current(&mut self, current: ActiveRuntimeScene) {
        self.current = current;
        self.additive = None;
        self.last_error = None;
        self.revision += 1;
    }

    pub fn set_additive(&mut self, additive: Option<ActiveRuntimeScene>) {
        self.additive = additive;
        self.last_error = None;
    }
}
