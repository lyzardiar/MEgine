use std::{collections::{BTreeMap, BTreeSet}, path::{Path, PathBuf}};

use crate::state::EditorState;

use super::asset_path;

#[derive(Default)]
pub(super) struct Catalog {
    revision: Option<u64>,
    root: PathBuf,
    mount: PathBuf,
    children: BTreeMap<PathBuf, Children>,
    expanded: BTreeSet<PathBuf>,
    selected: Option<PathBuf>,
    filter_key: String,
    rows_dirty: bool,
    pub(super) name: String,
    pub(super) files: BTreeMap<PathBuf, usize>,
    pub(super) rows: Vec<Entry>,
}

#[derive(Default)]
struct Children {
    folders: BTreeSet<PathBuf>,
    files: BTreeSet<PathBuf>,
}

pub(super) struct Entry {
    pub(super) path: PathBuf,
    pub(super) depth: usize,
    pub(super) folder: bool,
}

impl Catalog {
    pub(super) fn is_current(&self, revision: u64, root: &Path, mount: &Path) -> bool {
        self.revision == Some(revision) && self.root == root && self.mount == mount
    }

    pub(super) fn sync(&mut self, state: &EditorState, active: Option<&Path>, reveal: bool, filter: &str) -> bool {
        let selected = active.and_then(|path| path.strip_prefix(&state.project_root).ok());
        let was_indexed = selected.is_some_and(|path| self.files.contains_key(path));
        let remounted = self.root != state.project_root || self.mount != state.assets_root || self.revision.is_none();
        if remounted {
            *self = Self::default();
            self.name = me_project::Project::open(&state.project_root).map_or_else(
                |_| state.project_root.file_name().and_then(|name| name.to_str()).unwrap_or("Project").to_owned(),
                |project| project.manifest.name,
            );
        }
        let query = filter.trim().to_ascii_lowercase();
        if self.filter_key != query {
            self.filter_key = query;
            self.rows_dirty = true;
        }
        if !self.is_current(state.asset_index_revision, &state.project_root, &state.assets_root) {
            self.refresh(state);
            if remounted {
                self.expanded.insert(PathBuf::new());
                if let Ok(mount) = state.assets_root.strip_prefix(&state.project_root) { self.expand_to(mount); }
            }
        }
        let reveal = reveal || self.selected.as_deref() != selected || !was_indexed && selected.is_some_and(|path| self.files.contains_key(path));
        if reveal {
            self.selected = selected.map(Path::to_owned);
            if let Some(path) = selected.filter(|path| self.files.contains_key(*path)) { self.expand_to(path.parent().unwrap_or(Path::new(""))); }
        }
        if self.rows_dirty { self.collect_rows(); }
        reveal
    }

    fn refresh(&mut self, state: &EditorState) {
        self.root.clone_from(&state.project_root);
        self.mount.clone_from(&state.assets_root);
        self.revision = Some(state.asset_index_revision);
        self.rows_dirty = true;
        self.children.clear();
        self.files.clear();
        if !state.project_asset_index_is_current() { return; }
        for (index, entry) in state.asset_index.iter().enumerate() {
            let Some(path) = asset_path(&self.root, &self.mount, &entry.path) else { continue; };
            let folder = if entry.is_dir {
                self.children.entry(path.to_owned()).or_default();
                path
            } else {
                self.files.insert(path.to_owned(), index);
                let Some(parent) = path.parent() else { continue; };
                self.children.entry(parent.to_owned()).or_default().files.insert(path.to_owned());
                parent
            };
            for dir in folder.ancestors().take_while(|dir| !dir.as_os_str().is_empty()) {
                let inserted = self.children.entry(dir.parent().unwrap().to_owned()).or_default().folders.insert(dir.to_owned());
                if !inserted { break; }
            }
        }
    }

    fn expand_to(&mut self, path: &Path) {
        for dir in path.ancestors() { self.rows_dirty |= self.expanded.insert(dir.to_owned()); }
    }

    pub(super) fn has_assets(&self) -> bool { self.children.get(Path::new("")).is_some_and(|group| !group.folders.is_empty() || !group.files.is_empty()) }

    pub(super) fn has_folder(&self, path: &Path) -> bool { self.children.contains_key(path) }

    pub(super) fn is_filtering(&self) -> bool { !self.filter_key.is_empty() }

    pub(super) fn expanded_in_view(&self, path: &Path) -> bool { self.is_filtering() || self.expanded.contains(path) }

    #[cfg(test)]
    pub(super) fn expanded(&self, path: &Path) -> bool { self.expanded.contains(path) }

    pub(super) fn toggle(&mut self, path: &Path) {
        if !path.as_os_str().is_empty() && !self.has_folder(path) { return; }
        if !self.expanded.remove(path) { self.expanded.insert(path.to_owned()); }
        self.rows_dirty = true;
    }

    fn collect_rows(&mut self) {
        if self.is_filtering() {
            let mut rows = Vec::new();
            self.collect_filtered(Path::new(""), 0, false, &mut rows);
            self.rows = rows;
            self.rows_dirty = false;
            return;
        }
        let mut stack = Vec::new();
        let add = |stack: &mut Vec<Entry>, path: &Path, depth| {
            if !self.expanded.contains(path) { return; }
            let Some(group) = self.children.get(path) else { return; };
            stack.extend(group.files.iter().rev().map(|path| Entry { path: path.clone(), depth, folder: false }));
            stack.extend(group.folders.iter().rev().map(|path| Entry { path: path.clone(), depth, folder: true }));
        };
        add(&mut stack, Path::new(""), 0);
        let mut rows = Vec::new();
        while let Some(entry) = stack.pop() {
            if entry.folder { add(&mut stack, &entry.path, entry.depth + 1); }
            rows.push(entry);
        }
        self.rows = rows;
        self.rows_dirty = false;
    }

    fn collect_filtered(&self, dir: &Path, depth: usize, parent_matched: bool, rows: &mut Vec<Entry>) -> bool {
        let Some(group) = self.children.get(dir) else { return false; };
        let mut matched = false;
        let query = self.filter_key.as_str();
        for folder in &group.folders {
            let self_matched = parent_matched || folder.to_string_lossy().replace('\\', "/").to_ascii_lowercase().contains(query);
            let slot = rows.len();
            rows.push(Entry { path: folder.clone(), depth, folder: true });
            let child_matched = self.collect_filtered(folder, depth + 1, self_matched, rows);
            if self_matched || child_matched { matched = true; } else { rows.truncate(slot); }
        }
        for file in &group.files {
            if parent_matched || file.to_string_lossy().replace('\\', "/").to_ascii_lowercase().contains(query) {
                rows.push(Entry { path: file.clone(), depth, folder: false });
                matched = true;
            }
        }
        matched
    }
}
