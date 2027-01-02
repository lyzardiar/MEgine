//! Project text documents share the native dock, keyboard and IME pipeline.
mod buffer;
mod diagnostics;
pub(crate) use diagnostics::finish_rename;
mod explorer;
mod file;
mod input;
mod language;
mod panel;
#[cfg(test)]
mod tests;
pub(crate) mod assistant;

use crate::state::{EditorState, FocusPanel, FocusedInput};
use file::Document;
pub(crate) use file::ShaderSource;
pub(crate) use explorer::reveal_code_asset;
use std::{cell::Cell, path::Path};

pub(crate) use input::{insert, key, motion, press, release, wheel};

#[derive(Default, Copy, Clone, PartialEq, Eq)]
enum Field { #[default] Body, Find, Replace, Go, Rename, ExplorerFilter }

#[derive(Default)]
pub(crate) struct Workspace {
    docs: Vec<Document>,
    explorer: explorer::State,
    active: usize,
    pub(crate) review: Option<String>,
    field: Field,
    find: String,
    replace: String,
    go: String,
    rename: String,
    search: bool,
    replace_input: bool,
    close: bool,
    reload: bool,
    status: String,
    items: Vec<language::Item>,
    choice: usize,
    viewport: Cell<(usize, usize)>,
    drag: Option<bool>,
    diagnostics: std::cell::RefCell<diagnostics::Check>,
    pub(crate) diagnostics_redraw: Option<std::sync::Arc<dyn Fn() + Send + Sync>>,
    pub(crate) debugger: crate::script_debug_ui::ScriptDebugUiState,
    pub(crate) hot_reload: crate::script_hot_reload::ScriptReloadEditorState,
}

pub(crate) fn build(tree: &mut me_ui::UiTree, state: &EditorState, w: f32, h: f32) -> me_ui::UiNodeId {
    panel::build(tree, state, w, h)
}

pub(crate) fn focus(state: &mut EditorState) {
    state.focus_panel = FocusPanel::CodeEditor;
    state.focused_input = if state.code.docs.is_empty() && state.code.field != Field::ExplorerFilter { FocusedInput::None } else { FocusedInput::CodeEditor };
}

pub(crate) fn show(state: &mut EditorState) {
    if !state.dock.is_tab_active("code_editor") { state.open_dock_panel("code_editor", "Code", &["scene_view", "game_view"]); }
    focus(state);
}

pub(crate) fn open(state: &mut EditorState, path: &Path) {
    let index = if let Some(index) = state.code.docs.iter().position(|doc| doc.path == path) { index }
    else {
        match Document::load(state, path) {
            Ok(doc) => { state.code.docs.push(doc); state.code.docs.len() - 1 }
            Err(error) => { state.log("WARN", &error); state.code.status = error; show(state); return; }
        }
    };
    state.code.activate(index);
    show(state);
}

pub(crate) fn breakpoint_click(state: &mut EditorState, name: &str) -> bool {
    let Some(line) = name.strip_prefix("CodeBreakpoint_").and_then(|line| line.parse::<u32>().ok()) else { return false; };
    let Some(doc) = state.code.docs.get(state.code.active).filter(|doc| doc.debuggable()) else { return false; };
    if line == 0 || line as usize > doc.buffer.line_count() { return false; }
    state.code.status = if doc.dirty() { "Save this script before changing breakpoints".into() } else {
        state.code.debugger.toggle_breakpoint(&state.project_root, &doc.relative, line, state.is_playing)
    };
    true
}

pub(crate) fn open_script_location(state: &mut EditorState, location: &me_script::SourceLocation) -> bool {
    let Some((_, relative)) = crate::script_debug_ui::source_file(state, &location.script_path) else { return false; };
    let path = state.project_root.join(relative);
    jump(state, &path, location.line, location.col)
}

fn jump(state: &mut EditorState, path: &Path, line: u32, column: u32) -> bool {
    open(state, path);
    let Some(doc) = state.code.current().filter(|doc| doc.path == path) else { return false; };
    if doc.dirty() { state.code.status = "Save or reload the source to jump to its saved location".into(); return true; }
    let row = (line.saturating_sub(1) as usize).min(doc.buffer.line_count() - 1);
    let offset = utf16_byte_offset(doc.buffer.line(row), column.saturating_sub(1) as usize);
    doc.buffer.set(doc.buffer.line_start(row) + offset, false);
    state.code.reveal();
    true
}

fn utf16_byte_offset(line: &str, mut units: usize) -> usize {
    for (offset, ch) in line.char_indices() {
        if units < ch.len_utf16() { return offset; }
        units -= ch.len_utf16();
    }
    line.len()
}

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn show_completions(state: &mut EditorState) {
    if let Some(doc) = state.code.current() {
        doc.buffer.set(doc.buffer.text.len(), false);
        state.code.reveal();
        state.code.complete(true);
    }
}

impl Workspace {
    pub(crate) fn has_document(&self) -> bool { !self.docs.is_empty() }

    pub(crate) fn anchor(&self) -> &'static str {
        match self.field {
            Field::Body => "CodeCaret", Field::Find => "CodeFindInput", Field::Replace => "CodeReplaceInput", Field::Go => "CodeGoInput", Field::Rename => "CodeRenameInput", Field::ExplorerFilter => "CodeExplorerFilter",
        }
    }

    pub(crate) fn pending(&self, skipped: &std::collections::BTreeSet<usize>) -> Option<(usize, String)> {
        self.docs.iter().enumerate().find(|(i, doc)| !skipped.contains(i) && doc.dirty()).map(|(i, doc)| (i, doc.relative.clone()))
    }

    pub(crate) fn save(&mut self, index: usize, project: &Path, assets: &Path) -> Result<(), String> {
        let doc = self.docs.get_mut(index).ok_or("Document closed")?;
        let changed = diagnostics::input(doc) && doc.dirty();
        doc.save(project, assets)?;
        if changed { self.diagnostics.get_mut().invalidate(); }
        Ok(())
    }

    fn activate(&mut self, index: usize) {
        self.review = None;
        self.active = index.min(self.docs.len().saturating_sub(1));
        self.field = Field::Body;
        self.close = false;
        self.reload = false;
        self.items.clear();
        self.status.clear();
        self.drag = None;
    }

    fn current(&mut self) -> Option<&mut Document> { self.docs.get_mut(self.active) }

    fn reveal(&mut self) {
        let (rows, cols) = match self.viewport.get() { (0, 0) => (16, 48), size => size };
        let Some(doc) = self.current() else { return };
        let (row, col) = doc.buffer.position();
        let rows = rows.max(1);
        let cols = cols.max(1);
        doc.top = doc.top.clamp((row + 1).saturating_sub(rows), row).min(doc.buffer.line_count().saturating_sub(rows));
        doc.left = doc.left.clamp((col + 1).saturating_sub(cols), col);
    }

    fn complete(&mut self, explicit: bool) {
        let Some(doc) = self.docs.get(self.active) else { return };
        self.choice = 0;
        self.items = if doc.buffer.selection().is_empty() && (explicit || doc.buffer.text.len() <= 256 * 1024) {
            language::complete(&doc.buffer.text, doc.buffer.caret, &doc.ext, explicit)
        } else { Vec::new() };
        if explicit && self.items.is_empty() { self.status = "No completions here".into(); }
    }

    fn accept(&mut self, index: usize) {
        if index >= self.items.len() { return; }
        let item = self.items.remove(index);
        self.items.clear();
        let Some(doc) = self.current() else { return };
        let room = doc.room() + item.range.len();
        let buf = &mut doc.buffer;
        let (mut insert, mut cursor) = (item.insert, item.cursor);
        if insert.contains('\n') && buf.text.split_once('\n').is_some_and(|(line, _)| line.ends_with('\r')) {
            cursor += insert[..cursor].matches('\n').count();
            insert = insert.replace('\n', "\r\n");
        }
        if insert.len() > room { self.status = file::TOO_LARGE.into(); return; }
        buf.set(item.range.start, false);
        buf.set(item.range.end, true);
        buf.insert(&insert);
        buf.set(item.range.start + cursor, false);
        self.reveal();
    }

    fn find(&mut self, backwards: bool) {
        let Some(doc) = self.docs.get_mut(self.active) else { return };
        self.status = if doc.buffer.find(&self.find, backwards) { String::new() } else { "No match".into() };
        self.reveal();
    }

    fn replace(&mut self, all: bool) {
        if self.find.is_empty() { return; }
        let Some(doc) = self.docs.get_mut(self.active) else { return };
        if all {
            let growth = self.replace.len().saturating_sub(self.find.len());
            if growth > 0 && doc.buffer.text.matches(&self.find).count().saturating_mul(growth) > doc.room() {
                self.status = "Replacement would exceed 2 MiB".into();
                return;
            }
            let count = doc.buffer.replace_all(&self.find, &self.replace);
            self.status = format!("{count} replaced");
            self.reveal();
        } else {
            if doc.buffer.selected() == self.find {
                if self.replace.len() > doc.room() + self.find.len() { self.status = file::TOO_LARGE.into(); return; }
                doc.buffer.insert(&self.replace);
            }
            self.find(false);
        }
    }

    fn go(&mut self) {
        let Some(doc) = self.docs.get_mut(self.active) else { return };
        match self.go.parse::<usize>() {
            Ok(row) if (1..=doc.buffer.line_count()).contains(&row) => {
                doc.buffer.set(doc.buffer.line_start(row - 1), false);
                self.field = Field::Body;
                self.status.clear();
                self.reveal();
            }
            _ => self.status = format!("Enter a line from 1 to {}", doc.buffer.line_count()),
        }
    }
}

fn save(state: &mut EditorState) {
    let code = &mut state.code;
    match code.save(code.active, &state.project_root, &state.assets_root) {
        Ok(()) if code.close => discard(state),
        Ok(()) => { code.reload = false; code.status = "Saved".into(); }
        Err(error) => code.status = error,
    }
}

fn discard(state: &mut EditorState) {
    let index = state.code.active;
    let Some(doc) = state.code.docs.get(index) else { return };
    if state.code.reload {
        match Document::load(state, &doc.path) {
            Ok(fresh) => {
                if diagnostics::input(&fresh) { state.code.diagnostics.get_mut().invalidate(); }
                state.code.docs[index] = fresh;
            }
            Err(error) => { state.code.status = error; return; }
        }
    } else if state.code.close {
        if diagnostics::input(doc) { state.code.diagnostics.get_mut().invalidate(); }
        state.code.docs.remove(index);
    }
    state.code.activate(index);
    focus(state);
}

fn request_close(state: &mut EditorState, reload: bool) {
    let code = &mut state.code;
    code.activate(code.active);
    code.reload = reload;
    code.close = !reload;
    if code.current().is_some_and(|doc| !doc.dirty()) { discard(state); }
}

fn close_tab(state: &mut EditorState, index: usize) {
    if index >= state.code.docs.len() { return; }
    if state.code.docs[index].dirty() {
        state.code.activate(index);
        state.code.close = true;
        focus(state);
        return;
    }
    let doc = state.code.docs.remove(index);
    if diagnostics::input(&doc) { state.code.diagnostics.get_mut().invalidate(); }
    if index == state.code.active {
        state.code.activate(index);
    } else if index < state.code.active {
        state.code.active -= 1;
    }
    focus(state);
}
