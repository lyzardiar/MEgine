//! Hub user state and read-only discovery.

use me_project::{Project, ProjectError, ProjectTemplate, Result, SCHEMA_VERSION, asset_entry_visible, atomic_ron, open_plain_file, same_absolute_path, same_directory, unique_id};
use serde::{Deserialize, Serialize};
use std::{fs::{self, File}, io::Read, path::{Path, PathBuf}, thread, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub root: PathBuf,
    pub name: String,
    pub version: String,
    #[serde(default, deserialize_with = "me_project::deserialize_template_opt")]
    pub template: Option<ProjectTemplate>,
    pub registered_at: u64,
    pub last_opened_at: Option<u64>,
    pub engine: Option<PathBuf>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) binding: Option<Box<crate::binding::Journal>>,
}

impl Entry {
    pub fn from_project(project: &Project) -> Self {
        Self {
            root: project.root.clone(), name: project.manifest.name.clone(), version: project.manifest.engine_version.clone(),
            template: project.manifest.template, registered_at: now(), last_opened_at: None, engine: None, pinned: false, binding: None,
        }
    }

    pub(crate) fn refresh(&mut self, project: &Project) {
        self.name.clone_from(&project.manifest.name);
        self.version.clone_from(&project.manifest.engine_version);
        self.template = project.manifest.template;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Catalog {
    schema_version: u32,
    pub entries: Vec<Entry>,
    pub scan_dirs: Vec<PathBuf>,
    pub engines: Vec<PathBuf>,
    #[serde(default)]
    pub pinned_only: bool,
    #[serde(skip)]
    pub(crate) state_dir: Option<PathBuf>,
}

impl Default for Catalog {
    fn default() -> Self {
        Self { schema_version: SCHEMA_VERSION, entries: vec![], scan_dirs: vec![], engines: vec![], pinned_only: false, state_dir: None }
    }
}

impl Catalog {
    pub fn sorted(&mut self) {
        self.entries.sort_by(|a, b| b.pinned.cmp(&a.pinned)
            .then_with(|| b.last_opened_at.cmp(&a.last_opened_at))
            .then_with(|| if a.last_opened_at.is_none() { b.registered_at.cmp(&a.registered_at) } else { std::cmp::Ordering::Equal })
            .then_with(|| a.root.cmp(&b.root)));
    }

    pub fn lookup(&self, root: &Path) -> Option<usize> {
        self.entries.iter().position(|entry| entry.root == root)
            .or_else(|| self.entries.iter().position(|entry| same_directory(&entry.root, root)))
            .or_else(|| self.entries.iter().position(|entry| same_absolute_path(&entry.root, root)
                && (!entry.root.is_dir() || !root.is_dir())))
    }

    pub fn register(&mut self, project: &Project) -> (Entry, bool) {
        if let Some(index) = self.lookup(&project.root) {
            self.entries[index].refresh(project);
            return (self.entries[index].clone(), true);
        }
        let entry = Entry::from_project(project);
        self.entries.push(entry.clone());
        (entry, false)
    }

    pub fn discover(&self) -> (Vec<Entry>, Vec<String>) {
        let mut result = Vec::new();
        let mut errors = Vec::new();
        for root in &self.scan_dirs {
            let scan = match fs::read_dir(root) {
                Ok(scan) => scan,
                Err(err) => { errors.push(format!("{}: {err}", root.display())); continue; }
            };
            let mut consider = |path: &Path| {
                if self.lookup(path).is_none() && !result.iter().any(|item: &Entry| same_directory(&item.root, path))
                    && let Ok(project) = Project::open(path)
                {
                    result.push(Entry::from_project(&project));
                }
            };
            consider(root);
            for entry in scan {
                match entry {
                    Ok(entry) if asset_entry_visible(&entry) && entry.file_type().is_ok_and(|kind| kind.is_dir()) => consider(&entry.path()),
                    Err(err) => errors.push(format!("{}: {err}", root.display())),
                    _ => {}
                }
            }
        }
        result.sort_by(|a, b| a.root.cmp(&b.root));
        (result, errors)
    }
}

#[derive(Clone)]
pub struct Store {
    pub dir: PathBuf,
}

impl Store {
    pub fn new(dir: PathBuf) -> Self { Self { dir } }

    pub fn path(&self) -> PathBuf { self.dir.join("hub_projects.ron") }

    pub fn load(&self) -> Result<Catalog> {
        self.read_catalog().map(|(catalog, _)| catalog)
    }

    // A later project edit can no longer prove which side of the rename survived.
    // Persist only exact matches, re-reading under the same lock as the publisher.
    pub(crate) fn load_recovering(&self) -> Result<Catalog> {
        let (catalog, recovered) = self.read_catalog()?;
        if !recovered { return Ok(catalog); }
        let _lock = self.lock()?;
        let (current, recovered) = self.read_catalog()?;
        if recovered { self.commit_locked(&current)?; }
        Ok(current)
    }

    fn read_catalog(&self) -> Result<(Catalog, bool)> {
        let path = self.path();
        let mut file = match open_plain_file(&path, false, false) {
            Ok(file) => file,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok((Catalog { state_dir: Some(self.dir.clone()), ..Catalog::default() }, false)),
            Err(err) => return Err(ProjectError::at("StateUnreadable", &path, err)),
        };
        let mut text = String::new();
        file.read_to_string(&mut text).map_err(|err| ProjectError::at("StateUnreadable", &path, err))?;
        let invalid = |err| ProjectError::at("StateCorrupt", &path, err);
        let mut state: Catalog = ron::from_str(&text).map_err(invalid)?;
        if state.schema_version != SCHEMA_VERSION {
            return Err(ProjectError::at("StateCorrupt", &path, format!("unsupported schema {}", state.schema_version)));
        }
        state.state_dir = Some(self.dir.clone());
        let mut recovered = false;
        for entry in &mut state.entries { recovered |= crate::binding::recover(entry); }
        Ok((state, recovered))
    }

    pub(crate) fn lock(&self) -> Result<File> {
        fs::create_dir_all(&self.dir).map_err(|err| ProjectError::at("StateWriteFailed", &self.dir, err))?;
        let path = self.dir.join("hub_projects.lock");
        let file = open_plain_file(&path, true, true)
            .map_err(|err| ProjectError::at("StateWriteFailed", &path, err))?;
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(std::fs::TryLockError::WouldBlock) if Instant::now() < deadline => thread::sleep(Duration::from_millis(15)),
                Err(err) => return Err(ProjectError::at("StateBusy", &path, err)),
            }
        }
    }

    pub fn update<T>(&self, update: impl FnOnce(&mut Catalog) -> Result<T>) -> Result<T> {
        self.update_if_changed(|state| update(state).map(|value| (value, true)))
    }

    pub(crate) fn update_if_changed<T>(&self, update: impl FnOnce(&mut Catalog) -> Result<(T, bool)>) -> Result<T> {
        let _lock = self.lock()?;
        let mut state = self.load()?;
        let (value, changed) = update(&mut state)?;
        if changed { self.commit_locked(&state)?; }
        Ok(value)
    }

    pub(crate) fn commit_locked(&self, state: &Catalog) -> Result<()> { atomic_ron(&self.path(), state, true) }

    pub fn reset_corrupt(&self) -> Result<PathBuf> {
        let _lock = self.lock()?;
        let error = self.load().err().filter(|error| error.code == "StateCorrupt")
            .ok_or_else(|| ProjectError::new("StateChanged", "the current state file does not require recovery"))?;
        let backup = self.dir.join(format!("hub_projects.ron.corrupt.{}-{}", now(), unique_id()?));
        fs::rename(self.path(), &backup).map_err(|err| ProjectError::at("StateWriteFailed", &backup, err))?;
        if let Err(err) = atomic_ron(&self.path(), &Catalog::default(), false) {
            return Err(ProjectError::at("StateWriteFailed", &backup, format!("{}; {err}", error.message)));
        }
        Ok(backup)
    }

    pub fn relocate(&self, old: &Path, project: &Project, merge: bool) -> Result<Entry> {
        self.update(|state| {
            let index = state.lookup(old).ok_or_else(|| ProjectError::at("ProjectNotRegistered", old, "register the project first"))?;
            if let Some(other) = state.lookup(&project.root).filter(|other| index != *other) {
                if !merge {
                    return Err(ProjectError::at("DuplicateProject", &project.root, "target folder is already in the project list"));
                }
                let pinned = state.entries[index].pinned;
                state.entries[other].pinned |= pinned;
                let entry = state.entries[other].clone();
                state.entries.remove(index);
                return Ok(entry);
            }
            let entry = &mut state.entries[index];
            entry.root.clone_from(&project.root);
            entry.refresh(project);
            Ok(entry.clone())
        })
    }

    pub fn record_ready(&self, project: &Project) -> Result<()> {
        self.update(|state| {
            state.register(project);
            let index = state.lookup(&project.root).expect("registered project");
            state.entries[index].last_opened_at = Some(now());
            Ok(())
        })
    }
}

pub fn import_project(path: &Path) -> Result<Project> {
    if path.file_name().and_then(|name| name.to_str()).is_some_and(|name| [".mscene", ".mscene.ron", ".mscene.bin"].iter().any(|suffix| name.ends_with(suffix))) {
        return Err(ProjectError::at("SelectProjectRoot", path, "select the folder containing meproject.ron"));
    }
    Project::open(path)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}
