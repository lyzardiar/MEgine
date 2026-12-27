//! Discover loose fonts by enumerating only new or changed directories.

use std::{collections::BTreeMap, fs, io, path::{Path, PathBuf}, time::SystemTime};

pub struct FontAssetFile {
    path: PathBuf,
    relative: String,
    editor_visible: bool,
}

impl FontAssetFile {
    pub fn path(&self) -> &Path { &self.path }
    pub fn relative(&self) -> &str { &self.relative }
    pub fn editor_visible(&self) -> bool { self.editor_visible }

    /// Import with defaults when the sidecar is absent, preserving settings if another writer imported it first.
    pub fn import_if_missing(&self, project: &Path) -> Result<(), crate::FontImportError> {
        let invalid_path = || crate::FontImportError::InvalidPath(self.relative.clone());
        let relative = crate::sprite_index::normalize_asset_path(&self.relative).map_err(|_| invalid_path())?;
        if !self.editor_visible || self.path != project.join(&relative) || !self.path.starts_with(me_project::asset_mount(project)) {
            return Err(invalid_path());
        }
        let root = project.canonicalize()?;
        me_project::contained_file(&root, Path::new(&relative), "FileMissing").map_err(|_| invalid_path())?;
        crate::font::import_path(&self.path, &self.relative, None).map(|_| ())
    }
}

#[derive(Default)]
pub struct FontAssetFiles {
    mount: PathBuf,
    root: Directory,
}

impl FontAssetFiles {
    pub fn discover(&mut self, project: &Path) -> io::Result<Vec<FontAssetFile>> {
        self.discover_cancellable(project, || false)
    }

    pub fn discover_cancellable(&mut self, project: &Path, cancelled: impl Fn() -> bool) -> io::Result<Vec<FontAssetFile>> {
        check(&cancelled)?;
        let mount = me_project::asset_mount(project);
        if self.mount != mount {
            self.mount = mount;
            self.root = Directory::default();
        }
        let mut files = Vec::new();
        self.root.discover(project, &self.mount, true, true, &mut files, &cancelled)?;
        files.sort_unstable_by(|a, b| a.relative.cmp(&b.relative));
        Ok(files)
    }
}

fn check(cancelled: &impl Fn() -> bool) -> io::Result<()> {
    if cancelled() { return Err(io::ErrorKind::Interrupted.into()); }
    Ok(())
}

#[derive(Default)]
struct Directory {
    stamp: Option<(SystemTime, Option<SystemTime>)>,
    dirs: BTreeMap<PathBuf, (bool, Self)>,
    fonts: Vec<(PathBuf, bool)>,
}

impl Directory {
    fn discover(&mut self, project: &Path, dir: &Path, root: bool, visible: bool, files: &mut Vec<FontAssetFile>, cancelled: &impl Fn() -> bool) -> io::Result<()> {
        check(cancelled)?;
        let meta = match fs::symlink_metadata(dir) {
            Ok(meta) => meta,
            Err(error) if error.kind() == io::ErrorKind::NotFound => { *self = Self::default(); return Ok(()); }
            Err(error) => return Err(error),
        };
        if !meta.is_dir() || crate::file::is_link(&meta) {
            *self = Self::default();
            if root { return Err(io::Error::new(io::ErrorKind::InvalidData, "project assets root must be a regular directory")); }
            return Ok(());
        }
        let stamp = meta.modified().ok().map(|modified| (modified, meta.created().ok()));
        if stamp.is_none() || self.stamp != stamp {
            self.read_entries(dir, root && dir == project, cancelled)?;
            self.stamp = stamp;
        }
        files.extend(self.fonts.iter().filter_map(|(path, shown)| {
            let relative = path.strip_prefix(project).ok()?.to_str()?;
            #[cfg(not(windows))]
            if relative.contains('\\') { return None; }
            let relative = relative.replace('\\', "/");
            me_project::relative_path(Path::new(&relative)).ok()?;
            Some(FontAssetFile { path: path.clone(), relative, editor_visible: visible && *shown })
        }));
        for (path, (shown, child)) in &mut self.dirs {
            child.discover(project, path, false, visible && *shown, files, cancelled)?;
        }
        Ok(())
    }

    fn read_entries(&mut self, dir: &Path, flat_root: bool, cancelled: &impl Fn() -> bool) -> io::Result<()> {
        let mut dirs = Vec::new();
        let mut fonts = Vec::new();
        for entry in fs::read_dir(dir)? {
            check(cancelled)?;
            let entry = entry?;
            let name = entry.file_name();
            if name.to_str().is_none_or(|name| name.starts_with('.')) { continue; }
            let kind = entry.file_type()?;
            if !kind.is_dir() && !(kind.is_file() && super::is_font_asset(Path::new(&name))) { continue; }
            #[cfg(windows)]
            if crate::file::is_link(&entry.metadata()?) { continue; }
            let shown = me_project::asset_entry_visible(&entry);
            if flat_root && !shown { continue; }
            if kind.is_dir() { dirs.push((entry.path(), shown)); } else { fonts.push((entry.path(), shown)); }
        }
        let mut previous = std::mem::take(&mut self.dirs);
        self.dirs = dirs.into_iter().map(|(path, shown)| {
            let child = previous.remove(&path).map_or_else(Self::default, |(_, child)| child);
            (path, (shown, child))
        }).collect();
        self.fonts = fonts;
        Ok(())
    }
}
