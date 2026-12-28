//! Pending edits own the captured scope. Browsing a diff never edits a document.
use super::{CONTEXT_LIMIT, EditorState, Snapshot, diff::Diff, editing};
use crate::code_editor::{buffer, open, show};
use unicode_segmentation::UnicodeSegmentation;
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) struct Change {
    pub(crate) id: String,
    pub(crate) target: Snapshot,
    replacement: String,
    pub(crate) diff: Diff,
    pub(in crate::code_editor) top: usize,
    pub(in crate::code_editor) left: usize,
    pub(in crate::code_editor) hunk: usize,
    columns: usize,
}

impl Change {
    pub(super) fn new(state: &EditorState, target: &Snapshot, replacement: String) -> Option<Self> {
        if replacement == target.source || replacement.contains('\0') || replacement.len() > CONTEXT_LIMIT { return None; }
        // Complete partial lines locally. Context outside the selection stays off the wire.
        let buffer = &state.code.docs[target.index(state).ok()?].buffer;
        let start = buffer.row_at(target.range.start).saturating_sub(3);
        let end = buffer.row_at(target.range.end) + 4;
        let from = buffer.line_start(start);
        let to = buffer.line_start(end);
        let before = &buffer.text[from..to];
        let after = format!("{}{}{}", &buffer.text[from..target.range.start], replacement, &buffer.text[target.range.end..to]);
        let diff = Diff::between(before, &after, start + 1);
        if diff.hunks.is_empty() { return None; }
        let columns = diff.rows.iter().map(|row| buffer::width(&row.text)).max().unwrap_or(0);
        static SEQUENCE: AtomicU64 = AtomicU64::new(1);
        let id = SEQUENCE.fetch_add(1, Ordering::Relaxed).to_string();
        let mut change = Self { id, target: target.clone(), replacement, diff, top: 0, left: 0, hunk: 0, columns };
        change.focus_hunk(state.code.viewport.get());
        Some(change)
    }

    pub(in crate::code_editor) fn scroll(&mut self, rows: isize, cols: isize, (height, width): (usize, usize)) {
        self.top = self.top.saturating_add_signed(rows).min(self.diff.rows.len().saturating_sub(height));
        self.left = self.left.saturating_add_signed(cols).min(self.columns.saturating_sub(width));
    }

    pub(in crate::code_editor) fn navigate(&mut self, previous: bool, size: (usize, usize)) {
        let n = self.diff.hunks.len();
        self.hunk = (self.hunk + if previous { n - 1 } else { 1 }) % n;
        self.focus_hunk(size);
    }

    fn focus_hunk(&mut self, (height, width): (usize, usize)) {
        let row = self.diff.hunks[self.hunk];
        self.top = row.saturating_sub(3).min(self.diff.rows.len().saturating_sub(height));
        self.left = 0;
        if width < 12 { return; }
        let before = &self.diff.rows[row];
        if before.new.is_none() && let Some(after) = self.diff.rows.get(row + 1).filter(|r| r.old.is_none()) {
            let bytes = before.text.graphemes(true).zip(after.text.graphemes(true)).take_while(|(a, b)| a == b).map(|(g, _)| g.len()).sum::<usize>();
            let start = buffer::width(&before.text[..bytes]);
            self.left = (start + 8).saturating_sub(width).min(self.columns.saturating_sub(width));
        }
    }
}

pub(in crate::code_editor) fn current(state: &EditorState) -> Option<&Change> {
    let id = state.code.review.as_ref()?;
    state.agent_ui.code.changes.iter().find(|c| &c.id == id)
}

pub(in crate::code_editor) fn current_mut(state: &mut EditorState) -> Option<&mut Change> {
    let id = state.code.review.as_ref()?;
    state.agent_ui.code.changes.iter_mut().find(|c| &c.id == id)
}

fn reveal(state: &mut EditorState, id: &str) {
    let Some(pos) = state.agent_ui.code.changes.iter().position(|c| c.id == id) else { return };
    let path = state.agent_ui.code.changes[pos].target.path.clone();
    if !state.code.docs.iter().any(|d| d.path == path) { open(state, &path); }
    let index = match state.agent_ui.code.changes[pos].target.index(state) {
        Ok(index) => index,
        Err(_) => { state.agent_ui.status = "File changed. Reject and reattach it.".into(); return; }
    };
    state.code.activate(index);
    state.code.review = Some(id.to_owned());
    state.agent_ui.status.clear();
    show(state);
}

pub(in crate::code_editor) fn decide(state: &mut EditorState, id: &str, accept: bool) {
    if state.agent_busy() { return; }
    let Some(pos) = state.agent_ui.code.changes.iter().position(|c| c.id == id) else { return };
    if accept {
        if state.is_playing || !editing(state.agent.sessions.active().mode) { return; }
        let change = &state.agent_ui.code.changes[pos];
        let target = &change.target;
        let index = match target.index(state) {
            Ok(index) => index,
            Err(error) => { state.agent_ui.status = error; return; }
        };
        if change.replacement.len() > state.code.docs[index].room() + target.range.len() {
            state.agent_ui.status = crate::code_editor::file::TOO_LARGE.into();
            return;
        }
        let b = &mut state.code.docs[index].buffer;
        b.set(target.range.start, false);
        b.set(target.range.end, true);
        b.insert(&change.replacement);
        state.code.activate(index);
        state.code.reveal();
        show(state);
    } else if state.code.review.as_deref() == Some(id) {
        state.code.review = None;
    }
    state.agent_ui.code.changes.remove(pos);
    state.agent_ui.history_page = 0;
    state.agent_ui.status = if accept { "Accepted in Code · Ctrl+Z to undo" } else { "Change rejected." }.into();
}

pub(super) fn action(state: &mut EditorState, name: &str) -> bool {
    if let Some(id) = name.strip_prefix("AgentCodeOpen_") { reveal(state, id); }
    else if let Some(id) = name.strip_prefix("AgentCodeApply_") { decide(state, id, true); }
    else if let Some(id) = name.strip_prefix("AgentCodeReject_") { decide(state, id, false); }
    else if name == "AgentChangesPrev" { state.agent_ui.code.changes_page = state.agent_ui.code.changes_page.saturating_sub(1); }
    else if name == "AgentChangesNext" { state.agent_ui.code.changes_page += 1; }
    else { return false; }
    true
}
