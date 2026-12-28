//! Metadata-only render texture discovery and stable identity resolution.

use crate::{AssetMeta, ImporterKind, SpriteFilterMode, meta::ASSET_META_SCHEMA_VERSION};
use me_base::AssetGuid;
use me_platform::Vfs;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::{Path, PathBuf}, sync::Arc};

#[path = "render_texture/io.rs"]
mod metadata_io;
use metadata_io::{check_native_path, check_vfs_path, read_native, read_vfs};

pub const RENDER_TEXTURE_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_RENDER_TEXTURE_DIM: u32 = 256;
pub const MIN_RENDER_TEXTURE_DIM: u32 = 1;
pub const MAX_RENDER_TEXTURE_DIM: u32 = 4096;
pub const RECOMMENDED_RENDER_TEXTURE_DIM: u32 = 2048;
pub const MAX_RENDER_TEXTURE_NAME_LEN: usize = 128;
pub const RENDER_TEXTURE_SUFFIX: &str = ".rendertexture.ron";
const MAX_METADATA_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderTextureAsset {
    pub schema_version: u32,
    pub name: String,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub filter_mode: SpriteFilterMode,
    #[serde(default = "default_true")]
    pub has_depth: bool,
}

const fn default_true() -> bool { true }

impl Default for RenderTextureAsset {
    fn default() -> Self {
        Self { schema_version: RENDER_TEXTURE_SCHEMA_VERSION, name: "Render Texture".into(),
            width: DEFAULT_RENDER_TEXTURE_DIM, height: DEFAULT_RENDER_TEXTURE_DIM, filter_mode: SpriteFilterMode::Linear, has_depth: true }
    }
}

impl RenderTextureAsset {
    pub fn encode_bin(&self) -> Result<Vec<u8>, RenderTextureError> {
        self.validate()?;
        let payload = rkyv::to_bytes::<rkyv::rancor::Error>(self)
            .map_err(|err| RenderTextureError::InvalidRenderTexture(err.to_string()))?;
        let mut out = Vec::with_capacity(me_base::MEBIN_MAGIC.len() + payload.len());
        out.extend_from_slice(me_base::MEBIN_MAGIC);
        out.extend_from_slice(&payload);
        Ok(out)
    }

    pub fn parse_bytes(bytes: &[u8]) -> Result<Self, RenderTextureError> {
        if let Some(payload) = bytes.strip_prefix(me_base::MEBIN_MAGIC) {
            let mut aligned = rkyv::util::AlignedVec::<16>::new();
            let payload = if payload.as_ptr().align_offset(16) == 0 {
                payload
            } else {
                aligned.extend_from_slice(payload);
                aligned.as_slice()
            };
            return rkyv::from_bytes::<Self, rkyv::rancor::Error>(payload)
                .map_err(|err| RenderTextureError::InvalidRenderTexture(err.to_string()));
        }
        #[cfg(feature = "ron-format")]
        {
            return ron::de::from_bytes(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))
                .map_err(|err| RenderTextureError::InvalidRenderTexture(err.to_string()));
        }
        #[cfg(not(feature = "ron-format"))]
        {
            Err(RenderTextureError::InvalidRenderTexture("RON format support is disabled; expected MEBIN01 binary render texture".into()))
        }
    }

    pub fn validate(&self) -> Result<(), RenderTextureError> {
        if self.schema_version != RENDER_TEXTURE_SCHEMA_VERSION {
            return Err(RenderTextureError::UnsupportedRenderTextureVersion(self.schema_version));
        }
        let name = self.name.trim();
        if name.is_empty() || name.len() > MAX_RENDER_TEXTURE_NAME_LEN || self.name.chars().any(char::is_control) {
            return Err(RenderTextureError::InvalidRenderTextureName(self.name.clone()));
        }
        if ![self.width, self.height].into_iter().all(|side| (MIN_RENDER_TEXTURE_DIM..=MAX_RENDER_TEXTURE_DIM).contains(&side)) {
            return Err(RenderTextureError::InvalidRenderTextureSize { width: self.width, height: self.height });
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(default)]
pub struct RenderTextureRef {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guid: Option<AssetGuid>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub path: String,
}

impl RenderTextureRef {
    pub fn is_unbound(&self) -> bool {
        self.guid.is_none_or(|guid| guid.is_zero()) && self.path.trim().is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RenderTextureError {
    #[error("OutOfBoundsRenderTexturePath: {0}")]
    OutOfBoundsRenderTexturePath(String),
    #[error("DuplicateGuid: {0}")]
    DuplicateGuid(AssetGuid),
    #[error("IdentityConflict: expected {expected}, found {actual}")]
    IdentityConflict { expected: AssetGuid, actual: AssetGuid },
    #[error("MissingRenderTexture: {0}")]
    MissingRenderTexture(String),
    #[error("InvalidRenderTexture: {0}")]
    InvalidRenderTexture(String),
    #[error("InvalidRenderTextureSidecar: {0}")]
    InvalidRenderTextureSidecar(String),
    #[error("DuplicateRenderTextureName: {0}")]
    DuplicateRenderTextureName(String),
    #[error("InvalidRenderTextureName: {0:?}")]
    InvalidRenderTextureName(String),
    #[error("UnsupportedRenderTextureVersion: {0}")]
    UnsupportedRenderTextureVersion(u32),
    #[error("InvalidRenderTextureSize: {width}x{height}")]
    InvalidRenderTextureSize { width: u32, height: u32 },
}

#[derive(Clone, Debug)]
pub struct RenderTextureAssetSource {
    pub guid: AssetGuid,
    pub path: String,
    pub descriptor: RenderTextureAsset,
    pub descriptor_bytes: Arc<[u8]>,
    pub sidecar_bytes: Arc<[u8]>,
}

impl RenderTextureAssetSource {
    pub fn reference(&self) -> RenderTextureRef {
        RenderTextureRef { guid: Some(self.guid), path: self.path.clone() }
    }
}

type Bytes = Result<Arc<[u8]>, RenderTextureError>;

struct Entry {
    guid: Option<AssetGuid>,
    source: Result<RenderTextureAssetSource, RenderTextureError>,
}

#[derive(Default)]
pub struct RenderTextureAssetIndex {
    root: Option<PathBuf>,
    vfs: Option<Vfs>,
    by_path: BTreeMap<String, Entry>,
    by_guid: BTreeMap<AssetGuid, Vec<String>>,
    by_name: BTreeMap<String, Vec<String>>,
}

impl RenderTextureAssetIndex {
    pub fn scan(project: &Path) -> Result<Self, crate::AssetError> {
        Ok(Self::scan_except(project, None, &|| false)?)
    }

    /// Render textures may also live outside the mounted assets directory.
    pub(crate) fn scan_except(project: &Path, skip: Option<&Path>, cancelled: &impl Fn() -> bool) -> io::Result<Self> {
        let root = project.canonicalize()?;
        let mut index = Self { root: Some(root.clone()), ..Self::default() };
        let mut pending = vec![root.clone()];
        while let Some(directory) = pending.pop() {
            if cancelled() { return Err(io::ErrorKind::Interrupted.into()); }
            if skip == Some(directory.as_path()) { continue; }
            let relative = directory.strip_prefix(&root).expect("directory in project");
            if !relative.as_os_str().is_empty() && check_native_path(&root, relative).is_err() { continue; }
            for entry in fs::read_dir(directory)? {
                if cancelled() { return Err(io::ErrorKind::Interrupted.into()); }
                let entry = entry?;
                let path = entry.path();
                if entry.file_type()?.is_dir() && me_project::asset_entry_visible(&entry) { pending.push(path); }
                else { index.observe(&path); }
            }
        }
        Ok(index)
    }

    pub(crate) fn observe(&mut self, path: &Path) {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else { return };
        if !name.strip_suffix(".meta").unwrap_or(name).ends_with(RENDER_TEXTURE_SUFFIX) { return; }
        let Some(root) = self.root.as_deref() else { return };
        let Ok(relative) = path.strip_prefix(root) else { return };
        let relative = relative.to_string_lossy().replace('\\', "/");
        let Some(descriptor) = candidate(&relative) else { return };
        if self.by_path.contains_key(descriptor) { return; }
        let sidecar = format!("{descriptor}.meta");
        self.insert(descriptor, read_native(root, descriptor), read_native(root, &sidecar));
    }

    pub fn from_mounted_vfs(vfs: &Vfs) -> Result<Self, crate::AssetError> {
        Self::from_vfs(vfs, vfs.list_paths()?)
    }

    pub fn from_vfs(vfs: &Vfs, files: impl IntoIterator<Item = impl AsRef<str>>) -> Result<Self, crate::AssetError> {
        let mut index = Self { vfs: Some(vfs.clone()), ..Self::default() };
        for file in files {
            let Some(path) = candidate(file.as_ref()) else { continue };
            if index.by_path.contains_key(path) { continue; }
            index.insert(path, read_vfs(vfs, path), read_vfs(vfs, &format!("{path}.meta")));
        }
        Ok(index)
    }

    fn insert(&mut self, path: &str, descriptor: Bytes, sidecar: Bytes) {
        let meta = sidecar.as_ref().ok().and_then(|bytes| AssetMeta::parse_bytes(bytes).ok());
        let guid = meta.as_ref().map(|meta| meta.guid).filter(|guid| !guid.is_zero());
        if let Some(guid) = guid { self.by_guid.entry(guid).or_default().push(path.into()); }
        let source = (|| {
            let descriptor_bytes = descriptor?;
            let sidecar_bytes = sidecar.map_err(|err| match err {
                RenderTextureError::OutOfBoundsRenderTexturePath(_) => err,
                _ => RenderTextureError::InvalidRenderTextureSidecar(format!("{path}.meta: {err}")),
            })?;
            let guid = match (guid, meta) {
                (Some(guid), Some(meta)) if meta.importer == ImporterKind::RenderTexture && meta.schema_version == ASSET_META_SCHEMA_VERSION => guid,
                _ => return Err(RenderTextureError::InvalidRenderTextureSidecar(format!("{path}.meta"))),
            };
            let mut descriptor = RenderTextureAsset::parse_bytes(&descriptor_bytes).map_err(|error| RenderTextureError::InvalidRenderTexture(format!("{path}: {error}")))?;
            descriptor.validate()?;
            descriptor.name = descriptor.name.trim().into();
            self.by_name.entry(descriptor.name.clone()).or_default().push(path.into());
            Ok(RenderTextureAssetSource { guid, path: path.into(), descriptor, descriptor_bytes, sidecar_bytes })
        })();
        self.by_path.insert(path.into(), Entry { guid, source });
    }

    pub fn resolve_ref(&self, reference: &RenderTextureRef) -> Result<Option<&RenderTextureAssetSource>, RenderTextureError> {
        self.resolve(reference.guid, &reference.path)
    }

    pub fn resolve(&self, guid: Option<AssetGuid>, path: &str) -> Result<Option<&RenderTextureAssetSource>, RenderTextureError> {
        let guid = guid.filter(|guid| !guid.is_zero());
        let hint = if path.trim().is_empty() { None } else {
            let path = normalized_path(path)?;
            if let Some(root) = &self.root {
                check_native_path(root, Path::new(&path))?;
                if root.join(&path).is_dir() { return Err(RenderTextureError::OutOfBoundsRenderTexturePath(path)); }
            }
            if let Some(vfs) = &self.vfs { check_vfs_path(vfs, &path)?; }
            Some(path)
        };
        if let Some(guid) = guid && let Some(paths) = self.by_guid.get(&guid) {
            let [path] = paths.as_slice() else { return Err(RenderTextureError::DuplicateGuid(guid)); };
            return self.checked_source(&self.by_path[path]).map(Some);
        }
        match hint {
            Some(path) => {
                let entry = self.by_path.get(&path).ok_or_else(|| RenderTextureError::MissingRenderTexture(path.clone()))?;
                if let (Some(expected), Some(actual)) = (guid, entry.guid) && actual != expected {
                    return Err(RenderTextureError::IdentityConflict { expected, actual });
                }
                self.checked_source(entry).map(Some)
            }
            None if guid.is_none() => Ok(None),
            None => Err(RenderTextureError::MissingRenderTexture(guid.expect("bound GUID").to_string())),
        }
    }

    pub fn resolve_identifier(&self, identifier: &str) -> Result<&RenderTextureAssetSource, RenderTextureError> {
        let identifier = identifier.trim();
        let source = if let Ok(guid) = identifier.parse::<AssetGuid>() && !guid.is_zero() {
            self.resolve(Some(guid), "")?
        } else if identifier.starts_with("assets/") || identifier.starts_with("assets\\") || identifier.ends_with(RENDER_TEXTURE_SUFFIX) {
            self.resolve(None, identifier)?
        } else if let Some(paths) = self.by_name.get(identifier) {
            let [path] = paths.as_slice() else { return Err(RenderTextureError::DuplicateRenderTextureName(identifier.into())); };
            Some(self.checked_source(&self.by_path[path])?)
        } else {
            None
        };
        source.ok_or_else(|| RenderTextureError::MissingRenderTexture(identifier.into()))
    }

    /// Name identity also includes structurally valid descriptors with conflicting GUIDs.
    pub fn name_in_use(&self, name: &str, except_path: Option<&str>) -> bool {
        self.by_name.get(name).is_some_and(|paths| paths.iter().any(|path| Some(path.as_str()) != except_path))
    }

    pub fn validate_all(&self) -> impl Iterator<Item = (&str, RenderTextureError)> {
        self.by_path.iter().filter_map(|(path, entry)| self.checked_source(entry).err().map(|error| (path.as_str(), error)))
    }

    pub fn sources(&self) -> impl Iterator<Item = &RenderTextureAssetSource> {
        self.by_path.values().filter_map(|entry| self.checked_source(entry).ok())
    }

    fn checked_source<'a>(&'a self, entry: &'a Entry) -> Result<&'a RenderTextureAssetSource, RenderTextureError> {
        if let Some(guid) = entry.guid && self.by_guid[&guid].len() > 1 { return Err(RenderTextureError::DuplicateGuid(guid)); }
        let source = entry.source.as_ref().map_err(Clone::clone)?;
        if self.by_name[&source.descriptor.name].len() > 1 {
            return Err(RenderTextureError::DuplicateRenderTextureName(source.descriptor.name.clone()));
        }
        Ok(source)
    }
}

fn candidate(path: &str) -> Option<&str> {
    let path = path.strip_suffix(".meta").unwrap_or(path);
    (normalized_path(path).ok().as_deref() == Some(path)).then_some(path)
}

pub fn normalized_path(path: &str) -> Result<String, RenderTextureError> {
    let path = path.trim().replace('\\', "/");
    let error = || RenderTextureError::OutOfBoundsRenderTexturePath(path.clone());
    if !path.ends_with(RENDER_TEXTURE_SUFFIX) || path.split('/').any(|segment| segment.is_empty() || segment.starts_with('.') || segment.chars().any(char::is_control)) {
        return Err(error());
    }
    me_project::relative_path(Path::new(&path)).map_err(|_| error())?;
    Ok(path)
}

#[cfg(all(test, feature = "ron-format"))]
#[path = "render_texture_tests.rs"]
mod tests;
