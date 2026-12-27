//! Priority-layered overlay Virtual Filesystem (VFS) with strict path-traversal protection.

use me_base::time::{SystemTime, UNIX_EPOCH};
use parking_lot::RwLock;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

#[cfg(not(target_arch = "wasm32"))]
mod os;
#[cfg(not(target_arch = "wasm32"))]
pub use os::OsDirectoryMount;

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
    fn open_reader(&self, rel_path: &str) -> Result<Box<dyn std::io::Read + '_>, VfsError> {
        Ok(Box::new(std::io::Cursor::new(self.read_shared_bytes(rel_path)?)))
    }
    fn exists(&self, rel_path: &str) -> bool;
    fn stamp(&self, rel_path: &str) -> Result<FileStamp, VfsError>;
    /// Mounts with a discoverable file set return normalized project-relative keys.
    fn list_paths(&self) -> Result<Vec<String>, VfsError> { Ok(Vec::new()) }
    fn resolve_os_path(&self, _rel_path: &str) -> Option<PathBuf> {
        None
    }
}

/// Normalize a virtual path (`Assets/foo/bar.png`) and reject any `..` or root traversal.
pub fn normalize_virtual_path(path: &str) -> Result<String, VfsError> {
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

/// In-memory mount for embedded files and verified browser payloads.
#[derive(Default)]
pub struct MemoryMount {
    files: RwLock<HashMap<String, (Arc<[u8]>, FileStamp)>>,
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
        self.read_shared_bytes(rel_path).map(|bytes| bytes.to_vec())
    }

    fn read_shared_bytes(&self, rel_path: &str) -> Result<Arc<[u8]>, VfsError> {
        let norm = normalize_virtual_path(rel_path)?;
        self.files
            .read()
            .get(&norm)
            .map(|(b, _)| b.clone())
            .ok_or(VfsError::NotFound(norm))
    }

    fn exists(&self, rel_path: &str) -> bool {
        normalize_virtual_path(rel_path)
            .ok()
            .is_some_and(|n| self.files.read().contains_key(&n))
    }

    fn stamp(&self, rel_path: &str) -> Result<FileStamp, VfsError> {
        let norm = normalize_virtual_path(rel_path)?;
        self.files
            .read()
            .get(&norm)
            .map(|(_, s)| *s)
            .ok_or(VfsError::NotFound(norm))
    }

    fn list_paths(&self) -> Result<Vec<String>, VfsError> {
        let mut paths: Vec<_> = self.files.read().keys().cloned().collect();
        paths.sort_unstable();
        Ok(paths)
    }
}

/// Priority-ordered overlay VFS (higher priority mounts shadow lower mounts).
#[derive(Clone, Default)]
pub struct Vfs {
    mounts: Vec<(i32, Arc<dyn VfsMount>)>,
}

impl Vfs {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn mount(&mut self, priority: i32, mount: Arc<dyn VfsMount>) {
        self.mounts.push((priority, mount));
        self.mounts.sort_by_key(|a| std::cmp::Reverse(a.0));
    }

    pub fn read_bytes(&self, rel_path: &str) -> Result<Vec<u8>, VfsError> {
        let norm = normalize_virtual_path(rel_path)?;
        for (_, mount) in &self.mounts {
            match mount.read_bytes(&norm) {
                Ok(bytes) => return Ok(bytes),
                Err(VfsError::NotFound(_)) => continue,
                Err(err) => return Err(err),
            }
        }
        Err(VfsError::NotFound(norm))
    }

    pub fn read_shared_bytes(&self, rel_path: &str) -> Result<Arc<[u8]>, VfsError> {
        let norm = normalize_virtual_path(rel_path)?;
        for (_, mount) in &self.mounts {
            match mount.read_shared_bytes(&norm) {
                Ok(bytes) => return Ok(bytes),
                Err(VfsError::NotFound(_)) => continue,
                Err(err) => return Err(err),
            }
        }
        Err(VfsError::NotFound(norm))
    }

    /// Enumerate the overlay's visible keys once in sorted order.
    pub fn list_paths(&self) -> Result<Vec<String>, VfsError> {
        let mut paths = BTreeSet::new();
        for (_, mount) in &self.mounts {
            for path in mount.list_paths()? { paths.insert(normalize_virtual_path(&path)?); }
        }
        Ok(paths.into_iter().collect())
    }

    pub fn exists(&self, rel_path: &str) -> bool {
        let Ok(norm) = normalize_virtual_path(rel_path) else {
            return false;
        };
        self.mounts.iter().any(|(_, m)| m.exists(&norm))
    }

    pub fn stamp(&self, rel_path: &str) -> Result<FileStamp, VfsError> {
        let norm = normalize_virtual_path(rel_path)?;
        for (_, mount) in &self.mounts {
            match mount.stamp(&norm) {
                Ok(s) => return Ok(s),
                Err(VfsError::NotFound(_)) => continue,
                Err(err) => return Err(err),
            }
        }
        Err(VfsError::NotFound(norm))
    }

    pub fn resolve_os_path(&self, rel_path: &str) -> Option<PathBuf> {
        let norm = normalize_virtual_path(rel_path).ok()?;
        for (_, mount) in &self.mounts {
            if mount.exists(&norm) { return mount.resolve_os_path(&norm); }
        }
        None
    }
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
}
