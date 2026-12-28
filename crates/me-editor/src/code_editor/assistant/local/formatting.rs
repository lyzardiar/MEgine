use std::ops::Range;

pub(super) struct Source {
    pub mask: String,
    protected: Vec<Range<usize>>,
}

impl Source {
    pub fn scan(text: &str, ext: &str) -> Self {
        let script = matches!(ext, "js" | "mjs" | "ts");
        let nested = matches!(ext, "rs" | "ron" | "wgsl");
        if !script && !nested { return Self { mask: text.to_owned(), protected: Vec::new() }; }
        let bytes = text.as_bytes();
        let mut mask = bytes.to_vec();
        let mut protected = Vec::new();
        let mut i = 0;
        let mut previous = b';';
        while i < bytes.len() {
            let rest = &bytes[i..];
            let end = if rest.starts_with(b"//") || script && i == 0 && rest.starts_with(b"#!") {
                let end = rest.iter().position(|b| matches!(b, b'\n' | b'\r')).map_or(bytes.len(), |len| i + len);
                if rest.starts_with(b"///") || rest.starts_with(b"//!") { protected.push(i..end); }
                end
            } else if rest.starts_with(b"/*") {
                let end = comment_end(bytes, i, nested);
                if rest.starts_with(b"/**") || rest.starts_with(b"/*!") { protected.push(i..end); }
                end
            } else {
                let literal = if matches!(ext, "rs" | "ron") && rest[0] == b'r' { raw_end(bytes, i) }
                    else if script && rest[0] == b'`' { Some(template_end(bytes, i)) }
                    else if matches!(rest[0], b'"' | b'\'') && !(ext == "rs" && lifetime(&text[i..])) { Some(quoted_end(bytes, i, !script)) }
                    else if script && rest[0] == b'/' && can_start_regexp(previous) {
                        regexp_end(bytes, i)
                    } else { None };
                let Some(end) = literal else {
                    if !rest[0].is_ascii_whitespace() { previous = rest[0]; }
                    i += 1;
                    continue;
                };
                previous = b')';
                protected.push(i..end);
                end
            };
            for byte in &mut mask[i..end] {
                if !matches!(byte, b'\n' | b'\r') { *byte = b' '; }
            }
            i = end;
        }
        Self { mask: String::from_utf8(mask).unwrap(), protected }
    }

    pub fn trim(&self, text: &str, ext: &str) -> (usize, String) {
        if ext == "md" { return (0, String::new()); }
        let mut out = String::with_capacity(text.len());
        let mut count = 0;
        let mut offset = 0;
        let mut regions = self.protected.iter().peekable();
        for line in text.split_inclusive('\n') {
            let body = line.strip_suffix("\r\n").or_else(|| line.strip_suffix('\n')).unwrap_or(line);
            let trimmed = body.trim_end_matches([' ', '\t']);
            let first = offset + trimmed.len();
            let end = offset + body.len();
            while regions.peek().is_some_and(|range| range.end <= first) { regions.next(); }
            if first == end || regions.peek().is_some_and(|range| range.start < end) || trimmed.ends_with('\\') {
                out.push_str(line);
            } else {
                out.push_str(trimmed);
                out.push_str(&line[body.len()..]);
                count += 1;
            }
            offset += line.len();
        }
        (count, out)
    }
}

fn comment_end(bytes: &[u8], start: usize, nested: bool) -> usize {
    let mut depth = 1;
    let mut i = start + 2;
    while i + 1 < bytes.len() {
        if bytes[i..].starts_with(b"*/") {
            depth -= 1;
            if depth == 0 { return i + 2; }
            i += 2;
        } else if nested && bytes[i..].starts_with(b"/*") {
            depth += 1;
            i += 2;
        } else { i += 1; }
    }
    bytes.len()
}

fn lifetime(text: &str) -> bool {
    let Some(rest) = text.strip_prefix('\'') else { return false; };
    let mut chars = rest.char_indices();
    if !chars.next().is_some_and(|(_, ch)| ch.is_alphabetic() || ch == '_') { return false; }
    !chars.find(|&(_, ch)| !(ch.is_alphanumeric() || ch == '_')).is_some_and(|(_, ch)| ch == '\'')
}

fn raw_end(bytes: &[u8], start: usize) -> Option<usize> {
    let hashes = bytes[start + 1..].iter().take_while(|&&byte| byte == b'#').count();
    let open = start + 1 + hashes;
    if bytes.get(open) != Some(&b'"') { return None; }
    for (cursor, &byte) in bytes.iter().enumerate().skip(open + 1) {
        if byte != b'"' { continue; }
        let end = cursor + 1 + hashes;
        if bytes.get(cursor + 1..end).is_some_and(|suffix| suffix.iter().all(|&b| b == b'#')) { return Some(end); }
    }
    Some(bytes.len())
}

fn quoted_end(bytes: &[u8], start: usize, multiline: bool) -> usize {
    let quote = bytes[start];
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if bytes[i..].starts_with(b"\\\r\n") => i += 3,
            b'\\' => i += 2,
            byte if byte == quote => return i + 1,
            b'\n' | b'\r' if !multiline => return i,
            _ => i += 1,
        }
    }
    bytes.len()
}

fn template_end(bytes: &[u8], start: usize) -> usize {
    let mut modes = vec![0usize];
    let mut i = start + 1;
    let mut previous = b'{';
    while i < bytes.len() {
        let mode = modes.last_mut().unwrap();
        let rest = &bytes[i..];
        if *mode == 0 {
            if rest[0] == b'\\' { i += 2; continue; }
            if rest.starts_with(b"${") { modes.push(1); previous = b'{'; i += 2; continue; }
            if rest[0] == b'`' {
                modes.pop();
                if modes.is_empty() { return i + 1; }
                previous = b')';
            }
        } else {
            match rest[0] {
                b'{' => *mode += 1,
                b'}' => { *mode -= 1; if *mode == 0 { modes.pop(); } }
                b'`' => modes.push(0),
                b'"' | b'\'' => { i = quoted_end(bytes, i, false); previous = b')'; continue; }
                b'/' if rest.starts_with(b"//") => { i += rest.iter().position(|b| matches!(b, b'\n' | b'\r')).unwrap_or(rest.len()); continue; }
                b'/' if rest.starts_with(b"/*") => { i = comment_end(bytes, i, false); continue; }
                b'/' if can_start_regexp(previous) => {
                    if let Some(end) = regexp_end(bytes, i) { i = end; previous = b')'; continue; }
                }
                _ => {}
            }
            if !rest[0].is_ascii_whitespace() { previous = rest[0]; }
        }
        i += 1;
    }
    bytes.len()
}

fn can_start_regexp(previous: u8) -> bool {
    matches!(previous, b'=' | b'(' | b'[' | b',' | b'{' | b':' | b';' | b'!' | b'?' | b'&' | b'|')
}

fn regexp_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut in_class = false;
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'[' => in_class = true,
            b']' => in_class = false,
            b'\\' => { i += 2; continue; }
            b'/' if !in_class => return Some(i + 1),
            b'\n' | b'\r' => return None,
            _ => {}
        }
        i += 1;
    }
    None
}

pub(super) fn script_tokens(code: &str) -> Vec<&str> {
    let word = |ch: char| ch.is_alphanumeric() || matches!(ch, '_' | '$');
    let mut chars = code.char_indices().peekable();
    let mut tokens = Vec::new();
    while let Some((start, ch)) = chars.next() {
        if ch.is_whitespace() { continue; }
        let mut end = start + ch.len_utf8();
        if word(ch) {
            while let Some((offset, next)) = chars.next_if(|&(_, next)| word(next)) { end = offset + next.len_utf8(); }
        }
        tokens.push(&code[start..end]);
    }
    tokens
}

pub(super) fn json_format(source: &str) -> Option<String> {
    let newline = if source.contains("\r\n") { "\r\n" } else if source.contains('\r') && !source.contains('\n') { "\r" } else { "\n" };
    let bytes = source.as_bytes();
    let mut cursor = 0;
    let mut atoms = std::iter::from_fn(|| {
        cursor += bytes[cursor..].iter().take_while(|&&byte| byte.is_ascii_whitespace()).count();
        let start = cursor;
        cursor = match *bytes.get(start)? {
            b'"' => quoted_end(bytes, start, false),
            b'{' | b'}' | b'[' | b']' | b',' | b':' => start + 1,
            _ => start + bytes[start..].iter().take_while(|&&b| !b.is_ascii_whitespace() && !matches!(b, b'}' | b']' | b',')).count(),
        };
        Some(&source[start..cursor])
    }).peekable();

    let mut depth = 0usize;
    let mut previous = "";
    let mut out = String::with_capacity(source.len());
    let indent = |out: &mut String, depth| { out.push_str(newline); out.extend(std::iter::repeat_n(' ', depth * 2)); };
    while let Some(atom) = atoms.next() {
        match atom {
            "{" | "[" => {
                out.push_str(atom);
                depth += 1;
                if depth > 64 { return None; }
                if !atoms.peek().is_some_and(|&next| matches!((atom, next), ("{", "}") | ("[", "]"))) { indent(&mut out, depth); }
            }
            "}" | "]" => {
                depth -= 1;
                if !matches!((previous, atom), ("{", "}") | ("[", "]")) { indent(&mut out, depth); }
                out.push_str(atom);
            }
            "," => { out.push(','); indent(&mut out, depth); }
            ":" => out.push_str(": "),
            _ => out.push_str(atom),
        }
        if out.len() > 256 * 1024 { return None; }
        previous = atom;
    }
    if source.ends_with(['\n', '\r']) { out.push_str(newline); }
    Some(out)
}
