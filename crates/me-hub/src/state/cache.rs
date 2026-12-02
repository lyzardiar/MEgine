use super::{Effect, Page, State, Update};
use crate::{cache_backend::{self, Action, Backend, Completion, EngineChoice, Health, Inspection, LockState, Phase, REBUILD_TIMEOUT, Request}, launch_runner::Failure};
use me_project::{ProjectError, Role, same_directory};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::{Arc, atomic::{AtomicBool, Ordering}}, thread, time::Instant};

#[derive(Default)]
pub struct Cache {
    pub backend: Backend,
    pub current: Option<(PathBuf, cache_backend::Result<Inspection>)>,
    pub confirm: Option<Action>,
    pub results: HashMap<PathBuf, Finished>,
    pub jobs: HashMap<PathBuf, Job>,
    pub readonly_dismissed: bool,
    pub engine_picker: bool,
    generation: u64,
    scanning: Option<PathBuf>,
    manage_focus: bool,
}

pub struct Finished {
    pub action: Action,
    pub cancelled: bool,
    pub result: cache_backend::Result<Completion>,
}

pub struct Job {
    id: u64,
    pub action: Action,
    pub phase: Phase,
    pub start: Instant,
    displayed_seconds: u64,
    pub cancel: Arc<AtomicBool>,
}

pub(super) enum Event {
    Scan(u64, PathBuf, cache_backend::Result<Inspection>),
    Phase(u64, PathBuf, Phase),
    Done(u64, PathBuf, cache_backend::Result<Completion>),
}

impl Cache {
    pub fn report(&self, root: &Path) -> Option<&Inspection> { self.current.as_ref().filter(|(path, _)| path == root)?.1.as_ref().ok() }
    pub fn failure(&self, root: &Path) -> Option<&Failure> { self.results.get(root)?.result.as_ref().err() }
    pub fn is_running(&self, root: &Path) -> bool { self.jobs.contains_key(root) }
}

impl State {
    pub fn project_engine_choices(&self, project: &me_project::Project) -> Vec<&crate::install::Install> {
        if self.cache.engine_picker { self.snapshot.engines(Role::Cli).into_iter().filter(|engine| engine.matches(project)).collect() }
        else { self.snapshot.project_engines(project) }
    }

    pub fn cache_engine(&self) -> EngineChoice {
        let mut choice = EngineChoice { count: 0, chosen: None };
        let Some(row) = self.selected_row() else { return choice; };
        let Ok(project) = &row.project else { return choice; };
        let matches: Vec<_> = self.snapshot.engines(Role::Cli).into_iter().filter(|engine| engine.matches(project)).collect();
        choice.count = matches.len();
        let preferred = row.entry.engine.as_deref();
        choice.chosen = matches.iter().find(|engine| preferred.is_some_and(|root| root == engine.root || same_directory(root, &engine.root)))
            .or_else(|| (matches.len() == 1).then(|| &matches[0]))
            .map(|engine| (engine.root.clone(), engine.manifest.expected_info(Role::Cli)));
        choice
    }

    pub(super) fn cache_tick(&mut self) -> bool {
        let Some(job) = self.selected.as_ref().and_then(|root| self.cache.jobs.get_mut(root)) else { return false; };
        let seconds = job.start.elapsed().as_secs();
        std::mem::replace(&mut job.displayed_seconds, seconds) != seconds
    }

    pub(super) fn cache_selection_changed(&mut self) {
        self.cache.confirm = None;
        self.cache.readonly_dismissed = false;
        self.cache.engine_picker = false;
        self.cache.manage_focus = false;
        self.scan_cache();
    }

    pub fn scan_cache(&mut self) {
        let backend = self.cache.backend;
        self.cache.generation += 1;
        self.cache.current = None;
        self.cache.scanning = None;
        let Some(root) = self.selected_row().and_then(|row| row.project.as_ref().ok().map(|_| row.entry.root.clone())) else { return; };
        if self.cache.is_running(&root) { return; }
        self.cache.manage_focus |= self.modal.is_none() && self.focus.starts_with("HubCache");
        let (generation, tx, path) = (self.cache.generation, self.tx.clone(), root.clone());
        match thread::Builder::new().name("hub-cache-scan".into()).spawn(move || {
            let report = (backend.inspect)(&path);
            let _ = tx.send(Update::Cache(Box::new(Event::Scan(generation, path, report))));
        }) {
            Ok(_) => self.cache.scanning = Some(root),
            Err(error) => self.cache.current = Some((root, Err(ProjectError::new("CacheIoFailed", error.to_string()).into()))),
        }
    }

    pub fn cache_can(&self, action: Action) -> bool {
        let Some(root) = self.selected.as_deref() else { return false; };
        let Some(report) = self.cache.report(root) else { return false; };
        if self.active.contains(root) || self.cache.is_running(root) || report.lock != LockState::Unlocked ||
            matches!(report.health, Health::ScanIoError | Health::ReparsePointBlocked) || self.cache.failure(root).is_some_and(|failure|
                matches!(failure.error.code.as_str(), "CacheInUse" | "CacheMaintenanceInProgress") || failure.error.code == "ReadOnlyBlocked" && !self.cache.readonly_dismissed) { return false; }
        match action {
            Action::Clean => !report.quarantine_pending && report.reclaimable_files > 0,
            Action::Rebuild => !report.quarantine_pending && self.cache_engine().chosen.is_some(),
            Action::Rollback => report.can_rollback,
            Action::Purge => report.quarantine_bytes != 0 || report.health == Health::QuarantineResidue,
        }
    }

    pub fn cache_manage(&mut self) {
        self.detail = true;
        self.cache.manage_focus = true;
        if self.cache.scanning.as_ref() != self.selected.as_ref() { self.scan_cache(); }
        self.cache_focus();
    }

    fn cache_focus(&mut self) {
        let result = self.selected.as_deref().and_then(|root| self.cache.results.get(root));
        let id = if self.cache_can(Action::Rollback) { "HubCacheRollbackBtn" }
            else if self.cache_can(Action::Purge) { "HubCachePurgeBtn" }
            else if !self.cache.readonly_dismissed && result.is_some_and(|item| item.result.as_ref().is_err_and(|f| f.error.code == "ReadOnlyBlocked")) { "HubCacheClearReadOnlyBtn" }
            else if result.is_some_and(|item| item.result.is_err()) && !self.cache.readonly_dismissed { "HubCacheRetryBtn" }
            else if self.cache_can(Action::Clean) { "HubCacheCleanBtn" }
            else if self.cache_can(Action::Rebuild) { "HubCacheRebuildBtn" }
            else if self.selected.as_deref().and_then(|root| self.cache.report(root)).is_some_and(|r| r.lock != LockState::Unlocked) { "HubCacheRetryBtn" }
            else if self.selected.as_deref().and_then(|root| self.cache.report(root)).is_some_and(|r| !matches!(r.health, Health::ScanIoError | Health::ReparsePointBlocked) && !r.quarantine_pending) && self.cache_engine().chosen.is_none() { "HubCacheBindEngineBtn" }
            else { "HubCacheRescanBtn" };
        self.set_focus(id);
    }

    pub fn cache_escape(&mut self) -> bool {
        if let Some(action) = self.cache.confirm.take() {
            self.set_focus(if action == Action::Clean { "HubCacheCleanBtn" } else { "HubCacheRebuildBtn" });
            return true;
        }
        let readonly = self.selected.as_deref().and_then(|root| self.cache.results.get(root)).filter(|done| done.result.as_ref().is_err_and(|err| err.error.code == "ReadOnlyBlocked"));
        if let Some(item) = readonly.filter(|_| !self.cache.readonly_dismissed) {
            let id = match item.action { Action::Clean => "HubCacheCleanBtn", Action::Rebuild => "HubCacheRebuildBtn", _ => "HubCacheRescanBtn" };
            self.cache.readonly_dismissed = true;
            self.set_focus(id);
            return true;
        }
        false
    }

    pub fn cache_action(&mut self, id: &str) -> Option<Effect> {
        let root = self.selected.clone()?;
        if self.modal.is_some() { return None; }
        let result = self.cache.results.get(&root);
        match id {
            "HubCacheRescanBtn" => self.scan_cache(),
            "HubCacheCleanBtn" | "HubCacheRebuildBtn" => {
                let action = if id == "HubCacheCleanBtn" { Action::Clean } else { Action::Rebuild };
                if self.cache_can(action) { self.cache.confirm = Some(action); self.set_focus("HubCacheConfirmGoBtn"); }
            }
            "HubCacheConfirmGoBtn" => if let Some(action) = self.cache.confirm.take().filter(|action| self.cache_can(*action)) { self.start_cache(root, action, false); },
            "HubCacheConfirmCancelBtn" => { self.cache_escape(); }
            "HubCacheRollbackBtn" if self.cache_can(Action::Rollback) => self.start_cache(root, Action::Rollback, false),
            "HubCachePurgeBtn" if self.cache_can(Action::Purge) => self.start_cache(root, Action::Purge, false),
            "HubCacheRetryBtn" => if let Some(action) = result.filter(|done| done.result.is_err()).map(|done| done.action) { self.start_cache(root, action, false); } else { self.scan_cache(); },
            "HubCacheClearReadOnlyBtn" => if let Some(action) = result.filter(|done| done.result.as_ref().is_err_and(|f| f.error.code == "ReadOnlyBlocked")).map(|done| done.action) { self.start_cache(root, action, true); },
            "HubCacheCancelBtn" => if let Some(job) = self.cache.jobs.get(&root).filter(|job| job.action == Action::Rebuild && job.phase == Phase::Cooking) {
                job.cancel.store(true, Ordering::Release);
                self.set_focus("HubCacheRescanBtn");
            },
            "HubCacheDismissResultBtn" => { self.cache.results.remove(&root); self.cache_focus(); }
            "HubCacheOpenLogBtn" => return result.and_then(|done| match &done.result { Ok(report) => report.log_dir.clone(), Err(failure) => failure.attempt_dir.clone() }).map(Effect::Reveal),
            "HubCacheBindEngineBtn" => {
                if self.cache_engine().count > 1 {
                    self.cache.engine_picker = true;
                    self.engine_menu = true;
                    self.set_focus("HubProjEnginePickBtn");
                } else { self.page = Page::Installs; self.set_focus("HubAddEngineBtn"); }
            }
            _ => {}
        }
        None
    }

    fn start_cache(&mut self, root: PathBuf, action: Action, clear_readonly: bool) {
        let backend = self.cache.backend;
        if self.active.contains(&root) || self.cache.is_running(&root) { return; }
        let engine = if action == Action::Rebuild {
            let Some((path, _)) = self.cache_engine().chosen else { return; };
            Some(path)
        } else { None };
        self.cache.generation += 1;
        let id = self.cache.generation;
        let (store, tx, cancel) = (self.store.clone(), self.tx.clone(), Arc::new(AtomicBool::new(false)));
        let request = Request { root: root.clone(), action, engine, clear_readonly, timeout: REBUILD_TIMEOUT };
        self.cache.results.remove(&root);
        self.cache.readonly_dismissed = false;
        self.cache.jobs.insert(root.clone(), Job { id, action, phase: Phase::Preparing, start: Instant::now(), displayed_seconds: 0, cancel: cancel.clone() });
        self.set_focus("HubCacheRescanBtn");
        let worker = thread::Builder::new().name("hub-cache-maintenance".into()).spawn(move || {
            let result = (backend.run)(&store, &request, &cancel, &|phase| { let _ = tx.send(Update::Cache(Box::new(Event::Phase(id, request.root.clone(), phase)))); });
            let _ = tx.send(Update::Cache(Box::new(Event::Done(id, request.root, result))));
        });
        if let Err(error) = worker { self.accept_cache(Event::Done(id, root, Err(ProjectError::new("CacheIoFailed", error.to_string()).into()))); }
    }

    pub(super) fn accept_cache(&mut self, event: Event) {
        match event {
            Event::Scan(id, root, report) if id == self.cache.generation && self.selected.as_ref() == Some(&root) && !self.cache.is_running(&root) => {
                self.cache.scanning = None;
                self.cache.current = Some((root, report));
                if std::mem::take(&mut self.cache.manage_focus) && self.modal.is_none() && self.focus.starts_with("HubCache") { self.cache_focus(); }
            }
            Event::Phase(id, root, phase) => if let Some(job) = self.cache.jobs.get_mut(&root).filter(|job| job.id == id) {
                job.phase = phase;
                if phase == Phase::Cooking && self.selected.as_ref() == Some(&root) && self.modal.is_none() && self.focus == "HubCacheRescanBtn" { self.set_focus("HubCacheCancelBtn"); }
            },
            Event::Done(id, root, result) if self.cache.jobs.get(&root).is_some_and(|job| job.id == id) => {
                let job = self.cache.jobs.remove(&root).expect("matching maintenance job");
                self.cache.results.insert(root.clone(), Finished { action: job.action, cancelled: job.cancel.load(Ordering::Acquire), result });
                if self.selected.as_ref() == Some(&root) {
                    self.cache.manage_focus = self.focus.starts_with("HubCache") && self.modal.is_none();
                    self.scan_cache();
                    if self.cache.manage_focus { self.cache_focus(); }
                }
            }
            _ => {}
        }
    }
}
