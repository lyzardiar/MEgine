use super::{Edit, StripError, Token, error_at, source_lines};
use crate::sourcemap::{Segment, SourceMapV3};

pub(super) fn render(source: &str, module: &str, file: &str, tokens: &[Token<'_>], mut edits: Vec<Edit>) -> Result<(String, SourceMapV3), StripError> {
    let mut output = Output { js: String::with_capacity(source.len()), lines: vec![Vec::new()], original_col: 0, generated_col: 0 };
    edits.sort_unstable_by_key(|edit| (edit.range.start, edit.range.end));
    let mut pos = 0;
    for edit in edits {
        if edit.range.start < pos { return Err(error_at(source, edit.range.start, "overlapping TypeScript edits")); }
        output.copy(source, pos, edit.range.start, tokens);
        if let Some(replacement) = edit.replacement.as_deref() { output.replace(replacement); }
        output.erase(&source[edit.range.clone()], edit.replacement.is_some());
        pos = edit.range.end;
    }
    output.copy(source, pos, source.len(), tokens);
    output.anchor(None);
    Ok((output.js, SourceMapV3::new(file.into(), module.into(), output.lines)))
}

struct Output {
    js: String,
    lines: Vec<Vec<Segment>>,
    original_col: u32,
    generated_col: u32,
}

impl Output {
    fn anchor(&mut self, original: Option<u32>) {
        let original = original.map(|col| (self.lines.len() as u32 - 1, col));
        let row = self.lines.last_mut().unwrap();
        let segment = Segment { generated: self.generated_col, original };
        if let Some(last) = row.last_mut().filter(|last| last.generated == segment.generated) {
            *last = segment;
        } else if original.is_some() || row.last().is_some_and(|last| last.original.is_some()) {
            row.push(segment);
        }
    }

    fn newline(&mut self, separator: &str) {
        self.anchor(None);
        self.js.push_str(separator);
        self.lines.push(Vec::new());
        self.original_col = 0;
        self.generated_col = 0;
    }

    fn copy(&mut self, source: &str, mut start: usize, end: usize, tokens: &[Token<'_>]) {
        if start == end { return; }
        let mut token_index = tokens.partition_point(|token| token.start <= start);
        for (line, separator) in source_lines(&source[start..end]) {
            let text_end = start + line.len();
            if text_end > start {
                self.anchor(Some(self.original_col));
                while tokens.get(token_index).is_some_and(|token| token.start < text_end) {
                    let next = tokens[token_index].start;
                    self.copy_slice(&source[start..next]);
                    self.anchor(Some(self.original_col));
                    start = next;
                    token_index += 1;
                }
                self.copy_slice(&source[start..text_end]);
            }
            if !separator.is_empty() { self.newline(separator); }
            start = text_end + separator.len();
            while tokens.get(token_index).is_some_and(|token| token.start <= start) { token_index += 1; }
        }
    }

    fn copy_slice(&mut self, text: &str) {
        self.js.push_str(text);
        let columns = columns(text);
        self.original_col += columns;
        self.generated_col += columns;
    }

    fn erase(&mut self, text: &str, mut drop_line: bool) {
        for (line, separator) in source_lines(text) {
            let cols = columns(line);
            self.original_col += cols;
            if !drop_line && cols != 0 {
                self.anchor(None);
                self.js.extend(std::iter::repeat_n(' ', cols as usize));
                self.generated_col += cols;
            }
            if !separator.is_empty() { self.newline(separator); }
            drop_line = false;
        }
    }

    fn replace(&mut self, text: &str) {
        self.anchor(Some(self.original_col));
        self.js.push_str(text);
        self.generated_col += columns(text) - 1;
        self.anchor(Some(self.original_col));
        self.generated_col += 1;
    }
}

fn columns(text: &str) -> u32 { text.encode_utf16().count() as u32 }
