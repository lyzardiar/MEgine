use super::{Identity, Phase, Recovery, RecoveryStatus, load_catalog, recovery_error, target_for, tree_fingerprint};
use super::paths::{Layout, checked_remove, metadata, optional_id, pin_chain, read_plain};
use crate::catalog::{Catalog, Store};
use me_project::{DirectoryFileId, Result, atomic_ron_in, directory_file_id, open_plain_file, same_absolute_path};
use me_project::cache_paths::to_display_path;
use serde::{Deserialize, Serialize};
use std::{fs, path::{Path, PathBuf}, sync::atomic::AtomicBool};

#[derive(Serialize, Deserialize)]
pub(super) struct Journal {
    pub schema_version: u32,
    pub attempt_id: String,
    pub identity: Identity,
    pub package_fingerprint: Option<String>,
    pub payload_fingerprint: String,
    pub phase: Phase,
    pub directory: Option<DirectoryFileId>,
    pub target: PathBuf,
    pub state_was_present: bool,
}

impl Journal {
    pub fn load(layout: &Layout, attempt: &str) -> Result<Self> {
        let path = layout.log(attempt);
        let text = read_plain(&path, 64 * 1024 * 1024).map_err(|err| recovery_error(&path, err))?;
        let log: Self = ron::from_str(&text).map_err(|err| recovery_error(&path, err))?;
        let fingerprint = |value: &str| value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
        if log.schema_version != 1 || log.attempt_id != attempt || !same_absolute_path(&log.target, &target_for(&layout.engines, &log.identity))
            || !fingerprint(&log.payload_fingerprint) || log.package_fingerprint.as_deref().is_some_and(|value| !fingerprint(value))
            || (log.phase != Phase::Extracting && (log.directory.is_none() || log.package_fingerprint.is_none()))
        {
            return Err(recovery_error(&path, "inconsistent transaction record"));
        }
        Ok(log)
    }

    pub fn write(&self, layout: &Layout, replace: bool) -> Result<()> {
        let path = layout.log(&self.attempt_id);
        if replace { open_plain_file(&path, false, false).map_err(|err| recovery_error(&path, err))?; }
        atomic_ron_in(&path, &layout.scratch, self, replace)
    }

    pub fn transition(&mut self, layout: &Layout, phase: Phase) -> Result<()> {
        let previous = self.phase;
        self.phase = phase;
        if let Err(err) = self.write(layout, true) { self.phase = previous; return Err(err); }
        Ok(())
    }

    pub fn remove_log(&self, layout: &Layout) -> Result<()> {
        let path = layout.log(&self.attempt_id);
        fs::remove_file(&path).map_err(|err| recovery_error(&path, err))
    }

    pub fn receipt(&self, status: RecoveryStatus, path: &Path) -> Recovery {
        Recovery { attempt_id: self.attempt_id.clone(), identity: self.identity.clone(), phase: self.phase, status, path: to_display_path(path), error: None }
    }
}

pub(super) fn recover_locked(store: &Store, layout: &Layout) -> Result<Vec<Recovery>> {
    let attempts = layout.attempts()?;
    let pending = layout.pending_writes()?;
    let initial = load_catalog(store)?;
    let logs: Vec<_> = attempts.iter().map(|attempt| Journal::load(layout, attempt)).collect::<Result<_>>()?;
    let recovered = logs.iter().map(|log| recover_one(store, layout, log, &initial)).collect::<Result<_>>()?;
    for (path, id) in pending { checked_remove(&path, id)?; }
    Ok(recovered)
}

pub(super) fn recover_one(store: &Store, layout: &Layout, log: &Journal, snapshot: &Catalog) -> Result<Recovery> {
    if log.state_was_present && metadata(&store.path()).map_err(|err| recovery_error(&store.path(), err))?.is_none() {
        return Err(recovery_error(&store.path(), "transaction expected a pre-existing catalogue"));
    }
    // Never operate on the spelling supplied in the log. Reconstruct the controlled paths.
    let stage = layout.stage(&log.attempt_id);
    let target = target_for(&layout.engines, &log.identity);
    let stage_id = optional_id(&stage)?;
    let stage_registered = registered(snapshot, &stage, stage_id);
    if stage_registered || stage_id.is_some() && stage_id != log.directory {
        return Err(recovery_error(&stage, "staging directory does not match its transaction"));
    }
    let (status, path, remove) = match log.phase {
        Phase::Extracting | Phase::Verified => {
            if stage_id.is_some() && log.phase == Phase::Verified { check_payload(&stage, log)?; }
            if log.directory.is_some() && optional_id(&target).is_ok_and(|id| id == log.directory) {
                return Err(recovery_error(&target, "published directory has no publishing intent"));
            }
            (if stage_id.is_some() { RecoveryStatus::RemovedStaging } else { RecoveryStatus::Cleared }, &stage, stage_id)
        }
        Phase::Publishing | Phase::Registered => {
            let target_id = optional_id(&target)?;
            let target_registered = registered(snapshot, &target, target_id);
            if target_id.is_some() && (target_id != log.directory || stage_id.is_some()) || target_registered && target_id.is_none()
                || log.phase == Phase::Registered && !target_registered
            {
                return Err(recovery_error(&target, "publication evidence disagrees with the catalogue or directory identity"));
            }
            if target_id.is_some() {
                check_payload(&target, log)?;
                if target_registered { (RecoveryStatus::Completed, &target, None) }
                else { (RecoveryStatus::RolledBack, &target, target_id) }
            } else if stage_id.is_some() {
                check_payload(&stage, log)?;
                (RecoveryStatus::RemovedStaging, &stage, stage_id)
            } else { (RecoveryStatus::Cleared, &target, None) }
        }
    };
    // Confirm the same roots under the catalogue lock. Other writers may have updated projects.
    let state_lock = store.lock().map_err(|err| recovery_error(&store.path(), err))?;
    if load_catalog(store)?.engines != snapshot.engines { return Err(recovery_error(&store.path(), "engine registrations changed during recovery; retry")); }
    // The operation lock serializes managed publications. Manual registration refuses unowned managed paths.
    drop(state_lock);
    if let Some(id) = remove { checked_remove(path, id)?; }
    log.remove_log(layout)?;
    Ok(log.receipt(status, path))
}

fn check_payload(path: &Path, log: &Journal) -> Result<()> {
    let _pins = pin_chain(path, false).map_err(|err| recovery_error(path, err))?;
    if optional_id(path)? != log.directory { return Err(recovery_error(path, "directory identity changed during verification")); }
    if tree_fingerprint(path, &AtomicBool::new(false)).map_err(|err| recovery_error(path, err))? != log.payload_fingerprint {
        return Err(recovery_error(path, "payload fingerprint disagrees with transaction"));
    }
    Ok(())
}

pub(super) fn registered(catalog: &Catalog, path: &Path, id: Option<DirectoryFileId>) -> bool {
    catalog.engines.iter().any(|known| same_absolute_path(known, path) || id.is_some_and(|id| {
        let Ok(_pins) = pin_chain(known, false) else { return false; };
        directory_file_id(known).is_ok_and(|known| known == id)
    }))
}
