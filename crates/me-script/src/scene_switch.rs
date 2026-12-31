use me_base::AssetGuid;
use me_ecs::Resource;
use me_project::ProjectError;
use std::{collections::BTreeMap, sync::Arc};

/// Session and local values participate in the same callback transaction.
/// The two independent maps have separate lifetimes and quotas.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SceneSessionValues {
    session: Arc<BTreeMap<String, Arc<str>>>,
    pub(crate) local: crate::local_storage::LocalValues,
}

impl SceneSessionValues {
    pub(crate) fn get(&self, key: &str) -> Option<&str> {
        self.session.get(key).map(AsRef::as_ref)
    }

    pub(crate) fn same_snapshot(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.session, &other.session) && self.local.same_snapshot(&other.local)
    }

    pub(crate) fn set(&mut self, key: &str, value: Option<&str>) -> bool {
        if key.is_empty() || key.len() > 64 || !key.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_')) {
            return false;
        }
        if let Some(value) = value {
            if value.len() > 4096 || (self.session.len() >= 32 && !self.session.contains_key(key)) { return false; }
            if self.get(key) != Some(value) {
                Arc::make_mut(&mut self.session).insert(key.to_owned(), Arc::from(value));
            }
        } else if self.session.contains_key(key) {
            Arc::make_mut(&mut self.session).remove(key);
        }
        true
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SceneSwitchTarget {
    Index(u32),
    PathOrName(String),
    Guid(AssetGuid),
    AdditivePathOrName(String),
    AdditiveIndex(u32),
    UnloadAdditive,
    UnloadAdditivePathOrName(String),
}

impl SceneSwitchTarget {
    pub(crate) fn script_path(path: String, additive: bool) -> Option<Self> {
        let path = Self::validated_script_path(path)?;
        Some(if additive { Self::AdditivePathOrName(path) } else { Self::PathOrName(path) })
    }

    pub(crate) fn script_unload_additive(path: Option<String>) -> Option<Self> {
        let Some(path) = path else { return Some(Self::UnloadAdditive); };
        if !cfg!(any(target_os = "windows", target_os = "macos", target_os = "linux")) { return None; }
        Some(Self::UnloadAdditivePathOrName(Self::validated_script_path(path)?))
    }

    fn validated_script_path(path: String) -> Option<String> {
        if path.trim().is_empty() || path.len() > crate::host_api::MAX_TEXT_BYTES || me_project::relative_path(std::path::Path::new(&path)).is_err() { return None; }
        crate::loader::validate_project_path(&path).ok()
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
    pub(crate) session_values: SceneSessionValues,
    #[cfg(not(target_arch = "wasm32"))]
    storage: Option<crate::local_storage::native::Store>,
    pub current: ActiveRuntimeScene,
    pub(crate) scene_switching: bool,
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
        Self {
            current, scene_switching: true, session_values: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            storage: None,
            additive: None, last_error: None, pending: None, superseded: false, tearing_down: false, revision: 1,
        }
    }

    /// Attach only to the live play world. Schema and preflight VMs should
    /// never read or modify application preferences.
    pub fn for_play(current: ActiveRuntimeScene, scripts: &crate::ScriptSessionOptions) -> Self {
        #[cfg(target_arch = "wasm32")]
        { let _ = scripts; Self::new(current) }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut queue = Self::new(current);
            if let Some((store, values)) = crate::local_storage::native::Store::open(&scripts.project_root, scripts.mode) {
                queue.session_values.local = values;
                queue.storage = Some(store);
            }
            queue
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn for_packaged_scene(current: ActiveRuntimeScene, private_home: Option<&std::path::Path>) -> Self {
        let mut queue = Self::new(current);
        // A single-scene host has no consumer for scene switch requests.
        queue.scene_switching = false;
        let Some(home) = private_home else {
            tracing::warn!("No private data directory. Using in-memory storage for this run.");
            return queue;
        };
        match crate::local_storage::native::Store::private_player(home) {
            Ok((store, values)) => {
                queue.storage = Some(store);
                queue.session_values.local = values;
            }
            Err(error) => tracing::warn!(%error, "Private storage unavailable. Using memory for this run."),
        }
        queue
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn save_slots_folder(&self) -> Option<std::path::PathBuf> {
        self.storage.as_ref().map(|store| store.folder().join("slots"))
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn set_storage_for_test(&mut self, store: crate::local_storage::native::Store) {
        self.storage = Some(store);
    }

    pub(crate) fn commit_values(&mut self, values: SceneSessionValues) {
        #[cfg(not(target_arch = "wasm32"))]
        if !self.session_values.local.same_snapshot(&values.local)
            && let Some(store) = &mut self.storage
            && let Err(error) = store.save(&values.local)
        {
            tracing::warn!(%error, "Local save failed. Retaining changes in memory for this run.");
        }
        self.session_values = values;
    }

    pub fn request(&mut self, address: SceneSwitchTarget) -> bool {
        if !self.scene_switching { return false; }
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
