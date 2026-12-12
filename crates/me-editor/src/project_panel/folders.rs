use crate::state::EditorState;
use std::{
    cell::{Cell, Ref, RefCell},
    collections::{HashSet, hash_set::Drain},
    path::{Path, PathBuf},
    rc::Rc,
};

/// Changing directory expansion invalidates the display once, independent of its size.
#[derive(Default)]
pub(crate) struct Expansion {
    paths: HashSet<PathBuf>,
    revision: Rc<()>,
}

impl Expansion {
    pub(crate) fn contains(&self, path: &Path) -> bool {
        self.paths.contains(path)
    }

    pub(crate) fn insert(&mut self, path: PathBuf) -> bool {
        let changed = self.paths.insert(path);
        if changed {
            self.revision = Rc::new(());
        }
        changed
    }

    pub(crate) fn remove(&mut self, path: &Path) -> bool {
        let changed = self.paths.remove(path);
        if changed {
            self.revision = Rc::new(());
        }
        changed
    }

    pub(crate) fn retain(&mut self, keep: impl FnMut(&PathBuf) -> bool) {
        let before = self.paths.len();
        self.paths.retain(keep);
        if before != self.paths.len() {
            self.revision = Rc::new(());
        }
    }

    pub(crate) fn clear(&mut self) {
        if !self.paths.is_empty() {
            self.revision = Rc::new(());
        }
        self.paths.clear();
    }

    pub(crate) fn drain(&mut self) -> Drain<'_, PathBuf> {
        if !self.paths.is_empty() {
            self.revision = Rc::new(());
        }
        self.paths.drain()
    }
}

impl FromIterator<PathBuf> for Expansion {
    fn from_iter<T: IntoIterator<Item = PathBuf>>(iter: T) -> Self {
        Self {
            paths: iter.into_iter().collect(),
            revision: Rc::new(()),
        }
    }
}

type Row = (Option<usize>, usize);

#[derive(Default)]
pub(crate) struct Cache {
    layout: RefCell<Option<Layout>>,
    pub(crate) scroll: Cell<f32>,
    pub(crate) scroll_max: Cell<f32>,
    #[cfg(test)]
    rebuilds: std::cell::Cell<usize>,
}

struct Layout {
    revision: u64,
    mount: PathBuf,
    expanded: Rc<()>,
    rows: Vec<Row>,
}

impl Cache {
    pub(super) fn rows<'a>(&'a self, state: &EditorState) -> Ref<'a, [Row]> {
        if self.layout.borrow().as_ref().is_none_or(|layout| {
            layout.revision != state.asset_index_revision
                || layout.mount != state.assets_root
                || !Rc::ptr_eq(&layout.expanded, &state.expanded_dirs.revision)
        }) {
            *self.layout.borrow_mut() = Some(Layout::build(state));
            #[cfg(test)]
            self.rebuilds.set(self.rebuilds.get() + 1);
        }
        Ref::map(self.layout.borrow(), |cache| {
            cache.as_ref().unwrap().rows.as_slice()
        })
    }
}

pub(super) fn has_children(state: &EditorState, dir: &Path) -> bool {
    state
        .asset_children
        .get(dir)
        .and_then(|indices| indices.first())
        .and_then(|&index| state.asset_index.get(index))
        .is_some_and(|entry| entry.is_dir)
}

impl Layout {
    fn build(state: &EditorState) -> Self {
        let mut rows = vec![(None, 0)];
        let mut stack = Vec::new();
        let append_children = |path: &Path, depth, stack: &mut Vec<(usize, usize)>| {
            if !state.expanded_dirs.contains(path) {
                return;
            }
            let Some(children) = state.asset_children.get(path) else {
                return;
            };
            // Project Catalog sorts siblings with all folders before the files.
            // Skip the file suffix without enumerating or allocating for its entries.
            let directories = children.partition_point(|&index| {
                state
                    .asset_index
                    .get(index)
                    .is_some_and(|entry| entry.is_dir)
            });
            stack.extend(
                children[..directories]
                    .iter()
                    .rev()
                    .map(|&index| (index, depth)),
            );
        };
        append_children(&state.assets_root, 1, &mut stack);
        while let Some((index, depth)) = stack.pop() {
            rows.push((Some(index), depth));
            if let Some(entry) = state.asset_index.get(index) {
                append_children(&entry.path, depth + 1, &mut stack);
            }
        }
        Self {
            revision: state.asset_index_revision,
            mount: state.assets_root.clone(),
            expanded: Rc::clone(&state.expanded_dirs.revision),
            rows,
        }
    }
}

#[cfg(test)]
mod tests;
