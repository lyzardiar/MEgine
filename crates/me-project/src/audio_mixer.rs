#![cfg_attr(not(feature = "ron-format"), allow(dead_code, unused_imports))]
//! Project audio mixer graph, shared read states, and atomic RON persistence.

#[cfg(feature = "ron-format")]
use crate::{atomic_ron, publish::atomic_ron_checked};
use crate::{ProjectError, Result, cache_paths::is_reparse_or_symlink};
use me_base::AssetGuid;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, BTreeSet}, fs, io::{ErrorKind, Write}, path::{Path, PathBuf}};

#[path = "audio_mixer_sends.rs"]
mod sends;
pub use sends::{MAX_MIXER_SENDS_PER_GROUP, MixerSendDef};

pub const PROJECT_AUDIO_MIXER_REL_PATH: &str = "ProjectSettings/AudioMixer.ron";
pub const AUDIO_MIXER_SCHEMA_VERSION: u32 = 8;
pub const MAX_MIXER_DEPTH: usize = 8;
pub const MAX_MIXER_GROUPS: usize = 64;
pub const MAX_MIXER_SNAPSHOTS: usize = 64;
pub const MAX_MIXER_NAME_BYTES: usize = 64;

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(transparent)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub struct MixerGroupId(pub AssetGuid);

impl MixerGroupId {
    pub const MASTER: Self = Self(AssetGuid([12, 198, 129, 22, 44, 89, 80, 238, 139, 150, 7, 11, 165, 57, 247, 247]));
    pub const MUSIC: Self = Self(AssetGuid([73, 174, 87, 247, 85, 55, 81, 95, 171, 71, 140, 140, 81, 176, 103, 214]));
    pub const SFX: Self = Self(AssetGuid([23, 141, 83, 53, 8, 126, 93, 165, 166, 31, 88, 124, 129, 164, 81, 133]));
    pub const UI: Self = Self(AssetGuid([18, 63, 70, 238, 223, 213, 88, 214, 172, 89, 194, 107, 138, 5, 29, 186]));

    pub fn new_v4() -> Result<Self> { random_guid().map(Self) }
}

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(transparent)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub struct MixerSnapshotId(pub AssetGuid);

impl MixerSnapshotId {
    pub const DEFAULT: Self = Self(AssetGuid([75, 234, 27, 18, 237, 230, 83, 213, 165, 213, 24, 112, 85, 19, 59, 144]));

    pub fn new_v4() -> Result<Self> { random_guid().map(Self) }
}

fn random_guid() -> Result<AssetGuid> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|error| ProjectError::new("RandomUnavailable", error.to_string()))?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Ok(AssetGuid::from_bytes(bytes))
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub struct MixerGroupRef {
    pub id: MixerGroupId,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name_hint: String,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum SceneLoadMixerPolicy {
    #[default]
    ResetToStartupSnapshot,
    KeepCurrentSnapshot,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MixerGroupDef {
    pub id: MixerGroupId,
    pub name: String,
    #[serde(default, alias = "parent")]
    pub output: Option<MixerGroupId>,
    #[serde(default = "default_unity_gain")]
    pub volume: f32,
    #[serde(default)]
    pub muted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reverb: Option<MixerReverbDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub low_pass: Option<MixerLowPassDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub echo: Option<MixerEchoDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compressor: Option<MixerCompressorDef>,
    #[serde(default, skip_serializing_if = "MixerProcessingDef::is_empty")]
    pub processing: MixerProcessingDef,
    /// Pre-fader inserts, in signal order. Omitted by assets using the legacy order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insert_order: Option<Vec<MixerInsert>>,
    /// Parallel send taps into other non-Master groups (e.g. shared reverb/delay return buses).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sends: Vec<MixerSendDef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MixerInsert { HighPass, BandPass, Eq, LowPass, Reverb, Echo, Compressor }

impl MixerGroupDef {
    pub fn configured_inserts(&self) -> impl Iterator<Item = MixerInsert> {
        [
            (MixerInsert::HighPass, self.processing.high_pass.is_some()),
            (MixerInsert::BandPass, self.processing.band_pass.is_some()),
            (MixerInsert::Eq, self.processing.eq.is_some()),
            (MixerInsert::LowPass, self.low_pass.is_some()),
            (MixerInsert::Reverb, self.reverb.is_some()),
            (MixerInsert::Echo, self.echo.is_some()),
            (MixerInsert::Compressor, self.compressor.is_some()),
        ].into_iter().filter_map(|(insert, configured)| configured.then_some(insert))
    }

    pub fn ordered_inserts(&self) -> Vec<MixerInsert> {
        self.insert_order.clone().unwrap_or_else(|| self.configured_inserts().collect())
    }
}

/// Optional inserts shared by the group's snapshots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MixerProcessingDef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high_pass: Option<MixerFilterDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub band_pass: Option<MixerFilterDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eq: Option<MixerEqDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ducking: Option<MixerDuckingDef>,
}

impl MixerProcessingDef {
    pub fn is_empty(&self) -> bool { *self == Self::default() }

    fn is_valid(self) -> bool {
        self.high_pass.is_none_or(MixerFilterDef::is_valid) && self.band_pass.is_none_or(MixerFilterDef::is_valid)
            && self.eq.is_none_or(|eq| eq.bands.into_iter().all(MixerEqBand::is_valid))
            && self.ducking.is_none_or(MixerDuckingDef::is_valid)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MixerFilterDef {
    pub frequency_hz: f32,
    pub q: f32,
    #[serde(default)]
    pub bypass: bool,
}

impl Default for MixerFilterDef {
    fn default() -> Self { Self { frequency_hz: 1_000.0, q: std::f32::consts::FRAC_1_SQRT_2, bypass: false } }
}

impl MixerFilterDef {
    pub const FREQUENCY_HZ: (f32, f32) = (20.0, 20_000.0);
    pub const Q: (f32, f32) = (0.1, 20.0);

    fn is_valid(self) -> bool { in_range(self.frequency_hz, Self::FREQUENCY_HZ) && in_range(self.q, Self::Q) }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MixerEqBand {
    pub frequency_hz: f32,
    pub q: f32,
    pub gain_db: f32,
}

impl MixerEqBand {
    pub const GAIN_DB: (f32, f32) = (-24.0, 24.0);

    fn is_valid(self) -> bool {
        in_range(self.frequency_hz, MixerFilterDef::FREQUENCY_HZ) && in_range(self.q, MixerFilterDef::Q) && in_range(self.gain_db, Self::GAIN_DB)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MixerEqDef {
    pub bands: [MixerEqBand; 3],
    #[serde(default)]
    pub bypass: bool,
}

impl Default for MixerEqDef {
    fn default() -> Self {
        Self { bands: [120.0, 1_000.0, 8_000.0].map(|frequency_hz| MixerEqBand { frequency_hz, q: 1.0, gain_db: 0.0 }), bypass: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MixerDuckingDef {
    pub source: MixerGroupId,
    pub threshold_db: f32,
    pub reduction_db: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    #[serde(default)]
    pub bypass: bool,
}

impl MixerDuckingDef {
    pub const THRESHOLD_DB: (f32, f32) = (-80.0, 0.0);
    pub const REDUCTION_DB: (f32, f32) = (0.0, 40.0);
    pub const ATTACK_MS: (f32, f32) = (0.1, 200.0);
    pub const RELEASE_MS: (f32, f32) = (1.0, 2_000.0);

    pub fn new(source: MixerGroupId) -> Self { Self { source, threshold_db: -24.0, reduction_db: 12.0, attack_ms: 5.0, release_ms: 150.0, bypass: false } }

    fn is_valid(self) -> bool {
        in_range(self.threshold_db, Self::THRESHOLD_DB) && in_range(self.reduction_db, Self::REDUCTION_DB)
            && in_range(self.attack_ms, Self::ATTACK_MS) && in_range(self.release_ms, Self::RELEASE_MS)
    }
}

fn in_range(value: f32, (min, max): (f32, f32)) -> bool { (min..=max).contains(&value) }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MixerCompressorDef {
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub bypass: bool,
}

impl Default for MixerCompressorDef {
    fn default() -> Self { Self { threshold_db: -18.0, ratio: 4.0, attack_ms: 10.0, release_ms: 100.0, bypass: false } }
}

fn effect_parameter_in_range(value: f32, (min, max): (f64, f64)) -> bool { (min as f32..=max as f32).contains(&value) }

impl MixerCompressorDef {
    pub const THRESHOLD_DB: (f64, f64) = (-80.0, 0.0);
    pub const RATIO: (f64, f64) = (1.0, 20.0);
    pub const ATTACK_MS: (f64, f64) = (0.1, 200.0);
    pub const RELEASE_MS: (f64, f64) = (1.0, 2000.0);

    pub fn is_valid(self) -> bool {
        effect_parameter_in_range(self.threshold_db, Self::THRESHOLD_DB) && effect_parameter_in_range(self.ratio, Self::RATIO)
            && effect_parameter_in_range(self.attack_ms, Self::ATTACK_MS) && effect_parameter_in_range(self.release_ms, Self::RELEASE_MS)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MixerEchoDef {
    pub delay_ms: f32,
    pub feedback: f32,
    pub wet: f32,
    pub bypass: bool,
}

impl MixerEchoDef {
    pub const DELAY_MS: (f64, f64) = (1.0, 2000.0);
    pub const FEEDBACK: (f64, f64) = (0.0, 0.95);
    pub const WET: (f64, f64) = (0.0, 1.0);

    pub fn is_valid(self) -> bool {
        effect_parameter_in_range(self.delay_ms, Self::DELAY_MS) && effect_parameter_in_range(self.feedback, Self::FEEDBACK)
            && effect_parameter_in_range(self.wet, Self::WET)
    }
}

impl Default for MixerEchoDef {
    fn default() -> Self { Self { delay_ms: 250.0, feedback: 0.35, wet: 0.25, bypass: false } }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MixerLowPassDef {
    pub cutoff_hz: f32,
    pub bypass: bool,
}

impl MixerLowPassDef {
    pub const CUTOFF_HZ: (f64, f64) = (20.0, 20_000.0);

    pub fn is_valid(self) -> bool { effect_parameter_in_range(self.cutoff_hz, Self::CUTOFF_HZ) }
}

impl Default for MixerLowPassDef {
    fn default() -> Self { Self { cutoff_hz: 5000.0, bypass: false } }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MixerReverbDef {
    pub bypass: bool,
    pub wet: f32,
    pub decay_seconds: f32,
}

impl MixerReverbDef {
    pub const WET: (f64, f64) = (0.0, 1.0);
    pub const DECAY_SECONDS: (f64, f64) = (0.2, 5.0);

    pub fn is_valid(self) -> bool {
        effect_parameter_in_range(self.wet, Self::WET) && effect_parameter_in_range(self.decay_seconds, Self::DECAY_SECONDS)
    }
}

impl Default for MixerReverbDef {
    fn default() -> Self { Self { bypass: false, wet: 0.25, decay_seconds: 1.2 } }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MixerGroupOverride {
    pub volume: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muted: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MixerSnapshotDef {
    pub id: MixerSnapshotId,
    pub name: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: BTreeMap<MixerGroupId, MixerGroupOverride>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioMixerAsset {
    #[serde(default = "default_schema_v1")]
    pub schema_version: u32,
    #[serde(default = "default_snapshot_id", alias = "startup_snapshot")]
    pub default_snapshot: MixerSnapshotId,
    #[serde(default)]
    pub scene_load_policy: SceneLoadMixerPolicy,
    pub groups: Vec<MixerGroupDef>,
    pub snapshots: Vec<MixerSnapshotDef>,
}

fn default_schema_v1() -> u32 { 1 }
fn default_snapshot_id() -> MixerSnapshotId { MixerSnapshotId::DEFAULT }
fn default_unity_gain() -> f32 { 1.0 }

const BUILTIN_GROUPS: [(MixerGroupId, &str); 4] = [
    (MixerGroupId::MASTER, "Master"), (MixerGroupId::MUSIC, "Music"), (MixerGroupId::SFX, "Sfx"), (MixerGroupId::UI, "Ui"),
];

#[derive(Clone, Debug)]
pub enum AudioMixerLoadState {
    Legacy,
    Ready(AudioMixerAsset),
    BlockedCorruptFile(ProjectError),
    BlockedNewerSchema { version: u32, error: ProjectError },
}

impl AudioMixerLoadState {
    pub fn for_runtime(self) -> (AudioMixerAsset, Option<ProjectError>) {
        match self {
            Self::Ready(asset) => (asset, None),
            Self::Legacy => (AudioMixerAsset::builtin_default(), None),
            Self::BlockedCorruptFile(error) | Self::BlockedNewerSchema { error, .. } => (AudioMixerAsset::builtin_default(), Some(error)),
        }
    }
}

impl AudioMixerAsset {
    pub fn builtin_default() -> Self {
        let groups = BUILTIN_GROUPS.into_iter().map(|(id, name)| MixerGroupDef {
            id, name: name.into(), output: (id != MixerGroupId::MASTER).then_some(MixerGroupId::MASTER), volume: 1.0, muted: false, reverb: None, low_pass: None, compressor: None, echo: None, processing: MixerProcessingDef::default(), insert_order: None, sends: Vec::new(),
        }).collect();
        let snapshots = vec![MixerSnapshotDef { id: MixerSnapshotId::DEFAULT, name: "Default".into(), overrides: BTreeMap::new() }];
        Self { schema_version: AUDIO_MIXER_SCHEMA_VERSION, default_snapshot: MixerSnapshotId::DEFAULT, scene_load_policy: SceneLoadMixerPolicy::default(), groups, snapshots }
    }

    #[cfg(feature = "ron-format")]
    pub fn load_state(project: &Path) -> AudioMixerLoadState {
        Self::load_with_revision(project).0
    }

    /// The decoded asset and the bytes used for conflict detection come from the same read.
    #[cfg(feature = "ron-format")]
    pub fn load_with_revision(project: &Path) -> (AudioMixerLoadState, Option<Vec<u8>>) {
        let path = project.join(PROJECT_AUDIO_MIXER_REL_PATH);
        match read_source(&path) {
            Ok(None) => (AudioMixerLoadState::Legacy, None),
            Ok(Some(bytes)) => (Self::load_state_from_ron(&path, &bytes), Some(bytes)),
            Err(error) => (AudioMixerLoadState::BlockedCorruptFile(error), None),
        }
    }

    /// Decode a present project or packaged VFS entry with its diagnostic path.
    #[cfg(feature = "ron-format")]
    pub fn load_state_from_ron(path: &Path, bytes: &[u8]) -> AudioMixerLoadState {
        let text = match std::str::from_utf8(bytes) {
            Ok(text) => text,
            Err(error) => return AudioMixerLoadState::BlockedCorruptFile(ProjectError::at("InvalidAudioMixerRon", path, error)),
        };
        match decode(text, path) {
            Ok(asset) => AudioMixerLoadState::Ready(asset),
            Err((Some(version), error)) => AudioMixerLoadState::BlockedNewerSchema { version, error },
            Err((None, error)) => AudioMixerLoadState::BlockedCorruptFile(error),
        }
    }

    #[cfg(feature = "ron-format")]
    pub fn from_ron(text: &str) -> Result<Self> {
        decode(text, Path::new(PROJECT_AUDIO_MIXER_REL_PATH)).map_err(|(_, error)| error)
    }

    #[cfg(feature = "ron-format")]
    pub fn save(&self, project: &Path) -> Result<()> {
        let path = project.join(PROJECT_AUDIO_MIXER_REL_PATH);
        self.validate_at(&path)?;
        let replace = read_mixer_ron(project)?.is_some();
        if !replace {
            fs::create_dir_all(path.parent().expect("fixed audio mixer parent"))
                .map_err(|error| ProjectError::at("WriteAudioMixerFailed", &path, error))?;
        }
        atomic_ron(&path, self, replace)
    }

    /// Save against a loaded byte revision. An absent revision permits exclusive creation.
    #[cfg(feature = "ron-format")]
    pub fn save_if_revision(&self, project: &Path, revision: Option<&[u8]>) -> Result<Vec<u8>> {
        let path = project.join(PROJECT_AUDIO_MIXER_REL_PATH);
        let parent = path.parent().expect("fixed audio mixer parent");
        check_revision(&path, revision)?;
        self.validate_at(&path)?;
        if revision.is_none() {
            fs::create_dir_all(parent).map_err(|error| ProjectError::at("WriteAudioMixerFailed", &path, error))?;
        }
        atomic_ron_checked(&path, parent, self, revision.is_some(), || check_revision(&path, revision))
            .map_err(|error| check_revision(&path, revision).err().unwrap_or(error))
    }

    /// Back up the observed corrupt bytes before atomically replacing them with defaults.
    #[cfg(feature = "ron-format")]
    pub fn recover_corrupt(project: &Path, revision: &[u8]) -> Result<PathBuf> {
        let path = project.join(PROJECT_AUDIO_MIXER_REL_PATH);
        check_revision(&path, Some(revision))?;
        if !matches!(Self::load_state_from_ron(&path, revision), AudioMixerLoadState::BlockedCorruptFile(_)) {
            return Err(ProjectError::at("InvalidAudioMixerRecovery", &path, "expected a corrupt mixer revision"));
        }
        let backup = path.with_extension(format!("ron.corrupt.{}.bak", crate::unique_id()?));
        let mut file = fs::OpenOptions::new().create_new(true).write(true).open(&backup)
            .map_err(|error| ProjectError::at("BackupAudioMixerFailed", &backup, error))?;
        let saved = file.write_all(revision).and_then(|()| file.sync_all());
        drop(file);
        if let Err(error) = saved {
            let _ = fs::remove_file(&backup);
            return Err(ProjectError::at("BackupAudioMixerFailed", &backup, error));
        }
        Self::builtin_default().save_if_revision(project, Some(revision))?;
        Ok(backup)
    }

    /// Root first, then ascending depth and stable ID, independent of authored vector order.
    pub fn topological_order(&self) -> Result<Vec<MixerGroupId>> {
        let depths = validate_graph(self)?;
        let mut ordered: Vec<_> = depths.into_iter().collect();
        ordered.sort_unstable_by_key(|&(id, depth)| (depth, id));
        Ok(ordered.into_iter().map(|(id, _)| id).collect())
    }

    /// Resolve an explicit binding without changing the authored reference.
    pub fn resolve_group(&self, reference: &MixerGroupRef) -> MixerGroupId {
        if self.groups.iter().any(|group| group.id == reference.id) { reference.id } else { MixerGroupId::MASTER }
    }

    fn validate_at(&self, path: &Path) -> Result<()> {
        validate_mixer_graph(self).map_err(|error| ProjectError::at(&error.code, path, error.message))
    }
}

/// Read and strictly validate without rewriting or normalizing the source RON.
#[cfg(feature = "ron-format")]
pub fn read_mixer_ron(project: &Path) -> Result<Option<String>> {
    let path = project.join(PROJECT_AUDIO_MIXER_REL_PATH);
    let Some(bytes) = read_source(&path)? else { return Ok(None); };
    let text = String::from_utf8(bytes).map_err(|error| ProjectError::at("InvalidAudioMixerRon", &path, error))?;
    decode(&text, &path).map_err(|(_, error)| error)?;
    Ok(Some(text))
}

fn check_revision(path: &Path, revision: Option<&[u8]>) -> Result<()> {
    let disk = read_source(path).map_err(|error| ProjectError::at("AudioMixerChangedOnDisk", path, error))?;
    if disk.as_deref() != revision {
        return Err(ProjectError::at("AudioMixerChangedOnDisk", path, "mixer file changed on disk"));
    }
    Ok(())
}

fn read_source(path: &Path) -> Result<Option<Vec<u8>>> {
    for (entry, directory) in [(path.parent().expect("fixed audio mixer parent"), true), (path, false)] {
        let metadata = match fs::symlink_metadata(entry) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(ProjectError::at("ReadAudioMixerFailed", path, error)),
        };
        if is_reparse_or_symlink(&metadata) || !(if directory { metadata.is_dir() } else { metadata.is_file() }) {
            return Err(ProjectError::at("InvalidAudioMixerPath", path, format_args!("expected a plain file or directory at {}", entry.display())));
        }
    }
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(ProjectError::at("ReadAudioMixerFailed", path, error)),
    }
}

#[cfg(feature = "ron-format")]
fn decode(text: &str, path: &Path) -> std::result::Result<AudioMixerAsset, (Option<u32>, ProjectError)> {
    #[derive(Deserialize)]
    struct SchemaProbe {
        #[serde(default = "default_schema_v1")]
        schema_version: u32,
    }
    let text = text.trim_start_matches('\u{feff}');
    let invalid = |error| (None, ProjectError::at("InvalidAudioMixerRon", path, error));
    let probe: SchemaProbe = ron::from_str(text).map_err(invalid)?;
    if !matches!(probe.schema_version, 1..=AUDIO_MIXER_SCHEMA_VERSION) {
        let newer = (probe.schema_version > AUDIO_MIXER_SCHEMA_VERSION).then_some(probe.schema_version);
        return Err((newer, ProjectError::at("UnsupportedAudioMixerSchema", path, probe.schema_version)));
    }
    if probe.schema_version < AUDIO_MIXER_SCHEMA_VERSION {
        // Legacy groups must omit fields added in later versions, including explicit None.
        #[derive(Deserialize)]
        struct LegacyGroups {
            groups: Vec<LegacyGroup>,
        }
        #[derive(Deserialize)]
        struct LegacyGroup {
            #[serde(default, deserialize_with = "field_present")]
            reverb: bool,
            #[serde(default, deserialize_with = "field_present")]
            low_pass: bool,
            #[serde(default, deserialize_with = "field_present")]
            echo: bool,
            #[serde(default, deserialize_with = "field_present")]
            compressor: bool,
            #[serde(default, deserialize_with = "field_present")]
            processing: bool,
            #[serde(default, deserialize_with = "field_present")]
            insert_order: bool,
            #[serde(default, deserialize_with = "field_present")]
            sends: bool,
        }
        fn field_present<'de, D: serde::Deserializer<'de>>(value: D) -> std::result::Result<bool, D::Error> {
            serde::de::IgnoredAny::deserialize(value).map(|_| true)
        }
        let legacy: LegacyGroups = ron::from_str(text).map_err(invalid)?;
        if probe.schema_version == 1 && legacy.groups.iter().any(|group| group.reverb) {
            return Err((None, ProjectError::at("InvalidAudioMixerRon", path, "reverb requires audio mixer schema version 2")));
        }
        if probe.schema_version < 3 && legacy.groups.iter().any(|group| group.low_pass) {
            return Err((None, ProjectError::at("InvalidAudioMixerRon", path, "low_pass requires audio mixer schema version 3")));
        }
        if probe.schema_version < 4 && legacy.groups.iter().any(|group| group.echo) {
            return Err((None, ProjectError::at("InvalidAudioMixerRon", path, "echo requires audio mixer schema version 4")));
        }
        if probe.schema_version < 5 && legacy.groups.iter().any(|group| group.compressor) {
            return Err((None, ProjectError::at("InvalidAudioMixerRon", path, "compressor requires audio mixer schema version 5")));
        }
        if probe.schema_version < 6 && legacy.groups.iter().any(|group| group.processing) {
            return Err((None, ProjectError::at("InvalidAudioMixerRon", path, "processing requires audio mixer schema version 6")));
        }
        if probe.schema_version < 7 && legacy.groups.iter().any(|group| group.insert_order) {
            return Err((None, ProjectError::at("InvalidAudioMixerRon", path, "insert_order requires audio mixer schema version 7")));
        }
        if legacy.groups.iter().any(|group| group.sends) {
            return Err((None, ProjectError::at("InvalidAudioMixerRon", path, "sends requires audio mixer schema version 8")));
        }
    }
    let mut asset: AudioMixerAsset = ron::from_str(text).map_err(invalid)?;
    asset.schema_version = AUDIO_MIXER_SCHEMA_VERSION;
    asset.validate_at(path).map_err(|error| (None, error))?;
    Ok(asset)
}

pub fn validate_mixer_graph(asset: &AudioMixerAsset) -> Result<()> { validate_graph(asset).map(|_| ()) }

fn validate_graph(asset: &AudioMixerAsset) -> Result<BTreeMap<MixerGroupId, usize>> {
    let groups = &asset.groups;
    if asset.schema_version != AUDIO_MIXER_SCHEMA_VERSION {
        return Err(ProjectError::new("UnsupportedAudioMixerSchema", asset.schema_version.to_string()));
    }
    if !(BUILTIN_GROUPS.len()..=MAX_MIXER_GROUPS).contains(&groups.len()) {
        return Err(ProjectError::new("InvalidMixerGroupCount", groups.len().to_string()));
    }
    let mut parents = BTreeMap::new();
    for group in groups {
        if group.id.0.is_zero() || parents.insert(group.id, group.output).is_some() {
            return Err(ProjectError::new("InvalidMixerGroupId", group.id.0.to_string()));
        }
    }
    for (id, name) in BUILTIN_GROUPS {
        if !parents.contains_key(&id) { return Err(ProjectError::new("MissingBuiltinMixerGroup", name)); }
    }
    let master = groups.iter().find(|group| group.id == MixerGroupId::MASTER).expect("checked built-in IDs");
    if master.name != "Master" || master.output.is_some() {
        return Err(ProjectError::new("InvalidMixerMaster", "Master must keep its name and have no output"));
    }
    check_groups(groups, "MissingMixerOutput", |group| group.id != MixerGroupId::MASTER && group.output.is_none())?;
    check_groups(groups, "InvalidMixerGroupName", |group| !valid_name(&group.name))?;
    check_groups(groups, "InvalidMixerGroupVolume", |group| !valid_volume(group.volume))?;
    check_groups(groups, "InvalidMixerMasterReverb", |group| group.id == MixerGroupId::MASTER && group.reverb.is_some())?;
    check_groups(groups, "InvalidMixerReverbWet", |group| group.reverb.is_some_and(|reverb| !effect_parameter_in_range(reverb.wet, MixerReverbDef::WET)))?;
    check_groups(groups, "InvalidMixerReverbDecay", |group| group.reverb.is_some_and(|reverb| !effect_parameter_in_range(reverb.decay_seconds, MixerReverbDef::DECAY_SECONDS)))?;
    check_groups(groups, "InvalidMixerMasterLowPass", |group| group.id == MixerGroupId::MASTER && group.low_pass.is_some())?;
    check_groups(groups, "InvalidMixerLowPassCutoff", |group| group.low_pass.is_some_and(|low_pass| !low_pass.is_valid()))?;
    check_groups(groups, "InvalidMixerMasterEcho", |group| group.id == MixerGroupId::MASTER && group.echo.is_some())?;
    check_groups(groups, "InvalidMixerEchoDelay", |group| group.echo.is_some_and(|echo| !effect_parameter_in_range(echo.delay_ms, MixerEchoDef::DELAY_MS)))?;
    check_groups(groups, "InvalidMixerEchoFeedback", |group| group.echo.is_some_and(|echo| !effect_parameter_in_range(echo.feedback, MixerEchoDef::FEEDBACK)))?;
    check_groups(groups, "InvalidMixerEchoWet", |group| group.echo.is_some_and(|echo| !effect_parameter_in_range(echo.wet, MixerEchoDef::WET)))?;
    check_groups(groups, "InvalidMixerMasterCompressor", |group| group.id == MixerGroupId::MASTER && group.compressor.is_some())?;
    check_groups(groups, "InvalidMixerCompressor", |group| group.compressor.is_some_and(|compressor| !compressor.is_valid()))?;
    check_groups(groups, "InvalidMixerMasterProcessing", |group| group.id == MixerGroupId::MASTER && !group.processing.is_empty())?;
    check_groups(groups, "InvalidMixerProcessing", |group| !group.processing.is_valid())?;
    check_groups(groups, "InvalidMixerInsertOrder", |group| group.insert_order.as_ref().is_some_and(|order| {
        order.len() != group.configured_inserts().count()
            || order.iter().enumerate().any(|(index, insert)| order[..index].contains(insert) || !group.configured_inserts().any(|configured| configured == *insert))
    }))?;
    check_groups(groups, "InvalidMixerDuckingSource", |group| group.processing.ducking.is_some_and(|ducking| {
        ducking.source == group.id || ducking.source == MixerGroupId::MASTER || !parents.contains_key(&ducking.source)
    }))?;
    check_groups(groups, "MixerSelfLoop", |group| group.output == Some(group.id))?;
    check_groups(groups, "DanglingOutputTarget", |group| group.output.is_some_and(|id| !parents.contains_key(&id)))?;

    // An absent entry is white, an entry without depth is gray, and a resolved depth is black.
    let mut visits = BTreeMap::new();
    for group in groups { visit(group.id, &parents, &mut visits)?; }
    let depths: BTreeMap<_, _> = visits.into_iter().map(|(id, depth)| (id, depth.expect("resolved mixer depth"))).collect();
    check_groups(groups, "MixerDepthExceeded", |group| depths[&group.id] > MAX_MIXER_DEPTH)?;
    sends::validate_sends(groups, &parents)?;
    let mut names = BTreeSet::new();
    check_groups(groups, "DuplicateMixerGroupName", |group| !names.insert((group.output, group.name.to_lowercase())))?;
    validate_snapshots(asset, &parents)?;
    Ok(depths)
}

fn check_groups(groups: &[MixerGroupDef], code: &str, mut invalid: impl FnMut(&MixerGroupDef) -> bool) -> Result<()> {
    if let Some(group) = groups.iter().find(|group| invalid(group)) {
        return Err(ProjectError::new(code, format!("{} ({:?})", group.id.0, group.name)));
    }
    Ok(())
}

fn visit(id: MixerGroupId, parents: &BTreeMap<MixerGroupId, Option<MixerGroupId>>, visits: &mut BTreeMap<MixerGroupId, Option<usize>>) -> Result<usize> {
    if let Some(depth) = visits.get(&id) {
        return depth.ok_or_else(|| ProjectError::new("CycleDetected", id.0.to_string()));
    }
    visits.insert(id, None);
    let depth = match parents[&id] {
        Some(parent) => 1 + visit(parent, parents, visits)?,
        None => 0,
    };
    visits.insert(id, Some(depth));
    Ok(depth)
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_MIXER_NAME_BYTES && name == name.trim()
        && !name.chars().any(|ch| ch == '/' || ch == '\\' || ch.is_control())
}

fn valid_volume(volume: f32) -> bool { (0.0..=2.0).contains(&volume) }

fn validate_snapshots(asset: &AudioMixerAsset, parents: &BTreeMap<MixerGroupId, Option<MixerGroupId>>) -> Result<()> {
    let snapshots = &asset.snapshots;
    if !(1..=MAX_MIXER_SNAPSHOTS).contains(&snapshots.len()) {
        return Err(ProjectError::new("InvalidMixerSnapshotCount", snapshots.len().to_string()));
    }
    let mut ids = BTreeSet::new();
    for snapshot in snapshots {
        if snapshot.id.0.is_zero() || !ids.insert(snapshot.id) {
            return Err(ProjectError::new("InvalidMixerSnapshotId", snapshot.id.0.to_string()));
        }
    }
    if !ids.contains(&MixerSnapshotId::DEFAULT) { return Err(ProjectError::new("MissingDefaultMixerSnapshot", "Default")); }
    let mut names = BTreeSet::new();
    for snapshot in snapshots {
        if !valid_name(&snapshot.name) || (snapshot.id == MixerSnapshotId::DEFAULT && snapshot.name != "Default") {
            return Err(ProjectError::new("InvalidMixerSnapshotName", format!("{:?}", snapshot.name)));
        }
        if !names.insert(snapshot.name.as_str()) {
            return Err(ProjectError::new("DuplicateMixerSnapshotName", format!("{:?}", snapshot.name)));
        }
    }
    if !ids.contains(&asset.default_snapshot) {
        return Err(ProjectError::new("DanglingDefaultMixerSnapshot", asset.default_snapshot.0.to_string()));
    }
    for snapshot in snapshots {
        for (id, setting) in &snapshot.overrides {
            if !parents.contains_key(id) { return Err(ProjectError::new("UnknownMixerOverrideGroup", id.0.to_string())); }
            if !valid_volume(setting.volume) { return Err(ProjectError::new("InvalidMixerOverrideVolume", format!("{}: {}", id.0, setting.volume))); }
        }
    }
    Ok(())
}
