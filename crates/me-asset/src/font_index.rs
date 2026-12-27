//! Shared read-only font identity resolution for loose and packaged assets.

use crate::{AssetError, AssetMeta, FontImportError, FontImportSettings, FontSummary, is_font_asset};
use me_base::{AssetGuid, FontAssetRef, FontFaceKey};
use me_platform::{Vfs, VfsError};
use me_project::{PROJECT_FONT_SETTINGS_REL_PATH, ProjectError, ProjectFontSettings};
use std::{collections::BTreeMap, io::ErrorKind, path::Path, sync::Arc};

mod disk;
pub use disk::{FontAssetFile, FontAssetFiles};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, thiserror::Error)]
pub enum FontAssetIssue {
    #[error("font file missing")]
    FileMissing,
    #[error("font sidecar missing")]
    SidecarMissing,
    #[error("font sidecar invalid")]
    SidecarInvalid,
    #[error("font path has GUID {actual}, expected {expected}")]
    GuidConflict { expected: AssetGuid, actual: AssetGuid },
    #[error("font GUID is shared by multiple files")]
    DuplicateGuid,
    #[error("font bytes are invalid or exceed the size limit")]
    CorruptFontBinary,
    #[error("selected font face does not exist")]
    FaceIndexOutOfBounds,
    #[error("unsupported font format")]
    UnsupportedFontFormat,
    #[error("expected a regular project-relative font path")]
    InvalidPath,
    #[error("all user font slots are unavailable")]
    AllChainExhausted,
}

impl FontAssetIssue {
    pub fn code(self) -> &'static str {
        match self {
            Self::FileMissing => "FileMissing",
            Self::SidecarMissing => "SidecarMissing",
            Self::SidecarInvalid => "SidecarInvalid",
            Self::GuidConflict { .. } => "GuidConflict",
            Self::DuplicateGuid => "DuplicateGuid",
            Self::CorruptFontBinary => "CorruptFontBinary",
            Self::FaceIndexOutOfBounds => "FaceIndexOutOfBounds",
            Self::UnsupportedFontFormat => "UnsupportedFontFormat",
            Self::InvalidPath => "InvalidPath",
            Self::AllChainExhausted => "AllChainExhausted",
        }
    }
}

#[derive(Clone, Debug)]
pub struct FontAssetSource {
    /// Normalized project-relative path, also used as the packaged VFS key.
    pub path: String,
    pub key: FontFaceKey,
    pub settings: FontImportSettings,
    pub summary: FontSummary,
    pub bytes: Arc<[u8]>,
    pub content_hash: [u8; 32],
}

impl FontAssetSource {
    pub fn reference(&self) -> FontAssetRef { FontAssetRef { guid: Some(self.key.guid), path: self.path.clone() } }
}

#[derive(Clone)]
struct Entry {
    guid: Option<AssetGuid>,
    source: Result<FontAssetSource, FontAssetIssue>,
}

#[derive(Clone, Default)]
pub struct FontAssetIndex {
    by_path: BTreeMap<String, Entry>,
    by_guid: BTreeMap<AssetGuid, Vec<String>>,
}

impl FontAssetIndex {
    pub fn scan(project: &Path) -> Result<Self, AssetError> {
        let mut index = Self::default();
        for file in FontAssetFiles::default().discover(project)? { index.read_disk_file(&file); }
        Ok(index)
    }

    /// Refresh one discovered path and return its read issue, before GUID ambiguity is applied.
    pub fn read_disk_file(&mut self, file: &FontAssetFile) -> Option<FontAssetIssue> {
        let sidecar = crate::font::read_sidecar(file.path(), file.relative()).map_err(|error| match error {
            FontImportError::Io(error) if error.kind() == ErrorKind::NotFound => FontAssetIssue::SidecarMissing,
            _ => FontAssetIssue::SidecarInvalid,
        });
        self.insert(file.relative().to_owned(), sidecar, || crate::font::read_font_bytes(file.path()).map(Arc::from).map_err(binary_issue));
        self.by_path[file.relative()].source.as_ref().err().copied()
    }

    pub fn remove_path(&mut self, path: &str) {
        let Some(guid) = self.by_path.remove(path).and_then(|entry| entry.guid) else { return; };
        let paths = self.by_guid.get_mut(&guid).expect("indexed font GUID");
        paths.retain(|candidate| candidate != path);
        if paths.is_empty() { self.by_guid.remove(&guid); }
    }

    /// Include raw entry GUIDs so changes among ambiguous copies invalidate the snapshot.
    pub fn content_hash(&self) -> [u8; 32] {
        let mut hash = blake3::Hasher::new();
        for (path, entry) in &self.by_path {
            hash.update(&(path.len() as u64).to_le_bytes());
            hash.update(path.as_bytes());
            hash.update(entry.guid.unwrap_or_default().as_bytes());
            match &entry.source {
                Ok(font) => {
                    hash.update(&[1]);
                    hash.update(&font.key.face_index.to_le_bytes());
                    hash.update(&font.content_hash);
                }
                Err(issue) => {
                    let code = issue.code().as_bytes();
                    hash.update(&[0, code.len() as u8]);
                    hash.update(code);
                }
            }
        }
        *hash.finalize().as_bytes()
    }

    /// Discover fonts in a mounted payload. An explicit manifest list can still be used
    /// with `from_vfs` to retain diagnostic entries for missing files.
    pub fn from_mounted_vfs(vfs: &Vfs) -> Result<Self, AssetError> {
        Self::from_vfs(vfs, vfs.list_paths()?)
    }

    /// Index the font entries from an explicit payload file list. VFS mounts are read-only here.
    pub fn from_vfs(vfs: &Vfs, files: impl IntoIterator<Item = impl AsRef<str>>) -> Result<Self, AssetError> {
        let mut index = Self::default();
        for file in files {
            let relative = file.as_ref();
            if !is_font_asset(Path::new(relative)) { continue; }
            let relative = normalized(relative).map_err(|_| FontImportError::InvalidPath(relative.into()))?;
            if index.by_path.contains_key(&relative) { continue; }
            if matches!(vfs.stamp(&relative), Err(VfsError::NotFound(_))) {
                index.by_path.insert(relative, Entry { guid: None, source: Err(FontAssetIssue::FileMissing) });
                continue;
            }
            let sidecar = format!("{relative}.meta");
            let meta = bounded_vfs(vfs, &sidecar, crate::font::MAX_FONT_SIDECAR_BYTES).map_err(|error| match error {
                VfsError::NotFound(_) => FontAssetIssue::SidecarMissing,
                _ => FontAssetIssue::SidecarInvalid,
            }).and_then(|bytes| {
                let text = std::str::from_utf8(&bytes).map_err(|_| FontAssetIssue::SidecarInvalid)?;
                crate::font::decode_sidecar(text, &relative).map_err(|_| FontAssetIssue::SidecarInvalid)
            });
            index.insert(relative.clone(), meta, || {
                bounded_vfs(vfs, &relative, crate::MAX_FONT_ASSET_BYTES).map_err(|error| match error {
                    VfsError::NotFound(_) => FontAssetIssue::FileMissing,
                    _ => FontAssetIssue::CorruptFontBinary,
                })
            });
        }
        Ok(index)
    }

    /// GUID identity wins over stale hints. An unmatched GUID may report a conflict but never adopts a path's GUID.
    pub fn resolve(&self, reference: &FontAssetRef) -> Result<&FontAssetSource, FontAssetIssue> {
        let expected = reference.guid.filter(|guid| !guid.is_zero());
        if let Some(guid) = expected && let Some(paths) = self.by_guid.get(&guid) {
            let [path] = paths.as_slice() else { return Err(FontAssetIssue::DuplicateGuid); };
            return self.by_path[path].source.as_ref().map_err(|issue| *issue);
        }
        if reference.path.is_empty() { return Err(FontAssetIssue::FileMissing); }
        let path = normalized(&reference.path)?;
        if !is_font_asset(Path::new(&path)) { return Err(FontAssetIssue::UnsupportedFontFormat); }
        let entry = self.by_path.get(&path).ok_or(FontAssetIssue::FileMissing)?;
        if let (Some(expected), Some(actual)) = (expected, entry.guid) && actual != expected {
            return Err(FontAssetIssue::GuidConflict { expected, actual });
        }
        if entry.guid.is_some_and(|guid| self.by_guid[&guid].len() != 1) { return Err(FontAssetIssue::DuplicateGuid); }
        entry.source.as_ref().map_err(|issue| *issue)
    }

    /// Sources available to asset pickers, in stable path order.
    pub fn sources(&self) -> impl Iterator<Item = &FontAssetSource> {
        self.by_path.values().filter_map(|entry| entry.source.as_ref().ok()).filter(|source| self.by_guid[&source.key.guid].len() == 1)
    }

    fn insert(&mut self, path: String, meta: Result<AssetMeta, FontAssetIssue>, bytes: impl FnOnce() -> Result<Arc<[u8]>, FontAssetIssue>) {
        self.remove_path(&path);
        let guid = meta.as_ref().ok().map(|meta| meta.guid);
        if let Some(guid) = guid { self.by_guid.entry(guid).or_default().push(path.clone()); }
        let source = meta.and_then(|meta| {
            let bytes = bytes()?;
            let summary = FontSummary::from_bytes(Path::new(&path), &bytes, meta.font).map_err(binary_issue)?;
            let key = FontFaceKey { guid: meta.guid, face_index: meta.font.face_index };
            let content_hash = *blake3::hash(&bytes).as_bytes();
            Ok(FontAssetSource { path: path.clone(), key, settings: meta.font, summary, bytes, content_hash })
        });
        self.by_path.insert(path, Entry { guid, source });
    }
}

fn normalized(path: &str) -> Result<String, FontAssetIssue> {
    me_project::relative_path(Path::new(path)).map(|path| path.to_string_lossy().replace('\\', "/")).map_err(|_| FontAssetIssue::InvalidPath)
}

fn binary_issue(error: FontImportError) -> FontAssetIssue {
    match error {
        FontImportError::FaceIndexOutOfBounds { .. } => FontAssetIssue::FaceIndexOutOfBounds,
        FontImportError::UnsupportedFontFormat => FontAssetIssue::UnsupportedFontFormat,
        FontImportError::InvalidPath(_) => FontAssetIssue::InvalidPath,
        FontImportError::Io(error) if error.kind() == ErrorKind::NotFound => FontAssetIssue::FileMissing,
        _ => FontAssetIssue::CorruptFontBinary,
    }
}

pub fn load_project_font_settings_from_vfs(vfs: &Vfs) -> me_project::Result<ProjectFontSettings> {
    match vfs.read_shared_bytes(PROJECT_FONT_SETTINGS_REL_PATH) {
        Ok(bytes) => ProjectFontSettings::from_ron_bytes(&bytes),
        Err(VfsError::NotFound(_)) => Ok(ProjectFontSettings::legacy_default()),
        Err(error) => Err(ProjectError::at("ReadFontSettingsFailed", Path::new(PROJECT_FONT_SETTINGS_REL_PATH), error)),
    }
}

fn bounded_vfs(vfs: &Vfs, path: &str, max: usize) -> Result<Arc<[u8]>, VfsError> {
    let too_large = || VfsError::Io(std::io::Error::new(ErrorKind::InvalidData, "font asset exceeds its size limit"));
    if vfs.stamp(path)?.len > max as u64 { return Err(too_large()); }
    let bytes = vfs.read_shared_bytes(path)?;
    if bytes.len() > max { return Err(too_large()); }
    Ok(bytes)
}
