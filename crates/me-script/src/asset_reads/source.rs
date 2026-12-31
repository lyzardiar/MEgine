use me_asset::project_data::{MAX_BYTES, MAX_PATH_BYTES, is_data_location};
use me_asset::project_data::typed::{DataAsset, DataSchemas, is_typed_path};
use me_base::AssetGuid;
use me_ecs::Resource;
use me_platform::{FileStamp, MemoryMount, Vfs, VfsError, VfsMount};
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
    #[error("Structured script data is invalid or conflicts with an existing schema")]
    InvalidData,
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
            Self::InvalidData => "invalidData",
        }
    }
}

enum Mount {
    #[cfg(not(target_arch = "wasm32"))]
    Project(std::path::PathBuf),
    Memory(Arc<MemoryMount>),
    Packaged(PackagedDataMount),
}

enum SourceBytes {
    Owned(Vec<u8>),
    Memory(Arc<[u8]>),
}

impl SourceBytes {
    fn as_slice(&self) -> &[u8] {
        match self {
            Self::Owned(bytes) => bytes,
            Self::Memory(bytes) => bytes,
        }
    }
}

impl Mount {
    fn read(&self, path: &str) -> Result<SourceBytes, ScriptAssetReadError> {
        let bytes = match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Project(root) => SourceBytes::Owned(project::read(root, path)?),
            Self::Memory(mount) => SourceBytes::Memory(mount.read_shared_bytes(path).map_err(mount_error)?),
            Self::Packaged(mount) => {
                if mount.stamp(path).map_err(mount_error)?.len > MAX_BYTES as u64 { return Err(ScriptAssetReadError::TooLarge); }
                SourceBytes::Owned(mount.read_bytes(path).map_err(mount_error)?)
            }
        };
        if bytes.as_slice().len() > MAX_BYTES { return Err(ScriptAssetReadError::TooLarge); }
        Ok(bytes)
    }
}

fn mount_error(error: VfsError) -> ScriptAssetReadError {
    match error {
        VfsError::NotFound(_) => ScriptAssetReadError::Missing,
        _ => ScriptAssetReadError::ReadFailed,
    }
}

struct PackagedDataMount(Arc<Vfs>);

impl VfsMount for PackagedDataMount {
    fn read_bytes(&self, path: &str) -> Result<Vec<u8>, VfsError> { self.0.read_bytes(path) }
    fn read_shared_bytes(&self, path: &str) -> Result<Arc<[u8]>, VfsError> { self.0.read_shared_bytes(path) }
    fn exists(&self, path: &str) -> bool { self.0.exists(path) }
    fn stamp(&self, path: &str) -> Result<FileStamp, VfsError> { self.0.stamp(path) }
}

struct TypedSource {
    schema: String,
    bytes: SourceBytes,
}

#[derive(Default)]
struct Registered {
    paths: HashSet<String>,
    guids: HashMap<AssetGuid, String>,
    typed: HashMap<String, TypedSource>,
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
    /// Snapshot registered identities and structured data before Play.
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

    /// Register script data from the verified package file list.
    pub fn packaged(vfs: Arc<Vfs>, paths: &[String]) -> Result<Self, String> {
        let mount = PackagedDataMount(vfs);
        let entries = me_asset::project_data::mounted_entries(&mount, paths).map_err(|error| error.to_string())?;
        Self::new(Mount::Packaged(mount), entries).map_err(|error| error.to_string())
    }

    fn new(mount: Mount, entries: impl IntoIterator<Item = (AssetGuid, String)>) -> Result<Self, ScriptAssetReadError> {
        let mut registered = Registered::default();
        let mut schemas = DataSchemas::default();
        for (guid, path) in entries {
            if guid.is_zero() { return Err(ScriptAssetReadError::InvalidPath); }
            check_data_path(&path)?;
            if !registered.paths.insert(path.clone()) || registered.guids.contains_key(&guid) {
                return Err(ScriptAssetReadError::DuplicateRegistration);
            }
            if is_typed_path(&path) {
                let bytes = mount.read(&path)?;
                let asset = DataAsset::parse(bytes.as_slice()).map_err(|_| ScriptAssetReadError::InvalidData)?;
                schemas.register(&asset).map_err(|_| ScriptAssetReadError::InvalidData)?;
                registered.typed.insert(path.clone(), TypedSource { schema: asset.schema, bytes });
            }
            registered.guids.insert(guid, path);
        }
        Ok(Self { source: Arc::new(Source { mount, registered }) })
    }

    pub(crate) fn read(&self, reference: &str, kind: AssetReadKind) -> Result<String, ScriptAssetReadError> {
        let path = self.resolve(reference, kind)?;
        if let Some(typed) = self.source.registered.typed.get(path) { return read_text(typed.bytes.as_slice()); }
        match self.source.mount.read(path)? {
            SourceBytes::Owned(bytes) => {
                let text = String::from_utf8(bytes).map_err(|_| ScriptAssetReadError::InvalidUtf8)?;
                if let Some(text) = text.strip_prefix('\u{feff}') { return Ok(text.to_owned()); }
                Ok(text)
            }
            SourceBytes::Memory(bytes) => read_text(&bytes),
        }
    }

    pub fn contains_typed_guid(&self, guid: AssetGuid) -> bool {
        let registered = &self.source.registered;
        registered.guids.get(&guid).is_some_and(|path| registered.typed.contains_key(path))
    }

    /// Resolve a structured data binding to its registered path. An unassigned binding resolves to an empty path.
    pub fn resolve_data_reference(&self, guid: Option<AssetGuid>, hint: &str, expected: &str) -> Result<&str, String> {
        let guid = match guid {
            None if hint.is_empty() => return Ok(""),
            Some(guid) if !guid.is_zero() => guid,
            _ => return Err("a structured data asset requires a GUID".into()),
        };
        let registered = &self.source.registered;
        let path = registered.guids.get(&guid).ok_or_else(|| format!("asset GUID {guid} is not registered"))?;
        let typed = registered.typed.get(path).ok_or_else(|| format!("asset {path} is not structured data for schema {expected}"))?;
        if typed.schema != expected { return Err(format!("asset {path} has schema {}, expected {expected}", typed.schema)); }
        Ok(path)
    }

    fn resolve(&self, reference: &str, kind: AssetReadKind) -> Result<&str, ScriptAssetReadError> {
        if reference.len() > MAX_PATH_BYTES { return Err(ScriptAssetReadError::InvalidPath); }
        let registered = &self.source.registered;
        let path = if let Ok(guid) = reference.parse::<AssetGuid>() {
            registered.guids.get(&guid).ok_or(ScriptAssetReadError::Unregistered)?
        } else {
            check_data_path(reference)?;
            if is_typed_path(reference) { return Err(ScriptAssetReadError::InvalidPath); }
            registered.paths.get(reference).ok_or(ScriptAssetReadError::Unregistered)?
        };
        if extension(path) != Some(kind) { return Err(ScriptAssetReadError::InvalidType); }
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

fn check_data_path(path: &str) -> Result<(), ScriptAssetReadError> {
    if !is_data_location(path) { return Err(ScriptAssetReadError::InvalidPath); }
    extension(path).ok_or(ScriptAssetReadError::InvalidType)?;
    Ok(())
}

fn read_text(bytes: &[u8]) -> Result<String, ScriptAssetReadError> {
    let text = std::str::from_utf8(bytes).map_err(|_| ScriptAssetReadError::InvalidUtf8)?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(text).to_owned())
}
