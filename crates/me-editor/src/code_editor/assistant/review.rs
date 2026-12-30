//! Pending edits own the captured scope. Browsing a diff never edits a document.
use super::{CONTEXT_LIMIT, EditorState, ObjectSnapshot, Pending, Snapshot, diff::Diff, editing};
use crate::code_editor::{buffer, open, show};
use unicode_segmentation::UnicodeSegmentation;
use std::{ops::Range, sync::{Arc, atomic::{AtomicU64, Ordering}}};

// One reply can depend on objects and files for which no replacement was returned.
#[derive(Clone)]
struct Group {
    files: Vec<Snapshot>,
    objects: Vec<ObjectSnapshot>,
}

impl Group {
    fn verify(&self, state: &EditorState, app: Option<&me_app::App>) -> Result<(), String> {
        for object in &self.objects { object.validate(state, app.ok_or("Recheck the attached objects first.")?)?; }
        self.files.iter().try_for_each(|file| file.verify(state))
    }
}

pub(crate) struct Change {
    pub(crate) id: String,
    pub(crate) target: Snapshot,
    group: Arc<Group>,
    replacement: String,
    pub(crate) diff: Diff,
    pub(in crate::code_editor) top: usize,
    pub(in crate::code_editor) left: usize,
    pub(in crate::code_editor) hunk: usize,
    columns: usize,
}

impl Change {
    pub(super) fn prepare(state: &EditorState, edits: Vec<(usize, String)>, app: Option<&me_app::App>) -> Result<Vec<Self>, String> {
        if edits.is_empty() { return Ok(Vec::new()); }
        let code = &state.agent.ui.code;
        let group = Arc::new(Group { files: code.context.clone(), objects: code.objects.clone() });
        group.verify(state, app)?;
        let mut changes = Vec::new();
        for (index, text) in edits {
            let target = group.files.get(index).ok_or("Unknown attachment.")?;
            if text == target.source { continue; }
            if text.contains('\0') || text.len() > CONTEXT_LIMIT { return Err("Invalid code replacement.".into()); }
            changes.push(Self::build(state, target, text, group.clone()).ok_or("Code changed. Attach it again.")?);
        }
        Ok(changes)
    }

    fn build(state: &EditorState, target: &Snapshot, replacement: String, group: Arc<Group>) -> Option<Self> {
        // Complete partial lines locally. Context outside the selection stays off the wire.
        let closed = target.closed_file(state).ok()?;
        let buffer = match &closed { Some(doc) => &doc.buffer, None => &state.code.docs[target.index(state).ok()?].buffer };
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
        let mut change = Self { id, target: target.clone(), group, replacement, diff, top: 0, left: 0, hunk: 0, columns };
        change.focus_hunk(state.code.viewport.get());
        Some(change)
    }

    // Unchanged lines separate adjacent hunks. Cut at the end of their text, before
    // the line break, so an insertion/deletion at EOF also owns its separator.
    fn ranges(&self, index: usize, first_line: usize) -> (Range<usize>, Range<usize>) {
        let start = self.diff.hunks[index];
        let end = self.diff.rows[start..].iter().position(|r| r.old.is_some() && r.new.is_some()).map(|n| start + n);
        let previous = start.checked_sub(1).map(|i| &self.diff.rows[i]);
        let next = end.map(|i| &self.diff.rows[i]);
        let span = |text: &str, before: Option<usize>, after: Option<usize>| {
            let boundary = |line: usize| {
                if line < first_line { return 0; }
                let Some((end, _)) = text.match_indices('\n').nth(line - first_line) else { return text.len() };
                end - usize::from(text[..end].ends_with('\r'))
            };
            before.map_or(0, boundary)..after.map_or(text.len(), boundary)
        };
        let mut old = span(&self.target.source, previous.and_then(|r| r.old), next.and_then(|r| r.old));
        let mut new = span(&self.replacement, previous.and_then(|r| r.new), next.and_then(|r| r.new));
        if let Some(line) = next && self.target.source[old.clone()].ends_with(&line.text) && self.replacement[new.clone()].ends_with(&line.text) {
            old.end -= line.text.len();
            new.end -= line.text.len();
        }
        (old, new)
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
    state.agent.ui.code.changes.iter().find(|c| &c.id == id)
}

pub(in crate::code_editor) fn current_mut(state: &mut EditorState) -> Option<&mut Change> {
    let id = state.code.review.as_ref()?;
    state.agent.ui.code.changes.iter_mut().find(|c| &c.id == id)
}

fn reveal(state: &mut EditorState, id: &str) {
    let Some(pos) = state.agent.ui.code.changes.iter().position(|c| c.id == id) else { return };
    let path = state.agent.ui.code.changes[pos].target.path.clone();
    if !state.code.docs.iter().any(|d| d.path == path) { open(state, &path); }
    let index = match state.agent.ui.code.changes[pos].target.index(state) {
        Ok(index) => index,
        Err(_) => { state.agent.ui.status = "File changed. Reject and reattach it.".into(); return; }
    };
    state.code.activate(index);
    state.code.review = Some(id.to_owned());
    state.agent.ui.status.clear();
    show(state);
}

pub(in crate::code_editor) fn decide(state: &mut EditorState, id: &str, accept: bool) {
    resolve(state, id, None, accept, None);
}

pub(in crate::code_editor) fn decide_hunk(state: &mut EditorState, id: &str, hunk: usize, accept: bool) {
    if state.code.review.as_deref() == Some(id) { resolve(state, id, Some(hunk), accept, None); }
}

pub(crate) fn apply_with_objects(state: &mut EditorState, app: &me_app::App, id: &str, hunk: Option<usize>) {
    if hunk.is_none() || state.code.review.as_deref() == Some(id) { resolve(state, id, hunk, true, Some(app)); }
}

fn resolve(state: &mut EditorState, id: &str, hunk: Option<usize>, accept: bool, app: Option<&me_app::App>) {
    if state.agent_busy() || accept && (state.is_playing || !editing(state.agent.orchestrator.sessions.active().mode)) { return; }
    let Some(pos) = state.agent.ui.code.changes.iter().position(|c| c.id == id) else { return };
    let change = &state.agent.ui.code.changes[pos];
    if hunk.is_some_and(|i| i >= change.diff.hunks.len()) { return; }
    // Code input has no world handle. Recheck mixed replies on the next editor tick.
    if accept && app.is_none() && !change.group.objects.is_empty() {
        state.agent.ui.code.apply = Some(Pending::new(state, (id.to_owned(), hunk)));
        return;
    }
    if accept && let Err(error) = change.group.verify(state, app) {
        state.agent.ui.status = error;
        return;
    }
    let partial = hunk.filter(|_| change.diff.hunks.len() > 1);
    if accept || partial.is_some() {
        let mut group = change.group.clone();
        let mut target = change.target.clone();
        match target.closed_file(state) {
            Ok(Some(doc)) => state.code.docs.push(doc),
            Ok(None) => {}
            Err(error) => { state.agent.ui.status = error; return; }
        }
        let index = match target.index(state) {
            Ok(index) => index,
            Err(error) => { state.agent.ui.status = error; return; }
        };
        let doc = &mut state.code.docs[index];
        let (old, new) = match partial {
            Some(i) => change.ranges(i, doc.buffer.row_at(target.range.start) + 1),
            None => (0..target.source.len(), 0..change.replacement.len()),
        };
        let mut remaining = change.replacement.clone();
        if accept {
            if new.len() > doc.room() + old.len() {
                state.agent.ui.status = crate::code_editor::file::TOO_LARGE.into();
                return;
            }
            let start = target.range.start;
            doc.buffer.replace_range(start + old.start..start + old.end, &remaining[new.clone()]);
            if partial.is_some() || group.files.len() > 1 {
                target.source.replace_range(old, &remaining[new]);
                target.range.end = start + target.source.len();
                target.revision = doc.buffer.revision;
                target.digest = blake3::hash(doc.buffer.text.as_bytes());
                // Only our accepted edit advances this reply's baseline. Other replies keep theirs.
                let previous = group.clone();
                if let Some(file) = Arc::make_mut(&mut group).files.iter_mut().find(|file| file.path == target.path) { *file = target.clone(); }
                for peer in &mut state.agent.ui.code.changes {
                    if Arc::ptr_eq(&peer.group, &previous) { peer.group = group.clone(); }
                }
            }
            if partial.is_some() { state.code.reveal(); }
        } else {
            remaining.replace_range(new, &target.source[old]);
        }
        // Rebase both sides and issue a fresh ID so an old click cannot act on a shifted block.
        if let Some(i) = partial && let Some(mut next) = Change::build(state, &target, remaining, group) {
            next.hunk = i.min(next.diff.hunks.len() - 1);
            next.focus_hunk(state.code.viewport.get());
            state.code.review = Some(next.id.clone());
            state.agent.ui.code.changes[pos] = next;
            state.agent.ui.status.clear();
            return;
        }
        if accept {
            state.code.activate(index);
            state.code.reveal();
            show(state);
        }
    }
    if state.code.review.as_deref() == Some(id) { state.code.review = None; }
    state.agent.ui.code.changes.remove(pos);
    state.agent.ui.history_page = 0;
    state.agent.ui.status = if accept { "Accepted in Code · Ctrl+Z to undo" } else { "Change rejected." }.into();
}

pub(super) fn action(state: &mut EditorState, name: &str) -> bool {
    if let Some(id) = name.strip_prefix("AgentCodeOpen_") { reveal(state, id); }
    else if let Some(id) = name.strip_prefix("AgentCodeApply_") { decide(state, id, true); }
    else if let Some(id) = name.strip_prefix("AgentCodeReject_") { decide(state, id, false); }
    else if name == "AgentChangesPrev" { state.agent.ui.code.changes_page = state.agent.ui.code.changes_page.saturating_sub(1); }
    else if name == "AgentChangesNext" { state.agent.ui.code.changes_page += 1; }
    else { return false; }
    true
}
