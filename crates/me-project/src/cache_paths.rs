use crate::{ProjectError, Result};
use serde::{Deserialize, Serialize};
use std::{ffi::OsStr, fs::{self, Metadata}, io, path::{Path, PathBuf}};

pub const QUARANTINE_PREFIX: &str = ".hub-cache-quarantine-";
pub const CACHE_JOURNAL_FILE: &str = ".hub-cache-journal.ron";
pub const ACTIVE_LOCK_FILE: &str = ".project-active.lock";
pub const ACTIVE_SESSIONS_DIR: &str = ".active-sessions";
pub const MAX_CACHE_SCAN_DEPTH: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReparseKind {
    Symlink,
    JunctionOrMountPoint,
    OtherReparsePoint(u32),
    InvalidCacheRootKind,
    CanonicalEscape,
    DirectoryCycle,
}

#[cfg(windows)]
pub fn to_verbatim_fs_path(path: &Path) -> io::Result<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::{OsStrExt, OsStringExt}, path::{Component, Prefix}};
    let path = std::path::absolute(to_display_path(path))?;
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else { return Ok(path); };
    let mut normalized = PathBuf::from(prefix.as_os_str());
    for part in parts {
        match part {
            Component::ParentDir => { normalized.pop(); }
            Component::CurDir => {}
            _ => normalized.push(part.as_os_str()),
        }
    }
    let units: Vec<_> = normalized.as_os_str().encode_wide().collect();
    let wide: Vec<_> = match prefix.kind() {
        Prefix::Disk(_) => r"\\?\".encode_utf16().chain(units).collect(),
        Prefix::UNC(..) => r"\\?\UNC\".encode_utf16().chain(units.into_iter().skip(2)).collect(),
        _ => return Ok(normalized),
    };
    Ok(PathBuf::from(OsString::from_wide(&wide)))
}

#[cfg(not(windows))]
pub fn to_verbatim_fs_path(path: &Path) -> io::Result<PathBuf> { std::path::absolute(path) }

#[cfg(windows)]
pub fn to_display_path(path: &Path) -> PathBuf {
    use std::{ffi::OsString, os::windows::ffi::{OsStrExt, OsStringExt}, path::{Component, Prefix}};
    let Some(Component::Prefix(prefix)) = path.components().next() else { return path.to_owned(); };
    let units: Vec<_> = path.as_os_str().encode_wide().collect();
    let wide: Vec<_> = match prefix.kind() {
        Prefix::VerbatimDisk(_) => units[4..].to_vec(),
        Prefix::VerbatimUNC(..) => [b'\\' as u16; 2].into_iter().chain(units.into_iter().skip(8)).collect(),
        _ => return path.to_owned(),
    };
    PathBuf::from(OsString::from_wide(&wide))
}

#[cfg(not(windows))]
pub fn to_display_path(path: &Path) -> PathBuf { path.to_owned() }

pub fn display(path: &Path) -> String { to_display_path(path).to_string_lossy().into_owned() }

pub fn relative_display(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).components().map(|part| part.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

pub fn valid_tx_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn quarantine_id(name: &OsStr) -> Option<&str> {
    name.to_str()?.strip_prefix(QUARANTINE_PREFIX).filter(|id| valid_tx_id(id))
}

pub fn is_hub_internal_control_entry(name: &OsStr) -> bool {
    [ACTIVE_LOCK_FILE, ACTIVE_SESSIONS_DIR, CACHE_JOURNAL_FILE].iter().any(|control| same_component(name, control))
        || name.to_str().and_then(|name| name.strip_prefix(".mengine-stage-")).is_some_and(valid_tx_id)
}

pub(crate) fn same_component(name: &OsStr, expected: &str) -> bool {
    if cfg!(windows) { name.eq_ignore_ascii_case(expected) } else { name == expected }
}

pub fn is_reparse_or_symlink(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.file_type().is_symlink()
}

pub fn query_reparse_kind(path: &Path) -> ReparseKind {
    #[cfg(windows)]
    {
        use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
        use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_TAG_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FileAttributeTagInfo, GetFileInformationByHandleEx};
        let mut info = FILE_ATTRIBUTE_TAG_INFO::default();
        if let Ok(file) = fs::OpenOptions::new().access_mode(0).custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).open(path)
            && unsafe { GetFileInformationByHandleEx(file.as_raw_handle(), FileAttributeTagInfo, (&raw mut info).cast(), size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32) } != 0
        {
            return match info.ReparseTag {
                0xA000000C => ReparseKind::Symlink,
                0xA0000003 => ReparseKind::JunctionOrMountPoint,
                tag => ReparseKind::OtherReparsePoint(tag),
            };
        }
        ReparseKind::OtherReparsePoint(0)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        ReparseKind::Symlink
    }
}

pub(crate) fn metadata(path: &Path) -> io::Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub(crate) fn directory_violation(root: &Path, path: &Path, meta: &Metadata) -> io::Result<Option<ReparseKind>> {
    if is_reparse_or_symlink(meta) { return Ok(Some(query_reparse_kind(path))); }
    if !meta.is_dir() { return Ok(Some(ReparseKind::InvalidCacheRootKind)); }
    let actual = fs::canonicalize(path)?;
    if !actual.starts_with(root) { return Ok(Some(ReparseKind::CanonicalEscape)); }
    Ok(None)
}

pub(crate) fn violation(path: &Path, kind: ReparseKind) -> ProjectError {
    let code = if kind == ReparseKind::InvalidCacheRootKind { "InvalidCacheRootKind" } else { "ReparsePointBlocked" };
    ProjectError::at(code, path, format!("{kind:?}"))
}

pub fn verify_cache_ancestors(root: &Path) -> Result<()> {
    for path in [root.join("Library"), root.join("Library/Cache")] {
        if let Some(meta) = metadata(&path).map_err(|err| ProjectError::at("CacheIoFailed", &path, err))?
            && let Some(kind) = directory_violation(root, &path, &meta).map_err(|err| ProjectError::at("CacheIoFailed", &path, err))?
        {
            return Err(violation(&path, kind));
        }
    }
    Ok(())
}

pub(crate) fn entries(path: &Path) -> io::Result<Vec<PathBuf>> {
    let mut paths = fs::read_dir(path)?.map(|entry| entry.map(|entry| entry.path())).collect::<io::Result<Vec<_>>>()?;
    paths.sort_unstable_by(|a, b| a.file_name().cmp(&b.file_name()));
    Ok(paths)
}
