use super::{CachedLayout, CanvasTextLayout, TextRun, block_y, line_x};
#[cfg(feature = "font")]
use super::{CachedRun, FontKind, RichShape, RichTextGlyph, ShapedTextMetrics, TextEngine, attrs_for, edit_line};
use crate::{ParsedRichText, RichTextStyle, UiRect};
#[cfg(feature = "font")]
use crate::{canvas_font::ResolvedStack, font_fallback};
#[cfg(feature = "font")]
use cosmic_text::{AttrsList, Hinting, LayoutRun, LineIter, Metrics, ShapeLine, Shaping, Wrap};
use me_gpu::TextQuadInstance;
use std::ops::Range;
#[cfg(feature = "font")]
use std::collections::HashSet;

/// One aligned Canvas item, in the same coordinate space as glyph and link geometry.
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasInlineSprite<'a> {
    pub key: &'a str,
    pub source_range: Range<usize>,
    pub logical_index: usize,
    pub font_size: f32,
    pub line_index: usize,
    pub rect: UiRect,
    pub style: RichTextStyle,
}

pub enum CanvasRichTextItem<'a> {
    Glyph(TextQuadInstance),
    InlineSprite(CanvasInlineSprite<'a>),
}

#[derive(Clone, Debug)]
pub(super) struct CachedSprite {
    pub(super) glyph_offset: usize,
    pub(super) index: usize,
    pub(super) font_size: f32,
    pub(super) rect: UiRect,
}

impl CachedSprite {
    pub(super) fn aligned<'a>(&self, parsed: &'a ParsedRichText, line_index: usize, x: f32, y: f32) -> Option<CanvasInlineSprite<'a>> {
        let sprite = parsed.inline_sprites().get(self.index)?;
        Some(CanvasInlineSprite { key: &sprite.key, source_range: sprite.source_range.clone(), logical_index: sprite.logical_index,
            font_size: self.font_size, line_index, rect: UiRect { x: self.rect.x + x, y: self.rect.y + y, ..self.rect }, style: sprite.style })
    }
}

impl CachedLayout {
    /// Unwrapped width and the current layout's actual total line height.
    /// For layouts without inline items, width follows the existing measurement path.
    pub fn preferred_size(&self) -> [f32; 2] { [self.preferred_width.unwrap_or(self.metrics.width), self.metrics.height] }

    /// Supply the parsed value used to shape this layout, including its current author metadata.
    pub fn canvas_inline_sprites<'a>(&self, parsed: &'a ParsedRichText, run: TextRun<'_>, canvas: CanvasTextLayout) -> Vec<CanvasInlineSprite<'a>> {
        let y = block_y(run, self, Some(canvas));
        self.runs.iter().enumerate().flat_map(|(i, line)| {
            let x = line_x(run, line.line_w, true);
            line.inline.iter().filter_map(move |sprite| sprite.aligned(parsed, i, x, y))
        }).collect()
    }
}

#[cfg(feature = "font")]
struct SpriteMetrics {
    byte: usize,
    size: f32,
    width: f32,
    height: f32,
    advance: f32,
}

#[cfg(feature = "font")]
impl TextEngine {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn shape_canvas_inline(&mut self, parsed: &ParsedRichText, font_size: f32, font: FontKind, stack: &ResolvedStack,
        legacy: bool, line_height: f32, width: Option<f32>, rich: RichShape<'_>,
    ) -> CachedLayout {
        let mut text = parsed.text().to_owned();
        let sprites: Vec<_> = parsed.inline_sprites().iter().map(|sprite| {
            let byte = parsed.scalar_byte_offsets()[sprite.logical_index];
            let size = sprite.style.size.unwrap_or(font_size);
            // Three single-space words make a byte-preserving break on each side. The
            // first is replaced by the typed item before layout, and the others are removed.
            text.replace_range(byte..byte + 3, "   ");
            let width = (size * sprite.width_em).min(f32::MAX);
            SpriteMetrics { byte, size, width, height: (size * sprite.height_em).min(f32::MAX),
                advance: width + sprite.style.spacing_px.unwrap_or_default() }
        }).collect();
        let attrs = attrs_for(font);
        let primary = &self.canvas_registry.faces[stack.indices.first().copied().unwrap_or(self.canvas_registry.builtin)];
        let baseline = if legacy {
            let probe = ShapeLine::new(&mut self.legacy_canvas_font_system, " ", &AttrsList::new(&attrs), Shaping::Advanced, 8);
            probe.layout(font_size, None, Wrap::None, None, None, Hinting::Disabled).first()
                .map_or(line_height * 0.5, |line| center_baseline(line_height, line.max_ascent, line.max_descent))
        } else { center_baseline(line_height, primary.ascender * font_size, primary.descender * font_size) };
        let mut preferred_width = 0.0f32;
        let mut missing = Vec::new();
        let mut runs = Vec::new();
        let mut metrics = ShapedTextMetrics { line_height, ..Default::default() };
        for bytes in paragraphs(&text) {
            let part = &text[bytes.clone()];
            let mut shaped = if legacy {
                let mut spans = AttrsList::new(&attrs);
                rich.apply(&mut spans, 0..part.len(), bytes.start, &attrs);
                ShapeLine::new(&mut self.legacy_canvas_font_system, part, &spans, Shaping::Advanced, 8)
            } else {
                font_fallback::shape_line(&mut self.canvas_registry, self.editor_font_system.db(), stack, part, &mut missing, Some((rich, bytes.start)))
            };
            let preferred = place_sprite_words(&mut shaped, bytes.start, &sprites, font_size, line_height, width);
            preferred_width = preferred_width.max(preferred);
            let scalar = parsed.scalar_byte_offsets().partition_point(|&byte| byte < bytes.start);
            let maps = (scalar, parsed.text()[bytes.clone()].char_indices().map(|(byte, _)| byte).chain([part.len()]).collect());
            let wrap = super::rich::canvas_wrap(width.is_some(), Some(rich));
            for mut line in shaped.layout(font_size, width, wrap, None, None, Hinting::Disabled) {
                let wide = line.glyphs.iter().filter_map(|glyph| sprite_metrics(&sprites, glyph.metadata))
                    .find(|sprite| width.is_some_and(|limit| sprite.width > limit));
                if let Some(wide) = wide {
                    line.glyphs.retain(|glyph| glyph.metadata != 0);
                    line.glyphs[0].x = 0.0;
                    line.glyphs[0].w = wide.width;
                    line.w = wide.width;
                }
                let height = if wide.is_some() { line_height } else { line.line_height_opt.unwrap_or(line_height).max(line_height) };
                let sized_text = line.glyphs.iter().any(|glyph| glyph.metadata == 0 && glyph.line_height_opt.is_some());
                let nominal = if wide.is_none() && (sized_text || (legacy && line.max_ascent + line.max_descent > 0.0)) {
                    center_baseline(height, line.max_ascent, line.max_descent)
                } else { baseline };
                let extra = line.glyphs.iter().filter_map(|glyph| sprite_metrics(&sprites, glyph.metadata))
                    .map(|sprite| sprite.height - nominal).fold(0.0, f32::max);
                let top = metrics.height;
                let baseline = top + nominal + extra;
                let run = LayoutRun { line_i: 0, text: part, rtl: shaped.rtl, glyphs: &line.glyphs, decorations: &line.decorations,
                    line_y: baseline, line_top: top, line_height: height + extra, line_w: line.w };
                let mut glyphs = Vec::new();
                let mut rich_glyphs = Vec::new();
                let mut inline = Vec::new();
                for glyph in run.glyphs {
                    if let Some(sprite) = sprite_metrics(&sprites, glyph.metadata) {
                        inline.push(CachedSprite { glyph_offset: glyphs.len(), index: glyph.metadata - 1, font_size: sprite.size,
                            rect: UiRect { x: glyph.x, y: baseline - sprite.height, width: sprite.width, height: sprite.height } });
                    } else if part[glyph.start..glyph.end].chars().any(font_fallback::is_visible) {
                        let p = glyph.physical((0.0, 0.0), 1.0);
                        glyphs.push((p.cache_key, p.x as f32, p.y as f32));
                        rich_glyphs.push(RichTextGlyph::from_glyph(glyph, &maps));
                    }
                }
                metrics.height += run.line_height;
                metrics.width = metrics.width.max(run.line_w);
                metrics.glyph_count += glyphs.len();
                runs.push(CachedRun { line_y: baseline, line_w: run.line_w, source_bytes: super::canvas::source_bytes(&run, bytes.start),
                    rtl: run.rtl, glyphs, edit_line: Some(edit_line(&run, &maps)), rich_glyphs, inline });
            }
        }
        metrics.line_count = runs.len();
        let mut seen = HashSet::new();
        missing.retain(|ch| seen.insert(*ch));
        let preferred_width = (!sprites.is_empty()).then_some(preferred_width);
        CachedLayout { metrics, preferred_width, runs, missing, registered_fonts: !legacy }
    }
}

#[cfg(feature = "font")]
fn paragraphs(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    LineIter::new(text).map(|(range, _)| range).chain(text.ends_with(['\r', '\n']).then_some(text.len()..text.len())).flat_map(move |range| {
        let mut start = range.start;
        text[range].split(['\u{c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2028}', '\u{2029}']).map(move |part| {
            let end = start + part.len();
            let range = start..end;
            start = end + text[end..].chars().next().map_or(0, char::len_utf8);
            range
        })
    })
}

#[cfg(feature = "font")]
fn center_baseline(height: f32, ascent: f32, descent: f32) -> f32 { (height - ascent - descent) * 0.5 + ascent }

#[cfg(feature = "font")]
fn sprite_metrics(sprites: &[SpriteMetrics], metadata: usize) -> Option<&SpriteMetrics> { sprites.get(metadata.checked_sub(1)?) }

#[cfg(feature = "font")]
fn place_sprite_words(shaped: &mut ShapeLine, offset: usize, sprites: &[SpriteMetrics], font_size: f32, line_height: f32, width: Option<f32>) -> f32 {
    let mut preferred = 0.0;
    for span in &mut shaped.spans {
        for word in &mut span.words {
            word.glyphs.retain_mut(|glyph| {
                let byte = offset + glyph.start;
                let slot = sprites.partition_point(|sprite| sprite.byte <= byte);
                let Some(sprite) = sprite_metrics(sprites, slot).filter(|sprite| byte < sprite.byte + 3) else {
                    preferred += glyph.width(font_size);
                    return true;
                };
                if byte != sprite.byte { return false; }
                preferred += sprite.advance;
                glyph.metadata = slot;
                glyph.end = glyph.start + 3;
                glyph.metrics_opt = Some(Metrics::new(1.0, line_height));
                // Give an oversized item exactly a full line for wrapping.
                // Restore its authored width in the final geometry.
                glyph.x_advance = sprite.advance.min(width.unwrap_or(f32::INFINITY));
                glyph.y_advance = 0.0;
                glyph.x_offset = 0.0;
                glyph.y_offset = 0.0;
                glyph.ascent = 0.0;
                glyph.descent = 0.0;
                glyph.font_monospace_em_width = None;
                true
            });
            if word.glyphs.iter().any(|glyph| glyph.metadata != 0) { word.blank = false; }
        }
        span.words.retain(|word| !word.glyphs.is_empty());
    }
    preferred
}

#[cfg(all(test, feature = "font"))]
#[path = "inline_tests.rs"]
mod tests;
