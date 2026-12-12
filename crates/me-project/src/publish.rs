use crate::{ProjectError, Result};
use serde::Serialize;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[cfg(any(windows, unix))]
mod guard;
#[cfg(any(windows, unix))]
pub use guard::{DirectoryFileId, directory_file_id, open_plain_file, pin_plain_directory, same_open_file};

pub fn unique_id() -> Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|err| ProjectError::new("RandomUnavailable", err.to_string()))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

pub struct StagingDir {
    path: PathBuf,
    published: bool,
}

impl StagingDir {
    pub fn new(parent: &Path) -> Result<Self> {
        let path = parent.join(format!(".mengine-stage-{}", unique_id()?));
        fs::create_dir(&path).map_err(|err| ProjectError::at("StagingFailed", &path, err))?;
        Ok(Self { path, published: false })
    }

    pub fn path(&self) -> &Path { &self.path }

    pub fn publish(mut self, target: &Path) -> Result<()> {
        rename_exclusive(&self.path, target).map_err(|err| {
            let code = if err.kind() == io::ErrorKind::AlreadyExists || fs::symlink_metadata(target).is_ok() {
                "DestinationExists"
            } else {
                "PublishFailed"
            };
            ProjectError::at(code, target, err)
        })?;
        self.published = true;
        Ok(())
    }
}

impl Drop for StagingDir {
    fn drop(&mut self) {
        if !self.published {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

pub fn atomic_ron(path: &Path, value: &impl Serialize, replace: bool) -> Result<()> {
    let parent = path.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new("."));
    atomic_ron_in(path, parent, value, replace)
}

/// Atomically publish using a scratch directory on the same volume as `path`.
pub fn atomic_ron_in(path: &Path, scratch: &Path, value: &impl Serialize, replace: bool) -> Result<()> {
    atomic_ron_checked(path, scratch, value, replace, || Ok(())).map(|_| ())
}

/// Atomically publish a RON file after rechecking caller-owned revisions immediately before replacement.
pub fn atomic_ron_checked(path: &Path, scratch: &Path, value: &impl Serialize, replace: bool, check: impl FnMut() -> Result<()>) -> Result<Vec<u8>> {
    let encode = ron::ser::to_string_pretty(value, ron::ser::PrettyConfig::default())
        .map_err(|err| ProjectError::at("WriteFailed", path, err))?;
    atomic_bytes_checked(path, scratch, encode.as_bytes(), replace, check)?;
    Ok(encode.into_bytes())
}

/// Recheck caller-owned revisions on every attempt to publish the exact staged bytes.
pub fn atomic_bytes_checked(path: &Path, scratch: &Path, bytes: &[u8], replace: bool, mut check: impl FnMut() -> Result<()>) -> Result<()> {
    let stage = StagingDir::new(scratch)?;
    let temporary = stage.path().join("data.ron");
    let write = || -> io::Result<()> {
        let mut file = File::create(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        Ok(())
    };
    write().map_err(|err| ProjectError::at("WriteFailed", path, err))?;
    if replace { return replace_file(&temporary, path, check); }
    check()?;
    rename_exclusive(&temporary, path).map_err(|err| ProjectError::at("WriteFailed", path, err))
}

#[cfg(windows)]
fn replace_file(source: &Path, target: &Path, mut check: impl FnMut() -> Result<()>) -> Result<()> {
    use std::{thread, time::Duration};
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION};

    // A short-lived Windows file handle can temporarily block replacement.
    for _ in 0..5 {
        check()?;
        match fs::rename(source, target) {
            Err(err) if err.raw_os_error().is_some_and(|code| matches!(code as u32, ERROR_ACCESS_DENIED | ERROR_LOCK_VIOLATION | ERROR_SHARING_VIOLATION)) => {
                thread::sleep(Duration::from_millis(20));
            }
            result => return result.map_err(|err| ProjectError::at("WriteFailed", target, err)),
        }
    }
    check()?;
    fs::rename(source, target).map_err(|err| ProjectError::at("WriteFailed", target, err))
}

#[cfg(not(windows))]
fn replace_file(source: &Path, target: &Path, mut check: impl FnMut() -> Result<()>) -> Result<()> {
    check()?;
    fs::rename(source, target).map_err(|err| ProjectError::at("WriteFailed", target, err))
}

#[cfg(windows)]
pub fn rename_exclusive(source: &Path, target: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Component, Prefix};
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let wide = |path: &Path| -> io::Result<Vec<u16>> {
        let path = std::path::absolute(path)?;
        let mut units = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect::<Vec<_>>();
        // MoveFileExW needs verbatim paths at MAX_PATH, including when only the staging file exceeds it.
        if units.len() >= 260 && let Some(Component::Prefix(prefix)) = path.components().next() {
            match prefix.kind() {
                Prefix::Disk(_) => { units.splice(..0, r"\\?\".encode_utf16()); }
                Prefix::UNC(..) => { units.splice(..2, r"\\?\UNC\".encode_utf16()); }
                _ => {}
            }
        }
        Ok(units)
    };
    let (source, target) = (wide(source)?, wide(target)?);
    // Both buffers are NUL-terminated and valid until the call returns.
    if unsafe { MoveFileExW(source.as_ptr(), target.as_ptr(), 0) } != 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn rename_exclusive(source: &Path, target: &Path) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let (source, target) = (CString::new(source.as_os_str().as_bytes())?, CString::new(target.as_os_str().as_bytes())?);
    // Both paths are NUL-terminated and owned for the duration of the call.
    #[cfg(target_os = "linux")]
    let result = unsafe { libc::renameat2(libc::AT_FDCWD, source.as_ptr(), libc::AT_FDCWD, target.as_ptr(), libc::RENAME_NOREPLACE) };
    #[cfg(target_os = "macos")]
    let result = unsafe { libc::renamex_np(source.as_ptr(), target.as_ptr(), libc::RENAME_EXCL) };
    if result == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn rename_exclusive(_source: &Path, _target: &Path) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "exclusive rename unavailable"))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::os::windows::ffi::OsStrExt;

    #[test]
    fn atomic_ron_publishes_long_paths_without_overwriting() {
        let root = StagingDir::new(&std::env::temp_dir()).unwrap();
        let parent = root.path().join("long state ".repeat(12) + "data").join("状态".repeat(60));
        fs::create_dir_all(&parent).unwrap();
        let receipt = parent.join("result.ron");
        assert!(receipt.as_os_str().encode_wide().count() >= 260);
        atomic_ron(&receipt, &"Ready", false).unwrap();
        assert_eq!(atomic_ron(&receipt, &"Failed", false).unwrap_err().code, "WriteFailed");
        assert_eq!(fs::read_to_string(&receipt).unwrap(), r#""Ready""#);
        assert_eq!(fs::read_dir(parent).unwrap().count(), 1);
    }
}
