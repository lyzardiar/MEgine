#![cfg_attr(not(feature = "ron-format"), allow(dead_code, unused_imports))]
use crate::{BUILD_ID, ENGINE_VERSION, ProjectError, Result, cache_journal::{CacheJournal, CacheTxMode, CacheTxStage, now_ms}, cache_paths::*, unique_id};
use serde::{Deserialize, Serialize};
use std::{fs::{self, File, OpenOptions, TryLockError}, io::{self, Write}, path::{Path, PathBuf}, thread, time::Duration};

pub const HUB_LOCK_TX: &str = "MENGINE_HUB_LOCK_TX";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActiveRole { Editor, Player, Cli, Hub }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CacheLockState { Unlocked, ActiveShared, ActiveExclusive }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LockMode { Shared, Exclusive }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveSessionRecord {
    pub schema_version: u32,
    pub pid: u32,
    pub role: ActiveRole,
    pub mode: LockMode,
    pub operation: String,
    pub engine_version: String,
    pub build_id: String,
    pub started_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transaction_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConflictReason { ActiveLockHeld, OsHandleSharingViolation }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheLockConflict {
    pub reason: ConflictReason,
    pub active_holders: Vec<ActiveSessionRecord>,
}

pub struct SharedProjectLock { _session: Session, _sentinel: File }
pub struct ExclusiveProjectLock { _session: Session, _sentinel: File }

#[cfg(feature = "ron-format")]
impl SharedProjectLock {
    pub fn acquire(root: &Path, role: ActiveRole, operation: &str) -> Result<Self> {
        let sentinel = open_sentinel(root, true)?.expect("created sentinel");
        let mut attempts = 0;
        loop {
            match sentinel.try_lock_shared() {
                Ok(()) => {
                    if let Err(error) = ensure_no_delegated_worker(root) {
                        return Err(ProjectError::new("CacheMaintenanceInProgress", error.message));
                    }
                    let session = Session::new(root, role, LockMode::Shared, operation, None)?;
                    return Ok(Self { _session: session, _sentinel: sentinel });
                }
                Err(TryLockError::WouldBlock) if attempts < 3 => { attempts += 1; thread::sleep(Duration::from_millis(10)); }
                Err(TryLockError::WouldBlock) => return Err(ProjectError::at("CacheMaintenanceInProgress", root, "exclusive project cache lock held")),
                Err(TryLockError::Error(err)) => return Err(lock_io(root, err)),
            }
        }
    }
}

#[cfg(feature = "ron-format")]
impl ExclusiveProjectLock {
    pub fn acquire(root: &Path, role: ActiveRole, operation: &str, tx: Option<&str>) -> Result<Self> {
        let sentinel = open_sentinel(root, true)?.expect("created sentinel");
        match sentinel.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err(ProjectError::at("CacheInUse", root, "project activity lock held")),
            Err(TryLockError::Error(err)) => return Err(lock_io(root, err)),
        }
        ensure_no_delegated_worker(root)?;
        scan_sessions(root, true)?;
        let session = Session::new(root, role, LockMode::Exclusive, operation, tx)?;
        Ok(Self { _session: session, _sentinel: sentinel })
    }
}

fn lock_io(path: &Path, err: impl std::fmt::Display) -> ProjectError { ProjectError::at("CacheIoFailed", path, err) }

fn open_sentinel(root: &Path, create: bool) -> Result<Option<File>> {
    verify_cache_ancestors(root)?;
    let library = root.join("Library");
    let path = library.join(ACTIVE_LOCK_FILE);
    if create { fs::create_dir_all(&library).map_err(|err| lock_io(&library, err))?; }
    match metadata(&path).map_err(|err| lock_io(&path, err))? {
        Some(meta) if is_reparse_or_symlink(&meta) => return Err(violation(&path, query_reparse_kind(&path))),
        Some(meta) if !meta.is_file() || meta.len() != 0 => return Err(violation(&path, ReparseKind::InvalidCacheRootKind)),
        None if !create => return Ok(None),
        _ => {}
    }
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(create);
    no_follow(&mut options);
    options.open(&path).map(Some).map_err(|err| lock_io(&path, err))
}

#[allow(unused_variables)]
fn no_follow(options: &mut OpenOptions) {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
}

fn sessions(root: &Path, create: bool) -> Result<Option<PathBuf>> {
    let dir = root.join("Library").join(ACTIVE_SESSIONS_DIR);
    if create {
        match fs::create_dir(&dir) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
            Err(err) => return Err(lock_io(&dir, err)),
        }
    }
    let Some(meta) = metadata(&dir).map_err(|err| lock_io(&dir, err))? else { return Ok(None); };
    if let Some(kind) = directory_violation(root, &dir, &meta).map_err(|err| lock_io(&dir, err))? {
        return Err(violation(&dir, kind));
    }
    Ok(Some(dir))
}

struct Session { file: Option<File>, path: PathBuf }

#[cfg(feature = "ron-format")]
impl Session {
    fn new(root: &Path, role: ActiveRole, mode: LockMode, operation: &str, tx: Option<&str>) -> Result<Self> {
        let dir = sessions(root, true)?.expect("created session directory");
        let nonce = unique_id()?;
        let record = ActiveSessionRecord {
            schema_version: 1, pid: std::process::id(), role, mode, operation: operation.into(),
            engine_version: ENGINE_VERSION.into(), build_id: BUILD_ID.into(), started_at_ms: now_ms(), transaction_id: tx.map(str::to_owned),
        };
        let encoded = ron::to_string(&record).map_err(|err| lock_io(&dir, err))?;
        let path = dir.join(format!("{}-{}.ron", record.pid, &nonce[..8]));
        let stage = dir.join(format!(".{nonce}.tmp"));
        let file = OpenOptions::new().read(true).write(true).create_new(true).open(&stage).map_err(|err| lock_io(&stage, err))?;
        let mut session = Self { file: Some(file), path: stage };
        let file = session.file.as_mut().unwrap();
        file.write_all(encoded.as_bytes()).map_err(|err| lock_io(&session.path, err))?;
        file.try_lock_shared().map_err(|err| lock_io(&session.path, err))?;
        crate::publish::rename_exclusive(&session.path, &path).map_err(|err| lock_io(&path, err))?;
        session.path = path;
        Ok(session)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        drop(self.file.take());
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(feature = "ron-format")]
fn scan_sessions(root: &Path, purge_stale: bool) -> Result<Vec<ActiveSessionRecord>> {
    let mut live = Vec::new();
    let Some(dir) = sessions(root, false)? else { return Ok(live); };
    for path in entries(&dir).map_err(|err| lock_io(&dir, err))? {
        let Some(meta) = metadata(&path).map_err(|err| lock_io(&path, err))? else { continue; };
        if is_reparse_or_symlink(&meta) { return Err(violation(&path, query_reparse_kind(&path))); }
        if !meta.is_file() { return Err(violation(&path, ReparseKind::InvalidCacheRootKind)); }
        if path.extension().is_none_or(|ext| ext != "ron") { continue; }
        let mut options = OpenOptions::new();
        options.read(true).write(true);
        no_follow(&mut options);
        let probe = match options.open(&path) {
            Ok(file) => file,
            Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
            Err(err) => return Err(lock_io(&path, err)),
        };
        match probe.try_lock() {
            Ok(()) if purge_stale => {
                drop(probe);
                match fs::remove_file(&path) {
                    Ok(()) => {}
                    Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                    Err(err) => return Err(lock_io(&path, err)),
                }
            }
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                if let Ok(Some(record)) = crate::cache_inspect::read_ron::<ActiveSessionRecord>(&path)
                    && record.schema_version == 1
                {
                    live.push(record);
                }
            }
            Err(TryLockError::Error(err)) => return Err(lock_io(&path, err)),
        }
    }
    Ok(live)
}

fn probe_sentinel(root: &Path) -> Result<CacheLockState> {
    use CacheLockState::*;
    let Some(probe) = open_sentinel(root, false)? else { return Ok(Unlocked); };
    Ok(match probe.try_lock() {
        Ok(()) => { probe.unlock().map_err(|err| lock_io(root, err))?; Unlocked }
        Err(TryLockError::WouldBlock) => match probe.try_lock_shared() {
            Ok(()) => { probe.unlock().map_err(|err| lock_io(root, err))?; ActiveShared }
            Err(TryLockError::WouldBlock) => ActiveExclusive,
            Err(TryLockError::Error(err)) => return Err(lock_io(root, err)),
        },
        Err(TryLockError::Error(err)) => return Err(lock_io(root, err)),
    })
}

#[cfg(feature = "ron-format")]
pub fn probe_active_sessions(root: &Path) -> Result<(CacheLockState, Vec<ActiveSessionRecord>)> {
    use CacheLockState::*;
    let state = probe_sentinel(root)?;
    let holders = scan_sessions(root, false)?;
    let state = if holders.iter().any(is_delegated_worker) { ActiveExclusive } else { state };
    Ok((state, holders))
}

fn is_delegated_worker(record: &ActiveSessionRecord) -> bool {
    record.role == ActiveRole::Cli && record.operation == "DelegatedCook" && record.transaction_id.is_some()
}

#[cfg(feature = "ron-format")]
fn ensure_no_delegated_worker(root: &Path) -> Result<()> {
    if scan_sessions(root, false)?.iter().any(is_delegated_worker) {
        return Err(ProjectError::at("CacheInUse", root, "delegated Cook still holds its cache lease"));
    }
    Ok(())
}

pub struct DelegatedProjectLock { _lease: Session }

#[cfg(feature = "ron-format")]
pub fn verify_delegated_lock_tx(root: &Path, token: &str) -> Result<DelegatedProjectLock> {
    let invalid = || ProjectError::at("CacheInUse", root, "no matching live Hub rebuild transaction");
    let (tx, pid) = token.split_once(':').filter(|(tx, _)| valid_tx_id(tx)).ok_or_else(invalid)?;
    let pid = pid.parse::<u32>().map_err(|_| invalid())?;
    if crate::cache_platform::parent_process_id() != Some(pid) { return Err(invalid()); }
    let verify = || {
        let journal = CacheJournal::load(root)?.ok_or_else(invalid)?;
        let state = probe_sentinel(root)?;
        let records = scan_sessions(root, false)?;
        let owner = records.iter().any(|session| session.pid == pid && session.role == ActiveRole::Hub
            && session.mode == LockMode::Exclusive && session.operation == "Rebuild" && session.transaction_id.as_deref() == Some(tx));
        if journal.tx_id != tx || journal.mode != CacheTxMode::Rebuild || journal.stage != CacheTxStage::Rebuilding
            || state != CacheLockState::ActiveExclusive || !owner
        {
            return Err(invalid());
        }
        Ok(())
    };
    verify()?;
    // Publish a kernel-backed worker lease before rechecking the parent. It keeps other writers
    // out if Hub exits after this check while Cook still owns cache handles.
    let lease = Session::new(root, ActiveRole::Cli, LockMode::Exclusive, "DelegatedCook", Some(tx))?;
    verify()?;
    Ok(DelegatedProjectLock { _lease: lease })
}
