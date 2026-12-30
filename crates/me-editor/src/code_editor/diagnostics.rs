//! One asynchronous JS/TS query per workspace. All edits stay in normal, undoable tabs.
mod edits;
mod view;
mod worker;
#[cfg(test)]
mod tests;

use super::{Document, Field, language};
use crate::{project_panel::preview_stamp::FileStamp, state::EditorState};
use std::{collections::BTreeMap, sync::{Arc, mpsc}, thread};

pub(super) use view::{HEIGHT, build};

fn plural_suffix(count: usize) -> &'static str { if count == 1 { "" } else { "s" } }

#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
enum Action { #[default] Diagnostics, Definition, References, Rename }

#[derive(Default, PartialEq, serde::Deserialize)]
#[cfg_attr(test, derive(Clone))]
struct Diagnostic {
    code: Option<u32>,
    message: String,
    path: Option<String>,
    line: Option<u32>,
    column: Option<u32>,
    offset: Option<usize>,
    old: Option<String>,
    replacement: Option<String>,
}

#[derive(Default, PartialEq, serde::Deserialize)]
#[cfg_attr(test, derive(Clone))]
struct Report {
    total: usize,
    diagnostics: Vec<Diagnostic>,
    limited: Option<String>,
    #[serde(default)]
    versions: BTreeMap<String, String>,
}

#[derive(Default)]
pub(super) struct Check {
    action: Action,
    origin: (String, usize),
    tabs: BTreeMap<String, (u64, FileStamp)>,
    // Closing the panel or replacing the workspace releases the worker's only owner.
    lifetime: Arc<()>,
    request: Option<mpsc::Receiver<Result<Report, String>>>,
    result: Option<Result<Report, String>>,
    rename: Option<Arc<worker::Request>>,
    approval: Option<Report>,
    shown: bool,
    changed: bool,
    selected: usize,
}

pub(super) fn input(doc: &Document) -> bool { language::script(&doc.ext) || doc.ext == "json" }

impl Check {
    pub(super) fn visible(&self) -> bool { self.shown }

    pub(super) fn invalidate(&mut self) {
        if self.shown && !self.changed { *self = Self { shown: true, changed: true, ..Self::default() }; }
    }

    fn poll(&mut self, docs: &[Document]) {
        if !self.shown || self.changed { return; }
        if docs.iter().filter(|doc| input(doc)).any(|doc| match self.tabs.get(&doc.relative) {
            Some(&(revision, saved)) => doc.buffer.revision != revision || doc.saved_stamp() != saved,
            None => doc.dirty(),
        }) {
            self.invalidate();
            return;
        }
        self.result = Some(match self.request.as_ref().map(mpsc::Receiver::try_recv) {
            Some(Ok(result)) => result,
            Some(Err(mpsc::TryRecvError::Disconnected)) => Err("TypeScript query did not complete".into()),
            _ => return,
        });
        self.request = None;
    }

    fn report(&self) -> Option<&Report> { self.result.as_ref()?.as_ref().ok() }

    fn can_jump(&self) -> bool {
        self.report().is_some_and(|report| report.diagnostics.get(self.selected).and_then(|item| item.path.as_ref()).is_some_and(|path| report.versions.contains_key(path)))
    }

    fn can_apply(&self) -> bool {
        self.shown && self.action == Action::Rename && self.approval.is_none() && self.report().is_some_and(|report| report.limited.is_none() && report.total > 0 && report.total == report.diagnostics.len())
    }
}

fn start(state: &mut EditorState, action: Action) {
    let assets = state.rel_path(&state.assets_root);
    let code = &mut state.code;
    let Some(doc) = code.docs.get(code.active).filter(|doc| language::script(&doc.ext)) else { return; };
    let check = code.diagnostics.get_mut();
    check.poll(&code.docs);
    if check.request.is_some() {
        code.status = "Wait for the current TypeScript query".into();
        return;
    }
    let mut overlays = Vec::new();
    let mut tabs = BTreeMap::new();
    let mut remaining = 16 * 1024 * 1024usize;
    for tab in code.docs.iter().filter(|tab| input(tab)) {
        if tabs.insert(tab.relative.clone(), (tab.buffer.revision, tab.saved_stamp())).is_some() {
            code.status = "Close duplicate script tabs before querying TypeScript".into();
            return;
        }
        if tab.path == doc.path || tab.dirty() {
            let Some(room) = remaining.checked_sub(tab.buffer.text.len()) else { code.status = "Save some drafts before querying more than 16 MiB".into(); return; };
            remaining = room;
            overlays.push(worker::Draft { path: tab.relative.clone(), text: tab.buffer.text.clone() });
        }
    }
    let request = worker::Request {
        action, entry: doc.relative.clone(), assets,
        caret: doc.buffer.text[..doc.buffer.caret].encode_utf16().count(), rename: code.rename.clone(), overlays, dirty: doc.dirty(),
    };
    code.items.clear();
    code.status.clear();
    code.field = Field::Body;
    let request = Arc::new(request);
    *check = Check { action, origin: (doc.relative.clone(), doc.buffer.caret), tabs, shown: true, ..Check::default() };
    if action == Action::Rename { check.rename = Some(request.clone()); }
    launch(state, request);
}

fn launch(state: &mut EditorState, request: Arc<worker::Request>) {
    let root = state.project_root.clone();
    let redraw = state.code.diagnostics_redraw.clone();
    let check = state.code.diagnostics.get_mut();
    let (tx, rx) = mpsc::channel();
    let lifetime = Arc::downgrade(&check.lifetime);
    match thread::Builder::new().name("me-editor-typescript".into()).spawn(move || {
        if tx.send(worker::run(&root, request, lifetime)).is_ok() && let Some(redraw) = redraw { redraw(); }
    }) {
        Ok(_) => check.request = Some(rx),
        Err(error) => check.result = Some(Err(format!("Could not start TypeScript · {error}"))),
    }
}

fn definition(state: &mut EditorState) {
    let code = &mut state.code;
    let Some(doc) = code.docs.get(code.active) else { return; };
    let check = code.diagnostics.get_mut();
    check.poll(&code.docs);
    if check.shown && check.action == Action::Definition && check.origin.0 == doc.relative && check.origin.1 == doc.buffer.caret && check.can_jump() {
        result_action(state, false);
        return;
    }
    if language::script(&doc.ext) && state.project_root.canonicalize().is_ok_and(|root| worker::runtime(&root).is_ok()) {
        start(state, Action::Definition);
        return;
    }
    // Preserve instant single-file navigation in projects without Node/TypeScript.
    *check = Check::default();
    let doc = &mut code.docs[code.active];
    if let Some(offset) = language::definition(&doc.buffer.text, doc.buffer.caret) {
        doc.buffer.set(offset, false);
        code.status.clear();
        code.reveal();
    } else {
        code.status = if language::script(&doc.ext) { "No local definition · Install Node.js and project TypeScript for project lookup" } else { "No definition in this file" }.into();
    }
}

fn result_action(state: &mut EditorState, apply: bool) {
    let mut check = state.code.diagnostics.take();
    check.poll(&state.code.docs);
    if apply && check.can_apply() && let Some(request) = check.rename.take() {
        // A previously unrelated file may now import the symbol. Query the whole project again.
        check.approval = check.result.take().and_then(Result::ok);
        state.code.diagnostics.replace(check);
        launch(state, request);
        return;
    }
    if !apply && check.shown && check.can_jump() && let Some(report) = check.report() {
        match edits::jump(state, report, &report.diagnostics[check.selected]) {
            Err(error) => check.result = Some(Err(error)),
            Ok(()) if check.action == Action::Definition => check = Check::default(),
            _ => {}
        }
    }
    state.code.diagnostics.replace(check);
}

pub(crate) fn finish_rename(state: &mut EditorState) {
    let check = state.code.diagnostics.get_mut();
    if check.approval.is_none() { return; }
    check.poll(&state.code.docs);
    if check.request.is_some() { return; }
    let Some(approved) = check.approval.take() else { return; };
    let Some(Ok(current)) = &check.result else { return; };
    if *current != approved {
        check.invalidate();
        return;
    }
    let result = edits::apply(state, &approved);
    let check = state.code.diagnostics.get_mut();
    match result {
        Ok(()) => *check = Check::default(),
        Err(error) => check.result = Some(Err(error)),
    }
}

pub(super) fn command(state: &mut EditorState, name: &str) -> bool {
    let code = &mut state.code;
    match name {
        "CodeTypeScriptCheck" => start(state, Action::Diagnostics),
        "CodeDefinition" => definition(state),
        "CodeReferences" => start(state, Action::References),
        "CodeRename" => {
            let Some(doc) = code.docs.get(code.active).filter(|doc| language::script(&doc.ext)) else { return false; };
            code.rename = language::identifier(&doc.buffer.text, doc.buffer.caret, &doc.ext).unwrap_or_default();
            code.items.clear();
            *code.diagnostics.get_mut() = Check::default();
            code.field = Field::Rename;
            code.search = false;
            code.replace_input = true;
            code.status = "Enter a new name to preview all changes".into();
        }
        "CodeRenameInput" if code.field == Field::Rename => code.replace_input = true,
        "CodeRenameCancel" if code.field == Field::Rename => { code.field = Field::Body; code.status.clear(); }
        "CodeRenamePreview" if code.field == Field::Rename => start(state, Action::Rename),
        "CodeRenameApply" => result_action(state, true),
        "CodeTsJump" => result_action(state, false),
        "CodeTsClose" => *code.diagnostics.get_mut() = Check::default(),
        "CodeTsPrev" | "CodeTsNext" => {
            let check = code.diagnostics.get_mut();
            check.poll(&code.docs);
            if let Some(report) = check.report() {
                check.selected = if name == "CodeTsPrev" { check.selected.saturating_sub(1) } else { (check.selected + 1).min(report.diagnostics.len().saturating_sub(1)) };
            }
        }
        _ => return false,
    }
    super::focus(state);
    true
}
