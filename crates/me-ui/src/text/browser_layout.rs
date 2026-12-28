//! Keep script shaping inside Canvas. Break lines at Unicode opportunities,
//! split oversized words only on graphemes, and keep source offsets in Rust.
use super::{CacheKey, Canvas, Font, SCRATCH};
use crate::text::{CachedLayout, CachedRun, FontKind, LayoutMode, RichShape, RichTextGlyph, ShapedTextMetrics, characters, inline::CachedSprite};
use crate::{CharSpan, ParsedRichText, RichTextStyle, TextEditLine, UiRect};
use std::ops::Range;
use unicode_bidi::{Level, ParagraphBidiInfo};
use unicode_segmentation::UnicodeSegmentation;

struct Piece {
    bytes: Range<usize>,
    scalars: Range<usize>,
    level: Level,
    font: Font,
    color: Option<[u8; 4]>,
    width: f32,
    sprite: Option<(usize, f32, f32)>,
    break_after: bool,
    wrap_space: bool,
}

struct Paragraph<'a> {
    text: &'a str,
    size: f32,
    kind: FontKind,
    rich: Option<RichShape<'a>>,
    parsed: Option<&'a ParsedRichText>,
    limit: Option<f32>,
    geometry: bool,
}

#[allow(clippy::too_many_arguments)]
pub(in crate::text) fn shape(text: &str, size: f32, kind: FontKind, limit: Option<f32>, max_height: f32, mode: LayoutMode,
    rich: Option<RichShape<'_>>, parsed: Option<&ParsedRichText>,
) -> CachedLayout {
    let (line_height, geometry) = match mode {
        LayoutMode::Canvas { line_height_bits, edit, .. } => (f32::from_bits(line_height_bits), edit || rich.is_some()),
        _ => ((size * 1.35).max(size + 2.0), false),
    };
    let mut layout = CachedLayout {
        metrics: ShapedTextMetrics { line_height, ..Default::default() }, preferred_width: None,
        runs: Vec::new(), missing: Vec::new(), registered_fonts: false,
    };
    let paragraph = Paragraph { text, size, kind, rich, parsed, limit, geometry };
    SCRATCH.with_borrow_mut(|canvas| {
        let Some(canvas) = canvas else { return; };
        let (mut offset, mut scalar) = (0, 0);
        loop {
            let rest = &text[offset..];
            let length = rest.find(['\r', '\n', '\u{c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2028}', '\u{2029}']).unwrap_or(rest.len());
            let part = &rest[..length];
            let bidi = ParagraphBidiInfo::new(part, None);
            let mut pieces = paragraph.pieces(canvas, &bidi, offset, scalar);
            let unwrapped: f32 = pieces.iter().map(|p| p.width).sum();
            if parsed.is_some_and(|p| !p.inline_sprites().is_empty()) {
                layout.preferred_width = Some(layout.preferred_width.unwrap_or_default().max(unwrapped));
            }
            let mut start = 0;
            loop {
                let end = next_line(&mut pieces, start, limit);
                paragraph.emit_line(canvas, &mut layout, &pieces[start..end], offset, scalar, bidi.paragraph_level.is_rtl());
                if mode == LayoutMode::Ellipsis || (mode == LayoutMode::Widget && layout.metrics.height >= max_height) { return; }
                if end == pieces.len() { break; }
                start = end;
            }
            offset += length;
            let Some(ch) = text[offset..].chars().next() else { break; };
            let crlf = text[offset..].starts_with("\r\n");
            offset += ch.len_utf8() + usize::from(crlf);
            scalar += part.chars().count() + 1 + usize::from(crlf);
        }
    });
    layout.metrics.line_count = layout.runs.len();
    layout
}

fn next_line(pieces: &mut [Piece], start: usize, limit: Option<f32>) -> usize {
    let Some(limit) = limit else { return pieces.len(); };
    let mut width = 0.0;
    let mut last_break = None;
    for (i, piece) in pieces.iter().enumerate().skip(start) {
        if i > start && width + piece.width > limit {
            if !piece.wrap_space { return last_break.unwrap_or(i); }
            // Keep the source indices of trailing spaces on this line without
            // creating a blank line when the preceding word fits exactly.
            let mut end = i;
            while end < pieces.len() && pieces[end].wrap_space {
                pieces[end].width = 0.0;
                end += 1;
            }
            return end;
        }
        width += piece.width;
        if piece.break_after { last_break = Some(i + 1); }
    }
    pieces.len()
}

impl Paragraph<'_> {
    fn pieces(&self, canvas: &mut Canvas, bidi: &ParagraphBidiInfo<'_>, offset: usize, mut scalar: usize) -> Vec<Piece> {
        let styles = self.rich.map_or(&[][..], |rich| rich.styles);
        let sprites = self.parsed.map_or(&[][..], |p| p.inline_sprites());
        let links = self.parsed.map_or(&[][..], |p| p.links());
        let mut breaks = unicode_linebreak::linebreaks(bidi.text).peekable();
        let mut clusters = bidi.text.grapheme_indices(true).peekable();
        let mut pieces = Vec::new();
        while let Some((start, cluster)) = clusters.next() {
            let byte = offset + start;
            let first = styles.partition_point(|s| s.byte_range.end <= byte);
            let style = styles.get(first).filter(|s| s.byte_range.contains(&byte));
            let style_end = style.map_or_else(|| styles.get(first).map_or(self.text.len(), |s| s.byte_range.start), |s| s.byte_range.end);
            let style = style.map_or_else(RichTextStyle::default, |s| s.style);
            let level = bidi.levels[start];
            let font = Font::new(self.size, self.kind, style, level.is_rtl());
            let i = sprites.partition_point(|s| s.logical_index < scalar);
            let sprite = sprites.get(i).filter(|s| s.logical_index == scalar).map(|s| (i, font.size() * s.width_em, font.size() * s.height_em));
            let link = links.get(links.partition_point(|l| l.char_range.end <= scalar));
            let link_end = link.map_or(usize::MAX, |l| if scalar < l.char_range.start { l.char_range.start } else { l.char_range.end });
            let boundary = link_end.min(sprites.get(i).map_or(usize::MAX, |s| s.logical_index));
            let mut end = start + cluster.len();
            let mut count = cluster.chars().count();
            let visible = cluster.chars().any(characters::is_visible);
            // Cache frequent numeric updates per digit. Keep adjacent script letters
            // together so the browser sees joining forms, kerning and ligatures.
            let standalone = |s: &str| s.len() == 1 && s.as_bytes()[0].is_ascii_digit();
            if visible && sprite.is_none() && !standalone(cluster) {
                while let Some(&(next, value)) = clusters.peek() {
                    while breaks.next_if(|&(pos, _)| pos < next).is_some() {}
                    if breaks.peek().is_some_and(|&(pos, _)| pos == next) || offset + next >= style_end || scalar + count >= boundary
                        || level != bidi.levels[next] || standalone(value) || !value.chars().any(characters::is_visible)
                        || count >= 48 || count as f32 * font.size() >= 768.0 { break; }
                    clusters.next();
                    end += value.len();
                    count += value.chars().count();
                }
            }
            while breaks.next_if(|&(pos, _)| pos < end).is_some() {}
            let break_after = breaks.next_if(|&(pos, _)| pos == end).is_some();
            let value = &bidi.text[start..end];
            let width = if let Some((_, width, _)) = sprite { width + style.spacing_px.unwrap_or_default() }
                else if value == "\t" { canvas.width(font, " ") * 8.0 }
                else { canvas.width(font, value) };
            let wrap_space = matches!(value, " " | "\t");
            let mut piece = Piece { bytes: byte..offset + end, scalars: scalar..scalar + count, level, font, color: style.color, width, sprite, break_after, wrap_space };
            // Only exceptional overlong words need additional shaping probes.
            let budget = self.limit.unwrap_or(f32::INFINITY).min(1024.0);
            if width > budget && sprite.is_none() && value.len() > cluster.len() {
                // Measure complete prefixes to preserve joining forms within each line.
                let ends: Vec<_> = value.grapheme_indices(true).map(|(pos, s)| pos + s.len()).collect();
                let (mut from, mut pos) = (0, 0);
                while from < ends.len() {
                    let fit = ends[from..].partition_point(|&to| canvas.width(font, &value[pos..to]) <= budget);
                    from += fit.max(1);
                    let to = ends[from - 1];
                    let fragment = &value[pos..to];
                    let chars = fragment.chars().count();
                    pieces.push(Piece { bytes: byte + pos..byte + to, scalars: scalar..scalar + chars,
                        width: canvas.width(font, fragment), break_after: break_after && to == value.len(), ..piece });
                    pos = to;
                    scalar += chars;
                }
            } else {
                if !visible && cluster.chars().all(characters::is_format_control) { piece.width = 0.0; }
                pieces.push(piece);
                scalar += count;
            }
        }
        pieces
    }

    fn emit_line(&self, canvas: &mut Canvas, layout: &mut CachedLayout, pieces: &[Piece], offset: usize, scalar: usize, rtl: bool) {
        let top = layout.metrics.height;
        let font_size = pieces.iter().map(|p| p.font.size()).fold(self.size, f32::max);
        let mut height = layout.metrics.line_height;
        if let Some(rich) = self.rich && font_size > rich.base_size {
            height = (font_size * rich.canvas.line_height_scale.max(0.5)).max(font_size + 2.0).max(rich.min_line_height);
        }
        canvas.select(Font::new(font_size, self.kind, Default::default(), rtl));
        let center = canvas.ctx.measure("Mg").ok().map(|m| (m.font_bounding_box_ascent() - m.font_bounding_box_descent()) as f32 * 0.5)
            .filter(|v| v.is_finite()).unwrap_or(font_size * 0.3);
        let nominal = height * 0.5 + center;
        let extra = pieces.iter().filter_map(|p| p.sprite).map(|(_, _, h)| h - nominal).fold(0.0, f32::max);
        let baseline = top + nominal + extra;
        height += extra;
        let source_bytes = pieces.first().map_or(offset, |p| p.bytes.start)..pieces.last().map_or(offset, |p| p.bytes.end);
        let mut edit_line = self.geometry.then(|| TextEditLine {
            x: 0.0, top, height, baseline, start: pieces.first().map_or(scalar, |p| p.scalars.start),
            end: pieces.last().map_or(scalar, |p| p.scalars.end), spans: Vec::new(),
        });
        let mut glyphs = Vec::new();
        let mut rich_glyphs = Vec::new();
        let mut inline = Vec::new();
        let mut x = 0.0;
        let mut levels: Vec<_> = pieces.iter().map(|p| p.level).collect();
        // UAX #9 L1 resets trailing whitespace to the paragraph direction.
        for (level, _) in levels.iter_mut().zip(pieces).rev().take_while(|(_, p)| p.wrap_space) {
            *level = if rtl { Level::rtl() } else { Level::ltr() };
        }
        for i in ParagraphBidiInfo::reorder_visual(&levels) {
            let p = &pieces[i];
            let text = &self.text[p.bytes.clone()];
            if let Some((index, width, height)) = p.sprite {
                inline.push(CachedSprite { glyph_offset: glyphs.len(), index, font_size: p.font.size(), rect: UiRect { x, y: baseline - height, width, height } });
            } else if text.chars().any(characters::is_visible) {
                glyphs.push((CacheKey { font: p.font, text: text.into() }, x, 0.0));
                if self.rich.is_some() { rich_glyphs.push(RichTextGlyph { char_range: p.scalars.clone(), color: p.color }); }
                layout.metrics.glyph_count += text.graphemes(true).count();
            }
            if let Some(line) = &mut edit_line { p.append_spans(canvas, text, x, &mut line.spans); }
            x += p.width;
        }
        layout.metrics.width = layout.metrics.width.max(x);
        layout.metrics.height = top + height;
        layout.runs.push(CachedRun { line_y: baseline, line_w: x, source_bytes, rtl, glyphs, edit_line, rich_glyphs, inline });
    }
}

impl Piece {
    fn append_spans(&self, canvas: &mut Canvas, text: &str, x: f32, spans: &mut Vec<CharSpan>) {
        let position = |advance: f32| if self.level.is_rtl() { x + self.width - advance } else { x + advance };
        let mut index = self.scalars.start;
        let mut advance = 0.0;
        for (byte, cluster) in text.grapheme_indices(true) {
            let end = byte + cluster.len();
            let next = if end == text.len() { self.width } else { canvas.width(self.font, &text[..end]).min(self.width).max(advance) };
            let count = cluster.chars().count();
            let step = (next - advance) / count as f32;
            for i in 0..count {
                spans.push(CharSpan { index, leading: position(advance + step * i as f32), trailing: position(advance + step * (i + 1) as f32) });
                index += 1;
            }
            advance = next;
        }
    }
}
