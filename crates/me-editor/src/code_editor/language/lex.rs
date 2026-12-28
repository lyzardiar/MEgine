use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind { Word, Number, Comment, String, Punct }

pub(super) struct Lexeme<'a> {
    pub text: &'a str,
    pub range: Range<usize>,
    pub kind: Kind,
    pub closed: bool,
}

pub(super) fn word_start(c: char) -> bool { c == '_' || c == '$' || c.is_alphabetic() }
pub(super) fn word_continue(c: char) -> bool {
    word_start(c) || c.is_numeric() || matches!(c, '\u{0300}'..='\u{036f}' | '\u{200c}' | '\u{200d}')
}

pub(super) fn word_prefix(text: &str) -> &str {
    &text[..text.find(|c| !word_continue(c)).unwrap_or(text.len())]
}

pub(super) fn scan<'a>(text: &'a str, ext: &str) -> Vec<Lexeme<'a>> {
    let mut tokens = Vec::new();
    let mut offset = 0;
    while offset < text.len() {
        let rest = &text[offset..];
        let ch = rest.chars().next().unwrap();
        let (kind, len, closed) = if ch.is_whitespace() {
            offset += ch.len_utf8();
            continue;
        } else if rest.starts_with("//") || offset == 0 && rest.starts_with("#!/") {
            (Kind::Comment, rest.find(['\n', '\r']).unwrap_or(rest.len()), false)
        } else if let Some(comment) = rest.strip_prefix("/*") {
            comment.find("*/").map_or((Kind::Comment, rest.len(), false), |end| (Kind::Comment, end + 4, true))
        } else if matches!(ch, '\'' | '"' | '`') && !(ext == "rs" && ch == '\'' && rust_lifetime(rest)) {
            let (len, closed) = string_end(rest, ch);
            (Kind::String, len, closed)
        } else if word_start(ch) {
            (Kind::Word, word_prefix(rest).len(), true)
        } else if ch.is_ascii_digit() || ch == '.' && rest.as_bytes().get(1).is_some_and(u8::is_ascii_digit) {
            (Kind::Number, number_end(rest), true)
        } else {
            (Kind::Punct, ch.len_utf8(), true)
        };
        let end = offset + len;
        tokens.push(Lexeme { text: &text[offset..end], range: offset..end, kind, closed });
        offset = end;
    }
    tokens
}

fn rust_lifetime(text: &str) -> bool {
    let rest = &text[1..];
    rest.chars().next().is_some_and(word_start) && !rest[word_prefix(rest).len()..].starts_with('\'')
}

fn string_end(text: &str, quote: char) -> (usize, bool) {
    let mut escaped = false;
    for (i, c) in text.char_indices().skip(1) {
        if escaped { escaped = false; continue; }
        if c == quote { return (i + c.len_utf8(), true); }
        if c == '\\' { escaped = true; }
        else if quote != '`' && matches!(c, '\n' | '\r') { return (i, false); }
    }
    (text.len(), false)
}

fn number_end(text: &str) -> usize {
    let bytes = text.as_bytes();
    let radix = match bytes.get(..2) {
        Some(b"0x" | b"0X") => 16,
        Some(b"0o" | b"0O") => 8,
        Some(b"0b" | b"0B") => 2,
        _ => 10,
    };
    let mut end = if radix == 10 { 0 } else { 2 };
    let digits = |pos: usize| bytes[pos..].iter().take_while(|&&c| c == b'_' || (c as char).is_digit(radix)).count();
    end += digits(end);
    if radix == 10 && bytes.get(end) == Some(&b'.') && bytes.get(end + 1) != Some(&b'.') {
        end += 1;
        end += digits(end);
    }
    if radix == 10 && matches!(bytes.get(end), Some(b'e' | b'E')) {
        let start = end + if matches!(bytes.get(end + 1), Some(b'+' | b'-')) { 2 } else { 1 };
        let len = digits(start);
        if len > 0 { end = start + len; }
    }
    if bytes.get(end) == Some(&b'n') { end += 1; }
    end
}
