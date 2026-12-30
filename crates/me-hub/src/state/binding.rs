use super::{Modal, Page, ProjectRow, State, Update, Verified};
use crate::binding::{self, Draft, Outcome, Target};
use me_project::{Project, ProjectError, Result, Role, same_directory};
use std::{path::{Path, PathBuf}, sync::atomic::AtomicBool, thread};

#[cfg(test)]
mod tests;

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct ObservedBinding {
    pub root: PathBuf,
    revision: [u8; 32],
    from: Target,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct BindingIntent {
    pub project: ObservedBinding,
    pub target: Target,
    pub rollback: bool,
}

#[derive(Default)]
pub(super) struct BindingState {
    menu: bool,
    confirmation_id: u64,
    root: Option<PathBuf>,
    refreshing: bool,
    error: Option<(PathBuf, ProjectError)>,
}

impl State {
    pub fn binding_busy(&self) -> bool { self.binding.root.is_some() }

    pub(crate) fn binding_committing(&self) -> bool { self.binding_busy() && !self.binding.refreshing }

    pub fn binding_locked(&self, root: &Path) -> bool { self.binding.root.as_deref() == Some(root) }

    pub(crate) fn binding_error(&self, root: &Path) -> Option<&ProjectError> {
        self.binding.error.as_ref().filter(|(path, _)| path == root).map(|(_, error)| error)
    }

    pub(crate) fn binding_confirmation(&self) -> Option<&Draft> {
        let Some(Modal::Binding { draft, .. }) = &self.modal else { return None; };
        Some(draft)
    }

    pub(crate) fn binding_confirmation_stamp(&self) -> Option<(u64, [u8; 32])> {
        let Some(Modal::Binding { draft, id }) = &self.modal else { return None; };
        Some((*id, draft.token()))
    }

    pub(crate) fn binding_menu_open(&self) -> bool { self.binding.menu }

    pub(crate) fn close_binding_menu(&mut self) -> bool { std::mem::take(&mut self.binding.menu) }

    pub(crate) fn observed_binding(&self, row: &ProjectRow) -> Option<ObservedBinding> {
        if self.state_error.is_some() || self.engine_change_busy() || self.active.contains(&row.entry.root)
            || self.cache.is_running(&row.entry.root) || !self.snapshot.catalog.entries.iter().any(|entry| entry.root == row.entry.root)
        { return None; }
        let project = row.project.as_ref().ok()?;
        let revision = row.manifest_revision?;
        let mut matching = self.snapshot.installs.iter().filter(|item| item.install.as_ref().is_ok_and(|install| install.matches(project)));
        let first = matching.next()?;
        let source = if let Some(second) = matching.next() {
            let preferred = row.entry.engine.as_deref()?;
            [first, second].into_iter().chain(matching).find(|item| {
                item.install.as_ref().is_ok_and(|install| install.root == preferred || same_directory(&install.root, preferred))
            })?
        } else { first };
        Some(ObservedBinding { root: row.entry.root.clone(), revision, from: verified_target(source)? })
    }

    pub(crate) fn binding_targets<'a>(&'a self, project: &'a Project) -> impl Iterator<Item = Target> + 'a {
        self.snapshot.installs.iter().filter(move |item| item.install.as_ref().is_ok_and(|install| {
            project.manifest.engine_build.is_none() || !install.matches(project)
        })).filter_map(verified_target)
    }

    pub(crate) fn binding_rollback_target(&self, row: &ProjectRow, project: &Project) -> Option<Target> {
        let target = binding::rollback_target(&row.entry, project)?;
        self.snapshot.installs.iter().filter_map(verified_target).find(|item| item == &target)
    }

    pub(crate) fn toggle_binding_menu(&mut self, painted: &ObservedBinding) {
        let Some(row) = self.selected_row().filter(|row| self.observed_binding(row).as_ref() == Some(painted)) else { return; };
        if !row.project.as_ref().is_ok_and(|project| self.binding_targets(project).next().is_some()) { return; }
        self.binding.menu = !self.binding.menu;
        self.add_menu = false;
        self.row_menu = None;
        self.engine_menu = false;
        self.cache.engine_picker = false;
        self.set_focus("HubSwitchEngineBtn");
    }

    pub(crate) fn prepare_binding(&mut self, intent: &BindingIntent) {
        if self.page != Page::Projects || self.modal.is_some() || !self.binding_intent_is_current(intent) { return; }
        if !intent.rollback && !self.binding.menu { return; }
        let selection = (!intent.rollback).then_some(intent.target.root.as_path());
        let prepared = binding::prepare(&self.store, &intent.project.root, selection).and_then(|draft| {
            if draft.source_revision() == intent.project.revision && draft.root == intent.project.root
                && draft.from == intent.project.from && draft.to == intent.target && draft.rollback == intent.rollback
            { return Ok(draft); }
            Err(ProjectError::at("EngineBindingChanged", &intent.project.root, "the displayed binding changed. Refresh and select the installation again"))
        });
        self.close_binding_menu();
        self.binding.error = None;
        self.engine_menu = false;
        self.row_menu = None;
        self.cache.confirm = None;
        self.set_focus(binding_action(intent.rollback));
        match prepared {
            Ok(draft) => {
                self.binding.confirmation_id += 1;
                self.modal_error = None;
                self.modal = Some(Modal::Binding { draft: Box::new(draft), id: self.binding.confirmation_id });
                self.set_focus("HubBindingCancel");
            }
            Err(error) => {
                self.binding_failure(intent.project.root.clone(), error);
                self.refresh_snapshot();
            }
        }
    }

    pub(crate) fn cancel_binding(&mut self) {
        let Some(Modal::Binding { draft, .. }) = &self.modal else { return; };
        let action = binding_action(draft.rollback);
        let selected = self.selected.as_deref() == Some(draft.root.as_path());
        self.modal = None;
        self.modal_error = None;
        self.set_focus(if selected { action } else { "HubPinnedOnly" });
    }

    pub(crate) fn confirm_binding(&mut self) {
        let Some(draft) = self.binding_confirmation() else { return; };
        let root = draft.root.clone();
        let rollback = draft.rollback;
        let intent = BindingIntent {
            project: ObservedBinding { root: root.clone(), revision: draft.source_revision(), from: draft.from.clone() },
            target: draft.to.clone(), rollback,
        };
        if self.page != Page::Projects || !self.binding_intent_is_current(&intent) {
            self.cancel_binding();
            self.binding_failure(root, ProjectError::new("EngineBindingChanged", "the displayed binding is no longer current. Refresh and try again"));
            self.refresh_snapshot();
            return;
        }
        let Some(Modal::Binding { draft, .. }) = self.modal.take() else { return; };
        self.modal_error = None;
        self.binding.root = Some(root.clone());
        self.active.insert(root);
        self.notice = if rollback { "Verifying engine rollback…" } else { "Verifying engine switch…" }.into();
        self.set_focus("HubOpenEditorBtn");
        let (store, tx) = (self.store.clone(), self.tx.clone());
        let worker = thread::Builder::new().name("hub-engine-binding".into()).spawn(move || {
            let result = binding::commit(&store, *draft, &AtomicBool::new(false));
            let _ = tx.send(Update::Binding(Box::new(result)));
        });
        if let Err(error) = worker { self.accept_binding(Err(ProjectError::new("EngineBindingFailed", error.to_string()))); }
    }

    fn binding_intent_is_current(&self, intent: &BindingIntent) -> bool {
        let Some(row) = self.selected_row().filter(|row| self.observed_binding(row).as_ref() == Some(&intent.project)) else { return false; };
        let Ok(project) = &row.project else { return false; };
        if intent.rollback { self.binding_rollback_target(row, project).as_ref() == Some(&intent.target) }
        else { self.binding_targets(project).any(|target| target == intent.target) }
    }

    fn binding_failure(&mut self, root: PathBuf, error: ProjectError) {
        self.notice = error.to_string();
        self.binding.error = Some((root, error));
    }

    pub(super) fn accept_binding(&mut self, result: Result<Outcome>) {
        let Some(root) = self.binding.root.clone() else { return; };
        match result {
            Ok(outcome) => {
                self.queued_retries.remove(&root);
                self.requests.remove(&root);
                self.retry_engines.remove(&root);
                self.timeouts.remove(&root);
                self.diagnostics.remove(&root);
                self.cache.results.remove(&root);
                self.notice = format!("{} · {} [{}]", if outcome.rollback { "Engine restored" } else { "Engine switched" }, outcome.to.version, outcome.to.build);
            }
            Err(error) => self.binding_failure(root, error),
        }
        self.binding.refreshing = true;
        self.refresh_snapshot();
    }

    pub(super) fn finish_binding_refresh(&mut self) {
        if !std::mem::take(&mut self.binding.refreshing) { return; }
        let Some(root) = self.binding.root.take() else { return; };
        self.active.remove(&root);
        if self.selected.as_ref() == Some(&root) { self.cache_selection_changed(); }
    }
}

fn binding_action(rollback: bool) -> &'static str { if rollback { "HubRollbackEngineBtn" } else { "HubSwitchEngineBtn" } }

fn verified_target(item: &Verified) -> Option<Target> {
    let install = item.install.as_ref().ok()?;
    let all_required = super::ROLES.iter().enumerate().all(|(index, role)| {
        (*role == Role::Player && install.manifest.executable(*role).is_none()) || item.roles.get(index).is_some_and(Result::is_ok)
    });
    all_required.then(|| Target::of(install))
}
