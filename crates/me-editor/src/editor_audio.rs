//! Editor-facing audio host contract. The host registers one adapter for the shared engine.

#[path = "audio_importer_actions.rs"]
pub(crate) mod importer;
#[path = "audio_inspection.rs"]
pub(crate) mod inspection;
#[path = "audio_importer_ui.rs"]
pub(crate) mod importer_ui;
#[path = "inspector_audio.rs"]
pub(crate) mod ui;
#[path = "inspector_audio_actions.rs"]
pub(crate) mod actions;
#[path = "audio_clip_picker.rs"]
pub(crate) mod picker;
#[path = "audio_editor_input.rs"]
pub(crate) mod input;
#[path = "audio_scene_overlay.rs"]
pub(crate) mod overlay;
#[path = "editor_audio_host.rs"]
pub(crate) mod production;
#[cfg(test)]
#[path = "audio_editor_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "audio_editor_production_tests.rs"]
pub(crate) mod production_tests;

use me_app::App;
use me_base::AssetGuid;
use me_ecs::Entity;
use me_scene::TransactionBatch;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum LoadType { #[default] DecompressOnLoad, CompressedInMemory, Streaming }

impl LoadType {
    pub const ALL: [Self; 3] = [Self::DecompressOnLoad, Self::CompressedInMemory, Self::Streaming];
    pub const fn label(self) -> &'static str {
        match self { Self::DecompressOnLoad => "Decompress On Load", Self::CompressedInMemory => "Compressed In Memory", Self::Streaming => "Streaming" }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ImportSettings { pub load_type: LoadType, pub force_to_mono: bool, pub preload: bool }

#[derive(Clone, Debug)]
pub(crate) struct ClipInfo {
    pub codec: String,
    pub source_channels: u16,
    pub channels: u16,
    pub sample_rate: u32,
    pub frames: u64,
    pub peak_dbfs: f32,
    pub payload_bytes: u64,
    pub peaks: [f32; 64],
    pub waveform_warning: Option<String>,
}

fn pitch_fraction(pitch: f32) -> f32 {
    ((me_audio::sanitize_pitch(f64::from(pitch)) - me_audio::MIN_PITCH) / (me_audio::MAX_PITCH - me_audio::MIN_PITCH)) as f32
}

fn pitch_at_fraction(fraction: f32) -> f32 {
    (me_audio::MIN_PITCH + f64::from(fraction) * (me_audio::MAX_PITCH - me_audio::MIN_PITCH)) as f32
}

#[derive(Clone, Debug)]
pub(crate) struct AssetInfo { pub backing: PathBuf, pub guid: AssetGuid, pub settings: ImportSettings, pub clip: ClipInfo }

#[derive(Clone, Debug)]
pub(crate) struct ImportError { pub message: String, pub retained_cook: bool }

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Clip { #[default] None, BuiltIn(&'static str), Asset { guid: AssetGuid, path: String } }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Bus { Master, Music, #[default] Sfx, Ui }

impl Bus {
    pub const ALL: [Self; 4] = [Self::Master, Self::Music, Self::Sfx, Self::Ui];
    pub const fn label(self) -> &'static str {
        match self { Self::Master => "Master", Self::Music => "Music", Self::Sfx => "Sfx", Self::Ui => "Ui" }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Source {
    pub clip: Clip, pub bus: Bus, pub awake: bool, pub looping: bool, pub region: Option<[u64; 2]>,
    pub priority: u8, pub volume: f32, pub pitch: f32, pub spatial: bool, pub min: f32, pub max: f32,
}

impl Default for Source {
    fn default() -> Self {
        Self { clip: Clip::None, bus: Bus::Sfx, awake: true, looping: false, region: None, priority: 128, volume: 1.0, pitch: 1.0, spatial: true, min: 1.0, max: 40.0 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Playback { #[default] Stopped, Playing, Paused }

#[derive(Clone, Debug, Default)]
pub(crate) struct Voice {
    pub playback: Playback, pub frame: u64, pub frames: u64, pub sample_rate: u32,
    pub id: Option<u64>, pub residency: String, pub loops: u64, pub underruns: u64, pub diagnostic: Option<(bool, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Owner { Asset(PathBuf), Source(Entity), Runtime(Entity) }

#[derive(Clone, Copy, Debug)]
pub(crate) enum Transport { Play { spatialize_preview: bool }, Pause, Resume, Stop, Seek(u64), Loop(bool), Spatial(bool) }

#[derive(Clone, Copy, Debug)]
pub(crate) enum Lifecycle { StopPreview, SceneChanging, EnterPlay, Pause(bool), BeforeStep, AfterStep, ExitPlay, GameMute(bool) }

#[derive(Clone, Copy, Debug)]
pub(crate) struct BusView { pub gain: f32, pub muted: bool, pub voices: usize }

impl Default for BusView {
    fn default() -> Self { Self { gain: 1.0, muted: false, voices: 0 } }
}

pub(crate) enum Mutation {
    Source(Entity, Option<Source>),
    ResetSource(Entity),
    Listener(Entity, bool),
    Create { name: String, parent: Option<Entity>, source: Option<Source>, position: [f32; 3] },
}

/// Read methods are UI queries and may return cached cook metadata. Only commands may import or play.
/// Lifecycle and transport stop operations must synchronously relinquish the shared engine's handles.
pub(crate) trait AudioHost {
    fn asset(&self, app: &App, root: &Path, path: &Path) -> Result<AssetInfo, ImportError>;
    fn asset_for_drop(&self, app: &mut App, root: &Path, path: &Path) -> Result<AssetInfo, ImportError> {
        self.asset(app, root, path).or_else(|_| self.import(app, root, path, None))
    }
    fn inspect_asset(&self, app: &mut App, root: &Path, path: &Path) -> Result<AssetInfo, ImportError> {
        self.asset(app, root, path).or_else(|_| self.import(app, root, path, None))
    }
    fn inspection_worker(&self, _app: &App) -> Option<inspection::ReadPreview> { None }
    fn accept_inspection(&self, _app: &mut App, _root: &Path, _path: &Path, _asset: &AssetInfo) {}
    fn refresh_assets(&self, _app: &mut App, _root: &Path) {}
    fn audio_assets(&self, app: &App, root: &Path) -> Vec<(PathBuf, AssetGuid)>;
    fn clip_catalog(&self, _app: &App, _root: &Path) -> Option<std::rc::Rc<picker::Catalog>> { None }
    fn resolve(&self, app: &App, root: &Path, guid: AssetGuid) -> Option<PathBuf> {
        self.audio_assets(app, root).into_iter().find_map(|(path, key)| (guid == key).then_some(path))
    }
    fn import(&self, app: &mut App, root: &Path, path: &Path, settings: Option<ImportSettings>) -> Result<AssetInfo, ImportError>;
    fn import_draft(&self, app: &mut App, root: &Path, path: &Path, settings: ImportSettings, _expected: &inspection::Revision) -> Result<AssetInfo, ImportError> {
        self.import(app, root, path, Some(settings))
    }
    fn source(&self, app: &App, entity: Entity) -> Option<Source>;
    fn plan(&self, app: &App, label: &str, edit: Mutation) -> Option<TransactionBatch>;
    fn live_source(&self, app: &mut App, entity: Entity, source: Source);
    fn voice(&self, app: &App, owner: &Owner) -> Voice;
    fn transport(&self, app: &mut App, root: &Path, owner: &Owner, action: Transport) -> Result<(), String>;
    fn lifecycle(&self, app: &mut App, action: Lifecycle);
    fn bus(&self, app: &App, bus: Bus) -> BusView;
    fn set_bus(&self, app: &mut App, bus: Bus, view: BusView);
    fn device_status(&self, app: &App) -> Option<&'static str>;
    fn retry_device(&self, app: &mut App);
}

pub(crate) struct Host(pub &'static dyn AudioHost);

pub(crate) fn host(app: &App) -> Option<&'static dyn AudioHost> {
    app.world.get_non_send::<Host>().map(|host| host.0)
}

pub(crate) fn lifecycle(app: &mut App, action: Lifecycle) {
    if let Some(host) = host(app) { host.lifecycle(app, action); }
}

pub(crate) fn is_audio(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("wav") || ext.eq_ignore_ascii_case("ogg"))
}

pub(crate) fn unsupported(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "mp3" | "flac" | "m4a" | "aac" | "opus" | "wma" | "aiff" | "caf"))
}
