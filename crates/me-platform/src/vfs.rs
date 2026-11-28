//! Priority-layered overlay Virtual Filesystem (VFS) with strict path-traversal protection.

use parking_lot::RwLock;
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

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
    fn exists(&self, rel_path: &str) -> bool;
    fn stamp(&self, rel_path: &str) -> Result<FileStamp, VfsError>;
    fn resolve_os_path(&self, _rel_path: &str) -> Option<PathBuf> {
        None
    }
}

/// Normalize a virtual path (`Assets/foo/bar.png`) and reject any `..` or root traversal.
pub fn normalize_virtual_path(path: &str) -> Result<String, VfsError> {
    let cleaned = path.replace('\\', "/");
    let p = Path::new(&cleaned);
    let mut parts = Vec::new();
    for comp in p.components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg
                    .to_str()
                    .ok_or_else(|| VfsError::InvalidPath(path.to_owned()))?;
                parts.push(s);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(VfsError::InvalidPath(path.to_owned()));
            }
        }
    }
    if parts.is_empty() {
        return Err(VfsError::InvalidPath(path.to_owned()));
    }
    Ok(parts.join("/"))
}

pub struct OsDirectoryMount {
    root: PathBuf,
}

impl OsDirectoryMount {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn full_path(&self, rel_path: &str) -> Result<PathBuf, VfsError> {
        let norm = normalize_virtual_path(rel_path)?;
        Ok(self.root.join(norm))
    }
}

impl VfsMount for OsDirectoryMount {
    fn read_bytes(&self, rel_path: &str) -> Result<Vec<u8>, VfsError> {
        let path = self.full_path(rel_path)?;
        match std::fs::read(&path) {
            Ok(bytes) => Ok(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(VfsError::NotFound(rel_path.to_owned()))
            }
            Err(e) => Err(VfsError::Io(e)),
        }
    }

    fn exists(&self, rel_path: &str) -> bool {
        self.full_path(rel_path).is_ok_and(|p| p.is_file())
    }

    fn stamp(&self, rel_path: &str) -> Result<FileStamp, VfsError> {
        let path = self.full_path(rel_path)?;
        let meta = match std::fs::metadata(&path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(VfsError::NotFound(rel_path.to_owned()))
            }
            Err(e) => return Err(VfsError::Io(e)),
        };
        let modified_ns = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        Ok(FileStamp {
            modified_ns,
            len: meta.len(),
        })
    }

    fn resolve_os_path(&self, rel_path: &str) -> Option<PathBuf> {
        let path = self.full_path(rel_path).ok()?;
        path.is_file().then_some(path)
    }
}

/// In-memory mount for unit tests, embedded default shaders, and synthetic assets.
#[derive(Default)]
pub struct MemoryMount {
    files: RwLock<HashMap<String, (Vec<u8>, FileStamp)>>,
}

impl MemoryMount {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&self, rel_path: &str, bytes: Vec<u8>) -> Result<(), VfsError> {
        let norm = normalize_virtual_path(rel_path)?;
        let now_ns = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let stamp = FileStamp {
            modified_ns: now_ns,
            len: bytes.len() as u64,
        };
        self.files.write().insert(norm, (bytes, stamp));
        Ok(())
    }
}

impl VfsMount for MemoryMount {
    fn read_bytes(&self, rel_path: &str) -> Result<Vec<u8>, VfsError> {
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
}

/// Priority-ordered overlay VFS (higher priority mounts shadow lower mounts).
#[derive(Default)]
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
            if let Some(p) = mount.resolve_os_path(&norm) {
                return Some(p);
            }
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
}
