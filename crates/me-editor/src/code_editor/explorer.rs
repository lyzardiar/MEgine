//! Mounted project assets and open documents share the native Code dock.
use std::{cell::{Cell, RefCell}, fs::File, path::Path};

use crate::{asset_db::file_actions::is_text, state::EditorState};
use me_ui::{UiNodeId, UiTree};

mod catalog;
mod view;
#[cfg(test)]
mod tests;

use catalog::Catalog;

pub(super) const OPEN_EMPTY: &str = "CodeExplorerOpenEmpty";
const TOGGLE: &str = "CodeExplorerToggle";
const PROJECT: &str = "CodeExplorerProject";
const REVEAL: &str = "CodeExplorerReveal";
const DIRECTORY: &str = "CodeExplorerDir_";
const FILE: &str = "CodeExplorerFile_";
const OPEN: &str = "CodeExplorerOpen_";
const COMPACT: f32 = 620.0;
const RAIL: f32 = 30.0;
const SIDEBAR: f32 = 208.0;

#[derive(Default)]
pub(super) struct State {
    compact: Cell<bool>,
    hidden: bool,
    overlay: Cell<bool>,
    catalog: RefCell<Catalog>,
    offset: Cell<f32>,
    max_offset: Cell<f32>,
    reveal: Cell<bool>,
}

#[derive(Clone, Copy)]
pub(super) struct Layout {
    rail: f32,
    sidebar: f32,
    compact: bool,
    open: bool,
    pub(super) editor: f32,
}

impl Layout {
    pub(super) fn docked(self) -> bool { self.open && !self.compact }
    pub(super) fn overlay(self) -> bool { self.open && self.compact }
}

impl State {
    pub(super) fn layout(&self, w: f32) -> Layout {
        let compact = w < COMPACT;
        if self.compact.replace(compact) != compact { self.overlay.set(false); }
        let open = self.open();
        let rail = RAIL.min(w);
        let sidebar = SIDEBAR.min((w - rail).max(0.0));
        Layout { rail, sidebar, compact, open, editor: (w - rail - if open && !compact { sidebar } else { 0.0 }).max(0.0) }
    }

    fn open(&self) -> bool { if self.compact.get() { self.overlay.get() } else { !self.hidden } }

    pub(super) fn dismiss_overlay(&self) -> bool { self.overlay.replace(false) }

    pub(super) fn toggle(&mut self) {
        let opened = if self.compact.get() { !self.overlay.replace(!self.overlay.get()) }
            else { self.hidden = !self.hidden; !self.hidden };
        if opened { self.reveal.set(true); }
    }

    pub(super) fn wheel(&self, dy: f32) {
        if dy.is_finite() { self.offset.set((self.offset.get() - dy * 3.0).clamp(0.0, self.max_offset.get())); }
    }
}

pub(super) fn rail(tree: &mut UiTree, state: &EditorState, layout: Layout, h: f32) -> UiNodeId {
    view::rail(tree, state, layout, h)
}

pub(super) fn build(tree: &mut UiTree, state: &EditorState, layout: Layout, h: f32) -> (UiNodeId, Option<UiNodeId>) {
    view::build(tree, state, layout, h)
}

pub(super) fn press(state: &mut EditorState, name: &str) -> bool {
    if !name.starts_with("CodeExplorer") { return false; }
    if state.code.close || state.code.reload { return true; }
    let explorer = &mut state.code.explorer;
    let open = explorer.open();
    let catalog = explorer.catalog.get_mut();
    match name {
        TOGGLE => explorer.toggle(),
        OPEN_EMPTY if state.code.docs.is_empty() && !open => explorer.toggle(),
        PROJECT if catalog.is_current(state.asset_index_revision, &state.project_root, &state.assets_root) => catalog.toggle(Path::new("")),
        REVEAL => explorer.reveal.set(true),
        _ => {
            if let Some(index) = name.strip_prefix(OPEN).and_then(|index| index.parse::<usize>().ok()).filter(|&index| index < state.code.docs.len()) {
                explorer.dismiss_overlay();
                state.code.activate(index);
            } else if catalog.is_current(state.asset_index_revision, &state.project_root, &state.assets_root) {
                if let Some(relative) = name.strip_prefix(DIRECTORY).map(Path::new).filter(|path| catalog.has_folder(path)) {
                    if pin_directories(&state.project_root, &state.project_root.join(relative)).is_some() { catalog.toggle(relative); }
                    else { unavailable(state, relative); }
                } else if let Some(relative) = name.strip_prefix(FILE).map(Path::new).filter(|path| catalog.files.contains_key(*path)) {
                    let path = state.project_root.join(relative);
                    explorer.dismiss_overlay();
                    if let Some(parent) = path.parent()
                        && let Some(_pins) = pin_directories(&state.project_root, parent)
                        && let Ok(_file) = me_project::open_plain_file(&path, false, false) {
                        if is_text(&path) { super::open(state, &path); }
                        else { inspect(state, path); }
                    } else { unavailable(state, relative); }
                    super::focus(state);
                    return true;
                }
            }
        }
    }
    super::focus(state);
    true
}

fn asset_path<'a>(project: &Path, mount: &Path, path: &'a Path) -> Option<&'a Path> {
    let relative = path.strip_prefix(project).ok()?;
    (mount.starts_with(project) && path.starts_with(mount) && path != mount
        && relative.to_str().is_some() && me_project::relative_path(relative).is_ok_and(|checked| checked == relative)
        && !relative.iter().any(|part| {
            part.to_string_lossy().starts_with('.') || ["Library", "target", "tmp", me_project::PROJECT_FILE].iter().any(|name| part.eq_ignore_ascii_case(name))
        })
        && !relative.iter().next().is_some_and(|part| part.eq_ignore_ascii_case("ProjectSettings"))
        && !relative.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("meta"))).then_some(relative)
}

fn pin_directories(root: &Path, path: &Path) -> Option<Vec<File>> {
    let relative = path.strip_prefix(root).ok()?;
    let mut parent = root.to_owned();
    let mut pins = vec![me_project::pin_plain_directory(&parent).ok()?];
    for part in relative.components() {
        let std::path::Component::Normal(part) = part else { return None; };
        parent.push(part);
        pins.push(me_project::pin_plain_directory(&parent).ok()?);
    }
    Some(pins)
}

fn unavailable(state: &mut EditorState, relative: &Path) {
    state.code.status = format!("Asset is no longer available: {}", relative.display());
    state.refresh_assets();
}

fn inspect(state: &mut EditorState, path: std::path::PathBuf) {
    use crate::project_panel::{rows::Cursor, selection};
    if let Some(parent) = path.parent().filter(|parent| *parent != state.current_dir.as_path()) { state.open_folder(parent.to_owned()); }
    state.project_search.clear();
    state.project_type_filter = crate::state::AssetTypeFilter::All;
    crate::control_actions::inspect_asset(state, path.clone());
    let cursor = Cursor::Asset(path);
    selection::single(state, cursor.clone());
    state.project_keyboard_cursor = Some(cursor);
    state.script_ui.project_reveal.set(true);
}
