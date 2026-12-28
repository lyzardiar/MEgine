#[cfg(feature = "ron-format")]
use crate::{atomic_ron, cache_inspect::read_ron};
use crate::{ProjectError, Result, cache_inspect::{ScanIssue, walk_cache_tree}, cache_paths::*, publish::rename_exclusive};
use serde::{Deserialize, Serialize};
use std::{fs, io, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};

pub const CACHE_JOURNAL_SCHEMA_VERSION: u32 = 1;
pub const CACHE_OPS_DIR: &str = "cache-ops";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CacheTxMode { Clean, Rebuild }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CacheTxStage { PreparingQuarantine, Quarantined, Rebuilding, CommittingPurge, RollingBack }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheJournal {
    pub schema_version: u32,
    pub tx_id: String,
    pub mode: CacheTxMode,
    pub quarantine_dir: Option<String>,
    pub clear_readonly: bool,
    pub started_at: u64,
    pub stage: CacheTxStage,
    pub op_log_dir: Option<String>,
}

impl CacheJournal {
    pub fn new(tx_id: String, mode: CacheTxMode, quarantine: bool, clear_readonly: bool, op_log_dir: Option<String>) -> Self {
        let quarantine_dir = quarantine.then(|| format!("Library/{QUARANTINE_PREFIX}{tx_id}"));
        Self { schema_version: CACHE_JOURNAL_SCHEMA_VERSION, tx_id, mode, quarantine_dir, clear_readonly,
            started_at: now_ms(), stage: CacheTxStage::PreparingQuarantine, op_log_dir }
    }

    #[cfg(feature = "ron-format")]
    pub fn load(root: &Path) -> Result<Option<Self>> {
        let Some(path) = journal_path(root)? else { return Ok(None); };
        let journal = read_ron::<Self>(&path).map_err(|err| cache_io(&path, err))?;
        Ok(journal.filter(Self::valid))
    }

    #[cfg(feature = "ron-format")]
    pub fn publish(&self, root: &Path) -> Result<()> {
        if !self.valid() { return Err(ProjectError::new("CacheIoFailed", "invalid cache journal")); }
        let replace = journal_path(root)?.is_some();
        let path = root.join("Library").join(CACHE_JOURNAL_FILE);
        atomic_ron(&path, self, replace).map_err(|err| cache_io(&path, err.message))
    }

    #[cfg(feature = "ron-format")]
    pub fn transition(&mut self, root: &Path, stage: CacheTxStage) -> Result<()> {
        let next = Self { stage, ..self.clone() };
        next.publish(root)?;
        *self = next;
        Ok(())
    }

    pub fn clear(root: &Path) -> Result<()> {
        if let Some(path) = journal_path(root)? { fs::remove_file(&path).map_err(|err| cache_io(&path, err))?; }
        Ok(())
    }

    fn valid(&self) -> bool {
        self.schema_version == CACHE_JOURNAL_SCHEMA_VERSION && valid_tx_id(&self.tx_id)
            && self.quarantine_dir.as_ref().is_none_or(|dir| *dir == format!("Library/{QUARANTINE_PREFIX}{}", self.tx_id))
            && (self.mode == CacheTxMode::Rebuild || !matches!(self.stage, CacheTxStage::Rebuilding | CacheTxStage::RollingBack))
    }
}

fn journal_path(root: &Path) -> Result<Option<PathBuf>> {
    verify_cache_ancestors(root)?;
    let path = root.join("Library").join(CACHE_JOURNAL_FILE);
    let Some(meta) = metadata(&path).map_err(|err| cache_io(&path, err))? else { return Ok(None); };
    if is_reparse_or_symlink(&meta) { return Err(violation(&path, query_reparse_kind(&path))); }
    if !meta.is_file() { return Err(violation(&path, ReparseKind::InvalidCacheRootKind)); }
    Ok(Some(path))
}

pub fn now_ms() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64 }

fn cache_io(path: &Path, err: impl std::fmt::Display) -> ProjectError { ProjectError::at("CacheIoFailed", path, err) }

fn deletion_io(path: &Path, error: io::Error) -> ProjectError {
    #[cfg(windows)]
    if matches!(error.raw_os_error(), Some(5 | 32 | 33 | 1224)) {
        return ProjectError::at("CacheInUse", path, format!("OsHandleSharingViolation: {error}"));
    }
    cache_io(path, error)
}

fn managed_path(root: &Path, path: &Path, quarantine_only: bool) -> Result<()> {
    verify_cache_ancestors(root)?;
    let name = path.file_name();
    if path.parent() == Some(root.join("Library").as_path())
        && name.is_some_and(|name| quarantine_id(name).is_some() || (!quarantine_only && name == "Cache"))
    {
        return Ok(());
    }
    Err(ProjectError::at("ReparsePointBlocked", path, "path is outside the managed cache roots"))
}

pub fn quarantine_rename(root: &Path, quarantine: &Path) -> Result<()> {
    managed_path(root, quarantine, true)?;
    rename_exclusive(&root.join("Library/Cache"), quarantine).map_err(|err| deletion_io(quarantine, err))
}

pub fn rollback_rename(root: &Path, quarantine: &Path) -> Result<()> {
    managed_path(root, quarantine, true)?;
    preflight_cache_tree(root, quarantine, true, false)?;
    let cache = root.join("Library/Cache");
    rename_exclusive(quarantine, &cache).map_err(|err| deletion_io(&cache, err))
}

/// Checks the entire tree before any file can be deleted. Permission changes are deferred to commit.
pub fn preflight_cache_tree(root: &Path, path: &Path, allow_readonly: bool, for_deletion: bool) -> Result<()> {
    let _ = checked_tree(root, path, allow_readonly, for_deletion)?;
    Ok(())
}

fn checked_tree(root: &Path, path: &Path, allow_readonly: bool, for_deletion: bool) -> Result<Vec<PathBuf>> {
    managed_path(root, path, false)?;
    if metadata(path).map_err(|err| cache_io(path, err))?.is_none() { return Ok(Vec::new()); }
    let mut first_error = None;
    let mut readonly = Vec::new();
    walk_cache_tree(root, path, 0, true, |entry, status| {
        if first_error.is_some() { return; }
        let check = || -> Result<()> {
            let meta = status.map_err(|issue| match issue {
                ScanIssue::Io(err) => cache_io(entry, err),
                ScanIssue::Reparse(kind) => violation(entry, kind),
            })?;
            if for_deletion && entry.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("meta")) {
                return Err(ProjectError::at("ProtectedCacheEntry", entry, "asset sidecars are protected"));
            }
            if meta.permissions().readonly() {
                if !allow_readonly { return Err(ProjectError::at("ReadOnlyBlocked", entry, "retry with explicit read-only authorization")); }
                readonly.push(entry.to_owned());
            }
            crate::cache_platform::preflight_delete(entry, &meta, for_deletion && allow_readonly)
                .map_err(|err| deletion_io(entry, err))
        };
        if let Err(err) = check() { first_error = Some(err); }
    });
    first_error.map_or(Ok(readonly), Err)
}

/// Removes a previously inventoried cache or quarantine root, rechecking it before mutation.
pub fn safe_remove_cache_tree(root: &Path, path: &Path, clear_readonly: bool) -> Result<()> {
    let readonly = checked_tree(root, path, clear_readonly, true)?;
    for entry in readonly {
        let meta = fs::symlink_metadata(&entry).map_err(|err| cache_io(&entry, err))?;
        if is_reparse_or_symlink(&meta) { return Err(violation(&entry, query_reparse_kind(&entry))); }
        crate::cache_platform::preflight_delete(&entry, &meta, true).map_err(|err| deletion_io(&entry, err))?;
        let mut permissions = meta.permissions();
        #[cfg(not(unix))]
        permissions.set_readonly(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            permissions.set_mode(permissions.mode() | 0o200);
        }
        fs::set_permissions(&entry, permissions).map_err(|err| cache_io(&entry, err))?;
    }
    match fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(deletion_io(path, err)),
    }
}
