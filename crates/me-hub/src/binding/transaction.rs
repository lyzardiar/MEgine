use super::{Catalog, Change, Draft, Entry, Outcome, Project, ProjectError, Result, Store, changed, draft, project_revision};
use me_project::{PROJECT_FILE, active_lock::{ActiveRole, ExclusiveProjectLock}, atomic_bytes_checked, directory_file_id, pin_plain_directory};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(test)]
mod tests;

// Only the Hub catalog contains installation paths. A failed second switch must not erase the first rollback.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Journal {
    pub(super) previous: Option<Change>,
    pub(super) pending: Option<Pending>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Pending {
    change: Change,
    rollback: bool,
    before: [u8; 32],
    after: [u8; 32],
}

fn finish(entry: &mut Entry, pending: Pending, project: &Project) {
    entry.refresh(project);
    let target = if pending.rollback { &pending.change.old } else { &pending.change.new };
    entry.engine = Some(target.target.root.clone());
    entry.binding = (!pending.rollback).then(|| Box::new(Journal { previous: Some(pending.change), pending: None }));
}

// Resolve a crash on either side of the project rename. Never infer success from the version alone.
// Store::load is read-only; the next locked catalog update persists the recovered view.
pub(crate) fn recover(entry: &mut Entry) {
    let Some(journal) = &mut entry.binding else { return; };
    let Some(pending) = &journal.pending else { return; };
    if directory_file_id(&entry.root).ok() != Some(pending.change.project) { return; }
    let Ok((project, source)) = project_revision(&entry.root) else { return; };
    let revision = *blake3::hash(&source).as_bytes();
    if revision == pending.before {
        journal.pending = None;
        if journal.previous.is_none() { entry.binding = None; }
    } else if revision == pending.after {
        let pending = journal.pending.take().unwrap();
        finish(entry, pending, &project);
    }
}

impl Draft {
    fn recheck(&self, catalog: &Catalog, cancel: &AtomicBool) -> Result<Vec<u8>> {
        if cancel.load(Ordering::Acquire) { return Err(ProjectError::at("Cancelled", &self.root, "engine change cancelled")); }
        let (current, source) = draft(catalog, &self.root, (!self.rollback).then_some(self.to.root.as_path()))?;
        self.verify_files(&current)?;
        Ok(source)
    }
}

pub(crate) fn commit(store: &Store, plan: Draft, cancel: &AtomicBool) -> Result<Outcome> {
    let _pins = [&plan.root, &plan.from.root, &plan.to.root].map(|path| {
        pin_plain_directory(path).map_err(|err| ProjectError::at("EngineBindingChanged", path, err))
    }).into_iter().collect::<Result<Vec<_>>>()?;
    plan.recheck(&store.load()?, cancel)?;
    // Probing processes may take seconds. Do not hold the shared catalog lock during probes.
    plan.probe(cancel)?;
    publish(store, plan, cancel)
}

fn publish(store: &Store, plan: Draft, cancel: &AtomicBool) -> Result<Outcome> {
    if directory_file_id(&plan.root).ok() != Some(plan.change.project) { return Err(changed(&plan.root)); }
    let _project = ExclusiveProjectLock::acquire(&plan.root, ActiveRole::Hub, "ChangeEngine", None)?;
    let _catalog = store.lock()?;
    let mut catalog = store.load()?;
    let source = plan.recheck(&catalog, cancel)?;
    let index = catalog.lookup(&plan.root).ok_or_else(|| changed(&plan.root))?;
    let path = plan.root.join(PROJECT_FILE);
    if path.metadata().map_err(|err| ProjectError::at("ManifestUnreadable", &path, err))?.permissions().readonly() {
        return Err(ProjectError::at("ManifestReadOnly", &path, "the project manifest is read-only"));
    }
    let next = Project::edit_engine_binding(&source, &plan.to.version, plan.pinned.then_some(plan.to.build.as_str()))?;
    if source == next { return Err(changed(&plan.root)); }
    let pending = Pending { change: plan.change.clone(), rollback: plan.rollback, before: plan.revision, after: *blake3::hash(&next).as_bytes() };
    let mut staged = catalog.clone();
    staged.entries[index].binding.get_or_insert_with(Default::default).pending = Some(pending.clone());
    store.commit_locked(&staged)?;

    if let Err(err) = atomic_bytes_checked(&path, &plan.root, &next, true, || {
        if plan.recheck(&catalog, cancel)? != source { return Err(changed(&plan.root)); }
        Ok(())
    }) {
        store.commit_locked(&catalog)?;
        return Err(err);
    }
    let recovery = || ProjectError::at("EngineBindingRecoveryRequired", &plan.root,
        "project binding was written, but the catalog could not be finalized; reload the Hub before editing the project");
    let (project, actual) = project_revision(&plan.root).map_err(|_| recovery())?;
    if actual != next || directory_file_id(&plan.root).ok() != Some(pending.change.project) { return Err(recovery()); }
    finish(&mut catalog.entries[index], pending, &project);
    store.commit_locked(&catalog).map_err(|_| recovery())?;
    Ok(Outcome { root: plan.root, from: plan.from, to: plan.to, rollback: plan.rollback, pinned: plan.pinned })
}
