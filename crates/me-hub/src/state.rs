use crate::{catalog::{Catalog, Entry, Store, import_project}, cli::{add_engine, add_scan}, install::{Install, ROLES, roots}, launch_runner::{Attempt, Failure, Poll, Request, resolve_scene}};
use me_platform::ImeState;
use me_project::{Project, ProjectError, Result, Role};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, sync::{Arc, atomic::{AtomicBool, AtomicU64, Ordering}, mpsc}, thread};

mod new_project;
mod retry;
mod binding;
#[cfg(test)]
mod pinning_tests;
mod cache;
pub(crate) mod offline;
mod offline_tx;
pub(crate) mod online;

pub use new_project::Draft;
pub(crate) use binding::{BindingIntent, ObservedBinding};

#[cfg(test)]
#[path = "state/retry_tests.rs"]
mod retry_tests;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page { Projects, Installs, Scans }

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Prompt { ImportFolder, ImportManifest, Scan, Engine, OfflinePackage, Relocate, Scene, Remove }

impl Prompt {
    pub fn title(self) -> &'static str {
        match self {
            Self::ImportFolder => "Add Project Folder", Self::ImportManifest => "Add meproject.ron",
            Self::Scan => "Add Scan Folder", Self::Engine => "Locate Engine Installation", Self::Relocate => "Relocate Project",
            Self::Scene => "Choose Startup Scene", Self::Remove => "Remove Project Record",
            Self::OfflinePackage => "Import Offline Package",
        }
    }

    pub fn picks_folder(self) -> bool { !matches!(self, Self::ImportManifest | Self::Scene | Self::Remove | Self::OfflinePackage) }
}

pub enum Modal {
    New(Draft),
    Path { kind: Prompt, value: String, duplicate: bool },
    Binding { draft: Box<crate::binding::Draft>, id: u64 },
}

pub struct Verified {
    pub root: PathBuf,
    pub install: Result<Install>,
    pub roles: Vec<Result<PathBuf>>,
}

#[derive(Default)]
pub struct Snapshot {
    pub catalog: Catalog,
    pub recent: Vec<ProjectRow>,
    pub discovered: Vec<ProjectRow>,
    pub installs: Vec<Verified>,
    pub warnings: Vec<String>,
}

mod project_row;
pub use project_row::ProjectRow;

impl Snapshot {
    fn load(store: &Store) -> Result<Self> {
        let mut catalog = store.load_recovering()?;
        let (discovered, warnings) = catalog.discover();
        catalog.sorted();
        let recent = catalog.entries.iter().cloned().map(ProjectRow::read).collect();
        let discovered = discovered.into_iter().map(ProjectRow::read).collect();
        let installs = roots(store)?.into_iter().map(|root| {
            let install = Install::load(&root);
            let roles = install.as_ref().map_or_else(|_| Vec::new(), |install| ROLES.iter().map(|role| install.verify(*role)).collect());
            Verified { root, install, roles }
        }).collect();
        Ok(Self { catalog, recent, discovered, installs, warnings })
    }

    pub fn project_engines(&self, project: &Project) -> Vec<&Install> {
        self.installs.iter().filter_map(|item| {
            let install = item.install.as_ref().ok()?;
            (install.matches(project) && [0, 2].iter().any(|index| item.roles.get(*index).is_some_and(Result::is_ok))).then_some(install)
        }).collect()
    }

    pub fn engines(&self, role: Role) -> Vec<&Install> {
        let index = ROLES.iter().position(|candidate| *candidate == role).expect("engine role");
        self.installs.iter().filter_map(|item| {
            let install = item.install.as_ref().ok()?;
            (item.roles.get(index).is_some_and(Result::is_ok)).then_some(install)
        }).collect()
    }
}

pub enum Effect { Browse(bool), BrowseOfflinePackage, Reveal(PathBuf), Minimize, Maximize, Close, Drag }

enum RetryEngine { Rebound(PathBuf), Verified }

pub struct State {
    pub store: Store,
    pub snapshot: Snapshot,
    pub page: Page,
    pub query: String,
    pub selected: Option<PathBuf>,
    pub focus: String,
    pub ime: ImeState,
    pub replace_text: bool,
    pub modal: Option<Modal>,
    pub add_menu: bool,
    pub engine_menu: bool,
    binding: binding::BindingState,
    pub row_menu: Option<PathBuf>,
    pub state_error: Option<ProjectError>,
    pub projects_loading: bool,
    pub notice: String,
    pub modal_error: Option<ProjectError>,
    pub offset: usize,
    pub detail: bool,
    pub detail_offset: usize,
    pub headless: bool,
    pub active: HashSet<PathBuf>,
    pub cache: cache::Cache,
    pub offline: offline::Offline,
    pub online: online::Online,
    pub engine_registration_running: bool,
    pub timeouts: HashSet<PathBuf>,
    pub diagnostics: HashMap<PathBuf, Failure>,
    requests: HashMap<PathBuf, Request>,
    attempts: HashMap<PathBuf, (Attempt, u64)>,
    scene_overrides: HashMap<PathBuf, PathBuf>,
    scene_prompt_root: Option<PathBuf>,
    retry_engines: HashMap<PathBuf, RetryEngine>,
    queued_retries: HashSet<PathBuf>,
    verifying_engines: bool,
    verified_generation: u64,
    generation: u64,
    refresh_in_flight: Arc<AtomicBool>,
    refresh_pending: Arc<AtomicBool>,
    refresh_latest_gen: Arc<AtomicU64>,
    tx: mpsc::Sender<Update>,
    rx: mpsc::Receiver<Update>,
}

enum Update {
    Refresh(u64, Box<Result<Snapshot>>),
    Created(Result<Project>, Option<PathBuf>),
    Attempt(PathBuf, u64, Box<std::result::Result<Attempt, Failure>>),
    Engine(Result<Install>),
    Cache(Box<cache::Event>),
    Offline(Box<offline::Message>),
    Online(Box<online::Message>),
    Binding(Box<Result<crate::binding::Outcome>>),
}

impl State {
    pub fn new(store: Store, headless: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        // Keep the initial synchronous read so frame-0 callers and tests (`headless_ui.rs`,
        // `headless_polish.rs`, `pinning_tests.rs`) observe `state_error` and `projects_loading`
        // immediately before polling the background `load_recovering()` snapshot.
        let state_error = store.load().err();
        let projects_loading = state_error.is_none();
        let mut state = Self { store, snapshot: Snapshot::default(), page: Page::Projects, query: String::new(), selected: None,
            focus: String::new(), ime: ImeState::default(), replace_text: false, modal: None, add_menu: false, engine_menu: false,
            row_menu: None, state_error, projects_loading, notice: String::new(), modal_error: None, offset: 0, detail: true, detail_offset: 0, headless,
            active: HashSet::new(), cache: cache::Cache::default(), offline: offline::Offline::default(), online: online::Online::default(), engine_registration_running: false, binding: binding::BindingState::default(),
            timeouts: HashSet::new(), diagnostics: HashMap::new(), requests: HashMap::new(),
            attempts: HashMap::new(), scene_overrides: HashMap::new(), scene_prompt_root: None, retry_engines: HashMap::new(),
            queued_retries: HashSet::new(), verifying_engines: false, verified_generation: 0, generation: 0,
            refresh_in_flight: Arc::new(AtomicBool::new(false)),
            refresh_pending: Arc::new(AtomicBool::new(false)),
            refresh_latest_gen: Arc::new(AtomicU64::new(0)),
            tx, rx };
        state.refresh_snapshot();
        if !headless && state.state_error.is_none() { state.recover_offline(); }
        state
    }

    pub fn refresh(&mut self) {
        self.verifying_engines = true;
        if self.selected.as_deref().is_none_or(|root| !self.binding_locked(root)) { self.scan_cache(); }
        self.refresh_snapshot();
    }

    fn refresh_snapshot(&mut self) {
        self.generation += 1;
        self.refresh_latest_gen.store(self.generation, Ordering::SeqCst);
        self.refresh_pending.store(true, Ordering::SeqCst);
        if self.refresh_in_flight.swap(true, Ordering::SeqCst) {
            return;
        }
        let (store, tx, latest_gen, in_flight, pending) = (
            self.store.clone(),
            self.tx.clone(),
            Arc::clone(&self.refresh_latest_gen),
            Arc::clone(&self.refresh_in_flight),
            Arc::clone(&self.refresh_pending),
        );
        thread::spawn(move || loop {
            pending.store(false, Ordering::SeqCst);
            let run_gen = latest_gen.load(Ordering::SeqCst);
            let snapshot = Snapshot::load(&store);
            if tx.send(Update::Refresh(run_gen, Box::new(snapshot))).is_err() {
                in_flight.store(false, Ordering::SeqCst);
                break;
            }
            if pending.load(Ordering::SeqCst) {
                continue;
            }
            in_flight.store(false, Ordering::SeqCst);
            if pending.load(Ordering::SeqCst) && !in_flight.swap(true, Ordering::SeqCst) {
                continue;
            }
            break;
        });
    }

    pub fn poll(&mut self) -> bool {
        let mut redraw = self.cache_tick();
        while let Ok(update) = self.rx.try_recv() {
            redraw = true;
            match update {
                Update::Refresh(id, snapshot) if id == self.generation => self.accept_refresh(id, *snapshot),
                Update::Refresh(..) => {}
                Update::Created(Ok(project), engine) => {
                    self.modal = None;
                    self.modal_error = None;
                    self.page = Page::Projects;
                    self.query.clear();
                    self.offset = 0;
                    self.set_focus("HubNewProjectBtn");
                    self.notice = format!("Created {}", project.manifest.name);
                    self.select(project.root.clone());
                    self.refresh_snapshot();
                    if let Some(engine) = engine {
                        self.start(Request { root: project.root, role: Role::Editor, engine: Some(engine), scene: None, headless: self.headless });
                    }
                }
                Update::Created(Err(error), _) => {
                    self.modal_error = Some(error);
                    if let Some(Modal::New(draft)) = &mut self.modal { draft.busy = false; }
                }
                Update::Attempt(key, generation, result) => match *result {
                    Ok(attempt) => { self.attempts.insert(key, (attempt, generation)); }
                    Err(error) => self.failed(key, error, generation),
                },
                Update::Engine(Ok(install)) => {
                    self.engine_registration_running = false;
                    self.modal = None;
                    self.notice = format!("Verified {} [{}]", install.manifest.engine_version, install.manifest.build_id);
                    self.refresh();
                }
                Update::Engine(Err(error)) => { self.engine_registration_running = false; self.notice = error.to_string(); }
                Update::Cache(event) => self.accept_cache(*event),
                Update::Offline(message) => self.accept_offline(*message),
                Update::Online(message) => self.accept_online(*message),
                Update::Binding(result) => self.accept_binding(*result),
            }
        }

        let mut completed = Vec::new();
        for (root, (attempt, generation)) in &mut self.attempts {
            if self.timeouts.contains(root) { continue; }
            match attempt.poll() {
                Poll::Pending => {}
                Poll::Timeout => {
                    self.timeouts.insert(root.clone());
                    self.diagnostics.insert(root.clone(), attempt.failure("StartupTimeout", "Waiting for the child to report Ready"));
                    redraw = true;
                }
                Poll::Finished(result) => completed.push((root.clone(), *generation, result)),
            }
        }
        for (root, generation, result) in completed {
            redraw = true;
            self.attempts.remove(&root);
            match result {
                Ok(report) => {
                    self.active.remove(&root);
                    self.requests.remove(&root);
                    self.retry_engines.remove(&root);
                    self.notice = format!("Ready · {} · PID {}", report.role.flag(), report.pid);
                    self.refresh_snapshot();
                }
                Err(error) => self.failed(root, error, generation),
            }
        }
        redraw
    }

    fn accept_refresh(&mut self, id: u64, snapshot: Result<Snapshot>) {
        self.projects_loading = false;
        let verifying = std::mem::take(&mut self.verifying_engines);
        match snapshot {
            Ok(snapshot) => {
                let needs_scan = self.selected_row().is_none();
                self.update_project_rows(|state| state.snapshot = snapshot);
                self.state_error = None;
                if verifying { self.verified_generation = id; }
                if needs_scan && let Some(index) = self.selected.as_deref().and_then(|root| self.visible_index(root)) {
                    // Creation/import selects a path before the new snapshot contains it.
                    // Restoring the old first row here can hide the newly selected project.
                    if self.project_focus().is_none() { self.offset = index; }
                    self.scan_cache();
                }
                let roots: Vec<_> = self.diagnostics.keys().filter(|root| verifying || self.retry_engines.contains_key(*root)).cloned().collect();
                for root in roots { self.recheck_retry_engine(&root); }
            }
            Err(error) => self.state_error = Some(error),
        }
        self.finish_binding_refresh();
        for root in std::mem::take(&mut self.queued_retries) {
            if self.visible_rows().any(|(_, row)| row.entry.root == root) { self.retry_project(&root); }
        }
    }

    pub fn select(&mut self, path: PathBuf) {
        let changed = self.selected.as_ref() != Some(&path);
        if changed {
            self.row_menu = None;
            self.engine_menu = false;
            self.close_binding_menu();
            self.detail_offset = 0;
        }
        self.selected = Some(path);
        self.detail = true;
        if changed { self.cache_selection_changed(); }
    }

    pub fn rows(&self, recent: bool) -> impl Iterator<Item = &ProjectRow> {
        let query = self.query.to_lowercase();
        let pinned_only = self.snapshot.catalog.pinned_only;
        let rows = if recent { &self.snapshot.recent } else { &self.snapshot.discovered };
        rows.iter().filter(move |row| (!pinned_only || (recent && row.entry.pinned))
            && (query.is_empty() || row.entry.name.to_lowercase().contains(&query) || row.entry.root.to_string_lossy().to_lowercase().contains(&query)))
    }

    pub fn visible_rows(&self) -> impl Iterator<Item = (bool, &ProjectRow)> {
        self.rows(true).map(|row| (true, row)).chain(self.rows(false).map(|row| (false, row)))
    }

    pub fn selected_row(&self) -> Option<&ProjectRow> {
        let selected = self.selected.as_ref()?;
        self.visible_rows().map(|(_, row)| row).find(|row| &row.entry.root == selected)
    }

    fn visible_index(&self, root: &Path) -> Option<usize> {
        self.visible_rows().position(|(_, row)| row.entry.root == root)
    }

    fn project_focus(&self) -> Option<(&str, &Path)> {
        let (action, index) = self.focus.rsplit_once('_')?;
        if !action.starts_with("Proj") { return None; }
        let (_, row) = self.visible_rows().nth(index.parse().ok()?)?;
        Some((action, &row.entry.root))
    }

    fn update_project_rows(&mut self, update: impl FnOnce(&mut Self)) {
        let indexed_focus = self.project_focus().map(|(action, root)| (action.to_owned(), root.to_owned()));
        let anchor = self.visible_rows().nth(self.offset).map(|(_, row)| row.entry.root.clone());
        update(self);

        self.offset = anchor.and_then(|root| self.visible_index(&root)).unwrap_or(0);
        if self.row_menu.as_deref().is_some_and(|root| self.visible_index(root).is_none()) {
            self.row_menu = None;
            self.offset = 0;
        }
        if self.selected.is_some() && self.selected_row().is_none() {
            self.clear_project_selection();
        }
        if let Some((action, root)) = indexed_focus {
            if let Some(index) = self.visible_index(&root) {
                let action = if action.starts_with("ProjMenu") && self.row_menu.as_ref() != Some(&root) { "ProjMenu" } else { &action };
                let focus = format!("{action}_{index}");
                if self.focus != focus || self.offset > index {
                    self.offset = index;
                    self.set_focus(&focus);
                }
            } else {
                self.offset = 0;
                self.set_focus("HubPinnedOnly");
            }
        }
    }

    fn clear_project_selection(&mut self) {
        self.selected = None;
        self.row_menu = None;
        self.engine_menu = false;
        self.close_binding_menu();
        self.detail = false;
        self.detail_offset = 0;
        self.offset = 0;
        self.cache_selection_changed();
    }

    pub fn set_query(&mut self, query: String) {
        self.update_project_rows(|state| state.query = query);
        self.offset = 0;
    }

    pub fn set_project_pinned(&mut self, root: &Path, pinned: bool) -> Result<()> {
        let focused = self.project_focus().is_some_and(|(action, focused)| action.starts_with("ProjMenu") && focused == root);
        let result = self.store.update_if_changed(|catalog| {
            let index = catalog.lookup(root).ok_or_else(|| ProjectError::at("ProjectNotRegistered", root, "register the project first"))?;
            let changed = catalog.entries[index].pinned != pinned;
            catalog.entries[index].pinned = pinned;
            Ok((catalog.clone(), changed))
        });
        if result.is_ok() {
            self.row_menu = None;
        } else if result.as_ref().is_err_and(|error| error.code == "ProjectNotRegistered") {
            if self.selected.as_deref() == Some(root) { self.clear_project_selection(); }
            if self.row_menu.as_deref() == Some(root) { self.row_menu = None; }
            if focused { self.set_focus("HubPinnedOnly"); }
        } else if focused && self.row_menu.is_none() && let Some(index) = self.visible_index(root) {
            self.set_focus(&format!("ProjMenu_{index}"));
        }
        self.accept_pinning(result)
    }

    pub fn set_pinned_only(&mut self, pinned_only: bool) -> Result<()> {
        let result = self.store.update_if_changed(|catalog| {
            let changed = catalog.pinned_only != pinned_only;
            catalog.pinned_only = pinned_only;
            Ok((catalog.clone(), changed))
        });
        self.accept_pinning(result)
    }

    fn accept_pinning(&mut self, result: Result<Catalog>) -> Result<()> {
        match result {
            Ok(mut catalog) => {
                self.update_project_rows(|state| {
                    catalog.sorted();
                    let mut cached: HashMap<_, _> = std::mem::take(&mut state.snapshot.recent)
                        .into_iter().map(|row| (row.entry.root.clone(), row)).collect();
                    state.snapshot.recent = catalog.entries.iter().cloned().map(|mut entry| {
                        if let Some(mut row) = cached.remove(&entry.root) {
                            if let Ok(project) = &row.project { entry.refresh(project); }
                            row.entry = entry;
                            row
                        } else {
                            ProjectRow::read(entry)
                        }
                    }).collect();
                    state.snapshot.discovered.retain(|row| catalog.lookup(&row.entry.root).is_none());
                    state.snapshot.catalog = catalog;
                });
                self.notice.clear();
                self.refresh_snapshot();
                Ok(())
            }
            Err(error) => {
                self.notice = error.to_string();
                if error.code == "ProjectNotRegistered" { self.refresh_snapshot(); }
                Err(error)
            }
        }
    }

    pub fn override_path(&self) -> Option<&Path> { self.scene_overrides.get(&self.selected_row()?.entry.root).map(PathBuf::as_path) }

    pub fn launch(&mut self, role: Role) {
        let Some(root) = self.selected_row().map(|row| row.entry.root.clone()) else { return; };
        self.start(Request { root, role, scene: None, engine: None, headless: self.headless });
    }

    pub fn open_prompt(&mut self, kind: Prompt) {
        if self.binding_confirmation().is_some() || matches!(kind, Prompt::Remove | Prompt::Relocate | Prompt::Scene)
            && self.selected.as_deref().is_some_and(|root| self.binding_locked(root)) { return; }
        if kind == Prompt::Remove && self.selected.as_deref().is_some_and(|root| self.cache.is_running(root)) { return; }
        if kind == Prompt::OfflinePackage && !self.may_choose_offline() { return; }
        if kind == Prompt::Engine && self.engine_change_busy() { return; }
        self.add_menu = false;
        self.scene_prompt_root = if kind == Prompt::Scene { self.selected.clone() } else { None };
        self.modal = Some(Modal::Path { kind, value: String::new(), duplicate: false });
        self.modal_error = None;
        self.set_focus(if kind == Prompt::Remove { "ConfirmPath" } else { "HubPathInput" });
    }

    pub fn engine_change_busy(&self) -> bool { self.engine_registration_running || self.offline.working() || self.online.busy() || self.binding_busy() }

    pub fn may_choose_offline(&self) -> bool { self.state_error.is_none() && self.offline.may_choose() && !self.engine_change_busy() }

    pub fn submit_prompt(&mut self, merge: bool) {
        let Some(Modal::Path { kind, value, .. }) = &self.modal else { return; };
        if matches!(kind, Prompt::Remove | Prompt::Relocate | Prompt::Scene) && self.selected.as_deref().is_some_and(|root| self.binding_locked(root)) { return; }
        let path = PathBuf::from(value.trim());
        let result = match *kind {
            Prompt::ImportFolder | Prompt::ImportManifest => self.import_path(&path),
            Prompt::OfflinePackage => { if !path.as_os_str().is_empty() { self.preview_offline(path); } return; }
            Prompt::Scan => add_scan(&self.store, &path),
            Prompt::Engine => {
                if self.engine_change_busy() { return; }
                let (store, tx) = (self.store.clone(), self.tx.clone());
                self.engine_registration_running = true;
                self.modal_error = None;
                self.notice = "Verifying engine installation…".into();
                self.modal = None;
                thread::spawn(move || { let _ = tx.send(Update::Engine(add_engine(&store, &path))); });
                return;
            }
            Prompt::Relocate => self.selected.clone().map_or(Ok(()), |old| import_project(&path).and_then(|project| {
                let entry = self.store.relocate(&old, &project, merge)?;
                self.select(entry.root);
                Ok(())
            })),
            Prompt::Scene => self.scene_prompt_root.clone().ok_or_else(|| ProjectError::new("ProjectMissing", "select a project"))
                .and_then(|root| self.set_override(&root, &path)),
            Prompt::Remove => self.selected.clone().map_or(Ok(()), |root| {
                if self.cache.is_running(&root) { return Err(ProjectError::new("CacheMaintenanceInProgress", "Project cache maintenance is running")); }
                self.store.update(|catalog| {
                    if let Some(index) = catalog.lookup(&root) { catalog.entries.remove(index); }
                    Ok(())
                })?;
                self.selected = None;
                self.cache.results.remove(&root);
                self.cache_selection_changed();
                self.row_menu = None;
                self.scene_overrides.remove(&root);
                self.queued_retries.remove(&root);
                Ok(())
            }),
        };
        match result {
            Ok(()) => { self.modal = None; self.refresh_snapshot(); }
            Err(error) => {
                if let Some(Modal::Path { duplicate, .. }) = &mut self.modal { *duplicate = error.code == "DuplicateProject"; }
                self.modal_error = Some(error);
            }
        }
    }

    pub fn import_path(&mut self, path: &Path) -> Result<()> {
        let project = import_project(path)?;
        let (entry, duplicate) = self.store.update(|catalog| Ok(catalog.register(&project)))?;
        if duplicate { self.notice = format!("Project already registered as ‘{}’ · Focused existing entry", entry.name); }
        self.query.clear();
        self.offset = 0;
        self.select(entry.root);
        Ok(())
    }

    fn set_override(&mut self, root: &Path, path: &Path) -> Result<()> {
        let project = Project::open(root)?;
        let relative = if path.is_absolute() {
            let actual = path.canonicalize().map_err(|err| ProjectError::at("StartupSceneMissing", path, err))?;
            actual.strip_prefix(&project.root).map_err(|_| ProjectError::at("PathOutsideRoot", path, "choose a scene inside the project"))?.to_owned()
        } else { path.to_owned() };
        let scene = if let Some(request) = self.requests.get(root).filter(|_| !self.active.contains(root) && self.diagnostics.contains_key(root)) {
            resolve_scene(&project, Some(&relative), request.role, request.headless)?
        } else {
            project.scene(Some(&relative), Role::Editor, self.headless).or_else(|_| project.player_scene(Some(&relative)))?
        };
        if let Some(request) = self.requests.get_mut(root) { request.scene = Some(scene.relative.clone()); }
        self.scene_overrides.insert(root.to_owned(), scene.relative);
        Ok(())
    }

    pub fn choose_project_engine(&mut self, index: usize) {
        let Some(row) = self.selected_row() else { return; };
        if self.binding_locked(&row.entry.root) { return; }
        let Ok(project) = &row.project else { return; };
        let engines = self.project_engine_choices(project);
        let Some(engine) = engines.get(index) else { return; };
        let selection = engine.root.clone();
        let root = project.root.clone();
        let compatible = self.requests.get(&root).is_some_and(|request| self.snapshot.engines(request.role).into_iter().any(|install| install.root == selection));
        let result = self.store.update(|catalog| {
            catalog.register(project);
            let index = catalog.lookup(&project.root)
                .ok_or_else(|| ProjectError::at("ProjectNotRegistered", &project.root, "failed to register project"))?;
            catalog.entries[index].engine = Some(selection.clone());
            Ok(())
        });
        self.engine_menu = false;
        self.cache.engine_picker = false;
        if let Err(err) = result { self.notice = err.to_string(); return; }
        if let Some(request) = self.requests.get_mut(&root) { request.engine = None; }
        if compatible { self.retry_engines.insert(root.clone(), RetryEngine::Rebound(selection)); }
        else { self.retry_engines.remove(&root); }
        self.refresh_snapshot();
    }

    pub fn set_focus(&mut self, id: &str) {
        if self.focus != id {
            self.focus = id.to_owned();
            self.ime = ImeState::default();
            self.replace_text = false;
        }
    }

    pub fn accepts_text(&self) -> bool {
        match (&self.modal, self.focus.as_str()) {
            (None, "HubSearchInput") | (Some(Modal::Path { .. }), "HubPathInput") => true,
            (Some(Modal::New(draft)), "NewProjNameInput" | "NewProjFolderInput" | "NewProjParentInput") => !draft.busy,
            _ => false,
        }
    }

    fn text_field(&mut self) -> Option<&mut String> {
        match (self.modal.as_mut(), self.focus.as_str()) {
            (Some(Modal::Path { value, .. }), "HubPathInput") => Some(value),
            (Some(Modal::New(draft)), id) if !draft.busy => match id {
                "NewProjNameInput" => Some(&mut draft.name),
                "NewProjFolderInput" => Some(&mut draft.folder),
                "NewProjParentInput" => Some(&mut draft.parent),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn edit_text(&mut self, text: Option<&str>) {
        let replace = std::mem::take(&mut self.replace_text);
        if self.modal.is_none() && self.focus == "HubSearchInput" {
            let mut query = if replace { String::new() } else { self.query.clone() };
            if let Some(text) = text { query.extend(text.chars().filter(|c| !c.is_control())); }
            else if !replace { query.pop(); }
            self.set_query(query);
            self.modal_error = None;
            return;
        }
        let Some(field) = self.text_field() else { return; };
        if replace { field.clear(); }
        if let Some(text) = text { field.extend(text.chars().filter(|c| !c.is_control())); }
        else if !replace { field.pop(); }
        if let Some(Modal::New(draft)) = &mut self.modal {
            match self.focus.as_str() {
                "NewProjNameInput" if !draft.manual_folder => {
                    draft.folder = draft.name.trim().chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
                }
                "NewProjFolderInput" => draft.manual_folder = true,
                "NewProjParentInput" => draft.picked_parent = None,
                _ => {}
            }
        }
        if matches!(self.modal, Some(Modal::Path { duplicate: true, .. }))
            && let Some(Modal::Path { duplicate, .. }) = &mut self.modal { *duplicate = false; }
        self.modal_error = None;
    }
}
