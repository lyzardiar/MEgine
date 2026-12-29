use me_asset::project_data::{MAX_BYTES, MAX_PATH_BYTES, is_data_location};
use me_base::AssetGuid;
use me_ecs::Resource;
use me_platform::{MemoryMount, VfsError, VfsMount};
use std::{collections::{HashMap, HashSet}, path::Path, sync::Arc};

#[cfg(not(target_arch = "wasm32"))]
mod project;

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum ScriptAssetReadError {
    #[error("Script asset source is not configured")]
    Unavailable,
    #[error("Expected a registered asset GUID or an assets/Data/ path")]
    InvalidPath,
    #[error("Script asset is not registered")]
    Unregistered,
    #[error("Expected an asset of the requested type")]
    InvalidType,
    #[error("Script asset is missing")]
    Missing,
    #[error("Script asset must be a regular file without links")]
    InvalidFile,
    #[error("Script asset exceeds 1 MiB")]
    TooLarge,
    #[error("Script asset is not valid UTF-8")]
    InvalidUtf8,
    #[error("Script asset cannot be read")]
    ReadFailed,
    #[error("Script asset GUID or path appears more than once")]
    DuplicateRegistration,
}

impl ScriptAssetReadError {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Unavailable => "unavailable",
            Self::InvalidPath => "invalidPath",
            Self::Unregistered => "unregistered",
            Self::InvalidType => "invalidType",
            Self::Missing => "missing",
            Self::InvalidFile => "invalidFile",
            Self::TooLarge => "tooLarge",
            Self::InvalidUtf8 => "invalidUtf8",
            Self::ReadFailed => "readFailed",
            Self::DuplicateRegistration => "duplicateRegistration",
        }
    }
}

enum Mount {
    #[cfg(not(target_arch = "wasm32"))]
    Project(std::path::PathBuf),
    Memory(Arc<MemoryMount>),
}

#[derive(Default)]
struct Registered {
    paths: HashSet<String>,
    guids: HashMap<AssetGuid, String>,
}

/// The trusted, read-only data source for a Play session. Hosts register
/// project-relative paths alongside their existing raw asset GUIDs.
#[derive(Clone, Resource)]
pub struct ScriptAssetSources {
    source: Arc<Source>,
}

struct Source {
    mount: Mount,
    registered: Registered,
}

impl ScriptAssetSources {
    /// Snapshot registered identities before Play. The source bytes stay on disk until requested.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_project(root: &Path) -> Result<Self, String> {
        let entries = me_asset::project_data::scan(root).map_err(|error| error.to_string())?;
        Self::project(root, entries).map_err(|error| error.to_string())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn project(root: impl AsRef<Path>, entries: impl IntoIterator<Item = (AssetGuid, String)>) -> Result<Self, ScriptAssetReadError> {
        let root = std::fs::canonicalize(root).map_err(|error| project::io_error(&error))?;
        Self::new(Mount::Project(root), entries)
    }

    /// Use the verified package mount supplied by the host.
    pub fn memory(mount: Arc<MemoryMount>, entries: impl IntoIterator<Item = (AssetGuid, String)>) -> Result<Self, ScriptAssetReadError> {
        Self::new(Mount::Memory(mount), entries)
    }

    fn new(mount: Mount, entries: impl IntoIterator<Item = (AssetGuid, String)>) -> Result<Self, ScriptAssetReadError> {
        let mut registered = Registered::default();
        for (guid, path) in entries {
            if guid.is_zero() { return Err(ScriptAssetReadError::InvalidPath); }
            let path = data_path(&path)?;
            if !registered.paths.insert(path.clone()) || registered.guids.insert(guid, path).is_some() {
                return Err(ScriptAssetReadError::DuplicateRegistration);
            }
        }
        Ok(Self { source: Arc::new(Source { mount, registered }) })
    }

    pub(crate) fn read(&self, reference: &str, kind: AssetReadKind) -> Result<String, ScriptAssetReadError> {
        let path = self.resolve(reference, kind)?;
        let bytes = match &self.source.mount {
            #[cfg(not(target_arch = "wasm32"))]
            Mount::Project(root) => project::read(root, &path)?,
            Mount::Memory(mount) => {
                let bytes = mount.read_shared_bytes(&path).map_err(|error| match error {
                    VfsError::NotFound(_) => ScriptAssetReadError::Missing,
                    _ => ScriptAssetReadError::ReadFailed,
                })?;
                if bytes.len() > MAX_BYTES { return Err(ScriptAssetReadError::TooLarge); }
                bytes.to_vec()
            }
        };
        let text = String::from_utf8(bytes).map_err(|_| ScriptAssetReadError::InvalidUtf8)?;
        if let Some(text) = text.strip_prefix('\u{feff}') { return Ok(text.to_owned()); }
        Ok(text)
    }

    fn resolve(&self, reference: &str, kind: AssetReadKind) -> Result<String, ScriptAssetReadError> {
        if reference.len() > MAX_PATH_BYTES { return Err(ScriptAssetReadError::InvalidPath); }
        let path = if let Ok(guid) = reference.parse::<AssetGuid>() {
            self.source.registered.guids.get(&guid).cloned().ok_or(ScriptAssetReadError::Unregistered)?
        } else {
            let path = data_path(reference)?;
            if !self.source.registered.paths.contains(&path) { return Err(ScriptAssetReadError::Unregistered); }
            path
        };
        if extension(&path) != Some(kind) { return Err(ScriptAssetReadError::InvalidType); }
        Ok(path)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AssetReadKind { Json, Text }

fn extension(path: &str) -> Option<AssetReadKind> {
    let extension = Path::new(path).extension()?.to_str()?;
    if extension.eq_ignore_ascii_case("json") { return Some(AssetReadKind::Json); }
    if extension.eq_ignore_ascii_case("txt") { return Some(AssetReadKind::Text); }
    None
}

fn data_path(path: &str) -> Result<String, ScriptAssetReadError> {
    if !is_data_location(path) { return Err(ScriptAssetReadError::InvalidPath); }
    extension(path).ok_or(ScriptAssetReadError::InvalidType)?;
    Ok(path.to_owned())
}
