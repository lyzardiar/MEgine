//! Maps the shared offline transaction service to the Installs worker state.

use crate::{catalog::Store, engine_package::OpenPackage, offline_install as txn,
    state::offline::{Backend, Event, Failure, Outcome, Phase, Preview, PreviewResult, Report}};
use me_project::ProjectError;
use std::{path::Path, sync::atomic::{AtomicBool, Ordering}};

pub(super) struct Transaction;

impl Backend for Transaction {
    fn preview(&self, store: &Store, path: &Path) -> PreviewResult {
        let preview = txn::preview(store, path).map_err(|error| Failure::new(error, Some(path.to_owned())))?;
        let id = preview.identity;
        Ok(Preview { package: path.to_owned(), destination: preview.target, engine_version: id.engine_version, build_id: id.build_id,
            host_os: id.host_os, host_arch: id.host_arch, roles: preview.roles, fingerprint: preview.payload_fingerprint })
    }

    fn import(&self, store: &Store, confirmed: &Preview, cancel: &AtomicBool, publish: &mut dyn FnMut(Event)) -> Report {
        if cancel.load(Ordering::Acquire) { return Ok(Outcome::Cancelled); }
        // Keep the package's read-only handle open while the transaction opens its reader.
        let pinned = OpenPackage::open(&confirmed.package);
        if cancel.load(Ordering::Acquire) { return Ok(Outcome::Cancelled); }
        let pinned = pinned.map_err(|error| Failure::new(error, Some(confirmed.package.clone())))?;
        let current = pinned.preview();
        if current.payload_fingerprint != confirmed.fingerprint || current.identity.engine_version != confirmed.engine_version
            || current.identity.build_id != confirmed.build_id || current.identity.host_os != confirmed.host_os || current.identity.host_arch != confirmed.host_arch
            || current.roles != confirmed.roles {
            let error = ProjectError::at("EnginePackageChanged", &confirmed.package, "preview the current package before installing");
            return Err(Failure::new(error, Some(confirmed.package.clone())));
        }
        let mut previous = None;
        let report = txn::import(store, &confirmed.package, cancel, |event| {
            let state = (event.phase, event.cancellable);
            if previous != Some(state) {
                publish(Event::Phase { phase: phase(event.phase), cancellable: event.cancellable });
                previous = Some(state);
            }
            if event.phase == txn::Phase::Extracting && event.total_bytes > 0 {
                publish(Event::Bytes { done: event.bytes_read, total: event.total_bytes });
            }
        });
        drop(pinned);
        let recovery = report.recovery.into_iter().find_map(recovery_error);
        match report.status {
            txn::Status::Installed => Ok(Outcome::Installed { recovery }),
            txn::Status::AlreadyInstalled => Ok(Outcome::AlreadyInstalled { recovery }),
            txn::Status::Cancelled => Ok(Outcome::Cancelled),
            txn::Status::Failed => Err(Failure { error: report.error.unwrap_or_else(|| ProjectError::new("EngineInstallFailed", "transaction reported a failure")),
                path: report.path, phase: Some(phase(report.phase)) }),
        }
    }

    fn recover(&self, store: &Store) -> Report {
        let recovery = txn::recover(store).map_err(|error| Failure::new(error, Some(store.dir.join("engines"))))?;
        let summary = recovery.iter().map(|item| match item.status {
            txn::RecoveryStatus::RemovedStaging => "Removed staging",
            txn::RecoveryStatus::RolledBack => "Rolled back unfinished installation",
            txn::RecoveryStatus::Completed => "Preserved registered installation",
            txn::RecoveryStatus::Cleared => "Cleared completed transaction record",
            txn::RecoveryStatus::RecoveryRequired => "Recovery required",
        }).collect::<Vec<_>>().join(" · ");
        if let Some(failure) = recovery.into_iter().find_map(recovery_error) { return Err(failure); }
        Ok(Outcome::Recovered(summary))
    }
}

fn phase(phase: txn::Phase) -> Phase {
    match phase { txn::Phase::Extracting => Phase::Extracting, txn::Phase::Verified => Phase::Verified,
        txn::Phase::Publishing => Phase::Publishing, txn::Phase::Registered => Phase::Registered }
}

fn recovery_error(recovery: txn::Recovery) -> Option<Failure> {
    if recovery.status != txn::RecoveryStatus::RecoveryRequired { return None; }
    let error = recovery.error.unwrap_or_else(|| ProjectError::at("EngineInstallRecoveryRequired", &recovery.path, "operator review required"));
    Some(Failure { error, path: Some(recovery.path), phase: Some(phase(recovery.phase)) })
}
