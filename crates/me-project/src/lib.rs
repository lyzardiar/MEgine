//! Shared on-disk project and engine launch contracts.

pub mod active_lock;
pub mod android_apk;
pub mod audio_mixer;
pub mod cache_inspect;
pub mod cache_journal;
pub mod cache_paths;
mod cache_platform;
pub mod cache_verify;
#[cfg(not(target_arch = "wasm32"))]
pub mod creator_scripts;
#[cfg(all(test, feature = "ron-format"))]
mod cache_tests;
pub mod environment_settings;
pub mod android_permissions;
pub mod font_settings;
pub mod frame_pacing;
pub mod player_settings;
mod legacy_environment;
pub mod localization_settings;
mod paths;
#[cfg(feature = "ron-format")]
mod manifest_edit;
#[cfg(feature = "ron-format")]
mod ron_fields;
mod publish;
mod scene_list;
mod startup;
pub mod web_bundle;

pub use environment_settings::{MAX_BACKGROUND_INTENSITY, MainLightShadows, PROJECT_ENVIRONMENT_SETTINGS_REL_PATH, ProjectEnvironmentSettings, ProjectSsrSettings, ProjectVolumetricFogSettings};
#[cfg(all(feature = "ron-format", any(unix, windows)))]
pub use environment_settings::EnvironmentRevision;
pub use font_settings::{PROJECT_FONT_SETTINGS_REL_PATH, ProjectFontSettings, ProjectFontSettingsState};
pub use legacy_environment::{LegacyEnvironment, LegacyHdrSunExclusion, legacy_asset_file, legacy_pack_assets, legacy_scene_assets};
pub use paths::{Project, ProjectManifest, ProjectTemplate, SceneLocation, asset_entry_visible, asset_mount, contained_file, deserialize_template_opt, relative_path};
pub use scene_list::{BuiltSceneEntry, ProjectSceneEntry, ResolvedSceneList, RuntimeSceneCatalog, SceneAddress, SceneEntry, scene_short_name};
#[cfg(any(windows, unix))]
pub use paths::same_directory;
pub use publish::{StagingDir, atomic_bytes_checked, rename_exclusive, unique_id};
#[cfg(feature = "ron-format")]
pub use publish::{atomic_ron, atomic_ron_checked, atomic_ron_in};
#[cfg(any(windows, unix))]
pub use publish::{DirectoryFileId, SceneWriter, directory_file_id, open_plain_file, open_plain_single_link_file, opened_file_id, pin_plain_directory, same_open_file};
pub mod nav_settings;
pub mod physics_layers;
pub mod quality_settings;
pub mod script_order;
#[cfg(any(windows, unix))]
pub use paths::same_absolute_path;
#[cfg(feature = "ron-format")]
pub use startup::print_engine_info;
pub use startup::{EngineInfo, EngineManifest, HUB_READY_ACK, HUB_READY_ACK_EXTENSION, LaunchReport, LaunchStatus, Role};
#[cfg(all(not(target_arch = "wasm32"), feature = "ron-format"))]
pub use startup::StartupReporter;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProjectError {
    pub code: String,
    pub message: String,
    #[serde(skip)]
    pub path: Option<std::path::PathBuf>,
}

impl ProjectError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self { code: code.into(), message: message.into(), path: None }
    }

    pub fn at(code: &str, path: &std::path::Path, message: impl std::fmt::Display) -> Self {
        Self { path: Some(cache_paths::to_display_path(path)), ..Self::new(code, format!("{}: {message}", cache_paths::display(path))) }
    }
    pub fn is_activity_conflict(&self) -> bool {
        matches!(self.code.as_str(), "CacheInUse" | "CacheMaintenanceInProgress")
    }
}

impl std::fmt::Display for ProjectError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for ProjectError {}

pub type Result<T> = std::result::Result<T, ProjectError>;

pub const SCHEMA_VERSION: u32 = 1;
pub const PROJECT_FILE: &str = "meproject.ron";

/// Projects without a manifest may opt into the legacy global script entry.
pub fn conventional_script_entry(root: &std::path::Path) -> Option<String> {
    ["scripts/main.js", "scripts/main.ts"].into_iter().find(|entry| {
        !matches!(std::fs::symlink_metadata(root.join(entry)), Err(error) if error.kind() == std::io::ErrorKind::NotFound)
    }).map(str::to_owned)
}
pub const ENGINE_FILE: &str = "me-engine.ron";
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");
// Distributions supply the same explicit build ID to every binary in the pack.
pub const BUILD_ID: &str = match option_env!("MENGINE_BUILD_ID") {
    Some(id) => id,
    None => concat!("dev-", env!("CARGO_PKG_VERSION"), "-", env!("MENGINE_HOST_ID")),
};
