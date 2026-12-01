use super::{FileStamp, VfsError, VfsMount, normalize_virtual_path};
use std::{path::{Path, PathBuf}, time::UNIX_EPOCH};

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

    fn list_paths(&self) -> Result<Vec<String>, VfsError> {
        let mut paths = Vec::new();
        let mut dirs = vec![self.root.clone()];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(dir)? {
                let path = entry?.path();
                let metadata = std::fs::symlink_metadata(&path)?;
                if is_link(&metadata) { continue; }
                if metadata.is_dir() { dirs.push(path); }
                else if metadata.is_file()
                    && let Some(relative) = path.strip_prefix(&self.root).ok().and_then(Path::to_str)
                    && let Ok(relative) = normalize_virtual_path(relative)
                {
                    paths.push(relative);
                }
            }
        }
        paths.sort_unstable();
        Ok(paths)
    }
}

fn is_link(metadata: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    { use std::os::windows::fs::MetadataExt; metadata.file_attributes() & 0x400 != 0 }
    #[cfg(not(windows))]
    { metadata.is_symlink() }
}
