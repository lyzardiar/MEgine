use crate::{ProjectError, Result};
use serde::Serialize;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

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
    let stage = StagingDir::new(parent)?;
    let temporary = stage.path().join("data.ron");
    let encode = ron::ser::to_string_pretty(value, ron::ser::PrettyConfig::default())
        .map_err(|err| ProjectError::at("WriteFailed", path, err))?;
    let write = || -> io::Result<()> {
        let mut file = File::create(&temporary)?;
        file.write_all(encode.as_bytes())?;
        file.sync_all()?;
        drop(file);
        if replace { fs::rename(&temporary, path) } else { rename_exclusive(&temporary, path) }
    };
    write().map_err(|err| ProjectError::at("WriteFailed", path, err))
}

#[cfg(windows)]
fn rename_exclusive(source: &Path, target: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let wide = |path: &Path| path.as_os_str().encode_wide().chain(std::iter::once(0)).collect::<Vec<_>>();
    let (source, target) = (wide(source), wide(target));
    // Both buffers are NUL-terminated and valid until the call returns.
    if unsafe { MoveFileExW(source.as_ptr(), target.as_ptr(), 0) } != 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn rename_exclusive(source: &Path, target: &Path) -> io::Result<()> {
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
fn rename_exclusive(_source: &Path, _target: &Path) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "exclusive rename unavailable"))
}
