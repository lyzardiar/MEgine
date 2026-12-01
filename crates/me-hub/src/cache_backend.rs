//! Adapter boundary for the shared cache transaction implementation.

use crate::{cache_tx::{self, CacheBadgeState, CacheProgress, RecoverAction}, catalog::Store, cli::cache_failure, launch_runner::Failure, path_fmt::{clean_error_text, display_path, format_byte_size}};
use me_project::EngineInfo;
pub use me_project::{active_lock::{CacheLockState as LockState, ConflictReason}, cache_inspect::CacheHealthState as Health};
use serde::Serialize;
use std::{cell::RefCell, fs::File, io::Read, path::{Path, PathBuf}, sync::atomic::AtomicBool, time::Duration};

pub const REBUILD_TIMEOUT: Duration = cache_tx::DEFAULT_TIMEOUT;
pub const BACKEND: Backend = Backend { inspect, run };

pub type Result<T> = std::result::Result<T, Failure>;

#[derive(Clone, Copy)]
pub struct Backend {
    pub inspect: fn(&Path) -> Result<Inspection>,
    pub run: fn(&Store, &Request, &AtomicBool, &dyn Fn(Phase)) -> Result<Completion>,
}

impl Default for Backend {
    fn default() -> Self { BACKEND }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action { Clean, Rebuild, Rollback, Purge }

impl Action {
    pub fn label(self) -> &'static str {
        match self { Self::Clean => "Clean", Self::Rebuild => "Rebuild", Self::Rollback => "Restore", Self::Purge => "Purge" }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Request {
    pub root: PathBuf,
    pub action: Action,
    pub engine: Option<PathBuf>,
    pub clear_readonly: bool,
    pub timeout: Duration,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase { Preparing, Cooking, Purging, RollingBack }

#[derive(Clone, Copy, Default)]
pub struct Category { pub bytes: u64, pub files: u64, pub dirty: u64 }

pub struct Inspection {
    // The transaction backend serializes its authoritative report directly.
    pub ron: String,
    pub health: Health,
    pub lock: LockState,
    pub holders: Vec<me_project::active_lock::ActiveSessionRecord>,
    pub can_rollback: bool,
    pub cache_files: u64,
    pub reclaimable_bytes: u64,
    pub reclaimable_files: u64,
    pub quarantine_bytes: u64,
    pub quarantine_pending: bool,
    pub categories: [Category; 4],
    pub layouts_bytes: u64,
    pub unmanaged_bytes: u64,
    pub blocking_path: Option<PathBuf>,
    pub blocking_reason: Option<String>,
}

pub struct Completion {
    pub ron: String,
    pub summary: String,
    pub log_dir: Option<PathBuf>,
}

pub struct EngineChoice {
    pub count: usize,
    pub chosen: Option<(PathBuf, EngineInfo)>,
}

fn emit_ron(value: &impl Serialize) -> Result<String> {
    ron::ser::to_string_pretty(value, ron::ser::PrettyConfig::default())
        .map_err(|error| me_project::ProjectError::new("CacheIoFailed", error.to_string()).into())
}

fn inspect(root: &Path) -> Result<Inspection> {
    let report = cache_tx::inspect_hub_cache(root).map_err(|error| cache_failure(root, error))?;
    let mut categories = [Category::default(); 4];
    use me_project::cache_inspect::CacheSubcategoryKind::*;
    for category in &report.subcategories {
        let index = match category.kind { CookedAssets => 0, SpriteAtlases => 1, EditorFastCache => 2, OtherCacheEntries => 3 };
        categories[index] = Category { bytes: category.bytes, files: category.file_count, dirty: category.dirty_file_count };
    }
    let (blocking_path, blocking_reason) = if let Some(entry) = report.reparse_violations.first() {
        (Some(PathBuf::from(&entry.relative_path)), Some(format!("{:?} · Remove the link outside Hub, then re-scan.", entry.kind)))
    } else if let Some(entry) = report.io_errors.first() {
        (Some(PathBuf::from(&entry.relative_path)), Some(clean_error_text(&entry.message)))
    } else { (None, None) };
    Ok(Inspection { ron: emit_ron(&report)?, health: report.health_state, lock: report.lock_state, holders: report.active_holders,
        can_rollback: report.can_rollback, cache_files: report.cache_file_count, reclaimable_bytes: report.reclaimable_total_bytes,
        reclaimable_files: report.reclaimable_file_count, quarantine_bytes: report.quarantine_bytes,
        quarantine_pending: report.badge_state == CacheBadgeState::QuarantinePending, categories,
        layouts_bytes: report.protected_editor_layouts_bytes, unmanaged_bytes: report.unmanaged_library.bytes,
        blocking_path, blocking_reason })
}

fn run(store: &Store, request: &Request, cancel: &AtomicBool, phase: &dyn Fn(Phase)) -> Result<Completion> {
    let log = RefCell::new(None);
    let progress = |step| match step {
        CacheProgress::Logs(path) => { log.replace(Some(path)); }
        CacheProgress::Preflight | CacheProgress::Quarantining => phase(Phase::Preparing),
        CacheProgress::Cooking => phase(Phase::Cooking),
        CacheProgress::Verifying | CacheProgress::Committing => phase(Phase::Purging),
        CacheProgress::Restoring => phase(Phase::RollingBack),
    };
    let root = &request.root;
    let convert = |error| {
        let mut failure = cache_failure(root, error);
        if matches!(failure.error.code.as_str(), "RebuildFailedRestored" | "RebuildFailedEmpty" | "RebuildRollbackFailed")
            && let Some(path) = log.borrow().as_ref()
        {
            failure.attempt_dir = Some(PathBuf::from(display_path(path)));
            let mut stderr = Vec::new();
            if File::open(path.join("stderr.log")).and_then(|file| file.take(8192).read_to_end(&mut stderr)).is_ok()
                && let Some(detail) = String::from_utf8_lossy(&stderr).lines().find_map(|line| line.strip_prefix("me-cli error: "))
            { failure.error.message = clean_error_text(detail); }
        }
        failure
    };
    let clear = request.clear_readonly;
    let (ron, summary, log_dir) = match request.action {
        Action::Clean => {
            let report = cache_tx::execute_clean(root, clear, progress).map_err(convert)?;
            (emit_ron(&report)?, format!("Cleaned {} ({} files) in {} ms", format_byte_size(report.removed_bytes), report.removed_files, report.duration_ms), None)
        }
        Action::Rebuild => {
            let report = cache_tx::execute_rebuild(store, root, request.engine.as_deref(), clear, request.timeout, cancel, progress).map_err(convert)?;
            (emit_ron(&report)?, format!("Rebuilt {} ({} tex · {} mesh · {} atlas) in {:.1}s", format_byte_size(report.cache_root_bytes),
                report.textures_cooked, report.meshes_cooked, report.sprite_atlases_cooked, report.duration_ms as f64 / 1000.0), Some(report.log_dir.into()))
        }
        action => {
            let operation = if action == Action::Rollback { RecoverAction::Rollback } else { RecoverAction::Purge };
            let report = cache_tx::execute_recover(root, operation, clear, progress).map_err(convert)?;
            let verb = if action == Action::Rollback { "Restored" } else { "Purged" };
            (emit_ron(&report)?, format!("{verb} {} in {} folders", format_byte_size(report.affected_bytes), report.processed_dirs.len()), None)
        }
    };
    Ok(Completion { ron, summary, log_dir })
}
