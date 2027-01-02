use crate::AssetError;
use std::io::Write;
use std::path::Path;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn unique_name() -> String {
    me_base::fs_safe::unique_token()
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn unique_name() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let nanos = me_base::time::SystemTime::now().duration_since(me_base::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    format!("0-{nanos:x}-{}", SERIAL.fetch_add(1, Ordering::Relaxed))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), AssetError> {
    Ok(me_base::fs_safe::atomic_write(path, bytes)?)
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), AssetError> {
    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    Ok(atomic_replace(path, bytes, || Ok(()))?)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn atomic_replace(path: &Path, bytes: &[u8], mut recheck: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    let opts = me_base::fs_safe::AtomicWriteOptions {
        create_parent: false,
        sync: true,
        reject_symlink_target: false,
    };
    me_base::fs_safe::atomic_write_with(path, bytes, opts, || {
        recheck()?;
        Ok(true)
    })?;
    Ok(())
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn atomic_replace(path: &Path, bytes: &[u8], mut recheck: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temp = path.with_file_name(format!(".{name}.{}.tmp", unique_name()));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let published = written.and_then(|()| recheck()).and_then(|()| std::fs::rename(&temp, path));
    if published.is_err() { let _ = std::fs::remove_file(&temp); }
    published
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn is_link(metadata: &std::fs::Metadata) -> bool {
    me_base::fs_safe::is_reparse_or_symlink(metadata)
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn is_link(metadata: &std::fs::Metadata) -> bool {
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
