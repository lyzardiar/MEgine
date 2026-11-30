use crate::{catalog::{Catalog, Entry, Store, import_project}, cli::{add_engine, add_scan}, install::{Install, ROLES, roots, scaffold}, launch_runner::{Attempt, Failure, Poll, Request, WAIT}};
use me_platform::ImeState;
use me_project::{Project, ProjectError, ProjectTemplate, Result, Role, relative_path, same_directory};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, sync::mpsc, thread};

#[cfg(test)]
#[path = "state/retry_tests.rs"]
mod retry_tests;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page { Projects, Installs, Scans }

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Prompt { ImportFolder, ImportManifest, Scan, Engine, Relocate, Scene, Remove }

impl Prompt {
    pub fn title(self) -> &'static str {
        match self {
            Self::ImportFolder => "Add Project Folder", Self::ImportManifest => "Add meproject.ron",
            Self::Scan => "Add Scan Folder", Self::Engine => "Locate Engine Installation", Self::Relocate => "Relocate Project",
            Self::Scene => "Choose Startup Scene", Self::Remove => "Remove Project Record",
        }
    }

    pub fn picks_folder(self) -> bool { !matches!(self, Self::ImportManifest | Self::Scene | Self::Remove) }
}

pub struct Draft {
    pub name: String,
    pub parent: String,
    pub folder: String,
    pub manual_folder: bool,
    pub template: ProjectTemplate,
    pub engine: Option<PathBuf>,
    pub engine_menu: bool,
    pub engine_offset: usize,
    pub busy: bool,
}

impl Draft {
    pub fn target(&self) -> Result<PathBuf> {
        let folder = self.folder.trim();
        let parent = Path::new(self.parent.trim());
        if !parent.is_absolute() || !parent.is_dir() {
            return Err(ProjectError::new("InvalidDestination", "choose an existing absolute parent folder"));
        }
        let folder = relative_path(Path::new(folder))?;
        if folder.components().count() != 1 || self.name.trim().is_empty() {
            return Err(ProjectError::new("InvalidDestination", "enter a project name and single folder name"));
        }
        let target = parent.join(folder);
        if std::fs::symlink_metadata(&target).is_ok() {
            return Err(ProjectError::at("DestinationExists", &target, "folder already exists"));
        }
        Ok(target)
    }
}

pub enum Modal {
    New(Draft),
    Path { kind: Prompt, value: String, duplicate: bool },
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

pub struct ProjectRow {
    pub entry: Entry,
    pub project: Result<Project>,
}

impl ProjectRow {
    fn read(entry: Entry) -> Self {
        let project = Project::open(&entry.root);
        let mut entry = entry;
        if let Ok(project) = &project {
            entry.name.clone_from(&project.manifest.name);
            entry.version.clone_from(&project.manifest.engine_version);
            entry.template = project.manifest.template;
        }
        Self { entry, project }
    }
}

impl Snapshot {
    fn load(store: &Store) -> Result<Self> {
        let mut catalog = store.load()?;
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

pub enum Effect { Browse(bool), Reveal(PathBuf), Minimize, Maximize, Close, Drag }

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
    pub row_menu: Option<PathBuf>,
    pub state_error: Option<ProjectError>,
    pub notice: String,
    pub modal_error: Option<ProjectError>,
    pub offset: usize,
    pub detail: bool,
    pub detail_offset: usize,
    pub headless: bool,
    pub active: HashSet<PathBuf>,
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
    tx: mpsc::Sender<Update>,
    rx: mpsc::Receiver<Update>,
}

enum Update {
    Refresh(u64, Box<Result<Snapshot>>),
    Created(Result<Project>, Option<PathBuf>),
    Attempt(PathBuf, u64, Box<std::result::Result<Attempt, Failure>>),
    Engine(Result<Install>),
}

impl State {
    pub fn new(store: Store, headless: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let state_error = store.load().err();
        let mut state = Self { store, snapshot: Snapshot::default(), page: Page::Projects, query: String::new(), selected: None,
            focus: String::new(), ime: ImeState::default(), replace_text: false, modal: None, add_menu: false, engine_menu: false,
            row_menu: None, state_error, notice: String::new(), modal_error: None, offset: 0, detail: true, detail_offset: 0, headless,
            active: HashSet::new(), timeouts: HashSet::new(), diagnostics: HashMap::new(), requests: HashMap::new(),
            attempts: HashMap::new(), scene_overrides: HashMap::new(), scene_prompt_root: None, retry_engines: HashMap::new(),
            queued_retries: HashSet::new(), verifying_engines: false, verified_generation: 0, generation: 0, tx, rx };
        state.refresh_snapshot();
        state
    }

    pub fn refresh(&mut self) {
        self.verifying_engines = true;
        self.refresh_snapshot();
    }

    fn refresh_snapshot(&mut self) {
        self.generation += 1;
        let (store, tx, generation) = (self.store.clone(), self.tx.clone(), self.generation);
        thread::spawn(move || { let _ = tx.send(Update::Refresh(generation, Box::new(Snapshot::load(&store)))); });
    }

    pub fn poll(&mut self) -> bool {
        let mut redraw = false;
        while let Ok(update) = self.rx.try_recv() {
            redraw = true;
            match update {
                Update::Refresh(id, snapshot) if id == self.generation => self.accept_refresh(id, *snapshot),
                Update::Refresh(..) => {}
                Update::Created(Ok(project), engine) => {
                    self.modal = None;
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
                    self.modal = None;
                    self.notice = format!("Verified {} [{}]", install.manifest.engine_version, install.manifest.build_id);
                    self.refresh();
                }
                Update::Engine(Err(error)) => self.notice = error.to_string(),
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
        let verifying = std::mem::take(&mut self.verifying_engines);
        match snapshot {
            Ok(snapshot) => {
                self.snapshot = snapshot;
                self.state_error = None;
                if verifying { self.verified_generation = id; }
                let roots: Vec<_> = self.diagnostics.keys().filter(|root| verifying || self.retry_engines.contains_key(*root)).cloned().collect();
                for root in roots { self.recheck_retry_engine(&root); }
            }
            Err(error) => self.state_error = Some(error),
        }
        for root in std::mem::take(&mut self.queued_retries) { self.retry_project(&root); }
    }

    fn failed(&mut self, root: PathBuf, error: Failure, generation: u64) {
        self.active.remove(&root);
        self.diagnostics.insert(root.clone(), error);
        if generation < self.verified_generation { self.recheck_retry_engine(&root); }
    }

    fn engine_failure(&self, root: &Path) -> bool {
        self.diagnostics.get(root).is_some_and(|failure| matches!(failure.error.code.as_str(), "EngineUnavailable" | "VersionMismatch" | "EngineIdentityMismatch"))
    }

    fn recheck_retry_engine(&mut self, root: &Path) {
        if !self.engine_failure(root) { return; }
        let Some(request) = self.requests.get_mut(root) else { return; };
        let row = self.snapshot.recent.iter().chain(&self.snapshot.discovered).find(|row| row.entry.root == root);
        let Some((row, project)) = row.and_then(|row| row.project.as_ref().ok().map(|project| (row, project))) else {
            self.retry_engines.remove(root);
            return;
        };
        let matching: Vec<_> = self.snapshot.engines(request.role).into_iter().filter(|install| install.matches(project)).collect();
        let usable = |path: &Path| matching.iter().any(|install| same_directory(path, &install.root));
        let selected = row.entry.engine.as_deref();
        if let Some(RetryEngine::Rebound(path)) = self.retry_engines.get(root)
            && selected.is_some_and(|selected| same_directory(selected, path)) && usable(path)
        { return; }
        // Match install::select: automatic selection needs a unique match or an eligible catalog binding.
        let fallback = matching.len() == 1 || selected.is_some_and(usable);
        let explicit = request.engine.as_deref().is_some_and(usable);
        if explicit || fallback {
            if !explicit { request.engine = None; }
            self.retry_engines.insert(root.to_owned(), RetryEngine::Verified);
        } else {
            self.retry_engines.remove(root);
        }
    }

    pub fn select(&mut self, path: PathBuf) {
        if self.selected.as_ref() != Some(&path) {
            self.row_menu = None;
            self.engine_menu = false;
            self.detail_offset = 0;
        }
        self.selected = Some(path);
        self.detail = true;
    }

    pub fn rows(&self, recent: bool) -> impl Iterator<Item = &ProjectRow> {
        let query = self.query.to_lowercase();
        let rows = if recent { &self.snapshot.recent } else { &self.snapshot.discovered };
        rows.iter().filter(move |row| row.entry.name.to_lowercase().contains(&query) || row.entry.root.to_string_lossy().to_lowercase().contains(&query))
    }

    pub fn visible_rows(&self) -> impl Iterator<Item = (bool, &ProjectRow)> {
        self.rows(true).map(|row| (true, row)).chain(self.rows(false).map(|row| (false, row)))
    }

    pub fn selected_row(&self) -> Option<&ProjectRow> {
        let selected = self.selected.as_ref()?;
        self.snapshot.recent.iter().chain(&self.snapshot.discovered).find(|row| &row.entry.root == selected)
    }

    pub fn override_path(&self) -> Option<&Path> { self.scene_overrides.get(self.selected.as_ref()?).map(PathBuf::as_path) }

    #[allow(dead_code, reason = "Consumed by the Hub diagnostics UI integration")]
    pub fn retry_hint(&self, root: &Path) -> Option<String> {
        if self.active.contains(root) || !self.diagnostics.contains_key(root) { return None; }
        if let Some(scene) = self.scene_overrides.get(root) { return Some(format!("Scene override set to {} · Click Retry Launch", scene.display())); }
        if self.state_error.is_some() || !self.engine_failure(root) { return None; }
        Some(match self.retry_engines.get(root)? {
            RetryEngine::Rebound(_) => "EngineUpdated · Ready to Retry",
            RetryEngine::Verified => "Matching engine verified · Click Retry Launch",
        }.into())
    }

    pub fn launch(&mut self, role: Role) {
        let Some(root) = self.selected.clone() else { return; };
        self.start(Request { root, role, scene: None, engine: None, headless: self.headless });
    }

    pub fn start(&mut self, mut request: Request) {
        if !self.active.insert(request.root.clone()) { return; }
        let root = request.root.clone();
        self.queued_retries.remove(&root);
        self.diagnostics.remove(&root);
        self.retry_engines.remove(&root);
        if let Some(scene) = self.scene_overrides.remove(&root) { request.scene = Some(scene); }
        // The child receives the override once. A later retry without a new override resolves the current manifest.
        self.requests.insert(root.clone(), Request { scene: None, ..request.clone() });
        let (store, tx, generation) = (self.store.clone(), self.tx.clone(), self.verified_generation);
        thread::spawn(move || { let _ = tx.send(Update::Attempt(root, generation, Box::new(Attempt::start(store, request, WAIT)))); });
    }

    pub fn retry(&mut self) {
        if let Some(root) = self.selected.clone() { self.retry_project(&root); }
    }

    fn retry_project(&mut self, root: &Path) {
        if self.active.contains(root) || !self.diagnostics.contains_key(root) { return; }
        let Some(request) = self.requests.get(root).cloned() else { return; };
        if self.verifying_engines && self.engine_failure(root) {
            self.queued_retries.insert(root.to_owned());
            return;
        }
        self.start(request);
    }

    pub fn wait_more(&mut self) {
        if let Some(root) = &self.selected && let Some((attempt, _)) = self.attempts.get_mut(root) {
            attempt.extend();
            self.timeouts.remove(root);
            self.diagnostics.remove(root);
        }
    }

    pub fn cancel(&mut self) {
        if let Some(root) = &self.selected && self.timeouts.remove(root) {
            self.attempts.remove(root);
            self.active.remove(root);
            self.diagnostics.remove(root);
            self.requests.remove(root);
            self.retry_engines.remove(root);
        }
    }

    pub fn new_project(&mut self) {
        if self.state_error.is_some() { return; }
        self.add_menu = false;
        self.modal = Some(Modal::New(Draft { name: String::new(), parent: std::env::home_dir().unwrap_or_default().display().to_string(),
            folder: String::new(), manual_folder: false, template: ProjectTemplate::Canvas2D,
            engine: self.snapshot.engines(Role::Cli).first().map(|install| install.root.clone()), engine_menu: false, engine_offset: 0, busy: false }));
        self.modal_error = None;
        self.set_focus("NewProjNameInput");
    }

    pub fn create(&mut self, open: bool) {
        let Some(Modal::New(draft)) = &mut self.modal else { return; };
        if draft.busy { return; }
        let Ok(target) = draft.target() else { return; };
        let Some(engine) = draft.engine.clone() else { return; };
        draft.busy = true;
        self.modal_error = None;
        let (name, template, store, tx) = (draft.name.clone(), draft.template, self.store.clone(), self.tx.clone());
        thread::spawn(move || { let _ = tx.send(Update::Created(scaffold(&store, &target, &name, template, &engine), open.then_some(engine))); });
    }

    pub fn open_prompt(&mut self, kind: Prompt) {
        self.add_menu = false;
        self.scene_prompt_root = if kind == Prompt::Scene { self.selected.clone() } else { None };
        self.modal = Some(Modal::Path { kind, value: String::new(), duplicate: false });
        self.modal_error = None;
        self.set_focus(if kind == Prompt::Remove { "ConfirmPath" } else { "HubPathInput" });
    }

    pub fn submit_prompt(&mut self, merge: bool) {
        let Some(Modal::Path { kind, value, .. }) = &self.modal else { return; };
        let path = PathBuf::from(value.trim());
        let result = match *kind {
            Prompt::ImportFolder | Prompt::ImportManifest => self.import_path(&path),
            Prompt::Scan => add_scan(&self.store, &path),
            Prompt::Engine => {
                let (store, tx) = (self.store.clone(), self.tx.clone());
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
                self.store.update(|catalog| {
                    if let Some(index) = catalog.lookup(&root) { catalog.entries.remove(index); }
                    Ok(())
                })?;
                self.selected = None;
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
            project.scene(Some(&relative), request.role, request.headless)?
        } else {
            project.scene(Some(&relative), Role::Editor, self.headless).or_else(|_| project.scene(Some(&relative), Role::Player, self.headless))?
        };
        if let Some(request) = self.requests.get_mut(root) { request.scene = Some(scene.relative.clone()); }
        self.scene_overrides.insert(root.to_owned(), scene.relative);
        Ok(())
    }

    pub fn choose_project_engine(&mut self, index: usize) {
        let Some(row) = self.selected_row() else { return; };
        let Ok(project) = &row.project else { return; };
        let engines = self.snapshot.project_engines(project);
        let Some(engine) = engines.get(index) else { return; };
        let selection = engine.root.clone();
        let root = project.root.clone();
        let compatible = self.requests.get(&root).is_some_and(|request| self.snapshot.engines(request.role).into_iter().any(|install| install.root == selection));
        let result = self.store.update(|catalog| {
            catalog.register(project);
            let index = catalog.lookup(&project.root).expect("registered project");
            catalog.entries[index].engine = Some(selection.clone());
            Ok(())
        });
        self.engine_menu = false;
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

    pub fn text_field(&mut self) -> Option<&mut String> {
        match (self.modal.as_mut(), self.focus.as_str()) {
            (None, "HubSearchInput") => Some(&mut self.query),
            (Some(Modal::Path { value, .. }), "HubPathInput") => Some(value),
            (Some(Modal::New(draft)), id) if !draft.busy => match id {
                "NewProjNameInput" => Some(&mut draft.name),
                "NewProjFolderInput" => { draft.manual_folder = true; Some(&mut draft.folder) }
                "NewProjParentInput" => Some(&mut draft.parent),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn edit_text(&mut self, text: Option<&str>) {
        let replace = std::mem::take(&mut self.replace_text);
        let Some(field) = self.text_field() else { return; };
        if replace { field.clear(); }
        if let Some(text) = text { field.extend(text.chars().filter(|c| !c.is_control())); }
        else if !replace { field.pop(); }
        if self.focus == "HubSearchInput" { self.offset = 0; }
        if let Some(Modal::New(draft)) = &mut self.modal && self.focus == "NewProjNameInput" && !draft.manual_folder {
            draft.folder = draft.name.trim().chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
        }
        if matches!(self.modal, Some(Modal::Path { duplicate: true, .. }))
            && let Some(Modal::Path { duplicate, .. }) = &mut self.modal { *duplicate = false; }
        self.modal_error = None;
    }
}
