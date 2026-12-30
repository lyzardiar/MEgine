use super::{Diagnostic, Document, EditorState, Report};
use crate::code_editor::{buffer::Buffer, language};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path};

const STALE: &str = "Source changed. Run the TypeScript query again.";
const INVALID: &str = "Invalid TypeScript edit. No changes made.";

pub(super) fn version(text: &str) -> String { format!("{:x}", Sha256::digest(text.as_bytes())) }

fn checked<'a>(state: &'a EditorState, report: &Report, relative: &str, pending: &'a mut Vec<Document>) -> Result<(usize, &'a Document), String> {
    let digest = report.versions.get(relative).ok_or("Location is outside editable project assets")?;
    let safe = me_project::relative_path(Path::new(relative)).map_err(|_| INVALID)?;
    let path = state.project_root.join(safe);
    if !path.starts_with(&state.assets_root) || state.rel_path(&path) != relative { return Err(INVALID.into()); }
    let docs = &state.code.docs;
    let (index, doc) = if let Some((index, doc)) = docs.iter().enumerate().find(|(_, doc)| doc.path == path) {
        doc.verify_attachment(&state.project_root, &state.assets_root, doc.saved_stamp())?;
        (index, doc)
    } else {
        let fresh = Document::load(state, &path)?;
        if docs.iter().chain(pending.iter()).any(|doc| doc.saved_stamp() == fresh.saved_stamp()) {
            return Err("The same file is open under another path. No changes made.".into());
        }
        pending.push(fresh);
        (docs.len() + pending.len() - 1, pending.last().unwrap())
    };
    if version(&doc.buffer.text) != *digest { return Err(format!("{relative} · {STALE}")); }
    Ok((index, doc))
}

#[derive(Default)]
struct Utf16Cursor {
    byte: usize,
    units: usize,
}

impl Utf16Cursor {
    // Callers sort locations so each source (or legacy line) is scanned once.
    fn advance(&mut self, text: &str, target: usize) -> Result<usize, String> {
        while self.units < target {
            let next = text[self.byte..].chars().next().ok_or(STALE)?;
            self.byte += next.len_utf8();
            self.units += next.len_utf16();
        }
        if self.units != target { return Err(STALE.into()); }
        Ok(self.byte)
    }
}

#[derive(Default)]
struct Offsets {
    source: Utf16Cursor,
    line: Utf16Cursor,
    row: Option<usize>,
}

impl Offsets {
    fn byte(&mut self, buffer: &Buffer, item: &Diagnostic) -> Result<usize, String> {
        // TypeScript sends an absolute UTF-16 code-unit offset in the same source we hashed.
        if let Some(offset) = item.offset { return self.source.advance(&buffer.text, offset); }

        // Native syntax diagnostics and older reports only have 1-based line and column.
        let row = item.line.and_then(|line| line.checked_sub(1)).ok_or(INVALID)? as usize;
        let column = item.column.unwrap_or(1).checked_sub(1).ok_or(INVALID)? as usize;
        if row >= buffer.line_count() { return Err(STALE.into()); }
        if self.row != Some(row) {
            self.row = Some(row);
            self.line = Utf16Cursor::default();
        }
        let byte = self.line.advance(buffer.line(row), column)?;
        Ok(buffer.line_start(row) + byte)
    }
}

pub(super) fn jump(state: &mut EditorState, report: &Report, item: &Diagnostic) -> Result<(), String> {
    let mut pending = Vec::new();
    let (index, doc) = checked(state, report, item.path.as_deref().ok_or(INVALID)?, &mut pending)?;
    let byte = Offsets::default().byte(&doc.buffer, item)?;
    state.code.docs.extend(pending);
    state.code.activate(index);
    state.code.docs[index].buffer.set(byte, false);
    state.code.reveal();
    Ok(())
}

pub(super) fn apply(state: &mut EditorState, report: &Report) -> Result<(), String> {
    if report.total != report.diagnostics.len() || !(1..=2000).contains(&report.total) || report.limited.is_some() { return Err(INVALID.into()); }
    let mut files = BTreeMap::<&str, Vec<&Diagnostic>>::new();
    for item in &report.diagnostics { files.entry(item.path.as_deref().ok_or(INVALID)?).or_default().push(item); }
    if files.len() != report.versions.len() || files.len() > 128 { return Err(INVALID.into()); }

    // Keep unopened files private until every tab, original token and replacement has passed.
    let mut pending = Vec::new();
    let mut batches = Vec::new();
    let mut budget = 32 * 1024 * 1024usize;
    for (relative, mut items) in files {
        let (index, doc) = checked(state, report, relative, &mut pending)?;
        if !language::script(&doc.ext) { return Err(INVALID.into()); }
        budget = budget.checked_sub(doc.buffer.text.len()).ok_or("Rename exceeds 32 MiB of source. No changes made.")?;
        items.sort_unstable_by_key(|item| (item.offset, item.line, item.column));
        let mut offsets = Offsets::default();
        let mut changes = Vec::with_capacity(items.len());
        let (mut removed, mut inserted) = (0, 0);
        for item in items {
            let old = item.old.as_deref().filter(|s| !s.is_empty()).ok_or(INVALID)?;
            let new = item.replacement.as_deref().filter(|s| !s.is_empty() && !s.chars().any(char::is_control)).ok_or(INVALID)?;
            let at = offsets.byte(&doc.buffer, item)?;
            if doc.buffer.text.get(at..at + old.len()) != Some(old) { return Err(INVALID.into()); }
            changes.push((at, old.len(), new));
            removed += old.len();
            inserted += new.len();
        }
        // Legacy and absolute locations may be interleaved in byte order.
        changes.sort_unstable_by_key(|&(at, _, _)| at);
        if changes.windows(2).any(|pair| pair[0].0 + pair[0].1 > pair[1].0) { return Err(INVALID.into()); }
        if inserted > doc.room() + removed { return Err(super::super::file::TOO_LARGE.into()); }
        batches.push((index, changes));
    }

    let count = batches.len();
    state.code.docs.extend(pending);
    for (index, changes) in batches { state.code.docs[index].buffer.replace_ranges(changes.into_iter()); }
    state.code.items.clear();
    state.code.reveal();
    state.code.status = format!("Renamed {} occurrence{} in {count} unsaved tab{} · Save each tab to publish", report.total, super::plural_suffix(report.total), super::plural_suffix(count));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_offsets_use_utf16_across_all_script_line_breaks() {
        let text = "const icon = '🚀';\rconst speed = 1;\u{2028}void speed;\u{2029}void speed;";
        let buffer = Buffer::new(text.into());
        let tokens = text.match_indices("speed");
        let mut offsets = Offsets::default();
        for (index, (byte, _)) in tokens.enumerate() {
            let location = Diagnostic { offset: Some(text[..byte].encode_utf16().count()), line: Some(index as u32 + 2), ..Default::default() };
            assert_eq!(offsets.byte(&buffer, &location), Ok(byte));
        }
        let end = Diagnostic { offset: Some(text.encode_utf16().count()), ..Default::default() };
        assert_eq!(offsets.byte(&buffer, &end), Ok(text.len()));
    }

    #[test]
    fn offset_rejects_split_surrogates_and_positions_past_the_source() {
        let buffer = Buffer::new("🚀x".into());
        for offset in [1, 4, usize::MAX] {
            let item = Diagnostic { offset: Some(offset), line: Some(1), column: Some(1), ..Default::default() };
            assert_eq!(Offsets::default().byte(&buffer, &item), Err(STALE.into()));
        }
    }

    #[test]
    fn legacy_positions_still_use_utf16_columns() {
        let buffer = Buffer::new("🚀ab\r\n🚀c".into());
        let mut offsets = Offsets::default();
        for (line, column, byte) in [(1, 3, 4), (1, 4, 5), (2, 3, 12)] {
            let location = Diagnostic { line: Some(line), column: Some(column), ..Default::default() };
            assert_eq!(offsets.byte(&buffer, &location), Ok(byte));
        }
    }
}
