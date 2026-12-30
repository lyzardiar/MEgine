use super::{Action, Dependencies, Installed, LOCK, Lock, MAX_JSON, Outcome, SCHEMA, at, changed, guard_version, limited, manifest_roots, offline, parse, resolve, selection, transaction, tree};
use me_project::{Project, pin_plain_directory};
use serde::Serialize;
use std::{collections::BTreeSet, path::Path};

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum PreviewAction { Status, Plan(Action) }

#[derive(Debug, Serialize)]
pub struct PreviewBlocker {
    pub code: &'static str,
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct PackageDifference {
    pub name: String,
    pub installed: Option<String>,
    pub desired: Option<String>,
    pub kind: &'static str,
}

#[derive(Debug, Serialize)]
pub struct PreviewReport {
    pub schema: u32,
    pub action: &'static str,
    pub offline: bool,
    pub root_requirements: Option<Dependencies>,
    pub locked_versions: Option<Dependencies>,
    pub installed_versions: Option<Dependencies>,
    pub previous_versions: Option<Dependencies>,
    pub planned_versions: Option<Dependencies>,
    pub missing_cache: Dependencies,
    pub differences: Vec<PackageDifference>,
    pub changed: Option<bool>,
    pub blockers: Vec<PreviewBlocker>,
}

impl PreviewReport {
    fn check<T>(&mut self, code: &'static str, result: Outcome<T>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(message) => {
                self.blockers.push(PreviewBlocker { code, message });
                None
            }
        }
    }
}

fn versions(lock: &Lock) -> Dependencies {
    lock.packages.iter().map(|(name, item)| (name.clone(), item.package.version.clone())).collect()
}

fn differences(target: &Path, installed: Option<&Installed>, desired: Option<&Dependencies>, verified: Option<&Lock>) -> Vec<PackageDifference> {
    let current = installed.map(|state| &state.current.packages);
    let names: BTreeSet<_> = current.into_iter().flat_map(|packages| packages.keys()).chain(desired.into_iter().flat_map(|packages| packages.keys())).collect();
    names.into_iter().filter_map(|name| {
        let before = current.and_then(|packages| packages.get(name));
        let after = desired.and_then(|packages| packages.get(name));
        let kind = match (before, after) {
            (None, Some(_)) => "only_desired",
            (Some(_), None) => "only_installed",
            (Some(item), Some(version)) if &item.package.version != version || verified.and_then(|lock| lock.packages.get(name)).is_some_and(|locked| locked != item) => "changed",
            (Some(_), Some(_)) if !target.join(name).is_dir() => "missing_installed",
            _ => return None,
        };
        Some(PackageDifference { name: name.clone(), installed: before.map(|item| item.package.version.clone()), desired: after.cloned(), kind })
    }).collect()
}

fn missing_cache(lock: &Lock, cache: &Path) -> Outcome<Dependencies> {
    let mut missing = Dependencies::new();
    for (name, item) in &lock.packages {
        if !transaction::exists(&cache.join(&item.hash))? { missing.insert(name.clone(), item.package.version.clone()); }
    }
    Ok(missing)
}

/// Inspect package state or validate a proposed change without taking the project write lock.
/// A preview observes live files. Apply revalidates the project under the write lock.
pub fn preview(project: &Path, query: PreviewAction) -> Outcome<PreviewReport> {
    let project = Project::open(project).map_err(|err| err.to_string())?;
    if project.assets == project.root { return Err("asset packages require a project with an assets/ directory".into()); }
    let (action, is_offline) = match query {
        PreviewAction::Status => ("status", false),
        PreviewAction::Plan(action) => (match action { Action::Install { .. } => "install", Action::Update => "update", Action::Rollback => "rollback" }, offline(action)),
    };
    let mut report = PreviewReport {
        schema: SCHEMA, action, offline: is_offline,
        root_requirements: None, locked_versions: None, installed_versions: None, previous_versions: None, planned_versions: None,
        missing_cache: Dependencies::new(), differences: Vec::new(), changed: None, blockers: Vec::new(),
    };
    inspect(&project, query, &mut report);
    Ok(report)
}

fn inspect(project: &Project, query: PreviewAction, report: &mut PreviewReport) {
    let config = project.root.join("Packages");
    let library = project.root.join("Library");
    let cache = library.join("Packages");
    let target = project.assets.join("Packages");
    let dirs = [&project.root, &project.assets].into_iter().map(|dir| pin_plain_directory(dir).map_err(at(dir))).collect::<Outcome<Vec<_>>>();
    let Some(_guards) = report.check("package_paths", dirs) else { return; };
    let initial_pending = report.check("transaction_pending", transaction::check_pending(&target));
    if query == PreviewAction::Status {
        report.check("unexpected_backup", transaction::check_backup(&target));
        // A new project may have neither directory. Recovery files still take precedence.
        if matches!(transaction::exists(&config), Ok(false)) && matches!(transaction::exists(&target), Ok(false)) { return; }
    }
    let Some(_config) = report.check("package_paths", pin_plain_directory(&config).map_err(at(&config))) else { return; };
    let cache_dirs = [&library, &cache].into_iter().map(|dir| {
        transaction::exists(dir)?.then(|| pin_plain_directory(dir).map_err(at(dir))).transpose()
    }).collect::<Outcome<Vec<_>>>();
    let cache_dirs = report.check("cache_paths", cache_dirs);

    let manifest_path = config.join("manifest.json");
    let manifest_bytes = report.check("manifest", limited(&manifest_path, MAX_JSON));
    let roots = manifest_bytes.as_deref().and_then(|bytes| report.check("manifest", manifest_roots(&manifest_path, bytes)));
    report.root_requirements = roots.clone();
    let roots = roots.filter(|roots| report.check("manifest", resolve::validate_roots(roots)).is_some());

    let lock_path = config.join(LOCK);
    let lock_bytes = report.check("lock", transaction::optional(&lock_path));
    let old = lock_bytes.as_ref().and_then(|bytes| report.check("lock", read_lock(&lock_path, bytes.as_deref())));
    let installed = report.check("installed", transaction::read_installed(&target));
    let old_lock = old.as_ref().and_then(Option::as_ref);
    let state = installed.as_ref().and_then(Option::as_ref);
    report.locked_versions = old_lock.map(versions);
    report.installed_versions = state.map(|state| versions(&state.current));
    report.previous_versions = state.and_then(|state| state.previous.as_ref()).map(versions);
    if let Some(state) = state { report.check("installed", transaction::verify_installed(&target, state)); }

    match query {
        PreviewAction::Status => {
            if let Some(lock) = old_lock {
                if roots.as_ref().is_some_and(|roots| roots != &lock.dependencies) {
                    report.check::<()>("lock_requirements_changed", Err("manifest differs from packages-lock.json".into()));
                }
            }
            if let Some(lock) = old_lock.or_else(|| state.map(|state| &state.current)) && cache_dirs.is_some() {
                if let Some(missing) = report.check("cache", missing_cache(lock, &cache)) { report.missing_cache = missing; }
            }
            if old.is_some() && installed.is_some() {
                report.differences = differences(&target, state, report.locked_versions.as_ref(), old_lock);
            }
        }
        PreviewAction::Plan(action) => {
            if let (Some(roots), Some(_), Some(_), Some(_)) = (roots, old.as_ref(), installed.as_ref(), &cache_dirs) {
                plan(project, &config, &cache, &target, action, roots, old_lock, state, report);
            }
        }
    }

    if initial_pending.is_some() { report.check("transaction_pending", transaction::check_pending(&target)); }
    if let (Some(manifest_bytes), Some(lock_bytes), Some(installed)) = (manifest_bytes, lock_bytes, installed) {
        report.check("state_changed", (|| {
            if limited(&manifest_path, MAX_JSON)? != manifest_bytes || transaction::optional(&lock_path)? != lock_bytes
                || transaction::read_installed(&target)? != installed
            {
                return Err("package manifest, lock or installed marker changed during preview".into());
            }
            Ok(())
        })());
    }
}

fn read_lock(path: &Path, bytes: Option<&[u8]>) -> Outcome<Option<Lock>> {
    bytes.map(|bytes| {
        let lock: Lock = parse(path, bytes)?;
        lock.selected()?;
        Ok(lock)
    }).transpose()
}

fn plan(project: &Project, config: &Path, cache: &Path, target: &Path, action: Action, roots: Dependencies, old: Option<&Lock>, state: Option<&Installed>, report: &mut PreviewReport) {
    let registry = config.join("registry");
    let Some((pinned, selected)) = report.check("selection", selection(action, &roots, old, state, &registry)) else { return; };
    report.planned_versions = Some(selected.iter().map(|(name, package)| (name.clone(), package.version.clone())).collect());
    report.differences = differences(target, state, report.planned_versions.as_ref(), pinned);
    if let Some(lock) = pinned {
        let Some(missing) = report.check("cache", missing_cache(lock, cache)) else { return; };
        report.missing_cache = missing;
    }
    if offline(action) && !report.missing_cache.is_empty() {
        for (name, version) in &report.missing_cache {
            report.blockers.push(PreviewBlocker { code: "offline_cache_missing", message: format!("offline package unavailable: {name} {version}") });
        }
        return;
    }
    let Some(mut guids) = report.check("project_assets", tree::project_guids(project)) else { return; };
    let mut current = Lock { schema: SCHEMA, dependencies: roots, packages: Default::default() };
    for (name, package) in selected {
        let locked = pinned.and_then(|lock| lock.packages.get(&name));
        let Some((hash, cached)) = report.check("package_source", tree::prepare(&registry, cache, None, &package, locked, offline(action), &mut guids)) else { return; };
        if !cached { report.missing_cache.insert(name.clone(), package.version.clone()); }
        if report.check("version_drift", guard_version(old, &package, &hash)).is_none() { return; }
        current.packages.insert(name, super::Locked { package, hash });
    }
    report.differences = differences(target, state, report.planned_versions.as_ref(), Some(&current));
    let changed = changed(target, old, state, &current);
    report.changed = Some(changed);
    if changed {
        report.check("unexpected_backup", transaction::check_backup(target));
        let previous = state.and_then(|state| if state.current == current { state.previous.clone() } else { Some(state.current.clone()) });
        report.check("metadata_size", super::json(&Installed { current, previous }).map(|_| ()));
    }
}
