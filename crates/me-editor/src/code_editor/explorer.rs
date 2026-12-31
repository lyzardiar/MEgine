//! Mounted project assets and open documents share the native Code dock.
use std::{cell::{Cell, RefCell}, fs::File, path::Path};

use crate::{asset_db::file_actions::is_text, state::EditorState};
use me_app::App;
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
const FILTER: &str = "CodeExplorerFilter";
const FILTER_CLEAR: &str = "CodeExplorerFilterClear";
const DIRECTORY: &str = "CodeExplorerDir_";
const FILE: &str = "CodeExplorerFile_";
const OPEN: &str = "CodeExplorerOpen_";
const OPEN_FILES: &str = "CodeExplorerOpenFiles";
const ATTACH_FILE: &str = "CodeExplorerAttachFile_";
const ATTACH_OPEN: &str = "CodeExplorerAttachOpen_";
const COMPACT: f32 = 620.0;
const RAIL: f32 = 30.0;
const SIDEBAR: f32 = 208.0;

#[derive(Default)]
pub(super) struct State {
    compact: Cell<bool>,
    hidden: bool,
    pub(super) open_files_collapsed: bool,
    overlay: Cell<bool>,
    pub(super) filter: String,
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
        let sidebar = (w * 0.175).clamp(SIDEBAR, 252.0).min((w - rail).max(0.0));
        Layout { rail, sidebar, compact, open, editor: (w - rail - if open && !compact { sidebar } else { 0.0 }).max(0.0) }
    }

    pub(super) fn is_open(&self) -> bool { self.open() }

    fn open(&self) -> bool { if self.compact.get() { self.overlay.get() } else { !self.hidden } }

    pub(super) fn dismiss_overlay(&self) -> bool { self.overlay.replace(false) }

    pub(super) fn clear_filter(&mut self) {
        self.filter.clear();
        self.offset.set(0.0);
    }

    pub(super) fn reset_scroll(&self) { self.offset.set(0.0); }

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

pub(super) fn press(state: &mut EditorState, app: &mut App, name: &str) -> bool {
    if !name.starts_with("CodeExplorer") { return false; }
    if state.code.close || state.code.reload { return true; }
    if let Some(relative) = name.strip_prefix(ATTACH_FILE).or_else(|| name.strip_prefix(ATTACH_OPEN)) {
        attach(state, Path::new(relative), name.starts_with(ATTACH_OPEN));
        return true;
    }
    let explorer = &mut state.code.explorer;
    let open = explorer.open();
    let catalog = explorer.catalog.get_mut();
    match name {
        FILTER => {
            state.code.field = super::Field::ExplorerFilter;
            state.code.replace_input = false;
            super::focus(state);
            return true;
        }
        FILTER_CLEAR => {
            explorer.clear_filter();
            state.code.field = super::Field::ExplorerFilter;
            state.code.replace_input = false;
            super::focus(state);
            return true;
        }
        TOGGLE => {
            explorer.toggle();
            if !explorer.open() && state.code.field == super::Field::ExplorerFilter { state.code.field = super::Field::Body; }
        }
        OPEN_EMPTY if state.code.docs.is_empty() && !open => {
            explorer.toggle();
            state.code.field = super::Field::Body;
        }
        PROJECT if catalog.is_current(state.asset_index_revision, &state.project_root, &state.assets_root) => {
            state.code.field = super::Field::Body;
            if !catalog.is_filtering() { catalog.toggle(Path::new("")); }
        }
        REVEAL => {
            state.code.field = super::Field::Body;
            explorer.reveal.set(true);
        }
        OPEN_FILES if !state.code.docs.is_empty() => {
            state.code.field = super::Field::Body;
            explorer.open_files_collapsed = !explorer.open_files_collapsed;
            let offset = if explorer.open_files_collapsed { (explorer.offset.get() - state.code.docs.len() as f32).max(0.0) } else { 0.0 };
            explorer.offset.set(offset);
        }
        _ => {
            if let Some(index) = name.strip_prefix(OPEN).and_then(|index| index.parse::<usize>().ok()).filter(|&index| index < state.code.docs.len()) {
                explorer.dismiss_overlay();
                state.code.activate(index);
            } else if catalog.is_current(state.asset_index_revision, &state.project_root, &state.assets_root) {
                if let Some(relative) = name.strip_prefix(DIRECTORY).map(Path::new).filter(|path| catalog.has_folder(path)) {
                    state.code.field = super::Field::Body;
                    if !catalog.is_filtering() {
                        if pin_directories(&state.project_root, &state.project_root.join(relative)).is_some() { catalog.toggle(relative); }
                        else { unavailable(state, relative); }
                    }
                } else if let Some(relative) = name.strip_prefix(FILE).map(Path::new).filter(|path| catalog.files.contains_key(*path)) {
                    let path = state.project_root.join(relative);
                    explorer.dismiss_overlay();
                    state.code.field = super::Field::Body;
                    if is_text(&path) {
                        if let Some((_pins, _file)) = pin_file(&state.project_root, &path) {
                            super::open(state, &path);
                        } else { unavailable(state, relative); }
                    } else {
                        reveal_code_asset(state, app, path);
                    }
                    super::focus(state);
                    return true;
                }
            }
        }
    }
    super::focus(state);
    true
}

fn attach(state: &mut EditorState, relative: &Path, open: bool) {
    if state.agent_busy() { return; }
    let path = state.project_root.join(relative);
    if asset_path(&state.project_root, &state.assets_root, &path) != Some(relative) || !is_text(&path) { return; }
    let current = if open { state.code.docs.iter().any(|doc| doc.path == path) } else {
        let catalog = state.code.explorer.catalog.borrow();
        catalog.is_current(state.asset_index_revision, &state.project_root, &state.assets_root) && catalog.files.contains_key(relative)
    };
    if !current { return; }
    if let Some((_pins, _file)) = pin_file(&state.project_root, &path) {
        super::assistant::attach_file(state, &path);
    } else { unavailable(state, relative); }
}

fn pin_file(root: &Path, path: &Path) -> Option<(Vec<File>, File)> {
    let pins = pin_directories(root, path.parent()?)?;
    let file = me_project::open_plain_file(path, false, false).ok()?;
    Some((pins, file))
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

pub(crate) fn reveal_code_asset(state: &mut EditorState, app: &mut App, path: std::path::PathBuf) {
    use crate::{project_panel::{rows::Cursor, selection}, state::audio};
    if let Some(parent) = path.parent()
        && path.starts_with(&state.assets_root)
        && state.project_asset_index_is_current()
        && state.asset_children.get(parent).is_some_and(|children| {
            children.iter().any(|&index| state.asset_index.get(index).is_some_and(|entry| !entry.is_dir && entry.path == path))
        })
        && let Some(_pins) = pin_directories(&state.project_root, parent)
        && let Ok(_file) = me_project::open_plain_file(&path, false, false) {
        if (state.selected_asset.as_ref() != Some(&path) || state.audio.draft.as_ref().is_some_and(|draft| draft.path != path))
            && audio::importer::guard(state, audio::importer::Deferred::CodeAsset(path.clone())) { return; }
        if state.selected_asset.as_ref() == Some(&path) && audio::is_audio(&path) { audio::importer::inspect(state, app, &path); }
        crate::control_actions::click_asset(state, path.clone(), false, false, app, None);
        if state.current_dir != parent || state.project_favorite.is_some() { state.open_folder(parent.to_owned()); }
        state.project_search.clear();
        state.project_type_filter = crate::state::AssetTypeFilter::All;
        let cursor = Cursor::Asset(path);
        selection::single(state, cursor.clone());
        state.project_keyboard_cursor = Some(cursor);
        state.script_ui.project_reveal.set(true);
    } else {
        state.code.status = format!("Asset is no longer available: {}", state.rel_path(&path));
        state.refresh_assets();
    }
}
