use super::Result;
use me_asset::AssetMeta;
use me_project::{PROJECT_FILE, Project, cache_paths::is_reparse_or_symlink, open_plain_file, pin_plain_directory};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fs::{self, File}, io::{ErrorKind, Read}, path::{Path, PathBuf}};

pub(super) fn is_meta(path: &Path) -> bool { path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("meta")) }

fn skip(name: &str) -> bool {
    name.starts_with('.') || matches!(name.to_ascii_lowercase().as_str(),
        "library" | "target" | "tmp" | "temp" | "obj" | "node_modules" | "build" | "builds" | "dist" | "output" | "cache")
}

pub(super) fn inventory(project: &Project, include_meta: bool) -> Result<BTreeSet<PathBuf>> {
    let mut directories = vec![project.assets.clone()];
    let scripts = project.root.join("scripts");
    if include_meta && project.assets != project.root && scripts.try_exists().map_err(|e| e.to_string())? {
        directories.push(scripts.clone());
    }
    let mut result = BTreeSet::new();
    let mut names = BTreeSet::new();
    while let Some(dir) = directories.pop() {
        let _pin = pin_plain_directory(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;
        if dir != project.root && dir.join(PROJECT_FILE).try_exists().map_err(|e| e.to_string())? { continue; }
        for entry in fs::read_dir(&dir).map_err(|error| format!("{}: {error}", dir.display()))? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            let meta = fs::symlink_metadata(&path).map_err(|error| format!("{}: {error}", path.display()))?;
            if is_reparse_or_symlink(&meta) || skip(&entry.file_name().to_string_lossy()) { continue; }
            if meta.is_dir() { directories.push(path); continue; }
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            let scene = path.starts_with(&project.assets) && (name.ends_with(".mscene.ron") || name.ends_with(".mscene.bin"));
            if !meta.is_file() || !(scene || include_meta && is_meta(&path)) { continue; }
            if is_meta(&path) {
                let source = path.with_extension("");
                let source_meta = fs::symlink_metadata(&source).map_err(|e| format!("{}: missing companion: {e}", path.display()))?;
                if is_reparse_or_symlink(&source_meta) || !source_meta.is_file() && !source_meta.is_dir() {
                    return Err(format!("{}: unsafe companion", path.display()));
                }
                if source_meta.is_dir() { continue; }
            }
            let relative = path.strip_prefix(&project.root).map_err(|e| e.to_string())?;
            if !me_project::relative_path(relative).is_ok_and(|path| path == relative) || !names.insert(relative.to_string_lossy().to_lowercase()) {
                return Err(format!("ambiguous project path: {}", relative.display()));
            }
            result.insert(relative.to_owned());
        }
    }
    Ok(result)
}

pub(super) fn pin_parents(root: &Path, relative: &Path, create: bool) -> Result<Vec<File>> {
    let safe = me_project::relative_path(relative).map_err(|err| err.to_string())?;
    let mut path = root.to_owned();
    let mut handles = Vec::new();
    for part in safe.parent().unwrap().components() {
        path.push(part);
        if create && let Err(error) = fs::create_dir(&path) && error.kind() != ErrorKind::AlreadyExists {
            return Err(format!("{}: {error}", path.display()));
        }
        handles.push(pin_plain_directory(&path).map_err(|error| format!("{}: {error}", path.display()))?);
    }
    Ok(handles)
}

pub(super) fn read(root: &Path, path: &Path) -> Result<Vec<u8>> {
    let _parents = pin_parents(root, path, false)?;
    let mut bytes = Vec::new();
    open_plain_file(&root.join(path), false, false).and_then(|mut file| file.read_to_end(&mut bytes))
        .map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(bytes)
}

pub(super) fn digest(bytes: &[u8]) -> String { blake3::hash(bytes).to_hex().to_string() }

fn revision(root: &Path, path: &Path) -> Result<Option<String>> {
    let _parents = pin_parents(root, path, false)?;
    let file = match open_plain_file(&root.join(path), false, false) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        result => result.map_err(|error| format!("{}: {error}", path.display()))?,
    };
    let mut hash = blake3::Hasher::new();
    hash.update_reader(file).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(Some(hash.finalize().to_hex().to_string()))
}

pub(super) fn check(root: &Path, path: &Path, hash: &str) -> Result<()> {
    if revision(root, path)?.as_deref() == Some(hash) { Ok(()) } else { Err(format!("{}: revision conflict", path.display())) }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Companion {
    path: PathBuf,
    hash: Option<String>,
}

pub(super) fn companion(root: &Path, path: &Path, changing: &BTreeSet<PathBuf>) -> Result<Option<Companion>> {
    let mate = if is_meta(path) { path.with_extension("") } else { AssetMeta::sidecar_path(path) };
    if changing.contains(&mate) { return Ok(None); }
    let hash = revision(root, &mate)?;
    if is_meta(path) && hash.is_none() { return Err(format!("{}: missing source file", mate.display())); }
    Ok(Some(Companion { path: mate, hash }))
}

impl Companion {
    pub(super) fn verify(&self, root: &Path) -> Result<()> {
        if revision(root, &self.path)? != self.hash { return Err(format!("{}: companion modified", self.path.display())); }
        Ok(())
    }
}
