//! Canvas markup with literal fallback and visible Unicode scalar positions.

use std::ops::Range;

pub const MAX_LINK_ID_BYTES: usize = 256;
const MAX_BARE_ID_BYTES: usize = 128;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParsedLinkSpan {
    pub span_index: u32,
    pub link_id: String,
    pub char_range: Range<usize>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RichTextDiagnosticCode {
    EmptyLinkId, LinkIdTooLong, InvalidLinkId, NestedLinkNotAllowed,
    MismatchedCloseTag, OrphanCloseTag, UnclosedTag, InvalidColor, InvalidSize, InvalidTag,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RichTextDiagnostic {
    pub code: RichTextDiagnosticCode,
    /// The original tag in source UTF-8 bytes, usable for selection and repair.
    pub byte_range: Range<usize>,
}

impl RichTextDiagnostic {
    /// One-based line and Unicode scalar column in the original source.
    pub fn line_column(&self, source: &str) -> Option<(usize, usize)> {
        let prefix = source.get(..self.byte_range.start)?;
        let (mut line, mut column) = (1, 1);
        let mut chars = prefix.chars().peekable();
        while let Some(ch) = chars.next() {
            if matches!(ch, '\r' | '\n') {
                if ch == '\r' && chars.peek() == Some(&'\n') { chars.next(); }
                line += 1;
                column = 1;
            } else { column += 1; }
        }
        Some((line, column))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RichTextStyle {
    pub color: Option<[u8; 4]>,
    pub size: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RichTextRun {
    /// UTF-8 bytes in the visible text.
    pub byte_range: Range<usize>,
    pub style: RichTextStyle,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParsedRichText {
    text: String,
    styles: Vec<RichTextRun>,
    link_colors: Vec<(Range<usize>, [u8; 4])>,
    links: Vec<ParsedLinkSpan>,
    diagnostics: Vec<RichTextDiagnostic>,
    scalar_bytes: Vec<usize>,
}

impl ParsedRichText {
    pub fn text(&self) -> &str { &self.text }
    pub fn styles(&self) -> &[RichTextRun] { &self.styles }
    pub fn links(&self) -> &[ParsedLinkSpan] { &self.links }
    pub fn diagnostics(&self) -> &[RichTextDiagnostic] { &self.diagnostics }
    /// Only colors authored inside a link participate in its state tint.
    pub fn link_color_at(&self, scalar: usize) -> Option<[u8; 4]> {
        let index = self.link_colors.partition_point(|(range, _)| range.end <= scalar);
        self.link_colors.get(index).filter(|(range, _)| range.contains(&scalar)).map(|(_, rgba)| *rgba)
    }
    /// Visible Unicode scalar boundaries in UTF-8, including the final byte offset.
    pub fn scalar_byte_offsets(&self) -> &[usize] { &self.scalar_bytes }
    pub fn byte_range(&self, chars: Range<usize>) -> Option<Range<usize>> {
        (chars.start <= chars.end).then_some(())?;
        Some(*self.scalar_bytes.get(chars.start)?..*self.scalar_bytes.get(chars.end)?)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind { Link, Color, Size }

enum Tag { Link(String), Color([u8; 4]), Size(f32), Close, Invalid(RichTextDiagnosticCode) }

struct Token { range: Range<usize>, kind: Kind, tag: Tag, paired: bool }

pub fn escape_rich_text(source: &str) -> String {
    let mut escaped = String::with_capacity(source.len());
    for ch in source.chars() {
        if matches!(ch, '<' | '>' | '\\') { escaped.push('\\'); }
        escaped.push(ch);
    }
    escaped
}

/// Parse explicitly enabled Canvas markup. Callers with rich text disabled use the plain text path.
pub fn parse_rich_text(source: &str) -> ParsedRichText {
    let mut tokens = Vec::new();
    let mut chars = source.char_indices().peekable();
    while let Some((start, ch)) = chars.next() {
        if ch == '\\' && chars.peek().is_some_and(|(_, next)| matches!(next, '<' | '>' | '\\')) { chars.next(); }
        else if ch == '<' && let Some(token) = token_at(source, start) {
            while chars.peek().is_some_and(|(next, _)| *next < token.range.end) { chars.next(); }
            tokens.push(token);
        }
    }
    let diagnostics = pair(&mut tokens);
    render(source, tokens, diagnostics)
}

fn token_at(source: &str, start: usize) -> Option<Token> {
    let body = &source[start + 1..];
    let (closing, body) = body.strip_prefix('/').map_or((false, body), |body| (true, body));
    let name_end = body.find(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_').unwrap_or(body.len());
    let name = &body[..name_end];
    let kind = if name.eq_ignore_ascii_case("link") { Kind::Link }
        else if name.eq_ignore_ascii_case("color") { Kind::Color }
        else if name.eq_ignore_ascii_case("size") { Kind::Size }
        else { return None; };
    let suffix = &body[name_end..];
    let end = tag_end(suffix);
    let raw = &suffix[..end];
    let terminated = suffix.as_bytes().get(end) == Some(&b'>');
    let range = start..start + 1 + usize::from(closing) + name_end + end + usize::from(terminated);
    use RichTextDiagnosticCode::*;
    let tag = if closing {
        if raw.is_empty() && terminated { Tag::Close } else { Tag::Invalid(InvalidTag) }
    } else {
        let value = raw.strip_prefix('=');
        match kind {
            Kind::Link if terminated => value.ok_or(InvalidLinkId).and_then(link_id).map_or_else(Tag::Invalid, Tag::Link),
            Kind::Color if terminated => value.and_then(color).map_or(Tag::Invalid(InvalidColor), Tag::Color),
            Kind::Size if terminated => value.and_then(|size| size.parse::<f32>().ok()).filter(|size| size.is_finite() && *size > 0.0)
                .map_or(Tag::Invalid(InvalidSize), Tag::Size),
            _ => Tag::Invalid(InvalidTag),
        }
    };
    Some(Token { range, kind, tag, paired: false })
}

fn tag_end(suffix: &str) -> usize {
    // A quoted argument can contain illegal angle brackets. Scan to its closing
    // quote so it remains a single literal token, with a recovery boundary for broken quotes.
    if let Some(quote @ ('\'' | '"')) = suffix.strip_prefix('=').and_then(|value| value.chars().next()) {
        let mut escaped = false;
        let mut boundary = None;
        for (index, ch) in suffix.char_indices().skip(2) {
            if matches!(ch, '<' | '>') { boundary.get_or_insert(index); }
            if escaped { escaped = false; }
            else if ch == '\\' { escaped = true; }
            else if ch == quote {
                if boundary.is_some() && suffix.as_bytes().get(index + 1) != Some(&b'>') { return boundary.unwrap(); }
                return index + 1 + suffix[index + 1..].find(['<', '>']).unwrap_or(suffix.len() - index - 1);
            }
        }
        return boundary.unwrap_or(suffix.len());
    }
    suffix.find(['<', '>']).unwrap_or(suffix.len())
}

fn link_id(value: &str) -> Result<String, RichTextDiagnosticCode> {
    use RichTextDiagnosticCode::*;
    let mut chars = value.chars();
    let Some(first) = chars.next() else { return Err(EmptyLinkId); };
    let id = if matches!(first, '\'' | '"') {
        let inner = chars.as_str().strip_suffix(first).ok_or(InvalidLinkId)?;
        let mut decoded = String::new();
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            match ch {
                '\\' => decoded.push(chars.next().filter(|&ch| ch == first || ch == '\\').ok_or(InvalidLinkId)?),
                '\r' | '\n' | '\0' | '<' | '>' => return Err(InvalidLinkId),
                ch if ch == first => return Err(InvalidLinkId),
                ch => decoded.push(ch),
            }
        }
        decoded
    } else {
        if !value.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-.:/".contains(&b)) { return Err(InvalidLinkId); }
        if value.len() > MAX_BARE_ID_BYTES { return Err(LinkIdTooLong); }
        value.to_owned()
    };
    if id.is_empty() { Err(EmptyLinkId) } else if id.len() > MAX_LINK_ID_BYTES { Err(LinkIdTooLong) } else { Ok(id) }
}

fn color(value: &str) -> Option<[u8; 4]> {
    let hex = value.strip_prefix('#')?;
    if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) { return None; }
    let mut rgba = [255; 4];
    match hex.len() {
        3 | 4 => for (index, channel) in rgba.iter_mut().take(hex.len()).enumerate() {
            *channel = u8::from_str_radix(&hex[index..index + 1], 16).ok()? * 17;
        },
        6 | 8 => for (channel, index) in rgba.iter_mut().zip((0..hex.len()).step_by(2)) {
            *channel = u8::from_str_radix(&hex[index..index + 2], 16).ok()?;
        },
        _ => return None,
    }
    Some(rgba)
}

fn pair(tokens: &mut [Token]) -> Vec<RichTextDiagnostic> {
    use RichTextDiagnosticCode::*;
    let mut stack: Vec<(usize, bool)> = Vec::new();
    let mut diagnostics = Vec::new();
    let mut report = |code, token: &Token| diagnostics.push(RichTextDiagnostic { code, byte_range: token.range.clone() });
    for index in 0..tokens.len() {
        let token = &tokens[index];
        let kind = token.kind;
        if matches!(token.tag, Tag::Close) {
            let Some(position) = stack.iter().rposition(|(open, _)| tokens[*open].kind == kind) else {
                report(OrphanCloseTag, token);
                continue;
            };
            let (open, valid) = stack.remove(position);
            if position != stack.len() {
                report(MismatchedCloseTag, token);
                for (_, valid) in &mut stack[position..] { *valid = false; }
            } else if valid {
                tokens[open].paired = true;
                tokens[index].paired = true;
            }
        } else {
            let invalid = match token.tag {
                Tag::Invalid(code) => Some(code),
                Tag::Link(_) if stack.iter().any(|(open, _)| tokens[*open].kind == Kind::Link) => Some(NestedLinkNotAllowed),
                _ => None,
            };
            if let Some(code) = invalid { report(code, token); }
            if !matches!(token.tag, Tag::Invalid(InvalidTag)) { stack.push((index, invalid.is_none())); }
        }
    }
    for (open, valid) in stack {
        if valid { report(UnclosedTag, &tokens[open]); }
    }
    diagnostics.sort_by_key(|diag| diag.byte_range.start);
    diagnostics
}

fn render(source: &str, tokens: Vec<Token>, diagnostics: Vec<RichTextDiagnostic>) -> ParsedRichText {
    let mut parsed = ParsedRichText { text: String::with_capacity(source.len()), styles: Vec::new(), links: Vec::new(), link_colors: Vec::new(), diagnostics, scalar_bytes: Vec::new() };
    let mut frames = Vec::new();
    let mut style = RichTextStyle::default();
    let mut local_color = None;
    let mut char_offset = 0;
    let mut link = None;
    let mut offset = 0;
    for token in tokens {
        append(&mut parsed, &source[offset..token.range.start], style, local_color, true, &mut char_offset);
        offset = token.range.end;
        if !token.paired {
            append(&mut parsed, &source[token.range], style, local_color, false, &mut char_offset);
            continue;
        }
        match token.tag {
            Tag::Link(id) => link = Some((id, char_offset)),
            Tag::Color(value) => { frames.push((style, local_color)); style.color = Some(value); if link.is_some() { local_color = Some(value); } }
            Tag::Size(size) => { frames.push((style, local_color)); style.size = Some(size); }
            Tag::Close if token.kind == Kind::Link => {
                if let Some((link_id, start)) = link.take() && start < char_offset {
                    parsed.links.push(ParsedLinkSpan { span_index: parsed.links.len() as u32, link_id, char_range: start..char_offset });
                }
            }
            Tag::Close => (style, local_color) = frames.pop().expect("paired style tag"),
            Tag::Invalid(_) => unreachable!("invalid tags are literal"),
        }
    }
    append(&mut parsed, &source[offset..], style, local_color, true, &mut char_offset);
    parsed.scalar_bytes = parsed.text.char_indices().map(|(byte, _)| byte).chain([parsed.text.len()]).collect();
    parsed
}

fn append(parsed: &mut ParsedRichText, text: &str, style: RichTextStyle, local_color: Option<[u8; 4]>, unescape: bool, char_offset: &mut usize) {
    let start = parsed.text.len();
    if unescape {
        let mut chars = text.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '\\' && chars.peek().is_some_and(|next| matches!(next, '<' | '>' | '\\')) { parsed.text.push(chars.next().unwrap()); }
            else { parsed.text.push(ch); }
        }
    } else { parsed.text.push_str(text); }
    let end = parsed.text.len();
    let start_scalar = *char_offset;
    *char_offset += parsed.text[start..end].chars().count();
    if let Some(color) = local_color && start_scalar < *char_offset {
        if let Some((range, previous)) = parsed.link_colors.last_mut() && range.end == start_scalar && *previous == color { range.end = *char_offset; }
        else { parsed.link_colors.push((start_scalar..*char_offset, color)); }
    }
    if start == end || style == RichTextStyle::default() { return; }
    if let Some(previous) = parsed.styles.last_mut() && previous.byte_range.end == start && previous.style == style {
        previous.byte_range.end = end;
    } else { parsed.styles.push(RichTextRun { byte_range: start..end, style }); }
}
