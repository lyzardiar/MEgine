use crate::{ProjectError, Result};
#[cfg(feature = "ron-format")]
use serde::Serialize;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[cfg(any(windows, unix))]
mod guard;
#[cfg(any(windows, unix))]
pub use guard::{DirectoryFileId, SceneWriter, directory_file_id, open_plain_file, open_plain_single_link_file, opened_file_id, pin_plain_directory, same_open_file};

pub fn unique_id() -> Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|err| ProjectError::new("RandomUnavailable", err.to_string()))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

pub struct StagingDir {
    path: PathBuf,
    published: bool,
    #[cfg(windows)]
    owner: DirectoryFileId,
}

impl StagingDir {
    pub fn new(parent: &Path) -> Result<Self> {
        let path = parent.join(format!(".mengine-stage-{}", unique_id()?));
        fs::create_dir(&path).map_err(|err| ProjectError::at("StagingFailed", &path, err))?;
        Ok(Self {
            #[cfg(windows)]
            owner: directory_file_id(&path).map_err(|err| ProjectError::at("StagingFailed", &path, err))?,
            path,
            published: false,
        })
    }

    pub fn path(&self) -> &Path { &self.path }

    pub fn publish(mut self, target: &Path) -> Result<()> {
        self.rename_to(target).map_err(|err| {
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

    #[cfg(not(windows))]
    fn rename_to(&self, target: &Path) -> io::Result<()> { rename_exclusive(&self.path, target) }

    // A newly written script or binary can still be open briefly on Windows.
    // Retry just the rename. Re-running a template could change its GUIDs or
    // clobber a project created by another process during the wait.
    #[cfg(windows)]
    fn rename_to(&self, target: &Path) -> io::Result<()> {
        use std::time::{Duration, Instant};
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut delay = Duration::from_millis(20);
        loop {
            if directory_file_id(&self.path)? != self.owner {
                return Err(io::Error::other("Staging directory replaced before publication"));
            }
            match rename_exclusive(&self.path, target) {
                Err(err) if transient_handle_error(&err) => {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() || !fs::symlink_metadata(target).is_err_and(|e| e.kind() == io::ErrorKind::NotFound) {
                        return Err(err);
                    }
                    std::thread::sleep(delay.min(left));
                    delay = (delay * 2).min(Duration::from_millis(240));
                }
                result => return result,
            }
        }
    }

    #[cfg(windows)]
    fn discard(&self, mut wait: impl FnMut(std::time::Duration)) {
        // A just-exited Player can briefly block deletion. Recheck the directory after every wait.
        let mut delays = [10, 20, 40, 80, 160].into_iter();
        while directory_file_id(&self.path).ok() == Some(self.owner) {
            let Err(err) = fs::remove_dir_all(&self.path) else { return; };
            if !transient_handle_error(&err) && err.kind() != io::ErrorKind::DirectoryNotEmpty { return; }
            let Some(ms) = delays.next() else { return; };
            wait(std::time::Duration::from_millis(ms));
        }
    }
}

impl Drop for StagingDir {
    fn drop(&mut self) {
        if !self.published {
            #[cfg(windows)]
            self.discard(std::thread::sleep);
            #[cfg(not(windows))]
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

#[cfg(feature = "ron-format")]
pub fn atomic_ron(path: &Path, value: &impl Serialize, replace: bool) -> Result<()> {
    let parent = path.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new("."));
    atomic_ron_in(path, parent, value, replace)
}

/// Atomically publish using a scratch directory on the same volume as `path`.
#[cfg(feature = "ron-format")]
pub fn atomic_ron_in(path: &Path, scratch: &Path, value: &impl Serialize, replace: bool) -> Result<()> {
    atomic_ron_checked(path, scratch, value, replace, || Ok(())).map(|_| ())
}

/// Atomically publish a RON file after rechecking caller-owned revisions immediately before replacement.
#[cfg(feature = "ron-format")]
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
fn transient_handle_error(err: &io::Error) -> bool {
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION};
    err.raw_os_error().is_some_and(|code| matches!(code as u32, ERROR_ACCESS_DENIED | ERROR_LOCK_VIOLATION | ERROR_SHARING_VIOLATION))
}

#[cfg(windows)]
fn replace_file(source: &Path, target: &Path, mut check: impl FnMut() -> Result<()>) -> Result<()> {
    use std::{thread, time::Duration};

    // A short-lived Windows file handle can temporarily block replacement.
    for _ in 0..5 {
        check()?;
        match fs::rename(source, target) {
            Err(err) if transient_handle_error(&err) => {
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

    fn workspace() -> StagingDir {
        let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/project-publish");
        fs::create_dir_all(&parent).unwrap();
        StagingDir::new(&parent).unwrap()
    }

    fn locked_stage(parent: &Path) -> (StagingDir, File) {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};
        let stage = StagingDir::new(parent).unwrap();
        let path = stage.path().join("player.exe");
        fs::write(&path, b"temporary").unwrap();
        let lock = File::options().read(true).share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE).open(path).unwrap();
        (stage, lock)
    }

    #[test]
    fn discard_retries_after_a_windows_handle_is_released() {
        let temp = workspace();
        let (stage, lock) = locked_stage(temp.path());
        let mut held = Some(lock);
        stage.discard(|_| drop(held.take()));
        assert!(!stage.path().try_exists().unwrap(), "temporary files survived the released handle");
        assert!(held.is_none());
    }

    #[test]
    fn discard_rechecks_ownership_after_waiting() {
        let temp = workspace();
        let (stage, lock) = locked_stage(temp.path());
        let mut held = Some(lock);
        let sentinel = stage.path().join("sentinel");
        stage.discard(|_| {
            drop(held.take().unwrap());
            fs::rename(stage.path(), temp.path().join("displaced")).unwrap();
            fs::create_dir(stage.path()).unwrap();
            fs::write(&sentinel, b"other project").unwrap();
        });
        drop(stage);
        assert_eq!(fs::read(sentinel).unwrap(), b"other project");
    }

    #[test]
    fn discard_bounds_waits_for_a_persistent_lock() {
        let temp = workspace();
        let (stage, lock) = locked_stage(temp.path());
        let mut waits = Vec::new();
        stage.discard(|delay| {
            waits.push(delay.as_millis());
            assert!(waits.len() <= 5);
        });
        assert_eq!(waits, [10, 20, 40, 80, 160]);
        assert!(stage.path().join("player.exe").is_file());
        let path = stage.path().to_owned();
        drop(lock);
        drop(stage);
        assert!(!path.try_exists().unwrap());
    }

    #[test]
    fn stage_waits_for_a_windows_handle_without_recreating_the_project() {
        let temp = workspace();
        let target = temp.path().join("Pixel 2D");
        let stage = StagingDir::new(temp.path()).unwrap();
        let owner = directory_file_id(stage.path()).unwrap();
        fs::write(stage.path().join("scene.meta"), b"author-guid").unwrap();
        let lock = pin_plain_directory(stage.path()).unwrap();
        assert!(rename_exclusive(stage.path(), &target).is_err());
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(350));
            drop(lock);
        });
        stage.publish(&target).unwrap();
        release.join().unwrap();
        assert_eq!(directory_file_id(&target).unwrap(), owner);
        assert_eq!(fs::read(target.join("scene.meta")).unwrap(), b"author-guid");
    }

    #[test]
    fn stage_rejects_an_existing_destination_and_leaves_replaced_scratch_untouched() {
        let temp = workspace();
        let target = temp.path().join("Other");
        let stage = StagingDir::new(temp.path()).unwrap();
        let original = stage.path().to_owned();
        fs::rename(&original, temp.path().join("displaced")).unwrap();
        fs::create_dir(&original).unwrap();
        fs::write(original.join("sentinel"), b"other project").unwrap();
        assert_eq!(stage.publish(&target).unwrap_err().code, "PublishFailed");
        assert!(!target.exists());
        assert_eq!(fs::read(original.join("sentinel")).unwrap(), b"other project");
        let next = StagingDir::new(temp.path()).unwrap();
        assert_eq!(next.publish(&original).unwrap_err().code, "DestinationExists");
        assert_eq!(fs::read(original.join("sentinel")).unwrap(), b"other project");
    }

    #[cfg(feature = "ron-format")]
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
