use super::{CachedLayout, CanvasRichTextItem, CanvasTextStyle, TextEngine, TextRun, canvas_mode, line_width};
use crate::{ParsedRichText, RichTextRun};
#[cfg(feature = "font")]
use cosmic_text::{Attrs, AttrsList, Color, LayoutGlyph, Metrics, Style, Weight, Wrap};
use me_gpu::{GlyphAtlas, GpuDevice, TextQuadInstance};
use std::{ops::Range, sync::Arc};

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub(super) struct RichRunKey {
    bytes: Range<usize>,
    color: Option<[u8; 4]>,
    size: Option<u32>,
    bold: bool,
    italic: bool,
    spacing_px: Option<u32>,
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub(super) struct RichLayoutKey {
    runs: Vec<RichRunKey>,
    paragraph_gaps: Vec<(usize, u32)>,
    #[cfg(not(feature = "font"))]
    links: Vec<Range<usize>>,
}

/// Styling for a glyph cluster from the same layout as the scalar hit geometry.
#[derive(Clone, Debug, PartialEq)]
pub struct RichTextGlyph {
    pub char_range: Range<usize>,
    pub color: Option<[u8; 4]>,
}

impl RichTextGlyph {
    #[cfg(feature = "font")]
    pub(super) fn from_glyph(glyph: &LayoutGlyph, (offset, bytes): &(usize, Vec<usize>)) -> Self {
        let index = |byte| offset + bytes.partition_point(|&boundary| boundary < byte);
        Self { char_range: index(glyph.start)..index(glyph.end), color: glyph.color_opt.map(Color::as_rgba) }
    }

    pub fn authored_color(&self, tint: [f32; 4]) -> [f32; 4] {
        self.color.map_or(tint, |rgba| {
            let [r, g, b, a] = rgba.map(|channel| f32::from(channel) / 255.0);
            [r, g, b, a * tint[3]]
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct RichShape<'a> {
    pub(super) styles: &'a [RichTextRun],
    pub(super) paragraph_gaps: &'a [(usize, f32)],
    pub(super) canvas: super::CanvasTextLayout,
    pub(super) base_size: f32,
    pub(super) min_line_height: f32,
    pub(super) explicit_visible: bool,
}

#[cfg(feature = "font")]
pub(super) fn canvas_wrap(width_limit: bool, rich: Option<RichShape<'_>>) -> Wrap {
    // cosmic-text 0.19's unwrapped path drops the leading span when its
    // direction opposes the paragraph. An unlimited wrap budget keeps it.
    if width_limit || rich.is_some_and(|rich| rich.explicit_visible) { Wrap::WordOrGlyph } else { Wrap::None }
}

impl RichShape<'_> {
    pub(super) fn key(self, _parsed: Option<&ParsedRichText>) -> RichLayoutKey {
        let runs = self.styles.iter().map(|run| RichRunKey {
            bytes: run.byte_range.clone(),
            color: run.style.color,
            size: run.style.size.map(f32::to_bits),
            bold: run.style.bold,
            italic: run.style.italic,
            spacing_px: run.style.spacing_px.map(f32::to_bits),
        }).collect();
        RichLayoutKey {
            runs,
            paragraph_gaps: self.paragraph_gaps.iter().map(|&(byte, px)| (byte, px.to_bits())).collect(),
            #[cfg(not(feature = "font"))]
            links: _parsed.into_iter().flat_map(|p| p.links()).map(|link| link.char_range.clone()).collect(),
        }
    }

    /// Overlay the visual style spans on top of a base or fallback face's attributes.
    #[cfg(feature = "font")]
    pub(crate) fn apply(self, attrs: &mut AttrsList, range: Range<usize>, offset: usize, base: &Attrs<'_>) {
        let bold = if base.weight.0 < Weight::BOLD.0 { base.clone().weight(Weight::BOLD) } else { base.clone() };
        self.apply_face(attrs, range, offset, base, &bold);
    }

    #[cfg(feature = "font")]
    pub(crate) fn apply_face<'a>(self, attrs: &mut AttrsList, range: Range<usize>, offset: usize, base: &Attrs<'a>, bold: &Attrs<'a>) {
        if range.is_empty() { return; }
        // The ASCII fast path compares explicit spans only. Give the unstyled
        // suffix a span too, so "<b>f</b>i" cannot form a single bold ligature.
        attrs.add_span(range.clone(), base);
        let start = range.start + offset;
        let end = range.end + offset;
        let first = self.styles.partition_point(|run| run.byte_range.end <= start);
        for run in self.styles[first..].iter().take_while(|run| run.byte_range.start < end) {
            let mut style = if run.style.bold { bold.clone() } else { base.clone() };
            if let Some([r, g, b, a]) = run.style.color { style = style.color(Color::rgba(r, g, b, a)); }
            if run.style.italic && base.style == Style::Normal { style = style.style(Style::Italic); }
            if let Some(px) = run.style.spacing_px {
                // cosmic-text expects em. Keep the same Canvas advance inside size spans.
                let em = px / run.style.size.unwrap_or(self.base_size);
                style = style.letter_spacing(em.min(f32::MAX));
            }
            if let Some(size) = run.style.size {
                let super::LayoutMode::Canvas { line_height_bits, .. } = canvas_mode(size, self.canvas, false, false) else { unreachable!() };
                style = style.metrics(Metrics::new(size, f32::from_bits(line_height_bits).max(self.min_line_height)));
            }
            attrs.add_span((run.byte_range.start.max(start) - offset)..(run.byte_range.end.min(end) - offset), &style);
        }
    }
}

impl TextEngine {
    /// Shape parsed text once for drawing, measurement and visible-scalar geometry.
    pub fn shape_canvas_rich_text(&mut self, parsed: &ParsedRichText, run: TextRun<'_>, style: CanvasTextStyle<'_>) -> Arc<CachedLayout> {
        self.shape_canvas_rich_text_mode(parsed, run, style, false)
    }

    pub(super) fn shape_canvas_rich_text_mode(&mut self, parsed: &ParsedRichText, run: TextRun<'_>, style: CanvasTextStyle<'_>, explicit_visible: bool) -> Arc<CachedLayout> {
        let super::LayoutMode::Canvas { line_height_bits, .. } = canvas_mode(run.font_size, style.layout, false, false) else { unreachable!() };
        let rich = RichShape { styles: parsed.shaping_styles(), paragraph_gaps: parsed.paragraph_gaps(), canvas: style.layout, base_size: run.font_size, min_line_height: f32::from_bits(line_height_bits), explicit_visible };
        // Pass Unicode line separators to the shared native line shaper when system fonts are used.
        let needs_geometry = if cfg!(feature = "font") { parsed.text().contains(['\u{2028}', '\u{2029}']) } else { !parsed.links().is_empty() };
        let inline = (!parsed.inline_sprites().is_empty() || needs_geometry).then_some(parsed);
        self.shape_canvas_impl(parsed.text(), run.font_size, run.font, style, Some(line_width(run)), false, Some(rich), inline)
    }

    /// Draw an existing rich shape with the same rect/alignment as its geometry.
    /// The callback can apply link state colors to a glyph cluster's authored color.
    #[allow(clippy::too_many_arguments)]
    pub fn emit_shaped_canvas_rich_text(&mut self, gpu: &GpuDevice, atlas: &mut GlyphAtlas, run: TextRun<'_>, style: CanvasTextStyle<'_>,
        layout: &CachedLayout, out_quads: &mut Vec<TextQuadInstance>, mut paint: impl FnMut(&RichTextGlyph, [f32; 4]) -> [f32; 4],
    ) {
        let rect = run.rect;
        if ![rect.x, rect.y, rect.width, rect.height].into_iter().all(f32::is_finite) || rect.width < 1.0 || rect.height < 1.0 { return; }
        self.emit_layout(gpu, atlas, run, Some(style.layout), layout, out_quads, |glyph| {
            glyph.map_or(run.color, |glyph| paint(glyph, glyph.authored_color(run.color)))
        });
    }

    /// Emit glyphs and positioned inline items in paint order. The caller owns
    /// sprite lookup, sampling, and clipping, using the same Canvas run.
    #[allow(clippy::too_many_arguments)]
    pub fn emit_shaped_canvas_rich_items<'a>(&mut self, gpu: &GpuDevice, atlas: &mut GlyphAtlas, parsed: &'a ParsedRichText, run: TextRun<'_>,
        style: CanvasTextStyle<'_>, layout: &CachedLayout, emit: impl FnMut(CanvasRichTextItem<'a>), mut paint: impl FnMut(&RichTextGlyph, [f32; 4]) -> [f32; 4],
    ) {
        let rect = run.rect;
        if ![rect.x, rect.y, rect.width, rect.height].into_iter().all(f32::is_finite) || rect.width < 1.0 || rect.height < 1.0 { return; }
        self.emit_layout_items(gpu, atlas, run, Some(style.layout), layout, Some(parsed), 1.0, emit, |glyph| {
            glyph.map_or(run.color, |glyph| paint(glyph, glyph.authored_color(run.color)))
        });
    }

    /// Paint the explicit overflow snapshot in layout units using the target's glyph raster density.
    #[allow(clippy::too_many_arguments)]
    pub fn emit_canvas_visible_items<'a>(&mut self, gpu: &GpuDevice, atlas: &mut GlyphAtlas, parsed: &'a ParsedRichText, run: TextRun<'_>,
        style: CanvasTextStyle<'_>, visible: &super::CanvasVisibleText, raster_scale: f32, emit: impl FnMut(CanvasRichTextItem<'a>), mut paint: impl FnMut(&RichTextGlyph, [f32; 4]) -> [f32; 4],
    ) {
        let run = TextRun { rect: visible.text_rect(), ..run };
        if !crate::focus_nav::is_focus_rect(run.rect) { return; }
        self.emit_layout_items(gpu, atlas, run, Some(style.layout), visible.layout(), Some(parsed), raster_scale, emit, |glyph| {
            glyph.map_or(run.color, |glyph| paint(glyph, glyph.authored_color(run.color)))
        });
    }
}

#[cfg(all(test, feature = "font"))]
mod tests {
    use super::*;
    use crate::{CanvasFontCatalog, CanvasTextLayout, FontKind, TextAlign, TextAlignV, UiRect, parse_rich_text};
    use crate::canvas_font::CanvasFontRegistry;

    #[test]
    fn canvas_text_links_glyph_styles_share_scalar_indices_on_both_font_paths() {
        let parsed = parse_rich_text("A<link=tag><color=#2468AC80><size=28>B\n\nC</size></color></link>D");
        let run = TextRun { text: parsed.text(), font_size: 14.0, font: FontKind::Sans, color: [1.0, 1.0, 1.0, 0.5],
            rect: UiRect { x: 0.0, y: 0.0, width: 200.0, height: 120.0 }, clip: [0.0, 0.0, 200.0, 120.0], align: TextAlign::Left, ellipsis: false };
        let canvas = CanvasTextLayout { line_height_scale: 1.25, vertical: TextAlignV::Top, wrap: false, pixel_perfect: false };
        let mut engine = TextEngine::new();
        for registered in [false, true] {
            if registered {
                engine.canvas_registry = CanvasFontRegistry::new(CanvasFontCatalog { faces: Vec::new(), project_stack: Vec::new(), allow_system_fallback: false }, engine.editor_font_system.db());
                engine.layout_cache.clear();
            }
            let shape = engine.shape_canvas_rich_text(&parsed, run, canvas.into());
            let spans = shape.canvas_geometry(run, canvas);
            let segments = crate::link_hit_segments(&parsed, &spans, 1.0);
            assert_eq!(segments.iter().map(|segment| segment.line_index).collect::<Vec<_>>(), [0, 2]);
            for (line, expected) in [(0, 1..2), (2, 4..5)] {
                let glyph = shape.runs[line].rich_glyphs.iter().find(|glyph| glyph.color.is_some()).unwrap();
                assert_eq!(glyph.char_range, expected);
                assert_eq!(glyph.color, Some([0x24, 0x68, 0xAC, 0x80]));
                assert_eq!(glyph.authored_color(run.color)[3], 64.0 / 255.0);
                assert!(spans.lines()[line].height >= 28.0);
            }
        }
    }
}
