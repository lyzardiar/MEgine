//! Offline installation. Only an atomic catalogue replacement commits an installation.

use crate::{catalog::{Catalog, Store}, engine_package as pkg, install::{self, Install}};
use me_project::{ENGINE_FILE, EngineManifest, ProjectError, Result, Role, atomic_ron_in, directory_file_id, same_absolute_path, unique_id};
use me_project::cache_paths::to_display_path;
use serde::{Deserialize, Serialize};
use std::{fs, path::{Path, PathBuf}, sync::atomic::{AtomicBool, Ordering}, time::Duration};

mod journal;
mod paths;
mod package;
use journal::{Journal, recover_locked, recover_one, registered};
use paths::{Layout, assert_under_managed_root_is_registered, engine_root, metadata, optional_id, pin_chain, publish_directory, read_plain};
use package::{Package, identity_of_install, tree_fingerprint};
pub use pkg::Identity;

#[derive(Clone, Debug)]
pub struct Preview { pub identity: Identity, pub roles: Vec<Role>, pub target: PathBuf, pub payload_fingerprint: String }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase { Extracting, Verified, Publishing, Registered }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Checkpoint { Extracting, Verified, Renamed, Registered }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub phase: Phase,
    pub bytes_read: u64,
    pub total_bytes: u64,
    pub cancellable: bool,
    pub checkpoint: Option<Checkpoint>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status { Installed, AlreadyInstalled, Cancelled, Failed }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecoveryStatus { RemovedStaging, RolledBack, Completed, Cleared, RecoveryRequired }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Recovery {
    pub attempt_id: String,
    pub identity: Identity,
    pub phase: Phase,
    pub status: RecoveryStatus,
    pub path: PathBuf,
    pub error: Option<ProjectError>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub attempt_id: String,
    pub identity: Option<Identity>,
    pub package_fingerprint: Option<String>,
    pub payload_fingerprint: Option<String>,
    pub phase: Phase,
    pub status: Status,
    pub error: Option<ProjectError>,
    pub path: Option<PathBuf>,
    pub recovery: Vec<Recovery>,
}

impl Report {
    pub fn exit_code(&self) -> u8 {
        match self.status { Status::Installed | Status::AlreadyInstalled => 0, Status::Cancelled => 6,
            Status::Failed if self.error.as_ref().is_some_and(|err| err.code == "InvalidArgument") => 2, Status::Failed => 4 }
    }
}

pub fn preview(store: &Store, package: &Path) -> Result<Preview> { package::preview(store, package) }

pub fn import(store: &Store, path: &Path, cancel: &AtomicBool, progress: impl FnMut(Event)) -> Report {
    run_import(store, path, cancel, progress, || pkg::OpenPackage::open(path))
}

pub(crate) fn destination(store: &Store, identity: &Identity) -> Result<PathBuf> {
    Ok(to_display_path(&target_for(&engine_root(store)?, identity)))
}

pub(crate) fn pin_store(store: &Store) -> Result<Vec<fs::File>> {
    pin_chain(&store.dir, true).map_err(|error| recovery_error(&store.dir, error))
}

pub(crate) fn import_verified(store: &Store, path: &Path, package: pkg::OpenPackage, cancel: &AtomicBool, progress: impl FnMut(Event)) -> Report {
    run_import(store, path, cancel, progress, || Ok(package))
}

pub fn import_confirmed(store: &Store, path: &Path, preview: &Preview, cancel: &AtomicBool, progress: impl FnMut(Event)) -> Report {
    run_import(store, path, cancel, progress, || {
        let package = pkg::OpenPackage::open(path)?;
        let current = package.preview();
        let target = target_for(&engine_root(store)?, &current.identity);
        if current.payload_fingerprint != preview.payload_fingerprint || current.identity != preview.identity || current.roles != preview.roles
            || !same_absolute_path(&target, &preview.target) {
            return Err(ProjectError::at("EnginePackageChanged", path, "preview the current package before installing"));
        }
        Ok(package)
    })
}

pub fn recover(store: &Store) -> Result<Vec<Recovery>> {
    let Some(layout) = Layout::open(store, false)? else { return Ok(Vec::new()); };
    let _operation = layout.lock()?;
    recover_locked(store, &layout)
}

/// Run inside the Store lock, before adding an already verified manual installation.
pub fn check_manual_registration(catalog: &Catalog, install: &Install) -> Result<()> {
    check_manual_candidate(catalog, install, install::bundled_root().as_deref())
}

fn check_manual_candidate(catalog: &Catalog, install: &Install, bundled: Option<&Path>) -> Result<()> {
    if let Some(state) = &catalog.state_dir {
        assert_under_managed_root_is_registered(&Store::new(state.clone()), &install.root, registered(catalog, &install.root, optional_id(&install.root)?))?;
    }
    let identity = identity_of_install(&install.manifest)?;
    for root in known_roots(catalog, bundled) {
        if !same_absolute_path(&root, &install.root) && root_identity(&root).is_ok_and(|other| other == identity) {
            return Err(conflict(&root, "installation identity is already in use"));
        }
    }
    Ok(())
}

fn run_import<P: Package>(store: &Store, path: &Path, cancel: &AtomicBool, progress: impl FnMut(Event), open: impl FnOnce() -> Result<P>) -> Report {
    let mut report = Report { attempt_id: String::new(), identity: None, package_fingerprint: None, payload_fingerprint: None,
        phase: Phase::Extracting, status: Status::Failed, error: None, path: Some(path.to_owned()), recovery: Vec::new() };
    let result = (|| {
        report.attempt_id = unique_id()?;
        if path.as_os_str().is_empty() { return Err(ProjectError::new("InvalidArgument", "a package path is required")); }
        check_cancel(cancel)?;
        let mut package = open()?;
        let input = package.preview();
        report.identity = Some(input.identity.clone());
        report.payload_fingerprint = Some(input.payload_fingerprint.clone());
        check_cancel(cancel)?;
        let layout = Layout::open(store, true)?.expect("create mode returns a layout");
        let _operation = layout.lock()?;
        report.recovery = recover_locked(store, &layout)?;
        let target = target_for(&layout.engines, &input.identity);
        let stage = layout.stage(&report.attempt_id);
        let mut log = Journal { schema_version: 1, attempt_id: report.attempt_id.clone(), identity: input.identity.clone(),
            package_fingerprint: None, payload_fingerprint: input.payload_fingerprint.clone(), phase: Phase::Extracting,
            directory: None, target: target.clone(), state_was_present: state_exists(store)? };
        check_cancel(cancel)?;
        log.write(&layout, false)?;
        let mut transaction = Transaction { store, layout: &layout, log: &mut log, cancel, progress, total: 0, read: 0 };
        let outcome = transaction.execute(&stage, &target, &mut package);
        report.phase = log.phase;
        report.package_fingerprint.clone_from(&log.package_fingerprint);
        match outcome {
            Ok((Status::Installed, path)) => {
                report.phase = Phase::Registered;
                report.path = Some(to_display_path(&path));
                if let Err(err) = log.transition(&layout, Phase::Registered).and_then(|()| log.remove_log(&layout)) {
                    report.recovery.push(deferred(&log, &path, err));
                }
                Ok(Status::Installed)
            }
            Ok((Status::AlreadyInstalled, path)) => {
                report.recovery.push(cleanup(store, &layout, &log)?);
                report.phase = Phase::Registered;
                report.path = Some(to_display_path(&path));
                Ok(Status::AlreadyInstalled)
            }
            Ok(_) => unreachable!("execute returns only installed outcomes"),
            Err(err) => {
                if let Ok(mut record) = Journal::load(&layout, &log.attempt_id) {
                    // In-process rollback can use the ID captured immediately after exclusive mkdir,
                    // even when the following journal update failed. Startup requires durable evidence.
                    if record.phase == Phase::Extracting && record.directory.is_none() { record.directory = log.directory; }
                    match cleanup(store, &layout, &record) {
                        Ok(recovery) => report.recovery.push(recovery),
                        Err(cleanup_err) => {
                            let path = if log.phase == Phase::Publishing { &target } else { &stage };
                            report.recovery.push(deferred(&log, path, cleanup_err.clone()));
                            return Err(recovery_error(path, format!("{err}; {cleanup_err}")));
                        }
                    }
                } else {
                    return Err(recovery_error(&layout.log(&log.attempt_id), err));
                }
                Err(err)
            }
        }
    })();
    match result {
        Ok(status) => report.status = status,
        Err(err) => {
            if err.code == "Cancelled" { report.status = Status::Cancelled; }
            if err.path.is_some() { report.path.clone_from(&err.path); }
            report.error = Some(err);
        }
    }
    report
}

struct Transaction<'a, F> { store: &'a Store, layout: &'a Layout, log: &'a mut Journal, cancel: &'a AtomicBool, progress: F, total: u64, read: u64 }

impl<F: FnMut(Event)> Transaction<'_, F> {
    fn event(&mut self, checkpoint: Option<Checkpoint>) {
        let phase = if checkpoint == Some(Checkpoint::Registered) { Phase::Registered } else { self.log.phase };
        (self.progress)(Event { phase, bytes_read: self.read, total_bytes: self.total, cancellable: matches!(phase, Phase::Extracting | Phase::Verified), checkpoint });
    }

    fn execute(&mut self, stage: &Path, target: &Path, package: &mut impl Package) -> Result<(Status, PathBuf)> {
        fs::create_dir(stage).map_err(|err| ProjectError::at("EngineInstallStagingFailed", stage, err))?;
        self.log.directory = Some(directory_file_id(stage).map_err(|err| recovery_error(stage, err))?);
        self.log.write(self.layout, true)?;
        let mut started = false;
        let cancel = self.cancel;
        let fingerprint = package.extract(stage, cancel, |bytes, total| {
            self.read = bytes;
            self.total = total;
            let checkpoint = (!started && bytes > 0).then_some(Checkpoint::Extracting);
            started |= bytes > 0;
            self.event(checkpoint);
        })?;
        if !started { self.event(Some(Checkpoint::Extracting)); }
        self.log.package_fingerprint = Some(fingerprint);
        check_cancel(self.cancel)?;
        if optional_id(stage)? != self.log.directory { return Err(recovery_error(stage, "staging directory identity changed")); }
        if root_identity(stage)? != self.log.identity { return Err(ProjectError::at("EngineIdentityMismatch", stage, "package and installed manifest identities differ")); }
        package.verify_roles(stage, self.cancel)?;
        check_cancel(self.cancel)?;
        self.require_payload(stage, self.cancel)?;
        self.log.transition(self.layout, Phase::Verified)?;
        self.event(Some(Checkpoint::Verified));
        check_cancel(self.cancel)?;
        self.require_payload(stage, self.cancel)?;

        let bundled = install::bundled_root();
        for _ in 0..3 {
            let existing = matching_root(&load_catalog(self.store)?, target, &self.log.identity, bundled.as_deref())?;
            let existing_id = existing.as_deref().map(|path| check_existing(path, &self.log.identity, &self.log.payload_fingerprint, self.cancel)).transpose()?;
            let state_lock = self.store.lock();
            check_cancel(self.cancel)?;
            let state_lock = state_lock?;
            let mut state = load_catalog(self.store)?;
            if matching_root(&state, target, &self.log.identity, bundled.as_deref())? != existing { continue; }
            check_cancel(self.cancel)?;
            if let Some(path) = existing {
                if optional_id(&path)? != existing_id { return Err(conflict(&path, "existing directory changed during verification")); }
                return Ok((Status::AlreadyInstalled, path));
            }
            let id = optional_id(stage)?.filter(|id| Some(*id) == self.log.directory)
                .ok_or_else(|| recovery_error(stage, "staging identity changed before publication"))?;
            self.log.state_was_present |= state_exists(self.store)?;
            check_cancel(self.cancel)?;
            self.log.transition(self.layout, Phase::Publishing)?;
            check_cancel(self.cancel)?;
            self.event(None);
            let mut waited = false;
            let state_lock = publish_directory(stage, target, id, state_lock, Duration::from_secs(10), || {
                waited = true;
                let lock = self.store.lock()?;
                state = load_catalog(self.store)?;
                if matching_root(&state, target, &self.log.identity, bundled.as_deref())?.is_some() {
                    return Err(conflict(target, "installation identity was registered while waiting to publish"));
                }
                let present = state_exists(self.store)?;
                if self.log.state_was_present && !present {
                    return Err(recovery_error(&self.store.path(), "catalogue disappeared during publication"));
                }
                if present && !self.log.state_was_present {
                    self.log.state_was_present = true;
                    self.log.write(self.layout, true)?;
                }
                Ok(lock)
            })?;
            self.event(Some(Checkpoint::Renamed));
            if optional_id(target)? != self.log.directory { return Err(recovery_error(target, "publication directory identity changed")); }
            if waited { self.require_payload(target, &AtomicBool::new(false))?; }
            let mut current = load_catalog(self.store)?;
            if current.engines != state.engines || self.log.state_was_present && !state_exists(self.store)? {
                return Err(recovery_error(&self.store.path(), "catalogue changed during publication"));
            }
            current.engines.push(to_display_path(target));
            atomic_ron_in(&self.store.path(), &self.layout.scratch, &current, true)?;
            drop(state_lock);
            self.event(Some(Checkpoint::Registered));
            return Ok((Status::Installed, target.to_owned()));
        }
        Err(conflict(target, "installations changed repeatedly during verification; retry"))
    }

    fn require_payload(&self, path: &Path, cancel: &AtomicBool) -> Result<()> {
        let _pins = pin_chain(path, false).map_err(|err| recovery_error(path, err))?;
        if optional_id(path)? != self.log.directory { return Err(recovery_error(path, "staging directory identity changed")); }
        if tree_fingerprint(path, cancel)? != self.log.payload_fingerprint { return Err(ProjectError::at("EnginePackageIntegrityMismatch", path, "installation payload fingerprint changed")); }
        Ok(())
    }
}

fn matching_root(catalog: &Catalog, target: &Path, identity: &Identity, bundled: Option<&Path>) -> Result<Option<PathBuf>> {
    let mut matches = known_roots(catalog, bundled).into_iter().filter(|root| same_absolute_path(root, target) || root_identity(root).is_ok_and(|other| &other == identity));
    let existing = matches.next();
    if matches.next().is_some() { return Err(conflict(target, "multiple installations already claim this identity")); }
    if metadata(target).map_err(|err| conflict(target, err))?.is_some() && !existing.as_ref().is_some_and(|path| same_absolute_path(path, target)) {
        return Err(conflict(target, "destination is occupied by an unregistered directory or file"));
    }
    Ok(existing)
}

fn known_roots(catalog: &Catalog, bundled: Option<&Path>) -> Vec<PathBuf> {
    let mut roots = catalog.engines.clone();
    if let Some(root) = bundled && !roots.iter().any(|known| same_absolute_path(known, root)) { roots.push(root.to_owned()); }
    roots
}

fn root_identity(root: &Path) -> Result<Identity> {
    let path = root.join(ENGINE_FILE);
    let _pins = pin_chain(root, false).map_err(|err| ProjectError::at("EngineUnavailable", root, err))?;
    let text = read_plain(&path, 16 * 1024 * 1024).map_err(|err| ProjectError::at("EngineUnavailable", &path, err))?;
    let manifest: EngineManifest = ron::from_str(&text).map_err(|err| ProjectError::at("EngineIdentityMismatch", &path, err))?;
    identity_of_install(&manifest)
}

fn check_existing(path: &Path, identity: &Identity, fingerprint: &str, cancel: &AtomicBool) -> Result<me_project::DirectoryFileId> {
    let checked = (|| {
        let _pins = pin_chain(path, false).map_err(|err| conflict(path, err))?;
        let id = directory_file_id(path).map_err(|err| conflict(path, err))?;
        if &root_identity(path)? != identity || tree_fingerprint(path, cancel)? != fingerprint { return Err(conflict(path, "existing installation differs from verified package")); }
        Ok(id)
    })();
    checked.map_err(|err: ProjectError| if err.code == "Cancelled" { err } else { conflict(path, err) })
}

fn state_exists(store: &Store) -> Result<bool> { metadata(&store.path()).map(|m| m.is_some()).map_err(|err| recovery_error(&store.path(), err)) }
fn cleanup(store: &Store, layout: &Layout, log: &Journal) -> Result<Recovery> { recover_one(store, layout, log, &load_catalog(store)?) }
fn deferred(log: &Journal, path: &Path, error: ProjectError) -> Recovery { Recovery { error: Some(recovery_error(path, error)), ..log.receipt(RecoveryStatus::RecoveryRequired, path) } }
fn load_catalog(store: &Store) -> Result<Catalog> { store.load().map_err(|err| recovery_error(&store.path(), err)) }
fn recovery_error(path: &Path, error: impl std::fmt::Display) -> ProjectError { ProjectError::at("EngineInstallRecoveryRequired", path, error) }
fn conflict(path: &Path, error: impl std::fmt::Display) -> ProjectError { ProjectError::at("EnginePackageConflict", path, error) }
fn target_for(engines: &Path, identity: &Identity) -> PathBuf { engines.join(package::identity_digest(identity)) }
fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Acquire) { return Err(ProjectError::new("Cancelled", "installation cancelled before publication")); }
    Ok(())
}

#[cfg(test)]
mod tests;
