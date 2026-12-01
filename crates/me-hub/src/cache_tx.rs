use crate::{catalog::Store, install};
use me_project::{EngineInfo, Project, ProjectError, Result, Role, unique_id};
use me_project::active_lock::{ActiveRole, ActiveSessionRecord, CacheLockState, ExclusiveProjectLock, HUB_LOCK_TX, probe_active_sessions};
use me_project::cache_inspect::*;
use me_project::cache_journal::*;
use me_project::cache_paths::{CACHE_JOURNAL_FILE, QUARANTINE_PREFIX, display, relative_display, to_verbatim_fs_path};
use me_project::cache_verify::{CacheCookReceipt, verify_rebuilt_cache};
use serde::{Deserialize, Serialize};
use std::{path::{Path, PathBuf}, process::{Command, Stdio}, sync::atomic::{AtomicBool, Ordering}, time::{Duration, Instant}};

#[path = "cache_process.rs"]
mod process;
use process::{open_logs, read_cook_receipt, wait_for_cook};

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum CacheBadgeState { ReadyNonEmpty, EmptyZero, LockedInUse, QuarantinePending, BlockedError }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum RecoverAction { Rollback, Purge }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum CleanOutcome { Cleaned, AlreadyEmpty }
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CacheProgress { Preflight, Quarantining, Cooking, Verifying, Committing, Restoring, Logs(PathBuf) }

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct CacheCleanReport {
    pub schema_version: u32,
    pub project_root: String,
    pub outcome: CleanOutcome,
    pub removed_bytes: u64,
    pub removed_files: u64,
    pub duration_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct CacheRebuildReport {
    pub schema_version: u32,
    pub project_root: String,
    pub engine: EngineInfo,
    pub removed_bytes: u64,
    pub removed_files: u64,
    pub cache_root_bytes: u64,
    pub cache_file_count: u64,
    pub subcategories: Vec<CacheSubcategorySummary>,
    pub textures_cooked: usize,
    pub meshes_cooked: usize,
    pub sprite_atlases_cooked: usize,
    pub duration_ms: u64,
    pub log_dir: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct CacheRecoverReport {
    pub schema_version: u32,
    pub project_root: String,
    pub action: RecoverAction,
    pub processed_dirs: Vec<String>,
    pub affected_bytes: u64,
    pub cache_root_bytes: u64,
    pub cache_file_count: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct HubCacheInspectReport {
    pub schema_version: u32,
    pub project_root: String,
    pub cache_root: String,
    pub health_state: CacheHealthState,
    pub reclaimable_total_bytes: u64,
    pub reclaimable_file_count: u64,
    pub cache_root_bytes: u64,
    pub cache_file_count: u64,
    pub cache_dir_count: u64,
    pub subcategories: Vec<CacheSubcategorySummary>,
    pub quarantine_bytes: u64,
    pub quarantine_file_count: u64,
    pub quarantine_entries: Vec<QuarantineResidueEntry>,
    pub protected_editor_layouts_bytes: u64,
    pub protected_editor_layouts_files: u64,
    pub unmanaged_library: UnmanagedLibrarySummary,
    pub last_modified_unix_ms: Option<u64>,
    pub reparse_violations: Vec<ReparsePointViolation>,
    pub io_errors: Vec<CacheIoErrorEntry>,
    pub lock_state: CacheLockState,
    pub active_holders: Vec<ActiveSessionRecord>,
    pub can_rollback: bool,
    pub badge_state: CacheBadgeState,
}

impl HubCacheInspectReport {
    fn new(scan: CacheInspectionReport, lock_state: CacheLockState, active_holders: Vec<ActiveSessionRecord>, can_rollback: bool, badge_state: CacheBadgeState) -> Self {
        let CacheInspectionReport {
            schema_version, project_root, cache_root, health_state, reclaimable_total_bytes,
            reclaimable_file_count, cache_root_bytes, cache_file_count, cache_dir_count, subcategories, quarantine_bytes,
            quarantine_file_count, quarantine_entries, protected_editor_layouts_bytes, protected_editor_layouts_files,
            unmanaged_library, last_modified_unix_ms, reparse_violations, io_errors,
        } = scan;
        Self {
            schema_version, project_root, cache_root, health_state, reclaimable_total_bytes,
            reclaimable_file_count, cache_root_bytes, cache_file_count, cache_dir_count, subcategories, quarantine_bytes,
            quarantine_file_count, quarantine_entries, protected_editor_layouts_bytes, protected_editor_layouts_files,
            unmanaged_library, last_modified_unix_ms, reparse_violations, io_errors,
            lock_state, active_holders, can_rollback, badge_state,
        }
    }
}

pub fn inspect_hub_cache(path: &Path) -> Result<HubCacheInspectReport> {
    let project = open_project(path)?;
    let mut scan = inspect_resolved_cache(&project.root);
    let (lock_state, active_holders) = if blocked(&scan).is_ok() {
        match probe_active_sessions(&project.root) {
            Ok(holders) => holders,
            Err(err) => {
                scan.health_state = CacheHealthState::ScanIoError;
                scan.io_errors.push(CacheIoErrorEntry { relative_path: "Library".into(), message: err.to_string() });
                (CacheLockState::Unlocked, Vec::new())
            }
        }
    } else { (CacheLockState::Unlocked, Vec::new()) };
    let can_rollback = if blocked(&scan).is_ok() && lock_state == CacheLockState::Unlocked {
        match rollback_candidate(&project.root, &scan) {
            Ok(candidate) => candidate.is_some(),
            Err(err) => {
                scan.health_state = CacheHealthState::ScanIoError;
                scan.io_errors.push(CacheIoErrorEntry { relative_path: format!("Library/{CACHE_JOURNAL_FILE}"), message: err.to_string() });
                false
            }
        }
    } else { false };
    let badge_state = match scan.health_state {
        CacheHealthState::ReparsePointBlocked | CacheHealthState::ScanIoError => CacheBadgeState::BlockedError,
        _ if lock_state != CacheLockState::Unlocked => CacheBadgeState::LockedInUse,
        CacheHealthState::QuarantineResidue if scan.cache_file_count == 0 => CacheBadgeState::QuarantinePending,
        CacheHealthState::Empty => CacheBadgeState::EmptyZero,
        _ => CacheBadgeState::ReadyNonEmpty,
    };
    Ok(HubCacheInspectReport::new(scan, lock_state, active_holders, can_rollback, badge_state))
}

fn open_project(path: &Path) -> Result<Project> {
    Project::open(&to_verbatim_fs_path(path).map_err(|err| ProjectError::at("ProjectUnreadable", path, err))?)
}

fn blocked(scan: &CacheInspectionReport) -> Result<()> {
    if let Some(entry) = scan.reparse_violations.first() {
        let code = if entry.kind == me_project::cache_paths::ReparseKind::InvalidCacheRootKind { "InvalidCacheRootKind" } else { "ReparsePointBlocked" };
        return Err(ProjectError::new(code, format!("{}: {:?}", entry.relative_path, entry.kind)));
    }
    if let Some(entry) = scan.io_errors.first() {
        return Err(ProjectError::new("CacheScanIoError", format!("{}: {}", entry.relative_path, entry.message)));
    }
    Ok(())
}

fn rollback_candidate(root: &Path, scan: &CacheInspectionReport) -> Result<Option<PathBuf>> {
    let [entry] = scan.quarantine_entries.as_slice() else { return Ok(None); };
    if scan.cache_file_count != 0 { return Ok(None); }
    let Some(journal) = CacheJournal::load(root)? else { return Ok(None); };
    if journal.stage == CacheTxStage::CommittingPurge || journal.quarantine_dir.as_ref() != Some(&entry.relative_path) { return Ok(None); }
    Ok(Some(root.join(&entry.relative_path)))
}

struct Transaction {
    root: PathBuf,
    journal: CacheJournal,
    scan: CacheInspectionReport,
    quarantine: PathBuf,
    _lock: ExclusiveProjectLock,
}

impl Transaction {
    fn begin(root: PathBuf, id: String, mode: CacheTxMode, clear: bool, log: Option<String>, progress: &impl Fn(CacheProgress)) -> Result<Self> {
        let operation = if mode == CacheTxMode::Clean { "Clean" } else { "Rebuild" };
        let lock = ExclusiveProjectLock::acquire(&root, ActiveRole::Hub, operation, Some(&id))?;
        let scan = inspect_resolved_cache(&root);
        blocked(&scan)?;
        if scan.cache_file_count == 0 && !scan.quarantine_entries.is_empty() {
            return Err(ProjectError::at("QuarantinePending", &root, "recover the isolated cache first"));
        }
        if scan.quarantine_entries.is_empty() { CacheJournal::clear(&root)?; }
        let cache = root.join("Library/Cache");
        let existed = cache.try_exists().map_err(|err| ProjectError::at("CacheIoFailed", &cache, err))?;
        preflight_cache_tree(&root, &cache, clear, true)?;
        for path in residues(&root, &scan) { preflight_cache_tree(&root, &path, clear, true)?; }
        let quarantine = root.join("Library").join(format!("{QUARANTINE_PREFIX}{id}"));
        let mut journal = CacheJournal::new(id, mode, existed, clear, log);
        progress(CacheProgress::Quarantining);
        journal.publish(&root)?;
        if existed && let Err(error) = quarantine_rename(&root, &quarantine) {
            CacheJournal::clear(&root)?;
            return Err(error);
        }
        journal.transition(&root, CacheTxStage::Quarantined)?;
        Ok(Self { root, journal, scan, quarantine, _lock: lock })
    }

    fn commit(&mut self, progress: &impl Fn(CacheProgress)) -> Result<()> {
        let paths = std::iter::once(self.quarantine.clone()).chain(residues(&self.root, &self.scan)).collect::<Vec<_>>();
        for path in &paths { preflight_cache_tree(&self.root, path, self.journal.clear_readonly, true)?; }
        self.journal.transition(&self.root, CacheTxStage::CommittingPurge)?;
        progress(CacheProgress::Committing);
        for path in paths { safe_remove_cache_tree(&self.root, &path, self.journal.clear_readonly)?; }
        CacheJournal::clear(&self.root)
    }

    fn restore(&mut self, progress: &impl Fn(CacheProgress)) -> Result<()> {
        self.journal.transition(&self.root, CacheTxStage::RollingBack)?;
        progress(CacheProgress::Restoring);
        safe_remove_cache_tree(&self.root, &self.root.join("Library/Cache"), self.journal.clear_readonly)?;
        if self.journal.quarantine_dir.is_some() { rollback_rename(&self.root, &self.quarantine)?; }
        CacheJournal::clear(&self.root)
    }
}

fn residues(root: &Path, scan: &CacheInspectionReport) -> Vec<PathBuf> {
    scan.quarantine_entries.iter().map(|entry| root.join(&entry.relative_path)).collect()
}

pub fn execute_clean(path: &Path, clear_readonly: bool, progress: impl Fn(CacheProgress)) -> Result<CacheCleanReport> {
    let start = Instant::now();
    progress(CacheProgress::Preflight);
    let root = open_project(path)?.root;
    let scan = inspect_resolved_cache(&root);
    blocked(&scan)?;
    let empty = scan.reclaimable_file_count == 0 && scan.quarantine_entries.is_empty();
    if empty {
        if root.join("Library").join(CACHE_JOURNAL_FILE).exists() {
            let _lock = ExclusiveProjectLock::acquire(&root, ActiveRole::Hub, "Clean", None)?;
            let fresh = inspect_resolved_cache(&root);
            blocked(&fresh)?;
            if fresh.quarantine_entries.is_empty() { CacheJournal::clear(&root)?; }
        }
        return Ok(CacheCleanReport { schema_version: 1, project_root: display(&root), outcome: CleanOutcome::AlreadyEmpty,
            removed_bytes: 0, removed_files: 0, duration_ms: elapsed(start) });
    }
    let mut tx = Transaction::begin(root, unique_id()?, CacheTxMode::Clean, clear_readonly, None, &progress)?;
    if let Err(error) = tx.commit(&progress) {
        if tx.journal.stage != CacheTxStage::CommittingPurge && tx.journal.quarantine_dir.is_some() {
            rollback_rename(&tx.root, &tx.quarantine)?;
            CacheJournal::clear(&tx.root)?;
        }
        return Err(error);
    }
    Ok(CacheCleanReport { schema_version: 1, project_root: display(&tx.root), outcome: CleanOutcome::Cleaned,
        removed_bytes: tx.scan.reclaimable_total_bytes, removed_files: tx.scan.reclaimable_file_count, duration_ms: elapsed(start) })
}

pub fn execute_rebuild(store: &Store, path: &Path, engine: Option<&Path>, clear_readonly: bool, timeout: Duration, cancel: &AtomicBool, progress: impl Fn(CacheProgress)) -> Result<CacheRebuildReport> {
    let start = Instant::now();
    progress(CacheProgress::Preflight);
    let project = open_project(path)?;
    let (install, executable) = install::select(store, &project, engine, Role::Cli)?;
    let id = unique_id()?;
    let (log_dir, stdout, stderr) = open_logs(store, &project.root, &id)?;
    progress(CacheProgress::Logs(log_dir.clone()));
    blocked(&inspect_resolved_cache(&project.root))?;
    if cancel.load(Ordering::Acquire) { return Err(ProjectError::new("RebuildCancelled", "cancelled before isolating the cache")); }
    let mut tx = Transaction::begin(project.root, id, CacheTxMode::Rebuild, clear_readonly, Some(display(&log_dir)), &progress)?;
    let mut command = Command::new(executable);
    let cwd = if tx.root.as_os_str().to_string_lossy().encode_utf16().count() < 248 { &tx.root } else { &install.root };
    install::hide_console(&mut command);
    command.args([std::ffi::OsStr::new("cook"), tx.root.as_os_str(), std::ffi::OsStr::new("--clean")])
        .env(HUB_LOCK_TX, format!("{}:{}", tx.journal.tx_id, std::process::id()))
        .current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::from(stdout)).stderr(Stdio::from(stderr));
    let (cooked, scan) = rebuild(&mut tx, command, &log_dir, timeout, cancel, &progress)?;
    Ok(CacheRebuildReport { schema_version: 1, project_root: display(&tx.root), engine: install.manifest.expected_info(Role::Cli),
        removed_bytes: tx.scan.reclaimable_total_bytes, removed_files: tx.scan.reclaimable_file_count,
        cache_root_bytes: scan.cache_root_bytes, cache_file_count: scan.cache_file_count, subcategories: scan.subcategories,
        textures_cooked: cooked.textures_cooked, meshes_cooked: cooked.meshes_cooked, sprite_atlases_cooked: cooked.sprite_atlases_cooked,
        duration_ms: elapsed(start), log_dir: display(&log_dir) })
}

fn rebuild(tx: &mut Transaction, mut command: Command, log_dir: &Path, timeout: Duration, cancel: &AtomicBool, progress: &impl Fn(CacheProgress)) -> Result<(CacheCookReceipt, CacheInspectionReport)> {
    let outcome = (|| {
        tx.journal.transition(&tx.root, CacheTxStage::Rebuilding)?;
        progress(CacheProgress::Cooking);
        let mut child = command.spawn().map_err(|err| ProjectError::new("CookFailed", format!("start Cook: {err}")))?;
        wait_for_cook(&mut child, timeout, cancel)?;
        progress(CacheProgress::Verifying);
        let cooked = read_cook_receipt(log_dir)?;
        let scan = verify_rebuilt_cache(&tx.root, cooked)?;
        if cancel.load(Ordering::Acquire) { return Err(ProjectError::new("CookFailed", "cancelled before commit")); }
        tx.commit(progress)?;
        Ok((cooked, scan))
    })();
    let Err(error) = outcome else { return outcome; };
    let stderr = log_dir.join("stderr.log");
    if error.code == "CookWaitFailed" || tx.journal.stage == CacheTxStage::CommittingPurge { return Err(ProjectError::at("RebuildRollbackFailed", &stderr, error)); }
    if let Err(restore) = tx.restore(progress) {
        return Err(ProjectError::at("RebuildRollbackFailed", &stderr, format!("{error}; restore: {restore}")));
    }
    let code = if tx.journal.quarantine_dir.is_some() { "RebuildFailedRestored" } else { "RebuildFailedEmpty" };
    Err(ProjectError::at(code, &stderr, error))
}

pub fn execute_recover(path: &Path, action: RecoverAction, clear_readonly: bool, progress: impl Fn(CacheProgress)) -> Result<CacheRecoverReport> {
    progress(CacheProgress::Preflight);
    let root = open_project(path)?.root;
    let scan = inspect_resolved_cache(&root);
    blocked(&scan)?;
    if scan.quarantine_entries.is_empty() && !root.join("Library").join(CACHE_JOURNAL_FILE).exists() {
        return Err(ProjectError::at("QuarantineNotFound", &root, "no cache residue found"));
    }
    let _lock = ExclusiveProjectLock::acquire(&root, ActiveRole::Hub, "Recover", None)?;
    let scan = inspect_resolved_cache(&root);
    blocked(&scan)?;
    let paths = residues(&root, &scan);
    if paths.is_empty() {
        CacheJournal::clear(&root)?;
        return Err(ProjectError::at("QuarantineNotFound", &root, "no cache residue found"));
    }
    match action {
        RecoverAction::Rollback => {
            let path = rollback_candidate(&root, &scan)?.ok_or_else(|| ProjectError::at("RollbackConflict", &root, "no proven complete quarantine or live cache exists"))?;
            preflight_cache_tree(&root, &path, true, false)?;
            progress(CacheProgress::Restoring);
            safe_remove_cache_tree(&root, &root.join("Library/Cache"), clear_readonly)?;
            rollback_rename(&root, &path)?;
        }
        RecoverAction::Purge => {
            for path in &paths { preflight_cache_tree(&root, path, clear_readonly, true)?; }
            let mut journal = CacheJournal::new(unique_id()?, CacheTxMode::Clean, false, clear_readonly, None);
            journal.transition(&root, CacheTxStage::CommittingPurge)?;
            progress(CacheProgress::Committing);
            for path in &paths { safe_remove_cache_tree(&root, path, clear_readonly)?; }
        }
    }
    CacheJournal::clear(&root)?;
    let after = inspect_resolved_cache(&root);
    Ok(CacheRecoverReport { schema_version: 1, project_root: display(&root), action,
        processed_dirs: paths.iter().map(|path| relative_display(&root, path)).collect(), affected_bytes: scan.quarantine_bytes,
        cache_root_bytes: after.cache_root_bytes, cache_file_count: after.cache_file_count })
}

fn elapsed(start: Instant) -> u64 { start.elapsed().as_millis() as u64 }

#[cfg(test)]
#[path = "cache_tx_tests.rs"]
mod tests;
