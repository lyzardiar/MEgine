//! Project and mounted-package identity resolution for static navigation assets.

use crate::{AssetMeta, ImporterKind, file};
use me_base::AssetGuid;
use me_nav::{NavMeshArchiveV1, NavMeshFormatError, decode_navmesh, decode_navmesh_with_areas};
use me_platform::{Vfs, VfsError};
use std::{collections::{BTreeMap, HashMap}, fs, io, path::{Path, PathBuf}, sync::Arc};

mod publish;
#[cfg(feature = "ron-format")]
pub use publish::{NavMeshPublishError, publish_navmesh, publish_navmesh_area_revision, publish_navmesh_revision, repair_navmesh};
pub use publish::default_navmesh_path;

pub const NAVMESH_SUFFIX: &str = ".navmesh.bin";

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NavMeshAssetError {
    #[error("missing navigation asset {0}")]
    MissingAsset(String),
    #[error("corrupt navigation asset: {0}")]
    CorruptNavMesh(String),
    #[error("unsupported navigation version {0}")]
    UnsupportedVersion(u32),
}

impl From<NavMeshFormatError> for NavMeshAssetError {
    fn from(value: NavMeshFormatError) -> Self {
        match value {
            NavMeshFormatError::CorruptNavMesh(reason) => Self::CorruptNavMesh(reason),
            NavMeshFormatError::UnsupportedVersion(version) => Self::UnsupportedVersion(version),
        }
    }
}

#[derive(Clone, Debug)]
pub struct NavMeshAssetSource {
    pub guid: AssetGuid,
    pub path: String,
    pub guid_fallback: bool,
    pub binary: Arc<[u8]>,
    pub sidecar: Arc<[u8]>,
}

impl NavMeshAssetSource {
    pub fn decode(&self) -> Result<NavMeshArchiveV1, NavMeshAssetError> {
        if self.binary.starts_with(me_nav::NAVMESH_BIN_MAGIC) { return Ok(decode_navmesh(&self.binary)?); }
        self.decode_with_areas().map(|(archive, _)| archive)
    }

    pub fn decode_with_areas(&self) -> Result<(NavMeshArchiveV1, Vec<u8>), NavMeshAssetError> {
        Ok(decode_navmesh_with_areas(&self.binary)?)
    }
}

#[derive(Clone)]
enum Storage {
    Native(PathBuf),
    Mounted(Vfs),
}

pub struct NavMeshAssetIndex {
    storage: Storage,
    sidecars: BTreeMap<String, Result<(AssetMeta, Arc<[u8]>), NavMeshAssetError>>,
    by_guid: HashMap<AssetGuid, Vec<String>>,
}

impl NavMeshAssetIndex {
    pub fn scan(project: &Path) -> io::Result<Self> {
        if file::is_link(&project.symlink_metadata()?) { return Err(io::Error::new(io::ErrorKind::InvalidInput, "linked project root")); }
        let root = project.canonicalize()?;
        let mut paths = Vec::new();
        list_sidecars(&root, &root.join("assets"), &mut paths)?;
        Ok(Self::build(Storage::Native(root), paths))
    }

    pub fn from_mounted_vfs(vfs: &Vfs) -> Result<Self, VfsError> { Ok(Self::from_vfs(vfs, vfs.list_paths()?)) }

    pub fn from_vfs(vfs: &Vfs, paths: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        Self::build(Storage::Mounted(vfs.clone()), paths.into_iter().map(|path| path.as_ref().to_owned()))
    }

    fn build(storage: Storage, paths: impl IntoIterator<Item = String>) -> Self {
        let mut index = Self { storage, sidecars: BTreeMap::new(), by_guid: HashMap::new() };
        for path in paths {
            let Some(path) = path.strip_suffix(".meta").and_then(|path| normalized_navmesh_path(path).ok()) else { continue; };
            if index.sidecars.contains_key(&path) { continue; }
            let sidecar = index.read(&format!("{path}.meta")).and_then(|bytes| Ok((parse_meta(&path, &bytes)?, bytes)));
            if let Ok((meta, _)) = &sidecar {
                index.by_guid.entry(meta.guid).or_default().push(path.clone());
            }
            index.sidecars.insert(path, sidecar);
        }
        index
    }

    /// Shared identity resolution for the editor, runtime, and cook dependency closure.
    pub fn resolve(&self, guid: Option<AssetGuid>, path: &str) -> Result<Option<NavMeshAssetSource>, NavMeshAssetError> {
        let guid = guid.filter(|guid| !guid.is_zero());
        if guid.is_none() && path.is_empty() { return Ok(None); }
        let (path, guid_fallback) = self.binding_path(guid, path)?;
        let binary = self.read(&path)?;
        let (meta, sidecar) = match self.sidecars.get(&path) {
            Some(meta) => meta.as_ref().map_err(Clone::clone)?,
            None => return Err(NavMeshAssetError::CorruptNavMesh(format!("{path}: missing sidecar"))),
        };
        if self.by_guid[&meta.guid].len() != 1 { return Err(duplicate(meta.guid)); }
        Ok(Some(NavMeshAssetSource { guid: meta.guid, path, guid_fallback, binary, sidecar: sidecar.clone() }))
    }

    fn binding_path(&self, guid: Option<AssetGuid>, path: &str) -> Result<(String, bool), NavMeshAssetError> {
        if let Some(guid) = guid && let Some(paths) = self.by_guid.get(&guid) {
            return match paths.as_slice() {
                [only] => Ok((only.clone(), false)),
                _ => Err(duplicate(guid)),
            };
        }
        if path.is_empty() { return Err(NavMeshAssetError::MissingAsset(guid.map_or_else(String::new, |guid| guid.to_string()))); }
        Ok((normalized_navmesh_path(path)?, guid.is_some()))
    }

    fn read(&self, path: &str) -> Result<Arc<[u8]>, NavMeshAssetError> {
        let corrupt = |error: &dyn std::fmt::Display| NavMeshAssetError::CorruptNavMesh(format!("{path}: {error}"));
        let missing = || NavMeshAssetError::MissingAsset(path.into());
        match &self.storage {
            Storage::Native(root) => {
                let full = checked_path(root, path).map_err(|error| corrupt(&error))?;
                let metadata = full.symlink_metadata().map_err(|error| if error.kind() == io::ErrorKind::NotFound { missing() } else { corrupt(&error) })?;
                if !metadata.is_file() { return Err(corrupt(&"expected regular file")); }
                fs::read(full).map(Into::into).map_err(|error| if error.kind() == io::ErrorKind::NotFound { missing() } else { corrupt(&error) })
            }
            Storage::Mounted(vfs) => {
                if let Some(full) = vfs.resolve_os_path(path) {
                    let root = full.ancestors().nth(Path::new(path).components().count()).ok_or_else(|| corrupt(&"invalid mount root"))?;
                    checked_path(root, path).map_err(|error| corrupt(&error))?;
                }
                vfs.read_shared_bytes(path).map_err(|error| if matches!(error, VfsError::NotFound(_)) { missing() } else { corrupt(&error) })
            }
        }
    }
}

fn duplicate(guid: AssetGuid) -> NavMeshAssetError { NavMeshAssetError::CorruptNavMesh(format!("duplicate NavMesh3D AssetGuid {guid}")) }

fn parse_meta(path: &str, bytes: &[u8]) -> Result<AssetMeta, NavMeshAssetError> {
    let meta = AssetMeta::parse_bytes(bytes).map_err(|error| NavMeshAssetError::CorruptNavMesh(format!("{path}.meta: {error}")))?;
    if meta.guid.is_zero() || meta.importer != ImporterKind::NavMesh3D || meta.schema_version != crate::meta::ASSET_META_SCHEMA_VERSION {
        return Err(NavMeshAssetError::CorruptNavMesh(format!("{path}.meta: expected NavMesh3D schema 2 and nonzero GUID")));
    }
    Ok(meta)
}

pub fn normalized_navmesh_path(path: &str) -> Result<String, NavMeshAssetError> {
    let path = path.trim().replace('\\', "/");
    if !path.starts_with("assets/") || !path.ends_with(NAVMESH_SUFFIX) || me_project::relative_path(Path::new(&path)).is_err()
        || path.split('/').any(|part| part.is_empty() || part.starts_with('.') || part.ends_with(['.', ' '])
            || part.chars().any(|c| c.is_control() || "<>:\"|?*".contains(c)) || reserved(part.split('.').next().unwrap_or_default()))
    {
        return Err(NavMeshAssetError::CorruptNavMesh(format!("unsafe navigation asset path {path:?}")));
    }
    Ok(path)
}

fn reserved(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    matches!(name.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || ["COM", "LPT"].iter().any(|prefix| name.strip_prefix(prefix).is_some_and(|port| matches!(port, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")))
}

fn checked_path(root: &Path, path: &str) -> io::Result<PathBuf> {
    let mut current = root.to_path_buf();
    for part in Path::new(path) {
        current.push(part);
        match current.symlink_metadata() {
            Ok(metadata) if file::is_link(&metadata) => return Err(io::Error::new(io::ErrorKind::InvalidInput, "linked navigation asset path")),
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(root.join(path)),
            Err(error) => return Err(error),
        }
    }
    Ok(current)
}

fn list_sidecars(root: &Path, directory: &Path, paths: &mut Vec<String>) -> io::Result<()> {
    let metadata = match directory.symlink_metadata() {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    if !metadata.is_dir() || file::is_link(&metadata) { return Ok(()); }
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            if !entry.file_name().to_string_lossy().starts_with('.') { list_sidecars(root, &path, paths)?; }
        } else if entry.file_name().to_string_lossy().ends_with(".navmesh.bin.meta") {
            paths.push(path.strip_prefix(root).expect("listed within project").to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

/// Hash the stored CPU positions and index topology once when a mesh is loaded.
pub fn mesh_geometry_blake3(positions: &[[f32; 3]], indices: &[u32]) -> [u8; 32] {
    let mut hash = blake3::Hasher::new();
    hash.update(&(positions.len() as u64).to_le_bytes());
    for position in positions {
        for value in position { hash.update(&me_nav::canon_f32_le(*value)); }
    }
    hash.update(&(indices.len() as u64).to_le_bytes());
    for index in indices { hash.update(&index.to_le_bytes()); }
    *hash.finalize().as_bytes()
}
