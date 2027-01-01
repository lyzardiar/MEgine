//! Explicit changes of engine version/build. Discovery and installation never rewrite a project.

use crate::{catalog::{Catalog, Entry, Store}, install::{self, Install}};
use me_project::{DirectoryFileId, PROJECT_FILE, Project, ProjectError, ProjectManifest, Result, asset_mount, directory_file_id, open_plain_single_link_file, same_directory};
use serde::{Deserialize, Serialize};
use std::{io::Read, path::{Path, PathBuf}, sync::Arc};

mod transaction;
mod verification;

pub(crate) use transaction::{Journal, commit, recover};
use verification::{Executable, Installed, Stamp};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Target {
    pub root: PathBuf,
    pub version: String,
    pub build: String,
}

impl Target {
    pub fn of(install: &Install) -> Self {
        Self { root: install.root.clone(), version: install.manifest.engine_version.clone(), build: install.manifest.build_id.clone() }
    }
}

// Stored in the original switch direction even when staging a rollback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Change {
    project: DirectoryFileId,
    old: Stamp,
    new: Stamp,
    was_pinned: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Draft {
    pub root: PathBuf,
    pub from: Target,
    pub to: Target,
    pub rollback: bool,
    pub pinned: bool,
    change: Change,
    revision: [u8; 32],
    token: [u8; 32],
    executables: Arc<Vec<Executable>>,
}

impl Draft {
    pub fn token(&self) -> [u8; 32] { self.token }
    pub fn source_revision(&self) -> [u8; 32] { self.revision }
}

#[derive(Debug, Serialize)]
pub(crate) struct Outcome {
    pub root: PathBuf,
    pub from: Target,
    pub to: Target,
    pub rollback: bool,
    pub pinned: bool,
}

fn changed(root: &Path) -> ProjectError {
    ProjectError::at("EngineBindingChanged", root, "project or installation changed; refresh and confirm again")
}

fn project_revision(root: &Path) -> Result<(Project, Vec<u8>)> {
    let path = root.join(PROJECT_FILE);
    let failed = |err| ProjectError::at("ManifestUnreadable", &path, err);
    let mut file = open_plain_single_link_file(&path).map_err(failed)?;
    let mut source = Vec::new();
    file.read_to_end(&mut source).map_err(failed)?;
    let manifest = ProjectManifest::from_ron_bytes(&source)?;
    Ok((Project { root: root.to_owned(), assets: asset_mount(root), manifest }, source))
}

fn previous<'a>(entry: &'a Entry, project: &Project) -> Option<&'a Change> {
    let journal = entry.binding.as_ref()?;
    if journal.pending.is_some() { return None; }
    let change = journal.previous.as_ref()?;
    let bound = &change.new.target;
    (entry.engine.as_ref() == Some(&bound.root) && project.manifest.engine_version == bound.version
        && project.manifest.engine_build.as_ref() == Some(&bound.build)).then_some(change)
}

pub(crate) fn rollback_target(entry: &Entry, project: &Project) -> Option<Target> {
    previous(entry, project).map(|change| change.old.target.clone())
}

pub(crate) fn prepare(store: &Store, root: &Path, install: Option<&Path>) -> Result<Draft> {
    let dir = if root.file_name().is_some_and(|name| name.eq_ignore_ascii_case(PROJECT_FILE)) && !root.is_dir() {
        root.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new("."))
    } else { root };
    let dir = dir.canonicalize().map_err(|err| ProjectError::at("ProjectMissing", dir, err))?;
    draft(&store.load()?, &dir, install).map(|(plan, _)| plan)
}

fn draft(catalog: &Catalog, root: &Path, install: Option<&Path>) -> Result<(Draft, Vec<u8>)> {
    let index = catalog.lookup(root).ok_or_else(|| ProjectError::at("ProjectNotRegistered", root, "register the project first"))?;
    let entry = &catalog.entries[index];
    let root = &entry.root;
    if entry.binding.as_ref().is_some_and(|journal| journal.pending.is_some()) {
        return Err(ProjectError::at("EngineBindingRecoveryRequired", root, "cannot match the interrupted switch to the project revision"));
    }
    let owner = directory_file_id(root).map_err(|err| ProjectError::at("ProjectMissing", root, err))?;
    let (project, source) = project_revision(root)?;
    let rollback = install.is_none();
    let prior = if rollback {
        Some(previous(entry, &project).ok_or_else(|| ProjectError::at("EngineRollbackUnavailable", root, "no rollback matches the current binding"))?)
    } else { None };
    let target = install.or_else(|| prior.map(|change| change.old.target.root.as_path())).expect("switch or rollback");
    let roots = install::with_bundled(catalog.engines.clone());
    let selected = roots.iter().find(|dir| same_directory(dir, target))
        .ok_or_else(|| ProjectError::at("EngineUnavailable", target, "register this installation before selecting it"))?;
    let to = Installed::read(selected)?;
    let mut matches = Vec::new();
    for dir in &roots {
        if let Ok(item) = Installed::read(dir) && item.install.matches(&project)
            && !matches.iter().any(|known: &Installed| known.stamp.directory == item.stamp.directory)
        {
            matches.push(item);
        }
    }
    let from = match matches.len() {
        0 => return Err(ProjectError::at("EngineUnavailable", root, "the current engine must be installed and registered")),
        1 => match matches.pop() {
            Some(item) => item,
            None => return Err(ProjectError::at("EngineUnavailable", root, "the current engine must be installed and registered")),
        },
        _ => matches.into_iter().find(|item| entry.engine.as_ref().is_some_and(|preferred| same_directory(&item.install.root, preferred)))
            .ok_or_else(|| ProjectError::at("SelectEngine", root, "choose the current installation before switching"))?,
    };
    let change = if let Some(prior) = prior {
        if prior.project != owner || prior.new != from.stamp || prior.old != to.stamp { return Err(changed(root)); }
        prior.clone()
    } else {
        let was_pinned = project.manifest.engine_build.is_some();
        if was_pinned && to.install.matches(&project) {
            return Err(ProjectError::at("EngineAlreadyBound", target, "this build is already required; use the installation selector instead"));
        }
        Change { project: owner, old: from.stamp.clone(), new: to.stamp.clone(), was_pinned }
    };
    let pinned = !rollback || change.was_pinned;
    let mut executables = from.executables()?;
    if from.stamp != to.stamp { executables.extend(to.executables()?); }
    let revision = *blake3::hash(&source).as_bytes();
    let key = ron::to_string(&(root, entry.registered_at, &entry.engine, &entry.binding, &change, rollback, revision))
        .map_err(|err| ProjectError::at("EngineBindingInvalid", root, err))?;
    let plan = Draft { root: root.clone(), from: from.stamp.target, to: to.stamp.target, rollback, pinned, change, revision,
        token: *blake3::hash(key.as_bytes()).as_bytes(), executables: Arc::new(executables) };
    Ok((plan, source))
}
