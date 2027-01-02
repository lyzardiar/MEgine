use crate::AssetError;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) fn unique_name() -> String {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let nanos = me_base::time::SystemTime::now().duration_since(me_base::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    #[cfg(not(target_arch = "wasm32"))]
    let pid = std::process::id();
    #[cfg(target_arch = "wasm32")]
    let pid = 0;
    format!("{pid}-{nanos:x}-{}", SERIAL.fetch_add(1, Ordering::Relaxed))
}

pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), AssetError> {
    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    Ok(atomic_replace(path, bytes, || Ok(()))?)
}

pub(crate) fn atomic_replace(path: &Path, bytes: &[u8], recheck: impl FnOnce() -> std::io::Result<()>) -> std::io::Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temp = path.with_file_name(format!(".{name}.{}.tmp", unique_name()));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let published = written.and_then(|()| recheck()).and_then(|()| std::fs::rename(&temp, path));
    if published.is_err() { let _ = std::fs::remove_file(&temp); }
    published
}

pub(crate) fn is_link(metadata: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    metadata.file_type().is_symlink()
}

fn is_hard_link_unsupported(error: &std::io::Error) -> bool {
    if matches!(error.kind(), std::io::ErrorKind::Unsupported | std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::CrossesDevices) {
        return true;
    }
    #[cfg(unix)]
    if matches!(error.raw_os_error(), Some(1 | 18 | 38 | 45 | 95)) {
        // EPERM (1), EXDEV (18), ENOSYS (38), macOS ENOTSUP (45), Linux EOPNOTSUPP/ENOTSUP (95)
        return true;
    }
    #[cfg(windows)]
    if matches!(error.raw_os_error(), Some(1 | 5 | 17 | 50)) {
        // ERROR_INVALID_FUNCTION (1), ERROR_ACCESS_DENIED (5), ERROR_NOT_SAME_DEVICE (17), ERROR_NOT_SUPPORTED (50)
        return true;
    }
    false
}

fn publish_no_clobber(staged: &Path, dest: &Path, bytes: &[u8]) -> std::io::Result<()> {
    match std::fs::hard_link(staged, dest) {
        Ok(()) => Ok(()),
        Err(error) if is_hard_link_unsupported(&error) => {
            let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(dest)?;
            let written = file.write_all(bytes).and_then(|()| file.sync_all());
            drop(file);
            if written.is_err() {
                let _ = std::fs::remove_file(dest);
            }
            written
        }
        Err(error) => Err(error),
    }
}

pub(crate) fn publish_pair(asset: &Path, asset_bytes: &[u8], sidecar: &Path, sidecar_bytes: &[u8]) -> std::io::Result<()> {
    let name = crate::file::unique_name();
    let staged_asset = asset.with_file_name(format!(".asset-{name}.tmp"));
    let staged_sidecar = asset.with_file_name(format!(".asset-{name}.meta.tmp"));
    let mut staged = Vec::new();
    let result = (|| {
        for (path, bytes) in [(&staged_asset, asset_bytes), (&staged_sidecar, sidecar_bytes)] {
            let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
            staged.push(path);
            file.write_all(bytes)?;
            file.sync_all()?;
        }
        // Hard links publish complete files with atomic no-clobber behavior.
        // Fall back to create_new copy on filesystems without hard-link support (FAT32/exFAT/SMB).
        publish_no_clobber(&staged_sidecar, sidecar, sidecar_bytes)?;
        if let Err(error) = publish_no_clobber(&staged_asset, asset, asset_bytes) {
            let _ = std::fs::remove_file(sidecar);
            return Err(error);
        }
        Ok(())
    })();
    for path in staged { let _ = std::fs::remove_file(path); }
    result
}
