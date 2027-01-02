use super::{CookKey, envelope};
use crate::AssetError;
use std::path::{Path, PathBuf};

/// Content-addressed `.mengine/cache/` disk manager with LRU size GC.
pub struct CookCache {
    root: PathBuf,
    max_bytes: u64,
}

impl CookCache {
    pub fn new(root: impl Into<PathBuf>, max_bytes: u64) -> Result<Self, AssetError> {
        let root = root.into();
        std::fs::create_dir_all(&root)?;
        Ok(Self { root, max_bytes })
    }

    /// Read existing entries without creating a cache directory.
    #[cfg(all(not(target_arch = "wasm32"), any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    pub(crate) fn open_existing(root: PathBuf) -> Option<Self> {
        root.read_dir().ok()?.next()?.ok()?;
        Some(Self { root, max_bytes: 0 })
    }

    #[allow(dead_code)]
    pub(super) fn root(&self) -> &Path { &self.root }

    pub fn path_for(&self, key: CookKey) -> PathBuf {
        let hex = key.hex();
        self.root.join(&hex[..2]).join(format!("{hex}.mcook"))
    }

    pub fn contains(&self, key: CookKey) -> bool {
        self.path_for(key).is_file()
    }

    pub fn write_mcook(&self, key: CookKey, header_bytes: &[u8], payload: &[u8]) -> Result<PathBuf, AssetError> {
        self.write_encoded(key, &envelope::encode_native(header_bytes, payload)?)
    }

    pub(crate) fn write_mcook_at(&self, target: &Path, header_bytes: &[u8], payload: &[u8]) -> Result<(), AssetError> {
        self.write_encoded_at(target, &envelope::encode_native(header_bytes, payload)?)
    }

    pub(crate) fn write_encoded(&self, key: CookKey, file_bytes: &[u8]) -> Result<PathBuf, AssetError> {
        let target = self.path_for(key);
        self.write_encoded_at(&target, file_bytes)?;
        Ok(target)
    }

    pub(crate) fn write_encoded_at(&self, target: &Path, file_bytes: &[u8]) -> Result<(), AssetError> {
        crate::file::atomic_write(target, file_bytes)
    }

    /// Evict least-recently-modified `.mcook` files when disk cache exceeds `max_bytes`.
    pub fn run_gc(&self) -> Result<u64, AssetError> {
        let mut entries: Vec<(PathBuf, u64, std::time::SystemTime)> = Vec::new();
        let mut total_bytes = 0u64;
        if let Ok(shards) = std::fs::read_dir(&self.root) {
            for shard in shards.flatten() {
                if !shard.path().is_dir() {
                    continue;
                }
                if let Ok(files) = std::fs::read_dir(shard.path()) {
                    for f in files.flatten() {
                        let p = f.path();
                        if p.extension().and_then(|e| e.to_str()) != Some("mcook") {
                            continue;
                        }
                        if let Ok(meta) = f.metadata() {
                            let len = meta.len();
                            let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
                            total_bytes += len;
                            entries.push((p, len, mtime));
                        }
                    }
                }
            }
        }
        if total_bytes <= self.max_bytes {
            return Ok(0);
        }
        entries.sort_by_key(|(_, _, mtime)| *mtime);
        let mut freed = 0u64;
        for (path, len, _) in entries {
            if total_bytes.saturating_sub(freed) <= self.max_bytes {
                break;
            }
            if std::fs::remove_file(&path).is_ok() {
                freed += len;
            }
        }
        Ok(freed)
    }
}

pub(crate) fn write_mcook(target: &Path, header_bytes: &[u8], payload: &[u8]) -> Result<(), AssetError> {
    crate::file::atomic_write(target, &envelope::encode_native(header_bytes, payload)?)
}

pub(crate) fn read_mcook_parts(path: &Path) -> Result<(Vec<u8>, Vec<u8>), AssetError> {
    envelope::read_file(path, |bytes| {
        let parts = envelope::decode(bytes)?;
        Ok((parts.header.to_vec(), parts.payload.into_owned()))
    })
}
