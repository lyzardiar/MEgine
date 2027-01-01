use super::{FileStamp, VfsError, VfsMount, is_link, normalize_virtual_path, normalize_virtual_path_cow};
use std::{fs::OpenOptions, io::Read, path::{Path, PathBuf}, time::UNIX_EPOCH};

pub struct OsDirectoryMount {
    root: PathBuf,
}

impl OsDirectoryMount {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn checked_path_normalized(&self, norm: &str) -> Result<PathBuf, VfsError> {
        check_no_reparse_components(&self.root, norm)
    }

    fn open_checked_file_normalized(&self, norm: &str) -> Result<std::fs::File, VfsError> {
        let path = self.checked_path_normalized(norm)?;
        let mut opts = OpenOptions::new();
        opts.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            opts.custom_flags(0x0020_0000);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            if let Some(flag) = super::unix_o_nofollow() { opts.custom_flags(flag); }
        }
        let file = match opts.open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(VfsError::NotFound(norm.to_owned()))
            }
            Err(e) => return Err(VfsError::Io(e)),
        };
        let meta = file.metadata()?;
        if is_link(&meta) || !meta.is_file() {
            return Err(VfsError::InvalidPath(norm.to_owned()));
        }
        Ok(file)
    }
}

impl VfsMount for OsDirectoryMount {
    fn read_bytes(&self, rel_path: &str) -> Result<Vec<u8>, VfsError> {
        let norm = normalize_virtual_path_cow(rel_path)?;
        self.read_bytes_normalized(&norm)
    }

    fn read_bytes_normalized(&self, norm: &str) -> Result<Vec<u8>, VfsError> {
        let mut file = self.open_checked_file_normalized(norm)?;
        let cap = file.metadata().ok().and_then(|m| usize::try_from(m.len()).ok()).unwrap_or(0);
        let mut bytes = Vec::with_capacity(cap);
        file.read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    fn read_shared_bytes_normalized(&self, norm: &str) -> Result<std::sync::Arc<[u8]>, VfsError> {
        self.read_bytes_normalized(norm).map(std::sync::Arc::from)
    }

    fn open_reader(&self, rel_path: &str) -> Result<Box<dyn std::io::Read + '_>, VfsError> {
        let norm = normalize_virtual_path_cow(rel_path)?;
        Ok(Box::new(self.open_checked_file_normalized(&norm)?))
    }

    fn exists(&self, rel_path: &str) -> bool {
        normalize_virtual_path_cow(rel_path).ok().is_some_and(|n| self.exists_normalized(&n))
    }

    fn exists_normalized(&self, norm: &str) -> bool {
        self.checked_path_normalized(norm)
            .ok()
            .and_then(|p| std::fs::symlink_metadata(p).ok())
            .is_some_and(|m| !is_link(&m) && m.is_file())
    }

    fn stamp(&self, rel_path: &str) -> Result<FileStamp, VfsError> {
        let norm = normalize_virtual_path_cow(rel_path)?;
        self.stamp_normalized(&norm)
    }

    fn stamp_normalized(&self, norm: &str) -> Result<FileStamp, VfsError> {
        let path = self.checked_path_normalized(norm)?;
        let meta = match std::fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(VfsError::NotFound(norm.to_owned()))
            }
            Err(e) => return Err(VfsError::Io(e)),
        };
        if is_link(&meta) || !meta.is_file() {
            return Err(VfsError::InvalidPath(norm.to_owned()));
        }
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
        let norm = normalize_virtual_path_cow(rel_path).ok()?;
        self.resolve_os_path_normalized(&norm)
    }

    fn resolve_os_path_normalized(&self, norm: &str) -> Option<PathBuf> {
        let path = self.checked_path_normalized(norm).ok()?;
        let meta = std::fs::symlink_metadata(&path).ok()?;
        (!is_link(&meta) && meta.is_file()).then_some(path)
    }

    fn list_paths(&self) -> Result<Vec<String>, VfsError> {
        let root_meta = std::fs::symlink_metadata(&self.root)?;
        if is_link(&root_meta) {
            return Err(VfsError::InvalidPath(self.root.display().to_string()));
        }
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

fn check_no_reparse_components(root: &Path, normalized_rel: &str) -> Result<PathBuf, VfsError> {
    let root_meta = match std::fs::symlink_metadata(root) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(VfsError::NotFound(normalized_rel.to_owned()))
        }
        Err(e) => return Err(VfsError::Io(e)),
    };
    if is_link(&root_meta) {
        return Err(VfsError::InvalidPath(normalized_rel.to_owned()));
    }
    let mut current = root.to_path_buf();
    for part in normalized_rel.split('/') {
        current.push(part);
        let meta = match std::fs::symlink_metadata(&current) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(VfsError::NotFound(normalized_rel.to_owned()))
            }
            Err(e) => return Err(VfsError::Io(e)),
        };
        if is_link(&meta) {
            return Err(VfsError::InvalidPath(normalized_rel.to_owned()));
        }
    }
    Ok(current)
}


