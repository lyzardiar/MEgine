//! Canvas markup with literal fallback and visible Unicode scalar positions.

use std::{collections::{HashMap, HashSet}, ops::Range};

pub const MAX_LINK_ID_BYTES: usize = 256;
const MAX_BARE_ID_BYTES: usize = 128;
pub const MAX_INLINE_SPRITE_KEY_BYTES: usize = 64;
pub const MAX_INLINE_SPRITE_BINDINGS: usize = 64;
pub const MAX_INLINE_SPRITES: usize = 256;
pub const MAX_INLINE_SPRITE_ALT_BYTES: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InlineSpriteBinding<'a> {
    pub key: &'a str,
    pub width_em: f32,
    pub height_em: f32,
    pub alt: &'a str,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParsedInlineSprite {
    pub key: String,
    /// The original markup location in UTF-8 bytes.
    pub source_range: Range<usize>,
    pub logical_index: usize,
    pub width_em: f32,
    pub height_em: f32,
    pub alt: String,
    pub style: RichTextStyle,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParsedLinkSpan {
    pub span_index: u32,
    pub link_id: String,
    pub char_range: Range<usize>,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum RichTextDiagnosticCode {
    EmptyLinkId, LinkIdTooLong, InvalidLinkId, NestedLinkNotAllowed,
    MismatchedCloseTag, OrphanCloseTag, UnclosedTag, InvalidColor, InvalidSize, InvalidSpacing, InvalidStyle, InvalidTag,
    InvalidSpriteTag, UnknownSpriteBinding, InvalidSpriteBinding, SpriteInterpretationLimit,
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
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    /// Extra advance in logical Canvas pixels, independent of nested font sizes.
    pub spacing_px: Option<f32>,
    /// Extra advance for authored U+0020 spaces.
    pub word_spacing_px: Option<f32>,
    /// Extra vertical distance after an authored CR, LF, or U+2029 paragraph separator.
    pub paragraph_spacing_px: Option<f32>,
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
    shaping_styles: Option<Vec<RichTextRun>>,
    paragraph_gaps: Vec<(usize, f32)>,
    link_colors: Vec<(Range<usize>, [u8; 4])>,
    links: Vec<ParsedLinkSpan>,
    diagnostics: Vec<RichTextDiagnostic>,
    scalar_bytes: Vec<usize>,
    sprites: Vec<ParsedInlineSprite>,
    semantic_text: Option<String>,
}

impl ParsedRichText {
    /// Construct a layout source that preserves the complete literal text.
    pub fn plain_for_layout(text: String) -> Self {
        let scalar_bytes = text.char_indices().map(|(byte, _)| byte).chain([text.len()]).collect();
        Self { text, styles: Vec::new(), shaping_styles: None, paragraph_gaps: Vec::new(), link_colors: Vec::new(), links: Vec::new(), diagnostics: Vec::new(), scalar_bytes, sprites: Vec::new(), semantic_text: None }
    }

    /// Apply component-level character, word, and paragraph spacing defaults to runs that do not override them.
    pub fn with_base_spacing(mut self, character_px: f32, word_px: f32, paragraph_px: f32) -> Self {
        let char_sp = (character_px.is_finite() && character_px != 0.0).then_some(character_px);
        let word_sp = (word_px.is_finite() && word_px > 0.0).then_some(word_px);
        let para_sp = (paragraph_px.is_finite() && paragraph_px > 0.0).then_some(paragraph_px);
        if (char_sp.is_none() && word_sp.is_none() && para_sp.is_none()) || self.text.is_empty() {
            return self;
        }
        let fill = |mut style: RichTextStyle| {
            if style.spacing_px.is_none() { style.spacing_px = char_sp; }
            if style.word_spacing_px.is_none() { style.word_spacing_px = word_sp; }
            if style.paragraph_spacing_px.is_none() { style.paragraph_spacing_px = para_sp; }
            style
        };
        let mut merged = Vec::new();
        let mut cursor = 0usize;
        let base = fill(RichTextStyle::default());
        for run in std::mem::take(&mut self.styles) {
            if cursor < run.byte_range.start {
                push_style(&mut merged, cursor..run.byte_range.start, base);
            }
            let end = run.byte_range.end;
            push_style(&mut merged, run.byte_range, fill(run.style));
            cursor = end;
        }
        if cursor < self.text.len() {
            push_style(&mut merged, cursor..self.text.len(), base);
        }
        self.styles = merged;
        self.shaping_styles = None;
        self.paragraph_gaps.clear();
        derive_layout_styles(&mut self);
        self
    }

    /// The leading strong mark carries the original paragraph direction into the fragment shaper.
    pub(crate) fn shape_fragment(&self, bytes: Range<usize>, rtl: bool) -> (Self, usize, usize) {
        let direction = if rtl { '\u{200f}' } else { '\u{200e}' };
        let prefix_bytes = direction.len_utf8();
        let mut text = String::with_capacity(prefix_bytes + bytes.len());
        text.push(direction);
        text.push_str(&self.text[bytes.clone()]);
        let mut fragment = Self::plain_for_layout(text);
        let styles = self.shaping_styles();
        let first_style = styles.partition_point(|style| style.byte_range.end <= bytes.start);
        fragment.styles.extend(styles[first_style..].iter().take_while(|style| style.byte_range.start < bytes.end).map(|style| RichTextRun {
            byte_range: (prefix_bytes + style.byte_range.start.max(bytes.start) - bytes.start)..(prefix_bytes + style.byte_range.end.min(bytes.end) - bytes.start),
            style: style.style,
        }));
        let start = self.scalar_bytes.partition_point(|&byte| byte < bytes.start);
        let end = self.scalar_bytes.partition_point(|&byte| byte < bytes.end);
        #[cfg(all(target_arch = "wasm32", feature = "browser-font", not(feature = "font")))]
        for link in self.links.iter().filter(|l| l.char_range.start < end && l.char_range.end > start) {
            let range = link.char_range.start.max(start)..link.char_range.end.min(end);
            fragment.links.push(ParsedLinkSpan { char_range: 1 + range.start - start..1 + range.end - start, ..link.clone() });
        }
        let sprite_start = self.sprites.partition_point(|sprite| sprite.logical_index < start);
        fragment.sprites.extend(self.sprites[sprite_start..].iter().take_while(|sprite| sprite.logical_index < end).cloned().map(|mut sprite| {
            sprite.logical_index = 1 + sprite.logical_index - start;
            sprite
        }));
        (fragment, start, sprite_start)
    }

    /// Visible byte/scalar coordinates. Typed inline slots occupy one scalar;
    /// use `semantic_text` for a spoken label.
    pub fn text(&self) -> &str { &self.text }
    pub fn styles(&self) -> &[RichTextRun] { &self.styles }
    pub(crate) fn shaping_styles(&self) -> &[RichTextRun] { self.shaping_styles.as_deref().unwrap_or(&self.styles) }
    pub(crate) fn paragraph_gaps(&self) -> &[(usize, f32)] { &self.paragraph_gaps }
    pub fn links(&self) -> &[ParsedLinkSpan] { &self.links }
    pub fn diagnostics(&self) -> &[RichTextDiagnostic] { &self.diagnostics }
    pub fn inline_sprites(&self) -> &[ParsedInlineSprite] { &self.sprites }
    pub fn semantic_text(&self) -> &str { self.semantic_text.as_deref().unwrap_or(&self.text) }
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
enum SpacingKind { Character, Word, Paragraph }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind { Link, Color, Size, Bold, Italic, Underline, Strikethrough, Spacing(SpacingKind), Sprite }

enum Tag { Link(String), Color([u8; 4]), Size(f32), Bold, Italic, Underline, Strikethrough, Spacing(SpacingKind, f32), Sprite(usize), Close, Invalid(RichTextDiagnosticCode) }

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
    parse(source, true, None)
}

/// Interpret opt-in inline sprites using layout metadata independent of resource identity.
pub fn parse_rich_text_with_sprites(source: &str, bindings: &[InlineSpriteBinding<'_>]) -> ParsedRichText {
    parse(source, true, Some(bindings))
}

/// Interpret inline sprites while keeping ordinary rich-text tags literal.
pub fn parse_inline_sprites(source: &str, bindings: &[InlineSpriteBinding<'_>]) -> ParsedRichText {
    parse(source, false, Some(bindings))
}

fn parse(source: &str, rich_text: bool, bindings: Option<&[InlineSpriteBinding<'_>]>) -> ParsedRichText {
    let (tokens, diagnostics) = tokenize(source, rich_text, bindings);
    render(source, tokens, diagnostics, bindings.unwrap_or_default())
}

/// Original UTF-8 byte ranges of matched b, i, u, s and spacing tag pairs, in closing order.
/// Adjacent equal styles can merge in the rendered runs, but remain separate here.
pub fn rich_text_wrappers(source: &str) -> Vec<(Range<usize>, Range<usize>)> {
    let (tokens, _) = tokenize(source, true, None);
    let mut starts = Vec::new();
    let mut pairs = Vec::new();
    for token in tokens {
        if !token.paired || !matches!(token.kind, Kind::Bold | Kind::Italic | Kind::Underline | Kind::Strikethrough | Kind::Spacing(_)) { continue; }
        if matches!(token.tag, Tag::Close) {
            if let Some(start) = starts.pop() { pairs.push((start, token.range)); }
        } else {
            starts.push(token.range);
        }
    }
    pairs
}

fn tokenize(source: &str, rich_text: bool, bindings: Option<&[InlineSpriteBinding<'_>]>) -> (Vec<Token>, Vec<RichTextDiagnostic>) {
    let keys = bindings.map(|bindings| {
        let mut keys = HashMap::new();
        for (i, binding) in bindings.iter().take(MAX_INLINE_SPRITE_BINDINGS).enumerate() {
            keys.entry(binding.key).or_insert(i);
        }
        keys
    });
    let mut interpreted = 0;
    let mut tokens = Vec::new();
    let mut chars = source.char_indices().peekable();
    while let Some((start, ch)) = chars.next() {
        if ch == '\\' && chars.peek().is_some_and(|(_, next)| matches!(next, '<' | '>' | '\\')) { chars.next(); }
        else if ch == '<' && let Some(mut token) = token_at(source, start, rich_text, bindings.is_some()) {
            while chars.peek().is_some_and(|(next, _)| *next < token.range.end) { chars.next(); }
            if matches!(token.tag, Tag::Sprite(_)) {
                let key = &source[start + "<sprite=".len()..token.range.end - 1];
                token.tag = sprite_tag(key, bindings.unwrap(), keys.as_ref().unwrap(), &mut interpreted);
            }
            tokens.push(token);
        }
    }
    let diagnostics = pair(source, &mut tokens);
    (tokens, diagnostics)
}

fn token_at(source: &str, start: usize, rich_text: bool, sprites: bool) -> Option<Token> {
    let body = &source[start + 1..];
    let (closing, body) = body.strip_prefix('/').map_or((false, body), |body| (true, body));
    let name_end = body.find(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_').unwrap_or(body.len());
    let name = &body[..name_end];
    let kind = if rich_text && name.eq_ignore_ascii_case("link") { Kind::Link }
        else if rich_text && name.eq_ignore_ascii_case("color") { Kind::Color }
        else if rich_text && name.eq_ignore_ascii_case("size") { Kind::Size }
        else if rich_text && name.eq_ignore_ascii_case("b") { Kind::Bold }
        else if rich_text && name.eq_ignore_ascii_case("i") { Kind::Italic }
        else if rich_text && name.eq_ignore_ascii_case("u") { Kind::Underline }
        else if rich_text && name.eq_ignore_ascii_case("s") { Kind::Strikethrough }
        else if rich_text && name.eq_ignore_ascii_case("cspace") { Kind::Spacing(SpacingKind::Character) }
        else if rich_text && name.eq_ignore_ascii_case("wspace") { Kind::Spacing(SpacingKind::Word) }
        else if rich_text && name.eq_ignore_ascii_case("pspace") { Kind::Spacing(SpacingKind::Paragraph) }
        else if sprites && name.eq_ignore_ascii_case("sprite") { Kind::Sprite }
        else { return None; };
    let suffix = &body[name_end..];
    let end = tag_end(suffix);
    let raw = &suffix[..end];
    let terminated = suffix.as_bytes().get(end) == Some(&b'>');
    let range = start..start + 1 + usize::from(closing) + name_end + end + usize::from(terminated);
    use RichTextDiagnosticCode::*;
    let tag = if kind == Kind::Sprite {
        if !closing && terminated && raw.starts_with('=') { Tag::Sprite(0) } else { Tag::Invalid(InvalidSpriteTag) }
    } else if closing {
        if raw.is_empty() && terminated { Tag::Close } else { Tag::Invalid(InvalidTag) }
    } else {
        let value = raw.strip_prefix('=');
        match kind {
            Kind::Link if terminated => value.ok_or(InvalidLinkId).and_then(link_id).map_or_else(Tag::Invalid, Tag::Link),
            Kind::Color if terminated => value.and_then(color).map_or(Tag::Invalid(InvalidColor), Tag::Color),
            Kind::Size if terminated => value.and_then(|size| size.parse::<f32>().ok()).filter(|size| size.is_finite() && *size > 0.0)
                .map_or(Tag::Invalid(InvalidSize), Tag::Size),
            Kind::Bold if terminated && raw.is_empty() => Tag::Bold,
            Kind::Italic if terminated && raw.is_empty() => Tag::Italic,
            Kind::Underline if terminated && raw.is_empty() => Tag::Underline,
            Kind::Strikethrough if terminated && raw.is_empty() => Tag::Strikethrough,
            Kind::Bold | Kind::Italic | Kind::Underline | Kind::Strikethrough if terminated => Tag::Invalid(InvalidStyle),
            Kind::Spacing(kind) if terminated => value.and_then(spacing_px).map_or(Tag::Invalid(InvalidSpacing), |px| Tag::Spacing(kind, px)),
            _ => Tag::Invalid(InvalidTag),
        }
    };
    Some(Token { range, kind, tag, paired: false })
}

fn sprite_tag(key: &str, bindings: &[InlineSpriteBinding<'_>], keys: &HashMap<&str, usize>, interpreted: &mut usize) -> Tag {
    use RichTextDiagnosticCode::*;
    if !(1..=MAX_INLINE_SPRITE_KEY_BYTES).contains(&key.len()) || !key.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')) {
        return Tag::Invalid(InvalidSpriteTag);
    }
    let Some(&index) = keys.get(key) else { return Tag::Invalid(UnknownSpriteBinding); };
    let binding = bindings[index];
    if ![binding.width_em, binding.height_em].iter().all(|v| (0.25..=4.0).contains(v)) || binding.alt.len() > MAX_INLINE_SPRITE_ALT_BYTES
        || binding.alt.chars().any(|c| matches!(c, '\u{b}'..='\r' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}')) {
        return Tag::Invalid(InvalidSpriteBinding);
    }
    if *interpreted >= MAX_INLINE_SPRITES { return Tag::Invalid(SpriteInterpretationLimit); }
    *interpreted += 1;
    Tag::Sprite(index)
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

// Unitless values use the same logical pixels as size. Negative advances can
// reverse caret and link hit intervals, so unsupported values remain literal.
fn spacing_px(value: &str) -> Option<f32> {
    let number = value.strip_suffix("px").unwrap_or(value);
    let px = number.parse::<f32>().ok()?;
    (0.0..=128.0).contains(&px).then_some(px)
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

fn pair(source: &str, tokens: &mut [Token]) -> Vec<RichTextDiagnostic> {
    use RichTextDiagnosticCode::*;
    let mut stack: Vec<(usize, bool)> = Vec::new();
    let mut diagnostics = Vec::new();
    let mut sprite_diagnostics = HashSet::new();
    let mut report = |code, token: &Token| diagnostics.push(RichTextDiagnostic { code, byte_range: token.range.clone() });
    for index in 0..tokens.len() {
        let token = &tokens[index];
        let kind = token.kind;
        if kind == Kind::Sprite {
            if let Tag::Invalid(code) = token.tag {
                let raw = &source[token.range.clone()];
                let identity = match code {
                    UnknownSpriteBinding | InvalidSpriteBinding => &raw["<sprite=".len()..raw.len() - 1],
                    SpriteInterpretationLimit => "",
                    _ => raw,
                };
                if sprite_diagnostics.insert((code, identity)) { report(code, token); }
            } else {
                tokens[index].paired = true;
            }
            continue;
        }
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
    me_base::sort::sort_by_key(&mut diagnostics, |diag| diag.byte_range.start);
    diagnostics
}

fn render(source: &str, tokens: Vec<Token>, diagnostics: Vec<RichTextDiagnostic>, bindings: &[InlineSpriteBinding<'_>]) -> ParsedRichText {
    let mut parsed = ParsedRichText { text: String::with_capacity(source.len()), styles: Vec::new(), shaping_styles: None, paragraph_gaps: Vec::new(), links: Vec::new(), link_colors: Vec::new(),
        diagnostics, scalar_bytes: Vec::new(), sprites: Vec::new(), semantic_text: None };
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
            Tag::Bold => { frames.push((style, local_color)); style.bold = true; }
            Tag::Italic => { frames.push((style, local_color)); style.italic = true; }
            Tag::Underline => { frames.push((style, local_color)); style.underline = true; }
            Tag::Strikethrough => { frames.push((style, local_color)); style.strikethrough = true; }
            Tag::Spacing(kind, px) => {
                frames.push((style, local_color));
                match kind {
                    SpacingKind::Character => style.spacing_px = Some(px),
                    SpacingKind::Word => style.word_spacing_px = Some(px),
                    SpacingKind::Paragraph => style.paragraph_spacing_px = Some(px),
                }
            }
            Tag::Sprite(index) => {
                let binding = bindings[index];
                parsed.sprites.push(ParsedInlineSprite { key: binding.key.to_owned(), source_range: token.range, logical_index: char_offset,
                    width_em: binding.width_em, height_em: binding.height_em, alt: binding.alt.to_owned(), style });
                append(&mut parsed, "\u{fffc}", style, local_color, false, &mut char_offset);
            }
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
    derive_layout_styles(&mut parsed);
    if !parsed.sprites.is_empty() {
        let mut semantic = String::with_capacity(parsed.text.len());
        let mut from = 0;
        for sprite in &parsed.sprites {
            let bytes = &parsed.scalar_bytes[sprite.logical_index..sprite.logical_index + 2];
            semantic.push_str(&parsed.text[from..bytes[0]]);
            semantic.push_str(&sprite.alt);
            from = bytes[1];
        }
        semantic.push_str(&parsed.text[from..]);
        parsed.semantic_text = Some(semantic);
    }
    parsed
}

fn derive_layout_styles(parsed: &mut ParsedRichText) {
    // Paint and paragraph boundaries must preserve shaping across them.
    if parsed.styles.iter().any(|run| run.style.underline || run.style.strikethrough || run.style.word_spacing_px.is_some() || run.style.paragraph_spacing_px.is_some()) {
        let mut styles = Vec::new();
        for run in &parsed.styles {
            let style = RichTextStyle { underline: false, strikethrough: false, word_spacing_px: None, paragraph_spacing_px: None, ..run.style };
            let mut start = run.byte_range.start;
            if let Some(px) = run.style.word_spacing_px.filter(|&px| px > 0.0) {
                let space_style = RichTextStyle { spacing_px: Some(style.spacing_px.unwrap_or_default() + px), ..style };
                for (offset, _) in parsed.text[run.byte_range.clone()].match_indices(' ') {
                    let byte = run.byte_range.start + offset;
                    push_style(&mut styles, start..byte, style);
                    push_style(&mut styles, byte..byte + 1, space_style);
                    start = byte + 1;
                }
            }
            push_style(&mut styles, start..run.byte_range.end, style);
        }
        parsed.shaping_styles = Some(styles);
    }
    if !parsed.styles.iter().any(|run| run.style.paragraph_spacing_px.is_some_and(|px| px > 0.0)) { return; }
    let mut breaks = parsed.text.match_indices(['\r', '\n', '\u{2029}']).peekable();
    let mut styles = parsed.styles.iter().peekable();
    while let Some((start, separator)) = breaks.next() {
        // Native LineIter also treats LFCR as one separator.
        let paired = breaks.next_if(|&(next, ch)| next == start + 1
            && ((separator, ch) == ("\r", "\n") || cfg!(feature = "font") && (separator, ch) == ("\n", "\r"))).is_some();
        while styles.next_if(|run| run.byte_range.end <= start).is_some() {}
        let px = styles.peek().filter(|run| run.byte_range.contains(&start)).and_then(|run| run.style.paragraph_spacing_px);
        if let Some(px) = px.filter(|&px| px > 0.0) {
            parsed.paragraph_gaps.push((start + separator.len() + usize::from(paired), px));
        }
    }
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
    push_style(&mut parsed.styles, start..end, style);
}

fn push_style(styles: &mut Vec<RichTextRun>, byte_range: Range<usize>, style: RichTextStyle) {
    if byte_range.is_empty() || style == RichTextStyle::default() { return; }
    if let Some(previous) = styles.last_mut() && previous.byte_range.end == byte_range.start && previous.style == style {
        previous.byte_range.end = byte_range.end;
    } else { styles.push(RichTextRun { byte_range, style }); }
}
