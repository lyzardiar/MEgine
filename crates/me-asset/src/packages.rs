//! Local, versioned asset sets. Only the managed subtree is replaced, under the project activity lock.

mod preview;
mod resolve;
mod transaction;
mod tree;
#[cfg(test)]
mod tests;

pub use preview::{PackageDifference, PreviewAction, PreviewBlocker, PreviewReport, preview};

use me_project::{Project, StagingDir, active_lock::{ActiveRole, ExclusiveProjectLock}};
use serde::{Deserialize, Serialize, de::{DeserializeOwned, MapAccess, Visitor}};
use std::{collections::BTreeMap, fmt, fs, io::Read, path::Path};

type Dependencies = BTreeMap<String, String>;
type Outcome<T> = Result<T, String>;
const SCHEMA: u32 = 1;
const LOCK: &str = "packages-lock.json";
const MARKER: &str = ".mengine-packages.json";
const MAX_JSON: u64 = 4 * 1024 * 1024;
const MAX_CANDIDATES: usize = 2048;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Action {
    /// Respect the portable lock. Only a first install may resolve without one.
    Install { offline: bool },
    Update,
    Rollback,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub packages: BTreeMap<String, String>,
    pub assets: usize,
    pub changed: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: u32,
    #[serde(deserialize_with = "unique_map")]
    dependencies: Dependencies,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    name: String,
    version: String,
    #[serde(default, deserialize_with = "unique_map")]
    dependencies: Dependencies,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Locked {
    package: Package,
    hash: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Lock {
    schema: u32,
    #[serde(deserialize_with = "unique_map")]
    dependencies: Dependencies,
    #[serde(deserialize_with = "unique_map")]
    packages: BTreeMap<String, Locked>,
}

#[derive(Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Installed {
    current: Lock,
    previous: Option<Lock>,
}

// A duplicated key in a dependency list must not silently discard a constraint.
fn unique_map<'de, D: serde::Deserializer<'de>, V: Deserialize<'de>>(de: D) -> Result<BTreeMap<String, V>, D::Error> {
    struct Unique<V>(std::marker::PhantomData<V>);
    impl<'de, V: Deserialize<'de>> Visitor<'de> for Unique<V> {
        type Value = BTreeMap<String, V>;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("unique package names") }
        fn visit_map<A: MapAccess<'de>>(self, mut input: A) -> Result<Self::Value, A::Error> {
            let mut map = BTreeMap::new();
            while let Some((name, value)) = input.next_entry::<String, V>()? {
                if map.insert(name.clone(), value).is_some() {
                    return Err(serde::de::Error::custom(format!("duplicate package {name}")));
                }
            }
            Ok(map)
        }
    }
    de.deserialize_map(Unique(std::marker::PhantomData))
}

fn at(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    |err| format!("{}: {err}", path.display())
}

fn limited(path: &Path, max: u64) -> Outcome<Vec<u8>> {
    let file = me_project::open_plain_single_link_file(path).map_err(at(path))?;
    let mut bytes = Vec::new();
    file.take(max + 1).read_to_end(&mut bytes).map_err(at(path))?;
    if bytes.len() as u64 > max { return Err(format!("{} exceeds the size limit", path.display())); }
    Ok(bytes)
}

fn parse<T: DeserializeOwned>(path: &Path, bytes: &[u8]) -> Outcome<T> {
    serde_json::from_slice(bytes).map_err(|err| format!("{}: {err}", path.display()))
}

fn json<T: Serialize>(value: &T) -> Outcome<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(value).map_err(|err| err.to_string())?;
    bytes.push(b'\n');
    if bytes.len() as u64 > MAX_JSON { return Err("package metadata exceeds the size limit".into()); }
    Ok(bytes)
}

fn check_name(name: &str) -> Outcome<()> {
    if name.len() > 100 || !name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        || !name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'_'))
        || name.contains("..") || !tree::portable(name)
    {
        return Err(format!("invalid package name {name:?}"));
    }
    Ok(())
}

fn check_package(package: &Package) -> Outcome<()> {
    check_name(&package.name)?;
    if package.version.len() > 100 || semver::Version::parse(&package.version).is_err() {
        return Err(format!("invalid version for {}: {}", package.name, package.version));
    }
    package.dependencies.keys().try_for_each(|name| check_name(name))
}

impl Lock {
    fn selected(&self) -> Outcome<BTreeMap<String, Package>> {
        if self.schema != SCHEMA { return Err("unsupported package lock schema".into()); }
        self.dependencies.keys().try_for_each(|name| check_name(name))?;
        let mut selected = BTreeMap::new();
        for (name, locked) in &self.packages {
            check_package(&locked.package)?;
            if *name != locked.package.name || locked.hash.len() != 64 || !locked.hash.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) {
                return Err(format!("invalid locked identity for {name}"));
            }
            selected.insert(name.clone(), locked.package.clone());
        }
        resolve::validate(&self.dependencies, &selected)?;
        Ok(selected)
    }
}

fn descriptor(root: &Path, name: &str, version: &str) -> Outcome<Package> {
    let path = root.join(name).join(version).join("package.json");
    let package: Package = parse(&path, &limited(&path, MAX_JSON)?)?;
    check_package(&package)?;
    if package.name != name || package.version != version {
        return Err(format!("package identity does not match {}", path.display()));
    }
    Ok(package)
}

fn catalog(registry: &Path, roots: &Dependencies) -> Outcome<Vec<Package>> {
    let mut candidates = Vec::new();
    let mut pending: Vec<_> = roots.keys().cloned().collect();
    let mut seen = std::collections::BTreeSet::new();
    if !pending.is_empty() { tree::directory(registry)?; }
    while let Some(name) = pending.pop() {
        if !seen.insert(name.clone()) { continue; }
        let dir = registry.join(&name);
        if !dir.try_exists().map_err(at(&dir))? { continue; }
        tree::directory(&dir)?;
        for entry in fs::read_dir(&dir).map_err(at(&dir))? {
            let entry = entry.map_err(at(&dir))?;
            if candidates.len() >= MAX_CANDIDATES { return Err("too many local package versions".into()); }
            let version = entry.file_name().into_string().map_err(|_| "invalid registry directory name")?;
            tree::directory(&entry.path())?;
            let package = descriptor(registry, &name, &version)?;
            pending.extend(package.dependencies.keys().cloned());
            candidates.push(package);
        }
    }
    Ok(candidates)
}

fn selection<'a>(action: Action, roots: &Dependencies, old: Option<&'a Lock>, installed: Option<&'a Installed>, registry: &Path) -> Outcome<(Option<&'a Lock>, BTreeMap<String, Package>)> {
    let pinned = match action {
        Action::Install { offline: true } if old.is_none() => return Err("offline install requires packages-lock.json".into()),
        Action::Install { .. } => old,
        Action::Update => None,
        Action::Rollback => Some(installed.and_then(|state| state.previous.as_ref()).ok_or("no previous package installation")?),
    };
    let selected = if let Some(lock) = pinned {
        if &lock.dependencies != roots { return Err("manifest differs from the requested lock, restore matching dependencies or use packages update".into()); }
        lock.selected()?
    } else {
        resolve::solve(roots, &catalog(registry, roots)?)?
    };
    Ok((pinned, selected))
}

fn offline(action: Action) -> bool { matches!(action, Action::Install { offline: true } | Action::Rollback) }

fn manifest_roots(path: &Path, source: &[u8]) -> Outcome<Dependencies> {
    let manifest: Manifest = parse(path, source)?;
    if manifest.schema != SCHEMA { return Err("unsupported package manifest schema".into()); }
    manifest.dependencies.keys().try_for_each(|name| check_name(name))?;
    Ok(manifest.dependencies)
}

fn guard_version(old: Option<&Lock>, package: &Package, hash: &str) -> Outcome<()> {
    let name = &package.name;
    let version = &package.version;
    if old.and_then(|lock| lock.packages.get(name)).is_some_and(|item| &item.package.version == version && item.hash != hash) {
        return Err(format!("package content changed without a version bump: {name} {version}"));
    }
    Ok(())
}

fn changed(target: &Path, old: Option<&Lock>, installed: Option<&Installed>, current: &Lock) -> bool {
    installed.is_none_or(|state| &state.current != current) || old != Some(current)
        || current.packages.keys().any(|name| !target.join(name).is_dir())
}

/// Resolve, verify and publish a complete package set. No network or package code is executed.
pub fn apply(project: &Path, action: Action) -> Outcome<Report> {
    let project = Project::open(project).map_err(|err| err.to_string())?;
    if project.assets == project.root { return Err("asset packages require a project with an assets/ directory".into()); }
    let _lock = ExclusiveProjectLock::acquire(&project.root, ActiveRole::Cli, "packages", None).map_err(|err| err.to_string())?;
    let config = project.root.join("Packages");
    let cache = project.root.join("Library/Packages");
    let target = project.assets.join("Packages");
    let _guards = [&project.root, &project.assets, &config, &project.root.join("Library")].map(|dir| me_project::pin_plain_directory(dir).map_err(at(dir)))
        .into_iter().collect::<Outcome<Vec<_>>>()?;
    let manifest_path = config.join("manifest.json");
    let source = limited(&manifest_path, MAX_JSON)?;
    let roots = manifest_roots(&manifest_path, &source)?;
    let lock_path = config.join(LOCK);
    transaction::recover(&target, &lock_path)?;
    let old_bytes = transaction::optional(&lock_path)?;
    let old: Option<Lock> = old_bytes.as_deref().map(|bytes| parse(&lock_path, bytes)).transpose()?;
    if let Some(lock) = &old { lock.selected()?; }
    let installed = transaction::installed(&target)?;
    let registry = config.join("registry");
    let (pinned, selected) = selection(action, &roots, old.as_ref(), installed.as_ref(), &registry)?;
    let mut guids = tree::project_guids(&project)?;
    let project_count = guids.len();
    if !cache.try_exists().map_err(at(&cache))? { fs::create_dir(&cache).map_err(at(&cache))?; }
    let _cache = me_project::pin_plain_directory(&cache).map_err(at(&cache))?;
    let stage = StagingDir::new(&project.assets).map_err(|err| err.to_string())?;
    let mut current = Lock { schema: SCHEMA, dependencies: roots, packages: BTreeMap::new() };
    for (name, package) in selected {
        let locked = pinned.and_then(|lock| lock.packages.get(&name));
        let (hash, _) = tree::prepare(&registry, &cache, Some(&stage.path().join(&name)), &package, locked, offline(action), &mut guids)?;
        guard_version(old.as_ref(), &package, &hash)?;
        current.packages.insert(name, Locked { package, hash });
    }
    let changed = changed(&target, old.as_ref(), installed.as_ref(), &current);
    let report = Report {
        packages: current.packages.iter().map(|(name, item)| (name.clone(), item.package.version.clone())).collect(),
        assets: guids.len() - project_count,
        changed,
    };
    if changed {
        let previous = installed.as_ref().and_then(|state| if state.current == current { state.previous.clone() } else { Some(state.current.clone()) });
        let marker = stage.path().join(MARKER);
        fs::write(&marker, json(&Installed { current: current.clone(), previous })?).map_err(at(&marker))?;
        transaction::publish(stage, &target, installed.as_ref(), &lock_path, &json(&current)?, || {
            if limited(&manifest_path, MAX_JSON)? != source || transaction::optional(&lock_path)? != old_bytes {
                return Err("package manifest or lock changed during installation".into());
            }
            Ok(old_bytes.is_some())
        })?;
    }
    Ok(report)
}
