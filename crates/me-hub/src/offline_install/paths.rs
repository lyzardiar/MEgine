use super::{conflict, recovery_error};
use crate::catalog::Store;
use me_project::{DirectoryFileId, ProjectError, Result, directory_file_id, open_plain_file, pin_plain_directory, rename_exclusive, same_absolute_path};
use me_project::cache_paths::{is_reparse_or_symlink, to_verbatim_fs_path, valid_tx_id};
use std::{fs::{self, File, Metadata}, io::{self, Read}, path::{Path, PathBuf}, thread, time::{Duration, Instant}};

const CONTROL: &str = ".offline-install";
const LOCK: &str = "operation.lock";
const SCRATCH: &str = "writes";
const STAGE: &str = ".offline-stage-";

pub(super) struct Layout { pub engines: PathBuf, pub control: PathBuf, pub scratch: PathBuf, _pins: Vec<File> }

impl Layout {
    pub fn open(store: &Store, create: bool) -> Result<Option<Self>> {
        let engines = engine_root(store)?;
        let control = engines.join(CONTROL);
        let mut pins = match pin_chain(&control, create) {
            Ok(pins) => pins,
            Err(err) if !create && err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(recovery_error(&control, err)),
        };
        let scratch = control.join(SCRATCH);
        pins.extend(pin_chain(&scratch, true).map_err(|err| recovery_error(&scratch, err))?);
        Ok(Some(Self { engines, control, scratch, _pins: pins }))
    }

    pub fn lock(&self) -> Result<File> {
        let path = self.control.join(LOCK);
        let file = open_plain_file(&path, true, true).map_err(|err| recovery_error(&path, err))?;
        file.try_lock().map_err(|err| ProjectError::at("EngineInstallBusy", &path, err))?;
        Ok(file)
    }

    pub fn log(&self, attempt: &str) -> PathBuf { self.control.join(format!("{attempt}.ron")) }
    pub fn stage(&self, attempt: &str) -> PathBuf { self.engines.join(format!("{STAGE}{attempt}")) }

    pub fn attempts(&self) -> Result<Vec<String>> {
        let mut attempts = Vec::new();
        for entry in fs::read_dir(&self.control).map_err(|err| recovery_error(&self.control, err))? {
            let entry = entry.map_err(|err| recovery_error(&self.control, err))?;
            let name = entry.file_name();
            if name == LOCK || name == SCRATCH { continue; }
            let id = name.to_str().and_then(|name| name.strip_suffix(".ron")).filter(|id| valid_tx_id(id))
                .ok_or_else(|| recovery_error(&entry.path(), "unrecognized transaction entry"))?;
            attempts.push(id.to_owned());
        }
        attempts.sort_unstable();
        for entry in fs::read_dir(&self.engines).map_err(|err| recovery_error(&self.engines, err))? {
            let entry = entry.map_err(|err| recovery_error(&self.engines, err))?;
            if let Some(id) = entry.file_name().to_str().and_then(|name| name.strip_prefix(STAGE))
                && attempts.binary_search_by(|known| known.as_str().cmp(id)).is_err()
            {
                return Err(recovery_error(&entry.path(), "staging directory has no transaction record"));
            }
        }
        Ok(attempts)
    }

    pub fn pending_writes(&self) -> Result<Vec<(PathBuf, DirectoryFileId)>> {
        let mut pending = Vec::new();
        for entry in fs::read_dir(&self.scratch).map_err(|err| recovery_error(&self.scratch, err))? {
            let entry = entry.map_err(|err| recovery_error(&self.scratch, err))?;
            let path = entry.path();
            if !entry.file_name().to_str().and_then(|name| name.strip_prefix(".mengine-stage-")).is_some_and(valid_tx_id) {
                return Err(recovery_error(&path, "unrecognized atomic write staging directory"));
            }
            let id = directory_file_id(&path).map_err(|err| recovery_error(&path, err))?;
            let _pin = pin_plain_directory(&path).map_err(|err| recovery_error(&path, err))?;
            for item in fs::read_dir(&path).map_err(|err| recovery_error(&path, err))? {
                let item = item.map_err(|err| recovery_error(&path, err))?;
                if item.file_name() != "data.ron" { return Err(recovery_error(&item.path(), "unexpected atomic write staging file")); }
                open_plain_file(&item.path(), false, false).map_err(|err| recovery_error(&item.path(), err))?;
            }
            pending.push((path, id));
        }
        Ok(pending)
    }
}

pub(super) fn engine_root(store: &Store) -> Result<PathBuf> {
    to_verbatim_fs_path(&store.dir).map(|path| path.join("engines")).map_err(|err| recovery_error(&store.dir, err))
}

pub(super) fn pin_chain(path: &Path, create: bool) -> io::Result<Vec<File>> {
    let path = to_verbatim_fs_path(path)?;
    let mut ancestors: Vec<_> = path.ancestors().filter(|p| p.has_root()).collect();
    ancestors.reverse();
    let mut pinned = Vec::with_capacity(ancestors.len());
    for dir in ancestors {
        if create && metadata(dir)?.is_none() {
            match fs::create_dir(dir) {
                Ok(()) => {},
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {},
                Err(err) => return Err(err),
            }
        }
        pinned.push(pin_plain_directory(dir)?);
    }
    Ok(pinned)
}

pub(super) fn metadata(path: &Path) -> io::Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

pub(super) fn optional_id(path: &Path) -> Result<Option<DirectoryFileId>> {
    match metadata(path).map_err(|err| recovery_error(path, err))? {
        None => Ok(None),
        Some(meta) if is_reparse_or_symlink(&meta) || !meta.is_dir() => Err(recovery_error(path, "expected an ordinary directory")),
        Some(_) => directory_file_id(path).map(Some).map_err(|err| recovery_error(path, err)),
    }
}

pub(super) fn read_plain(path: &Path, limit: u64) -> io::Result<String> {
    let mut text = String::new();
    open_plain_file(path, false, false)?.take(limit + 1).read_to_string(&mut text)?;
    if text.len() as u64 > limit { return Err(io::Error::other("file exceeds size limit")); }
    Ok(text)
}

pub(super) fn checked_remove(path: &Path, id: DirectoryFileId) -> Result<()> {
    let mut pending = vec![path.to_owned()];
    while let Some(dir) = pending.pop() {
        let _pins = pin_chain(&dir, false).map_err(|err| recovery_error(&dir, err))?;
        for entry in fs::read_dir(&dir).map_err(|err| recovery_error(&dir, err))? {
            let path = entry.map_err(|err| recovery_error(&dir, err))?.path();
            let meta = fs::symlink_metadata(&path).map_err(|err| recovery_error(&path, err))?;
            if is_reparse_or_symlink(&meta) || !meta.is_dir() && !meta.is_file() { return Err(recovery_error(&path, "unexpected entry in transaction directory")); }
            if meta.is_dir() { pending.push(path); }
        }
    }
    let remove = || check_owner(path, id).and_then(|()| fs::remove_dir_all(path));
    for _ in 0..10 {
        match remove() {
            Err(err) if transient_handle_error(&err) => thread::sleep(Duration::from_millis(25)),
            result => return result.map_err(|err| recovery_error(path, err)),
        }
    }
    remove().map_err(|err| recovery_error(path, err))
}

pub(super) fn publish_directory(stage: &Path, target: &Path, id: DirectoryFileId, mut state_lock: File,
    wait_limit: Duration, mut reacquire: impl FnMut() -> Result<File>) -> Result<File> {
    let deadline = Instant::now() + wait_limit;
    let mut backoff = Duration::from_millis(25);
    loop {
        match check_owner(stage, id).and_then(|()| rename_exclusive(stage, target)) {
            Ok(()) => return Ok(state_lock),
            Err(err) => {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() || !transient_handle_error(&err) {
                    return Err(ProjectError::at("EngineInstallPublishFailed", target,
                        format!("could not rename {}: {err}", me_project::cache_paths::display(stage))));
                }
                // A staged executable can still be open after --engine-info exits.
                // Keep the install operation lock, but allow unrelated catalogue updates while waiting.
                drop(state_lock);
                thread::sleep(backoff.min(remaining));
                backoff = (backoff * 2).min(Duration::from_millis(500));
                state_lock = reacquire()?;
            }
        }
    }
}

fn check_owner(path: &Path, id: DirectoryFileId) -> io::Result<()> {
    if directory_file_id(path)? != id { return Err(io::Error::other("transaction directory identity changed")); }
    Ok(())
}

fn transient_handle_error(error: &io::Error) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION};
        error.raw_os_error().is_some_and(|code| matches!(code as u32, ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION))
    }
    #[cfg(not(windows))]
    {
        let _ = error;
        false
    }
}

pub(super) fn assert_under_managed_root_is_registered(store: &Store, root: &Path, registered: bool) -> Result<()> {
    let engines = engine_root(store)?;
    if !registered && root.ancestors().any(|parent| same_absolute_path(parent, &engines)) {
        return Err(conflict(root, "managed directories must be published by the offline installer"));
    }
    Ok(())
}
