//! Audited project asset tree walker and reusable file snapshot.

use crate::{AssetError, file};
use std::collections::HashSet;
use std::fs::{self, DirEntry};
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug)]
pub(crate) enum WalkScope { AssetsMount, ProjectRoot, AssetsOnly }

pub(crate) struct WalkOptions<'a> {
    pub(crate) scope: WalkScope,
    pub(crate) skip_dir: Option<&'a Path>,
    pub(crate) check_visibility: bool,
    pub(crate) detect_cycles: bool,
    pub(crate) strict_assets_root: bool,
    pub(crate) cancelled: &'a dyn Fn() -> bool,
}

fn never_cancelled() -> bool { false }

impl WalkOptions<'_> {
    pub(crate) fn for_scope(scope: WalkScope) -> Self {
        Self { scope, skip_dir: None, check_visibility: false, detect_cycles: false, strict_assets_root: true, cancelled: &never_cancelled }
    }
}

#[inline]
pub(crate) fn check_cancelled(cancelled: &dyn Fn() -> bool) -> io::Result<()> {
    if cancelled() { Err(io::ErrorKind::Interrupted.into()) } else { Ok(()) }
}

pub(crate) fn check_regular_dir(dir: &Path) -> io::Result<fs::Metadata> {
    let meta = fs::symlink_metadata(dir)?;
    if !meta.is_dir() || file::is_link(&meta) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("not a regular directory: {}", dir.display())));
    }
    Ok(meta)
}

pub(crate) struct CycleGuard {
    root: PathBuf,
    visited: HashSet<PathBuf>,
}

impl CycleGuard {
    pub(crate) fn new(root: PathBuf) -> Self { Self { root, visited: HashSet::new() } }
    pub(crate) fn enter(&mut self, dir: &Path) -> io::Result<PathBuf> {
        let actual = dir.canonicalize()?;
        if !actual.starts_with(&self.root) || !self.visited.insert(actual.clone()) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("cycle or escaped directory: {}", dir.display())));
        }
        Ok(actual)
    }
}

#[inline]
pub(crate) fn confirm_regular_dir(path: &Path) -> io::Result<bool> {
    #[cfg(windows)]
    { let current = fs::symlink_metadata(path)?; Ok(current.is_dir() && !file::is_link(&current)) }
    #[cfg(not(windows))]
    { let _ = path; Ok(true) }
}

pub(crate) fn check_entry_metadata(entry: &DirEntry) -> io::Result<Option<(bool, bool)>> {
    let kind = entry.file_type()?;
    if kind.is_symlink() || (!kind.is_dir() && !kind.is_file()) { return Ok(None); }
    #[cfg(windows)]
    {
        let meta = entry.metadata()?;
        Ok((!file::is_link(&meta)).then_some((meta.is_dir(), meta.is_file())))
    }
    #[cfg(not(windows))]
    Ok(Some((kind.is_dir(), kind.is_file())))
}

/// Walk a project asset tree, passing `(forward_slash_relative, path)` for each regular file.
pub(crate) fn walk_asset_tree(project: &Path, options: &WalkOptions<'_>, mut on_entry: impl FnMut(&str, &Path) -> io::Result<()>) -> io::Result<()> {
    check_cancelled(options.cancelled)?;
    let (start_dir, prefix) = match options.scope {
        WalkScope::AssetsMount => {
            let mount = me_project::asset_mount(project);
            let prefix = if mount == project { "" } else { "assets" };
            (mount, prefix)
        }
        WalkScope::ProjectRoot => (project.to_owned(), ""),
        WalkScope::AssetsOnly => (project.join("assets"), "assets"),
    };
    if options.skip_dir == Some(start_dir.as_path()) { return Ok(()); }
    match fs::symlink_metadata(&start_dir) {
        Ok(meta) if !meta.is_dir() || file::is_link(&meta) => {
            return if options.strict_assets_root {
                Err(io::Error::new(io::ErrorKind::InvalidInput, format!("project assets root must be a regular directory: {}", start_dir.display())))
            } else { Ok(()) };
        }
        Ok(_) => {}
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err),
    }
    let mut guard = options.detect_cycles.then(|| start_dir.canonicalize().map(CycleGuard::new)).transpose()?;
    walk_dir(&start_dir, prefix, options, guard.as_mut(), &mut on_entry)
}

fn walk_dir(dir: &Path, rel_dir: &str, options: &WalkOptions<'_>, mut guard: Option<&mut CycleGuard>, on_entry: &mut impl FnMut(&str, &Path) -> io::Result<()>) -> io::Result<()> {
    check_cancelled(options.cancelled)?;
    if let Some(g) = guard.as_deref_mut() { g.enter(dir)?; }
    let at_flat_root = rel_dir.is_empty();
    for entry in fs::read_dir(dir)? {
        check_cancelled(options.cancelled)?;
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str().filter(|n| !n.starts_with('.')) else { continue };
        if (options.check_visibility || at_flat_root) && !me_project::asset_entry_visible(&entry) { continue; }
        let path = entry.path();
        if options.skip_dir == Some(path.as_path()) { continue; }
        let Some((is_dir, is_file)) = check_entry_metadata(&entry)? else { continue };
        let relative = if at_flat_root { name.to_owned() } else { format!("{rel_dir}/{name}") };
        if is_dir {
            if confirm_regular_dir(&path)? { walk_dir(&path, &relative, options, guard.as_deref_mut(), on_entry)?; }
        } else if is_file {
            on_entry(&relative, &path)?;
        }
    }
    Ok(())
}

/// Reusable, sorted snapshot of all regular files in a project's asset mount.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug)]
pub struct ProjectFileSnapshot { root: PathBuf, flat: bool, files: Vec<(String, PathBuf)> }

#[cfg(not(target_arch = "wasm32"))]
impl ProjectFileSnapshot {
    pub fn scan(project: &Path) -> Result<Self, AssetError> {
        let flat = me_project::asset_mount(project) == project;
        Ok(Self { root: project.to_owned(), flat, files: collect_layout_files(project, flat)? })
    }
    pub fn root(&self) -> &Path { &self.root }
    pub fn is_flat(&self) -> bool { self.flat }
    pub fn files(&self) -> &[(String, PathBuf)] { &self.files }
}

pub(crate) fn collect_layout_files(project: &Path, flat: bool) -> Result<Vec<(String, PathBuf)>, AssetError> {
    let scope = if flat { WalkScope::ProjectRoot } else { WalkScope::AssetsOnly };
    let mut files = Vec::new();
    walk_asset_tree(project, &WalkOptions::for_scope(scope), |rel, path| {
        files.push((rel.to_owned(), path.to_owned()));
        Ok(())
    }).map_err(|err| {
        if err.kind() == io::ErrorKind::InvalidInput && err.to_string().starts_with("project assets root must be a regular directory") {
            AssetError::InvalidSprite("project assets root must be a regular directory".into())
        } else { err.into() }
    })?;
    files.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

pub(crate) fn collect_dir_files(dir: &Path, relative: &str, out: &mut Vec<(String, PathBuf)>) -> Result<(), AssetError> {
    check_regular_dir(dir)?;
    walk_dir(dir, relative, &WalkOptions::for_scope(WalkScope::ProjectRoot), None, &mut |rel, path| {
        out.push((rel.to_owned(), path.to_owned()));
        Ok(())
    })?;
    Ok(())
}
