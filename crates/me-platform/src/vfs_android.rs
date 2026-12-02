//! APK assets and the writable, prefix-limited Android Save mount.

use crate::{FileStamp, MemoryMount, OsDirectoryMount, VfsError, VfsMount, vfs::normalize_virtual_path};
use ndk::asset::{Asset, AssetManager};
use std::{ffi::CString, fs, io::{Read, Write}, os::fd::OwnedFd, path::PathBuf};

pub struct AndroidAssetMount(AssetManager);

pub struct AndroidAssetFd {
    pub fd: OwnedFd,
    pub start_offset: u64,
    pub byte_len: u64,
}

impl AndroidAssetMount {
    pub fn new(manager: AssetManager) -> Self { Self(manager) }

    fn open(&self, path: &str) -> Result<Asset, VfsError> {
        let path = normalize_virtual_path(path)?;
        let name = CString::new(format!("mengine/{path}")).map_err(|_| VfsError::InvalidPath(path.clone()))?;
        self.0.open(&name).ok_or(VfsError::NotFound(path))
    }

    /// For STORED APK entries, return an owned handle to only this asset's byte range.
    pub fn open_fd(&self, path: &str) -> Result<AndroidAssetFd, VfsError> {
        let descriptor = self.open(path)?.open_file_descriptor()?;
        Ok(AndroidAssetFd { fd: descriptor.fd, start_offset: descriptor.offset as u64, byte_len: descriptor.size as u64 })
    }
}

impl VfsMount for AndroidAssetMount {
    fn open_reader(&self, path: &str) -> Result<Box<dyn Read + '_>, VfsError> { Ok(Box::new(self.open(path)?)) }

    fn read_bytes(&self, path: &str) -> Result<Vec<u8>, VfsError> {
        let mut asset = self.open(path)?;
        let mut bytes = Vec::new();
        asset.read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    fn exists(&self, path: &str) -> bool { self.open(path).is_ok() }

    fn stamp(&self, path: &str) -> Result<FileStamp, VfsError> {
        Ok(FileStamp { modified_ns: 0, len: self.open(path)?.length() as u64 })
    }
}

pub enum AndroidSaveMount {
    Private { root: PathBuf, mount: OsDirectoryMount },
    Memory(MemoryMount),
}

impl AndroidSaveMount {
    pub fn new(internal_data: Option<PathBuf>) -> Self {
        if let Some(path) = internal_data {
            let root = path.join("Save");
            return Self::Private { mount: OsDirectoryMount::new(&root), root };
        }
        tracing::warn!("Android private data directory unavailable; saves are in memory for this process");
        Self::Memory(MemoryMount::new())
    }

    fn key(path: &str) -> Result<String, VfsError> {
        let normalized = normalize_virtual_path(path)?;
        normalized.strip_prefix("Save/").map(str::to_owned).ok_or(VfsError::NotFound(normalized.clone()))
    }

    fn mount(&self) -> &dyn VfsMount {
        match self { Self::Private { mount, .. } => mount, Self::Memory(mount) => mount }
    }

    pub fn write_bytes(&self, path: &str, data: &[u8]) -> Result<(), VfsError> {
        let key = Self::key(path)?;
        let Self::Private { root, .. } = self else {
            let Self::Memory(mount) = self else { unreachable!() };
            return mount.insert(&key, data.to_vec());
        };
        let path = root.join(key);
        let parent = path.parent().ok_or_else(|| VfsError::InvalidPath(path.display().to_string()))?;
        fs::create_dir_all(parent)?;
        let parent = parent.canonicalize()?;
        if !parent.starts_with(root.canonicalize()?) {
            return Err(VfsError::InvalidPath(path.display().to_string()));
        }
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let temporary = parent.join(format!(".save-{}-{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&temporary)?;
        let result = file.write_all(data).and_then(|()| file.sync_all()).and_then(|()| fs::rename(&temporary, &path));
        if result.is_err() { let _ = fs::remove_file(&temporary); }
        result.map_err(Into::into)
    }
}

impl VfsMount for AndroidSaveMount {
    fn read_bytes(&self, path: &str) -> Result<Vec<u8>, VfsError> { self.mount().read_bytes(&Self::key(path)?) }

    fn exists(&self, path: &str) -> bool { Self::key(path).is_ok_and(|key| self.mount().exists(&key)) }

    fn stamp(&self, path: &str) -> Result<FileStamp, VfsError> { self.mount().stamp(&Self::key(path)?) }
}
