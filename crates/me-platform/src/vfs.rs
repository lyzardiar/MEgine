//! Priority-layered overlay Virtual Filesystem (VFS) with strict path-traversal protection.

use me_base::FxHashMap;
use me_base::time::{SystemTime, UNIX_EPOCH};
use parking_lot::RwLock;
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

#[cfg(not(target_arch = "wasm32"))]
mod os;
#[cfg(not(target_arch = "wasm32"))]
pub use os::OsDirectoryMount;
pub use crate::vfs_pak::{MEPAK_MAGIC, PakArchiveMount, PakError, write_pak_bytes, write_pak_file};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FileStamp {
    pub modified_ns: u128,
    pub len: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum VfsError {
    #[error("path escapes virtual root: `{0}`")]
    InvalidPath(String),
    #[error("virtual file not found: `{0}`")]
    NotFound(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

pub trait VfsMount: Send + Sync {
    fn read_bytes(&self, rel_path: &str) -> Result<Vec<u8>, VfsError>;
    fn read_shared_bytes(&self, rel_path: &str) -> Result<Arc<[u8]>, VfsError> { self.read_bytes(rel_path).map(Arc::from) }
    /// Variant of [`Self::read_bytes`] when `norm` was already validated by [`normalize_virtual_path_cow`].
    fn read_bytes_normalized(&self, norm: &str) -> Result<Vec<u8>, VfsError> {
        self.read_bytes(norm)
    }
    /// Variant of [`Self::read_shared_bytes`] when `norm` was already validated by [`normalize_virtual_path_cow`].
    fn read_shared_bytes_normalized(&self, norm: &str) -> Result<Arc<[u8]>, VfsError> {
        self.read_shared_bytes(norm)
    }
    fn open_reader(&self, rel_path: &str) -> Result<Box<dyn std::io::Read + '_>, VfsError> {
        Ok(Box::new(std::io::Cursor::new(self.read_shared_bytes(rel_path)?)))
    }
    fn exists(&self, rel_path: &str) -> bool;
    /// Variant of [`Self::exists`] when `norm` was already validated by [`normalize_virtual_path_cow`].
    fn exists_normalized(&self, norm: &str) -> bool {
        self.exists(norm)
    }
    fn stamp(&self, rel_path: &str) -> Result<FileStamp, VfsError>;
    /// Variant of [`Self::stamp`] when `norm` was already validated by [`normalize_virtual_path_cow`].
    fn stamp_normalized(&self, norm: &str) -> Result<FileStamp, VfsError> {
        self.stamp(norm)
    }
    /// Mounts with a discoverable file set return normalized project-relative keys.
    fn list_paths(&self) -> Result<Vec<String>, VfsError> { Ok(Vec::new()) }
    fn resolve_os_path(&self, _rel_path: &str) -> Option<PathBuf> {
        None
    }
    /// Variant of [`Self::resolve_os_path`] when `norm` was already validated by [`normalize_virtual_path_cow`].
    fn resolve_os_path_normalized(&self, norm: &str) -> Option<PathBuf> {
        self.resolve_os_path(norm)
    }
}

/// Normalize a virtual path (`Assets/foo/bar.png`) without allocating when already canonical.
pub fn normalize_virtual_path_cow<'a>(path: &'a str) -> Result<Cow<'a, str>, VfsError> {
    let bytes = path.as_bytes();
    if bytes.is_empty() || bytes[0] == b'/' || bytes[bytes.len() - 1] == b'/' {
        return normalize_virtual_path_owned(path).map(Cow::Owned);
    }
    let mut seg_start = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'\\' | b':' | b'\0' => return normalize_virtual_path_owned(path).map(Cow::Owned),
            b'/' => {
                let seg = &bytes[seg_start..i];
                if seg.is_empty() || seg == b"." || seg == b".." {
                    return normalize_virtual_path_owned(path).map(Cow::Owned);
                }
                seg_start = i + 1;
            }
            _ => {}
        }
    }
    let last = &bytes[seg_start..];
    if last.is_empty() || last == b"." || last == b".." {
        return normalize_virtual_path_owned(path).map(Cow::Owned);
    }
    Ok(Cow::Borrowed(path))
}

/// Normalize a virtual path (`Assets/foo/bar.png`) and reject any `..` or root traversal.
pub fn normalize_virtual_path(path: &str) -> Result<String, VfsError> {
    normalize_virtual_path_cow(path).map(Cow::into_owned)
}

fn normalize_virtual_path_owned(path: &str) -> Result<String, VfsError> {
    let cleaned = path.replace('\\', "/");
    if cleaned.starts_with('/') || cleaned.contains([':', '\0']) { return Err(VfsError::InvalidPath(path.to_owned())); }
    let mut parts = Vec::new();
    for part in cleaned.split('/') {
        match part {
            "" | "." => {}
            ".." => return Err(VfsError::InvalidPath(path.to_owned())),
            _ => parts.push(part),
        }
    }
    if parts.is_empty() {
        return Err(VfsError::InvalidPath(path.to_owned()));
    }
    Ok(parts.join("/"))
}

#[cfg(unix)]
pub(crate) fn unix_o_nofollow() -> Option<i32> {
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd", target_os = "openbsd", target_os = "netbsd", target_os = "dragonfly"))]
    { return Some(0x0100); }
    #[cfg(all(any(target_os = "linux", target_os = "android"), any(target_arch = "aarch64", target_arch = "arm")))]
    { return Some(0x8000); }
    #[cfg(all(any(target_os = "linux", target_os = "android"), not(any(target_arch = "aarch64", target_arch = "arm"))))]
    { return Some(0x20000); }
    #[allow(unreachable_code)]
    None
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn is_link(meta: &std::fs::Metadata) -> bool {
    me_base::fs_safe::is_reparse_or_symlink(meta)
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn is_link(meta: &std::fs::Metadata) -> bool {
    meta.is_symlink()
}

/// In-memory mount for embedded files and verified browser payloads.
#[derive(Default)]
pub struct MemoryMount {
    files: RwLock<FxHashMap<String, (Arc<[u8]>, FileStamp)>>,
}

impl MemoryMount {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&self, rel_path: &str, bytes: Vec<u8>) -> Result<(), VfsError> {
        self.insert_bytes(rel_path, bytes)
    }

    /// Mounts already shared bytes without copying the payload.
    pub fn insert_shared(&self, rel_path: &str, bytes: Arc<[u8]>) -> Result<(), VfsError> {
        self.insert_bytes(rel_path, bytes)
    }

    fn insert_bytes(&self, rel_path: &str, bytes: impl Into<Arc<[u8]>> + AsRef<[u8]>) -> Result<(), VfsError> {
        let norm = normalize_virtual_path(rel_path)?;
        let now_ns = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let mut files = self.files.write();
        let modified_ns = files.get(&norm).map_or(now_ns, |(_, old)| now_ns.max(old.modified_ns.saturating_add(1)));
        let stamp = FileStamp { modified_ns, len: bytes.as_ref().len() as u64 };
        files.insert(norm, (bytes.into(), stamp));
        Ok(())
    }
}

impl VfsMount for MemoryMount {
    fn read_bytes(&self, rel_path: &str) -> Result<Vec<u8>, VfsError> {
        let norm = normalize_virtual_path_cow(rel_path)?;
        self.read_bytes_normalized(&norm)
    }

    fn read_bytes_normalized(&self, norm: &str) -> Result<Vec<u8>, VfsError> {
        self.read_shared_bytes_normalized(norm).map(|bytes| bytes.to_vec())
    }

    fn read_shared_bytes(&self, rel_path: &str) -> Result<Arc<[u8]>, VfsError> {
        let norm = normalize_virtual_path_cow(rel_path)?;
        self.read_shared_bytes_normalized(&norm)
    }

    fn read_shared_bytes_normalized(&self, norm: &str) -> Result<Arc<[u8]>, VfsError> {
        self.files
            .read()
            .get(norm)
            .map(|(b, _)| b.clone())
            .ok_or_else(|| VfsError::NotFound(norm.to_owned()))
    }

    fn exists(&self, rel_path: &str) -> bool {
        normalize_virtual_path_cow(rel_path)
            .ok()
            .is_some_and(|n| self.exists_normalized(&n))
    }

    fn exists_normalized(&self, norm: &str) -> bool {
        self.files.read().contains_key(norm)
    }

    fn stamp(&self, rel_path: &str) -> Result<FileStamp, VfsError> {
        let norm = normalize_virtual_path_cow(rel_path)?;
        self.stamp_normalized(&norm)
    }

    fn stamp_normalized(&self, norm: &str) -> Result<FileStamp, VfsError> {
        self.files
            .read()
            .get(norm)
            .map(|(_, s)| *s)
            .ok_or_else(|| VfsError::NotFound(norm.to_owned()))
    }

    fn list_paths(&self) -> Result<Vec<String>, VfsError> {
        let mut paths: Vec<_> = self.files.read().keys().cloned().collect();
        paths.sort_unstable();
        Ok(paths)
    }
}

#[derive(Clone)]
struct VfsMountEntry {
    id: Option<String>,
    priority: i32,
    mount: Arc<dyn VfsMount>,
}

/// Priority-ordered overlay VFS (higher priority mounts shadow lower mounts).
pub struct Vfs {
    mounts: RwLock<Arc<[VfsMountEntry]>>,
}

impl Default for Vfs {
    fn default() -> Self {
        Self { mounts: RwLock::new(Arc::from([])) }
    }
}

impl Clone for Vfs {
    fn clone(&self) -> Self {
        Self { mounts: RwLock::new(Arc::clone(&self.mounts.read())) }
    }
}

impl Vfs {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn mount(&mut self, priority: i32, mount: Arc<dyn VfsMount>) {
        self.mount_shared(priority, mount);
    }

    /// Thread-safely appends an unnamed overlay mount ordered by descending priority.
    pub fn mount_shared(&self, priority: i32, mount: Arc<dyn VfsMount>) {
        let mut guard = self.mounts.write();
        let mut next = guard.to_vec();
        next.push(VfsMountEntry { id: None, priority, mount });
        sort_mounts(&mut next);
        *guard = Arc::from(next);
    }

    /// Thread-safely inserts or atomically replaces a named mount (e.g. a DLC bundle).
    pub fn mount_named(&self, id: impl Into<String>, priority: i32, mount: Arc<dyn VfsMount>) {
        let id = id.into();
        let mut guard = self.mounts.write();
        let mut next = guard.to_vec();
        next.retain(|entry| entry.id.as_deref() != Some(id.as_str()));
        next.push(VfsMountEntry { id: Some(id), priority, mount });
        sort_mounts(&mut next);
        *guard = Arc::from(next);
    }

    /// Removes all mounts registered under `id`. Returns `true` if at least one was removed.
    pub fn unmount_named(&self, id: &str) -> bool {
        let mut guard = self.mounts.write();
        let before = guard.len();
        let mut next = guard.to_vec();
        next.retain(|entry| entry.id.as_deref() != Some(id));
        if next.len() == before {
            return false;
        }
        *guard = Arc::from(next);
        true
    }

    /// Returns `(id, priority)` pairs for all named mounts in priority order.
    pub fn mounted_ids(&self) -> Vec<(String, i32)> {
        self.mounts
            .read()
            .iter()
            .filter_map(|entry| entry.id.as_ref().map(|id| (id.clone(), entry.priority)))
            .collect()
    }

    fn snapshot_mounts(&self) -> Arc<[VfsMountEntry]> {
        Arc::clone(&self.mounts.read())
    }

    pub fn read_bytes(&self, rel_path: &str) -> Result<Vec<u8>, VfsError> {
        let norm = normalize_virtual_path_cow(rel_path)?;
        for entry in self.snapshot_mounts().iter() {
            match entry.mount.read_bytes_normalized(&norm) {
                Ok(bytes) => return Ok(bytes),
                Err(VfsError::NotFound(_)) => continue,
                Err(err) => return Err(err),
            }
        }
        Err(VfsError::NotFound(norm.into_owned()))
    }

    pub fn read_shared_bytes(&self, rel_path: &str) -> Result<Arc<[u8]>, VfsError> {
        let norm = normalize_virtual_path_cow(rel_path)?;
        for entry in self.snapshot_mounts().iter() {
            match entry.mount.read_shared_bytes_normalized(&norm) {
                Ok(bytes) => return Ok(bytes),
                Err(VfsError::NotFound(_)) => continue,
                Err(err) => return Err(err),
            }
        }
        Err(VfsError::NotFound(norm.into_owned()))
    }

    /// Enumerate the overlay's visible keys once in sorted order.
    pub fn list_paths(&self) -> Result<Vec<String>, VfsError> {
        let mut paths = BTreeSet::new();
        for entry in self.snapshot_mounts().iter() {
            for path in entry.mount.list_paths()? { paths.insert(normalize_virtual_path(&path)?); }
        }
        Ok(paths.into_iter().collect())
    }

    pub fn exists(&self, rel_path: &str) -> bool {
        let Ok(norm) = normalize_virtual_path_cow(rel_path) else {
            return false;
        };
        self.snapshot_mounts().iter().any(|entry| entry.mount.exists_normalized(&norm))
    }

    pub fn stamp(&self, rel_path: &str) -> Result<FileStamp, VfsError> {
        let norm = normalize_virtual_path_cow(rel_path)?;
        for entry in self.snapshot_mounts().iter() {
            match entry.mount.stamp_normalized(&norm) {
                Ok(s) => return Ok(s),
                Err(VfsError::NotFound(_)) => continue,
                Err(err) => return Err(err),
            }
        }
        Err(VfsError::NotFound(norm.into_owned()))
    }

    pub fn resolve_os_path(&self, rel_path: &str) -> Option<PathBuf> {
        let norm = normalize_virtual_path_cow(rel_path).ok()?;
        for entry in self.snapshot_mounts().iter() {
            if entry.mount.exists_normalized(&norm) {
                return entry.mount.resolve_os_path_normalized(&norm);
            }
        }
        None
    }
}

fn sort_mounts(mounts: &mut [VfsMountEntry]) {
    mounts.sort_by(|a, b| {
        std::cmp::Reverse(a.priority)
            .cmp(&std::cmp::Reverse(b.priority))
            .then_with(|| a.id.as_deref().unwrap_or("").cmp(b.id.as_deref().unwrap_or("")))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vfs_rejects_traversal_and_respects_priority() {
        let low = Arc::new(MemoryMount::new());
        low.insert("shaders/pbr.wgsl", b"low".to_vec()).unwrap();
        let high = Arc::new(MemoryMount::new());
        high.insert("shaders/pbr.wgsl", b"high".to_vec()).unwrap();

        let mut vfs = Vfs::new();
        vfs.mount(0, low);
        vfs.mount(10, high);

        assert_eq!(vfs.read_bytes("shaders/pbr.wgsl").unwrap(), b"high");
        assert!(matches!(
            vfs.read_bytes("../secret.txt"),
            Err(VfsError::InvalidPath(_))
        ));
    }

    #[test]
    fn memory_overlay_enumerates_once_and_retains_shares_across_replacement() {
        let low = Arc::new(MemoryMount::new());
        low.insert("assets/fonts/main.ttc", vec![1]).unwrap();
        low.insert("assets/fonts/fallback.ttf", vec![2]).unwrap();
        let high = Arc::new(MemoryMount::new());
        high.insert(r"assets\fonts\main.ttc", vec![3]).unwrap();
        let mut vfs = Vfs::new();
        vfs.mount(0, low);
        vfs.mount(1, high.clone());
        assert_eq!(vfs.list_paths().unwrap(), ["assets/fonts/fallback.ttf", "assets/fonts/main.ttc"]);
        let share = vfs.read_shared_bytes("assets/fonts/main.ttc").unwrap();
        assert!(Arc::ptr_eq(&share, &high.read_shared_bytes("assets/fonts/main.ttc").unwrap()));
        let stamp = vfs.stamp("assets/fonts/main.ttc").unwrap();
        high.insert("assets/fonts/main.ttc", vec![4]).unwrap();
        assert!(vfs.stamp("assets/fonts/main.ttc").unwrap().modified_ns > stamp.modified_ns);
        assert_eq!(&*share, &[3]);
        assert_eq!(vfs.read_bytes("assets/fonts/main.ttc").unwrap(), [4]);
        for invalid in ["C:relative", "http://host/file", "/asset", "a/../bad", "nul\0key"] {
            assert!(matches!(vfs.read_bytes(invalid), Err(VfsError::InvalidPath(_))));
        }
    }

    #[test]
    fn mount_named_uses_deterministic_tie_breaking_by_id() {
        let vfs = Vfs::new();
        let b = Arc::new(MemoryMount::new());
        b.insert("shared.txt", b"b".to_vec()).unwrap();
        let a = Arc::new(MemoryMount::new());
        a.insert("shared.txt", b"a".to_vec()).unwrap();

        vfs.mount_named("pack.b", 10, b);
        vfs.mount_named("pack.a", 10, a);
        assert_eq!(vfs.mounted_ids(), vec![("pack.a".to_owned(), 10), ("pack.b".to_owned(), 10)]);
        assert_eq!(vfs.read_bytes("shared.txt").unwrap(), b"a");
    }
}
