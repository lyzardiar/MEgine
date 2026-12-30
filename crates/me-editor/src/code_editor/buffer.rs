use std::{collections::VecDeque, ops::Range};

use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};
use unicode_width::UnicodeWidthStr;

const TAB: usize = 4;
const SPACES: &str = "    ";
const HISTORY_STEPS: usize = 256;
const HISTORY_BYTES: usize = 16 * 1024 * 1024;
const SPARSE_CHANGES: usize = 32;

fn advance(grapheme: &str, col: usize) -> usize {
    match grapheme {
        "\t" => TAB - col % TAB,
        "\r\n" | "\n" => 0,
        _ => grapheme.width(),
    }
}

pub fn width(s: &str) -> usize {
    s.split_inclusive('\n').map(|line| line.graphemes(true).fold(0, |col, grapheme| col + advance(grapheme, col))).sum()
}

pub fn expand(s: &str) -> String {
    if !s.contains('\t') {
        return s.to_owned();
    }
    let mut expanded = String::with_capacity(s.len());
    let mut col = 0;
    for grapheme in s.graphemes(true) {
        let cells = advance(grapheme, col);
        if grapheme == "\t" {
            expanded.push_str(&SPACES[..cells]);
        } else {
            expanded.push_str(grapheme);
        }
        col = if grapheme.ends_with('\n') { 0 } else { col + cells };
    }
    expanded
}

#[derive(Clone, Copy)]
struct Selection {
    caret: usize,
    anchor: usize,
}

impl Selection {
    fn at(offset: usize) -> Self {
        Self { caret: offset, anchor: offset }
    }
}

struct Change {
    start: usize,
    removed: String,
    inserted: String,
}

impl Change {
    fn bytes(&self) -> usize {
        std::mem::size_of::<Self>() + self.removed.capacity() + self.inserted.capacity()
    }
}

struct Edit {
    changes: Vec<Change>,
    before: Selection,
    after: Selection,
    bytes: usize,
}

pub(crate) struct Buffer {
    pub text: String,
    pub caret: usize,
    pub anchor: usize,
    pub revision: u64,
    lines: Vec<usize>,
    line_ending: &'static str,
    preferred_col: Option<usize>,
    undo: VecDeque<Edit>,
    redo: Vec<Edit>,
    undo_bytes: usize,
}

impl Buffer {
    pub fn new(text: String) -> Self {
        let mut lines = vec![0];
        lines.extend(new_line_starts(&text, 0));
        let line_ending = match lines.get(1) {
            Some(&end) if text.as_bytes()[..end].ends_with(b"\r\n") => "\r\n",
            _ => "\n",
        };
        Self { text, caret: 0, anchor: 0, revision: 0, lines, line_ending, preferred_col: None, undo: VecDeque::new(), redo: Vec::new(), undo_bytes: 0 }
    }

    pub fn selection(&self) -> Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    pub fn selected(&self) -> &str {
        &self.text[self.selection()]
    }

    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    pub fn line(&self, row: usize) -> &str {
        let start = self.line_start(row);
        let next = self.line_start(row.saturating_add(1));
        let line = &self.text[start..next];
        line.strip_suffix("\r\n").or_else(|| line.strip_suffix('\n')).unwrap_or(line)
    }

    pub fn line_start(&self, row: usize) -> usize {
        self.lines.get(row).copied().unwrap_or(self.text.len())
    }

    pub fn position(&self) -> (usize, usize) {
        let row = self.row_at(self.caret);
        let line = self.line(row);
        let end = (self.caret - self.lines[row]).min(line.len());
        (row, width(&line[..end]))
    }

    pub fn offset(&self, row: usize, col: usize) -> usize {
        let start = self.line_start(row);
        let line = self.line(row);
        let mut current_col = 0;
        for (offset, grapheme) in line.grapheme_indices(true) {
            let cells = advance(grapheme, current_col);
            if col <= current_col || col < current_col + cells.div_ceil(2) {
                return start + offset;
            }
            current_col += cells;
        }
        start + line.len()
    }

    pub fn set(&mut self, mut offset: usize, extend: bool) {
        offset = offset.min(self.text.len());
        while !self.text.is_char_boundary(offset) {
            offset -= 1;
        }
        let mut cursor = GraphemeCursor::new(offset, self.text.len(), true);
        if !cursor.is_boundary(&self.text, 0).unwrap() {
            offset = cursor.prev_boundary(&self.text, 0).unwrap().unwrap_or(0);
        }
        self.caret = offset;
        if !extend {
            self.anchor = offset;
        }
        self.preferred_col = None;
    }

    pub fn select_all(&mut self) {
        self.restore(Selection { anchor: 0, caret: self.text.len() });
    }

    pub fn select_word(&mut self) {
        let row = self.row_at(self.caret);
        let start = self.lines[row];
        let end = start + self.line(row).len();
        if start == end {
            return;
        }
        let at = if self.caret >= end { self.grapheme_offset(end, false) } else { self.caret };
        let mut first = at;
        let mut last = self.grapheme_offset(at, true);
        let class = char_class(&self.text[first..last]);
        while first > start {
            let prev = self.grapheme_offset(first, false);
            if char_class(&self.text[prev..first]) != class {
                break;
            }
            first = prev;
        }
        while last < end {
            let next = self.grapheme_offset(last, true);
            if char_class(&self.text[last..next]) != class {
                break;
            }
            last = next;
        }
        self.restore(Selection { anchor: first, caret: last });
    }

    pub fn horizontal(&mut self, right: bool, word: bool, extend: bool) {
        let range = self.selection();
        let offset = if !extend && !range.is_empty() && !word {
            if right { range.end } else { range.start }
        } else {
            self.move_offset(right, word)
        };
        self.set(offset, extend);
    }

    pub fn vertical(&mut self, delta: isize, extend: bool) {
        let (row, col) = self.position();
        let target = row.saturating_add_signed(delta).min(self.line_count() - 1);
        let col = self.preferred_col.unwrap_or(col);
        self.set(self.offset(target, col), extend);
        self.preferred_col = Some(col);
    }

    pub fn home_end(&mut self, end: bool, document: bool, extend: bool) {
        let offset = if document {
            if end { self.text.len() } else { 0 }
        } else {
            let row = self.row_at(self.caret);
            let line = self.line(row);
            let start = self.lines[row];
            if end {
                start + line.len()
            } else {
                let indent = start + indent_len(line);
                if self.caret == indent { start } else { indent }
            }
        };
        self.set(offset, extend);
    }

    pub fn insert(&mut self, text: &str) {
        self.replace_range(self.selection(), text);
    }

    pub(super) fn replace_range(&mut self, range: Range<usize>, text: &str) {
        let after = Selection::at(range.start + text.len());
        self.replace(range, text, after);
    }

    pub fn type_text(&mut self, text: &str) {
        let Some(key) = text.chars().next().filter(|key| key.len_utf8() == text.len()) else {
            self.insert(text);
            return;
        };
        let range = self.selection();
        let suffix = &self.text[range.end..];
        let prefix = &self.text[..range.start];
        let quote = matches!(key, '"' | '\'' | '`');
        let escaped = quote && prefix.bytes().rev().take_while(|&byte| byte == b'\\').count() % 2 != 0;
        if range.is_empty() && !escaped && matches!(key, ')' | ']' | '}' | '"' | '\'' | '`') && suffix.starts_with(key) {
            self.set(range.end + text.len(), false);
            return;
        }
        let Some(close) = matching_close(key).filter(|_| !escaped) else {
            self.insert(text);
            return;
        };
        if range.is_empty() && (suffix.chars().next().is_some_and(|ch| ch.is_alphanumeric() || ch == '_') || quote && prefix.chars().next_back().is_some_and(|ch| ch.is_alphanumeric() || ch == '_')) {
            self.insert(text);
            return;
        }
        let mut paired = String::with_capacity(range.len() + 2);
        paired.push(key);
        paired.push_str(self.selected());
        paired.push(close);
        let after = Selection { caret: self.caret + text.len(), anchor: self.anchor + text.len() };
        self.replace(range, &paired, after);
    }

    pub fn newline(&mut self) {
        let range = self.selection();
        let row = self.row_at(range.start);
        let line = self.line(row);
        let prefix_end = (range.start - self.lines[row]).min(line.len());
        let prefix = &line[..prefix_end];
        let indent = &prefix[..indent_len(prefix)];
        let ending = self.lines.get(row + 1).or_else(|| self.lines.get(row).filter(|&&start| start != 0));
        let ending = match ending {
            Some(&end) if self.text[..end].ends_with("\r\n") => "\r\n",
            Some(_) => "\n",
            None => self.line_ending,
        };
        let mut inserted = String::from(ending);
        inserted.push_str(indent);
        let mut closing = None;
        if let Some(open @ ('(' | '[' | '{')) = prefix.trim_end().chars().next_back() {
            inserted.push_str(indent_unit(indent));
            closing = matching_close(open).filter(|&close| self.text[range.end..].starts_with(close));
        }
        let after = Selection::at(range.start + inserted.len());
        if closing.is_some() {
            inserted.push_str(ending);
            inserted.push_str(indent);
        }
        self.replace(range, &inserted, after);
    }

    pub fn indent(&mut self, outdent: bool) {
        if self.selection().is_empty() && !outdent {
            let col = self.position().1;
            self.insert(&SPACES[..TAB - col % TAB]);
            return;
        }
        let changes = self.selected_rows().filter_map(|row| {
            let line = self.line(row);
            let start = self.lines[row];
            let whitespace = &line[..indent_len(line)];
            if !outdent {
                return Some((start, 0, indent_unit(whitespace)));
            }
            let len = whitespace.bytes().take(TAB).position(|byte| byte == b'\t').map_or(whitespace.len().min(TAB), |index| index + 1);
            (len != 0).then_some((start, len, ""))
        });
        let (changes, after, _) = self.prepare_batch(changes);
        self.record(changes, after);
    }

    pub fn toggle_comment(&mut self) {
        let rows = self.selected_rows();
        let include_blank = rows.len() == 1;
        let relevant = rows.filter_map(|row| {
            let line = self.line(row);
            let indent = indent_len(line);
            let body = &line[indent..];
            (include_blank || !body.is_empty()).then_some((self.lines[row] + indent, body))
        });
        let uncomment = relevant.clone().all(|(_, body)| body.starts_with("//"));
        let changes = relevant.map(|(start, body)| {
            if uncomment {
                let len = if body.starts_with("// ") { 3 } else { 2 };
                (start, len, "")
            } else {
                (start, 0, "// ")
            }
        });
        let (changes, after, _) = self.prepare_batch(changes);
        self.record(changes, after);
    }

    pub fn delete(&mut self, backward: bool, word: bool) {
        let mut range = self.selection();
        if range.is_empty() {
            let offset = self.move_offset(!backward, word);
            if backward {
                range.start = offset;
                if !word && self.text[range.start..range.end].chars().next().and_then(matching_close).is_some_and(|close| self.text[range.end..].starts_with(close)) {
                    range.end = self.grapheme_offset(range.end, true);
                }
            } else {
                range.end = offset;
            }
        }
        let after = Selection::at(range.start);
        self.replace(range, "", after);
    }

    pub fn undo(&mut self) {
        if let Some(edit) = self.undo.pop_back() {
            self.undo_bytes -= edit.bytes;
            self.apply_changes(&edit.changes, true);
            self.restore(edit.before);
            self.redo.push(edit);
        }
    }

    pub fn redo(&mut self) {
        if let Some(edit) = self.redo.pop() {
            self.apply_changes(&edit.changes, false);
            self.restore(edit.after);
            self.undo_bytes += edit.bytes;
            self.undo.push_back(edit);
        }
    }

    pub fn find(&mut self, needle: &str, backward: bool) -> bool {
        if needle.is_empty() {
            return false;
        }
        let range = self.selection();
        let found = if backward {
            self.text[..range.start].rfind(needle).or_else(|| self.text.rfind(needle))
        } else {
            self.text[range.end..].find(needle).map(|offset| range.end + offset).or_else(|| self.text.find(needle))
        };
        if let Some(start) = found {
            self.restore(Selection { anchor: start, caret: start + needle.len() });
        }
        found.is_some()
    }

    pub fn replace_all(&mut self, needle: &str, replacement: &str) -> usize {
        if needle.is_empty() {
            return 0;
        }
        if needle == replacement {
            return self.text.matches(needle).count();
        }
        let changes = self.text.match_indices(needle).map(|(start, found)| (start, found.len(), replacement));
        let (changes, after, count) = self.prepare_batch(changes);
        self.record(changes, after);
        count
    }

    // The project rename preflight has checked every range against this revision.
    pub(super) fn replace_ranges<'a>(&mut self, edits: impl Iterator<Item = (usize, usize, &'a str)>) {
        let (changes, after, _) = self.prepare_batch(edits);
        self.record(changes, after);
    }

    pub(super) fn row_at(&self, offset: usize) -> usize {
        self.lines.partition_point(|&start| start <= offset) - 1
    }

    fn selected_rows(&self) -> Range<usize> {
        let range = self.selection();
        let start = self.row_at(range.start);
        let end = if range.is_empty() { start } else { self.row_at(range.end - 1) };
        start..end + 1
    }

    fn grapheme_offset(&self, offset: usize, right: bool) -> usize {
        let mut cursor = GraphemeCursor::new(offset, self.text.len(), true);
        if right {
            cursor.next_boundary(&self.text, 0).unwrap().unwrap_or(self.text.len())
        } else {
            cursor.prev_boundary(&self.text, 0).unwrap().unwrap_or(0)
        }
    }

    fn move_offset(&self, right: bool, word: bool) -> usize {
        if !word {
            return self.grapheme_offset(self.caret, right);
        }
        let mut at = self.caret;
        let mut class = None;
        loop {
            let next = self.grapheme_offset(at, right);
            if next == at {
                break;
            }
            let next_class = char_class(&self.text[next.min(at)..next.max(at)]);
            if right {
                let current = class.get_or_insert(next_class);
                if next_class == CharClass::Space {
                    *current = CharClass::Space;
                } else if *current != next_class {
                    break;
                }
            } else if let Some(current) = class {
                if current != next_class {
                    break;
                }
            } else if next_class != CharClass::Space {
                class = Some(next_class);
            }
            at = next;
        }
        at
    }

    fn restore(&mut self, selection: Selection) {
        self.caret = selection.caret;
        self.anchor = selection.anchor;
        self.preferred_col = None;
    }

    fn replace(&mut self, range: Range<usize>, inserted: &str, after: Selection) {
        if &self.text[range.clone()] == inserted {
            self.restore(after);
            return;
        }
        let change = Change { start: range.start, removed: self.text[range].to_owned(), inserted: inserted.to_owned() };
        self.record(vec![change], after);
    }

    fn prepare_batch<'a>(&self, mut pending: impl Iterator<Item = (usize, usize, &'a str)>) -> (Vec<Change>, Selection, usize) {
        // Keep small edits as separate deltas and stream larger batches into one undo entry.
        let prefix: Vec<_> = pending.by_ref().take(SPARSE_CHANGES + 1).collect();
        let dense = prefix.len() > SPARSE_CHANGES;
        let start = prefix.first().map_or(0, |change| change.0);
        let mut changes = Vec::with_capacity(if dense { 1 } else { prefix.len() });
        let mut after = Selection { caret: self.caret, anchor: self.anchor };
        let mut replacement = String::new();
        let mut end = start;
        let mut count = 0;
        for (at, removed, inserted) in prefix.into_iter().chain(pending) {
            if self.caret >= at {
                after.caret = after.caret - removed.min(self.caret - at) + inserted.len();
            }
            if self.anchor >= at {
                after.anchor = after.anchor - removed.min(self.anchor - at) + inserted.len();
            }
            if dense {
                replacement.push_str(&self.text[end..at]);
                replacement.push_str(inserted);
            } else {
                changes.push(Change { start: at, removed: self.text[at..at + removed].to_owned(), inserted: inserted.to_owned() });
            }
            end = at + removed;
            count += 1;
        }
        if dense {
            replacement.shrink_to_fit();
            changes.push(Change { start, removed: self.text[start..end].to_owned(), inserted: replacement });
        }
        (changes, after, count)
    }

    fn record(&mut self, changes: Vec<Change>, after: Selection) {
        if changes.is_empty() {
            return;
        }
        let before = Selection { caret: self.caret, anchor: self.anchor };
        let bytes = changes.iter().map(Change::bytes).sum::<usize>();
        self.apply_changes(&changes, false);
        self.restore(after);
        self.redo.clear();
        while self.undo.len() >= HISTORY_STEPS || self.undo_bytes.saturating_add(bytes) > HISTORY_BYTES {
            let Some(oldest) = self.undo.pop_front() else { break };
            self.undo_bytes -= oldest.bytes;
        }
        if bytes <= HISTORY_BYTES {
            self.undo_bytes += bytes;
            self.undo.push_back(Edit { changes, before, after, bytes });
        }
    }

    // Changes are ordered by their offsets in the original text. Shift inverse offsets by the size of preceding changes.
    fn apply_changes(&mut self, changes: &[Change], reverse: bool) {
        if let [change] = changes {
            let (removed, inserted) = if reverse { (&change.inserted, &change.removed) } else { (&change.removed, &change.inserted) };
            self.replace_raw(change.start..change.start + removed.len(), inserted);
        } else {
            let start = changes[0].start;
            let mut end = start;
            let mut shift = 0;
            let mut replacement = String::new();
            for change in changes {
                let (at, removed, inserted) = if reverse {
                    (change.start.wrapping_add_signed(shift), &change.inserted, &change.removed)
                } else {
                    (change.start, &change.removed, &change.inserted)
                };
                replacement.push_str(&self.text[end..at]);
                replacement.push_str(inserted);
                end = at + removed.len();
                shift += change.inserted.len() as isize - change.removed.len() as isize;
            }
            self.replace_raw(start..end, &replacement);
        }
        self.revision = self.revision.wrapping_add(1);
    }

    fn replace_raw(&mut self, range: Range<usize>, inserted: &str) {
        let first = self.lines.partition_point(|&offset| offset <= range.start);
        let last = self.lines.partition_point(|&offset| offset <= range.end);
        let shift = inserted.len() as isize - range.len() as isize;
        if shift != 0 {
            for offset in &mut self.lines[last..] {
                *offset = offset.wrapping_add_signed(shift);
            }
        }
        self.lines.splice(first..last, new_line_starts(inserted, range.start));
        self.text.replace_range(range, inserted);
    }
}

fn new_line_starts(text: &str, base: usize) -> impl Iterator<Item = usize> + '_ {
    text.bytes().enumerate().filter_map(move |(index, byte)| (byte == b'\n').then_some(base + index + 1))
}

fn indent_len(line: &str) -> usize {
    line.bytes().take_while(|&byte| matches!(byte, b' ' | b'\t')).count()
}

fn indent_unit(indent: &str) -> &'static str {
    if indent.starts_with('\t') { "\t" } else { SPACES }
}

fn matching_close(open: char) -> Option<char> {
    Some(match open {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '"' | '\'' | '`' => open,
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CharClass {
    Space,
    Word,
    Symbol,
}

fn char_class(grapheme: &str) -> CharClass {
    let first = grapheme.chars().next().unwrap();
    if first.is_whitespace() {
        CharClass::Space
    } else if first.is_alphanumeric() || first == '_' {
        CharClass::Word
    } else {
        CharClass::Symbol
    }
}

#[cfg(test)]
mod tests;
