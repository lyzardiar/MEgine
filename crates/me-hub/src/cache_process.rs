use crate::catalog::Store;
use me_project::{ProjectError, Result, cache_journal::CACHE_OPS_DIR, cache_paths::to_verbatim_fs_path, cache_verify::{COOK_RECEIPT_PREFIX, CacheCookReceipt}};
use std::{fs::{self, File}, io::{BufRead, BufReader}, path::{Path, PathBuf}, process::Child, sync::atomic::{AtomicBool, Ordering}, thread, time::{Duration, Instant}};

pub(super) fn wait_for_cook(child: &mut Child, timeout: Duration, cancel: &AtomicBool) -> Result<()> {
    let start = Instant::now();
    let failure = loop {
        if cancel.load(Ordering::Acquire) { break "Cook cancelled".into(); }
        if start.elapsed() >= timeout { break "Cook timed out".into(); }
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => return Err(ProjectError::new("CookFailed", format!("Cook exited {status}"))),
            Ok(None) => thread::sleep(Duration::from_millis(5).min(timeout.saturating_sub(start.elapsed()))),
            Err(err) => break format!("poll Cook: {err}"),
        }
    };
    let _ = child.kill();
    child.wait().map_err(|err| ProjectError::new("CookWaitFailed", format!("{failure}; wait for Cook: {err}")))?;
    Err(ProjectError::new("CookFailed", failure))
}

pub(super) fn open_logs(store: &Store, root: &Path, id: &str) -> Result<(PathBuf, File, File)> {
    let base = to_verbatim_fs_path(&store.dir).map_err(|err| ProjectError::at("CacheLogFailed", &store.dir, err))?;
    let error = |err: std::io::Error| ProjectError::at("CacheLogFailed", &base, err);
    for ancestor in base.ancestors() {
        match ancestor.canonicalize() {
            Ok(ancestor) => {
                if ancestor.starts_with(root) { return Err(ProjectError::at("CacheLogFailed", &base, "cache operation logs must be outside the project")); }
                break;
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(error(err)),
        }
    }
    let logs = base.join(CACHE_OPS_DIR);
    fs::create_dir_all(&logs).map_err(error)?;
    let logs = logs.canonicalize().map_err(error)?;
    if logs.starts_with(root) { return Err(ProjectError::at("CacheLogFailed", &logs, "cache operation logs must be outside the project")); }
    let dir = logs.join(id);
    fs::create_dir(&dir).map_err(error)?;
    let stdout = File::create_new(dir.join("stdout.log")).map_err(error)?;
    let stderr = File::create_new(dir.join("stderr.log")).map_err(error)?;
    Ok((dir, stdout, stderr))
}

pub(super) fn read_cook_receipt(dir: &Path) -> Result<CacheCookReceipt> {
    let output = dir.join("stdout.log");
    let error = |err: std::io::Error| ProjectError::at("CookFailed", &output, err);
    let mut receipt = None;
    for line in BufReader::new(File::open(&output).map_err(error)?).lines() {
        if let Some(value) = line.map_err(error)?.strip_prefix(COOK_RECEIPT_PREFIX) { receipt = ron::from_str(value).ok(); }
    }
    receipt.ok_or_else(|| ProjectError::at("CookFailed", &output, "Cook did not produce a valid rebuild receipt"))
}
