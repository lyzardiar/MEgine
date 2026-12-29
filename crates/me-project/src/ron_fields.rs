//! Locate authored RON fields without reserializing comments or unrelated values.

use std::{cmp::Reverse, ops::Range};

const UNSUPPORTED: &str = "Cannot locate the authored RON fields safely.";

type ScanResult<T> = std::result::Result<T, &'static str>;

pub(crate) struct ValueSpan { pub range: Range<usize>, pub comment: bool }

pub(crate) struct Fields<const N: usize> {
    pub values: [Option<ValueSpan>; N],
    pub close: usize,
    pub missing_comma: Option<usize>,
}

impl<const N: usize> Fields<N> {
    pub fn insert(&self, edits: &mut Vec<(Range<usize>, String)>, source: &str, key: &str, value: &str) {
        let newline = if source.contains("\r\n") { "\r\n" } else { "\n" };
        edits.push((self.close..self.close, format!("{newline}    {key}: {value},{newline}")));
        if let Some(end) = self.missing_comma { edits.push((end..end, ",".into())); }
    }
}

/// Replace values from right to left. At a shared insertion point the comma goes in last.
pub(crate) fn apply(source: &str, mut edits: Vec<(Range<usize>, String)>) -> Vec<u8> {
    edits.sort_by_key(|(range, _)| Reverse(range.start));
    let mut result = source.to_owned();
    for (range, text) in edits { result.replace_range(range, &text); }
    result.into_bytes()
}

/// Return the inner value, leaving any comments around it and the Some wrapper intact.
pub(crate) fn option_payload(value: &str) -> ScanResult<Range<usize>> {
    let mut scan = Scanner { bytes: value.as_bytes(), pos: 0 };
    if !scan.tail().starts_with(b"Some") { return Ok(0..value.len()); }
    scan.pos += 4;
    scan.trivia()?;
    scan.take(b'(')?;
    let inner = scan.value(b')')?;
    if scan.peek() == Some(b',') { scan.pos += 1; scan.trivia()?; }
    scan.take(b')')?;
    if scan.peek().is_some() { return Err(UNSUPPORTED); }
    Ok(inner.range)
}

pub(crate) fn top_level_fields<const N: usize>(source: &str, keys: [&str; N]) -> ScanResult<Fields<N>> {
    let mut scan = Scanner { bytes: source.as_bytes(), pos: source.len() - source.trim_start_matches('\u{feff}').len() };
    scan.trivia()?;
    while scan.tail().starts_with(b"#![") {
        scan.pos += 3;
        scan.value(b']')?;
        scan.take(b']')?;
        scan.trivia()?;
    }
    if scan.peek() != Some(b'(') {
        scan.identifier()?;
        scan.trivia()?;
    }
    scan.take(b'(')?;
    let mut fields = Fields { values: std::array::from_fn(|_| None), close: 0, missing_comma: None };
    loop {
        scan.trivia()?;
        if scan.peek() == Some(b')') { break; }
        let key = &source[scan.identifier()?];
        let key = key.strip_prefix("r#").unwrap_or(key);
        scan.trivia()?;
        scan.take(b':')?;
        let value = scan.value(b')')?;
        let end = value.range.end;
        if let Some(index) = keys.iter().position(|name| *name == key) && fields.values[index].replace(value).is_some() {
            return Err(UNSUPPORTED);
        }
        match scan.peek() {
            Some(b',') => { scan.pos += 1; }
            Some(b')') => { fields.missing_comma = Some(end); break; }
            _ => return Err(UNSUPPORTED),
        }
    }
    fields.close = scan.pos;
    scan.take(b')')?;
    scan.trivia()?;
    if scan.peek().is_some() { return Err(UNSUPPORTED); }
    Ok(fields)
}

struct Scanner<'a> { bytes: &'a [u8], pos: usize }

impl Scanner<'_> {
    fn tail(&self) -> &[u8] { &self.bytes[self.pos..] }
    fn peek(&self) -> Option<u8> { self.tail().first().copied() }

    fn take(&mut self, expected: u8) -> ScanResult<()> {
        if self.peek() != Some(expected) { return Err(UNSUPPORTED); }
        self.pos += 1;
        Ok(())
    }

    fn identifier(&mut self) -> ScanResult<Range<usize>> {
        let start = self.pos;
        let raw = self.tail().starts_with(b"r#");
        if raw { self.pos += 2; }
        let body = self.pos;
        while self.peek().is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_' || (raw && matches!(b, b'.' | b'+' | b'-')) || (b >= 0x80 && self.whitespace_len() == 0)) { self.pos += 1; }
        if self.pos == body { return Err(UNSUPPORTED); }
        Ok(start..self.pos)
    }

    // Match RON's Pattern_White_Space so authored spacing stays outside replacement spans.
    fn whitespace_len(&self) -> usize {
        match self.tail() {
            [b' ' | b'\t'..=b'\r', ..] => 1,
            [0xc2, 0x85, ..] => 2,
            [0xe2, 0x80, 0x8e | 0x8f | 0xa8 | 0xa9, ..] => 3,
            _ => 0,
        }
    }

    fn trivia(&mut self) -> ScanResult<Option<usize>> {
        let mut comment = None;
        loop {
            let width = self.whitespace_len();
            if width != 0 { self.pos += width; }
            else if self.tail().starts_with(b"//") {
                comment.get_or_insert(self.pos);
                while self.peek().is_some_and(|b| b != b'\n') { self.pos += 1; }
            } else if self.tail().starts_with(b"/*") {
                comment.get_or_insert(self.pos);
                self.pos += 2;
                let mut depth = 1;
                while depth > 0 {
                    if self.tail().starts_with(b"/*") { depth += 1; self.pos += 2; }
                    else if self.tail().starts_with(b"*/") { depth -= 1; self.pos += 2; }
                    else if self.peek().is_some() { self.pos += 1; }
                    else { return Err(UNSUPPORTED); }
                }
            } else { return Ok(comment); }
        }
    }

    fn quoted(&mut self, quote: u8) -> ScanResult<()> {
        self.pos += 1;
        while let Some(byte) = self.peek() {
            self.pos += 1;
            if byte == quote { return Ok(()); }
            if byte == b'\\' {
                if self.peek().is_none() { break; }
                self.pos += 1;
            }
        }
        Err(UNSUPPORTED)
    }

    fn raw_string(&mut self) -> ScanResult<bool> {
        if self.peek() != Some(b'r') { return Ok(false); }
        let hashes = self.tail()[1..].iter().take_while(|&&b| b == b'#').count();
        if self.tail().get(hashes + 1) != Some(&b'"') { return Ok(false); }
        self.pos += hashes + 2;
        while let Some(byte) = self.peek() {
            self.pos += 1;
            if byte == b'"' && self.tail().get(..hashes).is_some_and(|suffix| suffix.iter().all(|&b| b == b'#')) {
                self.pos += hashes;
                return Ok(true);
            }
        }
        Err(UNSUPPORTED)
    }

    fn value(&mut self, close: u8) -> ScanResult<ValueSpan> {
        self.trivia()?;
        let start = self.pos;
        let mut end = start;
        let mut comment = None;
        let mut stack = Vec::new();
        loop {
            comment = comment.or(self.trivia()?);
            let Some(byte) = self.peek() else { return Err(UNSUPPORTED); };
            if stack.is_empty() && (byte == close || byte == b',') { break; }
            if !self.raw_string()? {
                match byte {
                    b'"' | b'\'' => { self.quoted(byte)?; end = self.pos; continue; }
                    b'(' => stack.push(b')'),
                    b'[' => stack.push(b']'),
                    b'{' => stack.push(b'}'),
                    b')' | b']' | b'}' if stack.pop() != Some(byte) => return Err(UNSUPPORTED),
                    _ => {},
                }
                self.pos += 1;
            }
            end = self.pos;
        }
        if start == end { return Err(UNSUPPORTED); }
        Ok(ValueSpan { range: start..end, comment: comment.is_some_and(|position| position < end) })
    }
}
