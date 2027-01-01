//! Lightweight no-op text shaping stubs compiled when feature `font` is disabled.

use crate::canvas_font::{CanvasFontCatalog, CanvasFontFaceKey, CanvasFontQuery, MissingGlyphDiagnostic};
use crate::text_edit::TextEditLayout;
use crate::{CharSpan, LinkHitSegment, ParsedRichText, RichTextStyle, UiRect};
use me_gpu::{GlyphAtlas, GpuDevice, TextQuadInstance};
use std::ops::Range;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum FontKind {
    #[default]
    Sans,
    SansSemibold,
    SansItalic,
    Mono,
    Icon,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum TextAlign {
    #[default]
    Auto,
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum TextAlignV {
    Top,
    #[default]
    Middle,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasTextLayout {
    pub line_height_scale: f32,
    pub vertical: TextAlignV,
    pub wrap: bool,
    pub pixel_perfect: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ShapedTextMetrics {
    pub width: f32,
    pub height: f32,
    pub glyph_count: usize,
    pub line_count: usize,
    pub line_height: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct SdfGlyphQuad {
    pub bounds: [f32; 4],
    pub uv_rect: [f32; 4],
    pub uv_clamp: [f32; 4],
    pub color: [f32; 4],
    pub clip_rect: [f32; 4],
    pub px_range: f32,
    pub font_size: f32,
    pub em_scale: f32,
    pub is_sdf: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct TextRun<'a> {
    pub text: &'a str,
    pub font_size: f32,
    pub font: FontKind,
    pub color: [f32; 4],
    pub rect: UiRect,
    pub clip: [f32; 4],
    pub align: TextAlign,
    pub ellipsis: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct CanvasTextStyle<'a> {
    pub layout: CanvasTextLayout,
    pub fonts: CanvasFontQuery<'a>,
}

impl From<CanvasTextLayout> for CanvasTextStyle<'_> {
    fn from(layout: CanvasTextLayout) -> Self {
        Self { layout, fonts: CanvasFontQuery::default() }
    }
}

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

#[derive(Clone, Debug, PartialEq)]
pub struct RichTextGlyph {
    pub char_range: Range<usize>,
    pub color: Option<[u8; 4]>,
}

impl RichTextGlyph {
    pub fn authored_color(&self, tint: [f32; 4]) -> [f32; 4] {
        self.color.map_or(tint, |rgba| {
            let [r, g, b, a] = rgba.map(|channel| f32::from(channel) / 255.0);
            [r, g, b, a * tint[3]]
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum CanvasVisibleOverflow {
    Clip,
    Ellipsis,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CanvasVisibleAtomKind {
    Text,
    InlineSprite(usize),
}

#[derive(Clone, Debug)]
pub struct CanvasVisibleAtom {
    pub source_bytes: Range<usize>,
    pub source_scalars: Range<usize>,
    pub kind: CanvasVisibleAtomKind,
    pub link_span: Option<u32>,
    pub rect: UiRect,
}

#[derive(Clone, Debug)]
pub struct CanvasVisibleLine {
    pub source_bytes: Range<usize>,
    pub rect: UiRect,
    pub baseline: f32,
    pub rtl: bool,
    pub atoms: Vec<CanvasVisibleAtom>,
    pub marker: Option<UiRect>,
}

#[derive(Clone, Debug, Default)]
pub struct CachedLayout {
    metrics: ShapedTextMetrics,
}

impl CachedLayout {
    pub fn metrics(&self) -> ShapedTextMetrics { self.metrics }
    pub fn missing_codepoints(&self) -> &[char] { &[] }
    pub fn lines(&self) -> impl ExactSizeIterator<Item = (Range<usize>, f32, f32)> + '_ {
        std::iter::empty()
    }
    pub fn visit_canvas_lines(
        &self,
        _run: TextRun<'_>,
        _canvas: CanvasTextLayout,
        _visit: impl FnMut(usize, UiRect, f32, &[CharSpan]),
    ) {}
    pub fn canvas_geometry(&self, _run: TextRun<'_>, _canvas: CanvasTextLayout) -> TextEditLayout {
        TextEditLayout::default()
    }
    pub fn preferred_size(&self) -> [f32; 2] { [0.0, 0.0] }
    pub fn canvas_inline_sprites<'a>(
        &self,
        _parsed: &'a ParsedRichText,
        _run: TextRun<'_>,
        _canvas: CanvasTextLayout,
    ) -> Vec<CanvasInlineSprite<'a>> {
        Vec::new()
    }
}

#[derive(Clone, Debug)]
pub struct CanvasVisibleText {
    layout: Arc<CachedLayout>,
    rect: UiRect,
}

impl CanvasVisibleText {
    pub fn layout(&self) -> &CachedLayout { &self.layout }
    pub fn shared_layout(&self) -> Arc<CachedLayout> { self.layout.clone() }
    pub fn text_rect(&self) -> UiRect { self.rect }
    pub fn lines(&self) -> &[CanvasVisibleLine] { &[] }
    pub fn intrinsic_size(&self) -> [f32; 2] { [0.0, 0.0] }
    pub fn link_segments(&self, _underline_thickness: f32) -> Vec<LinkHitSegment> { Vec::new() }
}

/// No-op text engine used when the `font` feature is disabled.
#[derive(Default)]
pub struct TextEngine;

impl TextEngine {
    pub fn new() -> Self { Self }
    pub fn measure(&mut self, _text: &str, _font_size: f32, _max_width: f32) -> ShapedTextMetrics {
        ShapedTextMetrics::default()
    }
    pub fn measure_with(&mut self, _text: &str, _font_size: f32, _font: FontKind, _max_width: f32) -> ShapedTextMetrics {
        ShapedTextMetrics::default()
    }
    pub fn measure_canvas_text(
        &mut self,
        _text: &str,
        _font_size: f32,
        _layout: CanvasTextLayout,
        _max_width: Option<f32>,
    ) -> ShapedTextMetrics {
        ShapedTextMetrics::default()
    }
    pub fn emit_text_quads(
        &mut self,
        _gpu: &GpuDevice,
        _atlas: &mut GlyphAtlas,
        _text: &str,
        _font_size: f32,
        _font: FontKind,
        _color: [f32; 4],
        _rect: UiRect,
        _clip: [f32; 4],
        _align: TextAlign,
        _ellipsis: bool,
        _out_quads: &mut Vec<TextQuadInstance>,
    ) {}
    pub fn emit_text(&mut self, _gpu: &GpuDevice, _atlas: &mut GlyphAtlas, _run: TextRun<'_>, _out_quads: &mut Vec<TextQuadInstance>) {}
    pub fn emit_canvas_text(&mut self, _gpu: &GpuDevice, _atlas: &mut GlyphAtlas, _run: TextRun<'_>, _layout: CanvasTextLayout, _out_quads: &mut Vec<TextQuadInstance>) {}
    pub fn emit_canvas_edit_text(&mut self, _gpu: &GpuDevice, _atlas: &mut GlyphAtlas, _run: TextRun<'_>, _layout: CanvasTextLayout, _out_quads: &mut Vec<TextQuadInstance>) {}
    pub fn layout_canvas_edit_text(&mut self, _run: TextRun<'_>, _canvas: CanvasTextLayout) -> TextEditLayout {
        TextEditLayout::default()
    }
    pub fn supports_password_bullet(&mut self, _font: FontKind) -> bool { false }
    pub fn measure_single_line(&mut self, _text: &str, _font_size: f32, _font: FontKind) -> f32 { 0.0 }
    pub fn emit_single_line_tail(
        &mut self,
        _gpu: &GpuDevice,
        _atlas: &mut GlyphAtlas,
        _run: TextRun<'_>,
        _out_quads: &mut Vec<TextQuadInstance>,
    ) -> f32 { 0.0 }
    pub fn fit_canvas_font_size(
        &mut self,
        _parsed: Option<&ParsedRichText>,
        run: TextRun<'_>,
        _style: CanvasTextStyle<'_>,
        bounds: [f32; 2],
        scale: f32,
        _explicit_visible: bool,
    ) -> f32 {
        let [min, max] = bounds;
        if !min.is_finite() || min <= 0.0 { return 1.0; }
        if !max.is_finite() || max <= min || !scale.is_finite() || scale <= 0.0 { return min; }
        (run.font_size / scale).clamp(min, max)
    }
    pub fn init_canvas_font_catalog(&mut self, _catalog: CanvasFontCatalog) -> bool { false }
    pub fn set_canvas_font_catalog(&mut self, _catalog: CanvasFontCatalog, _gpu: &GpuDevice, _atlas: &mut GlyphAtlas) -> bool { false }
    pub fn canvas_project_faces_by_line(&self, _layout: &CachedLayout) -> Vec<Vec<CanvasFontFaceKey>> { Vec::new() }
    pub fn canvas_project_stack(&mut self, _fonts: CanvasFontQuery<'_>) -> Arc<[CanvasFontFaceKey]> { Arc::from([]) }
    pub fn canvas_layout_counts(&self) -> [u64; 2] { [0, 0] }
    pub fn canvas_font_epoch(&self) -> u64 { 0 }
    pub fn take_canvas_missing_glyph_diagnostics(&mut self) -> Vec<MissingGlyphDiagnostic> { Vec::new() }
    pub fn shape_canvas_text(
        &mut self,
        _text: &str,
        _font_size: f32,
        _font: FontKind,
        _style: CanvasTextStyle<'_>,
        _max_width: Option<f32>,
        _edit: bool,
    ) -> Arc<CachedLayout> {
        Arc::new(CachedLayout::default())
    }
    pub fn emit_canvas_text_with_fonts(
        &mut self,
        _gpu: &GpuDevice,
        _atlas: &mut GlyphAtlas,
        _run: TextRun<'_>,
        _style: CanvasTextStyle<'_>,
        _edit: bool,
        _out_quads: &mut Vec<TextQuadInstance>,
    ) {}
    pub fn set_scene_canvas_atlas(&mut self, _atlas: Option<&GlyphAtlas>) {}
    pub fn is_scene_canvas_atlas(&self, _atlas: &GlyphAtlas) -> bool { false }
    pub fn emit_scene_canvas_text(
        &mut self,
        _gpu: &GpuDevice,
        _atlas: &mut GlyphAtlas,
        _run: TextRun<'_>,
        _style: CanvasTextStyle<'_>,
        _edit: bool,
        _raster_scale: f32,
        _out_quads: &mut Vec<TextQuadInstance>,
    ) {}
    pub fn layout_canvas_edit_text_with_fonts(&mut self, _run: TextRun<'_>, _style: CanvasTextStyle<'_>) -> TextEditLayout {
        TextEditLayout::default()
    }
    pub fn supports_canvas_password_bullet(&mut self, _font: FontKind, _fonts: CanvasFontQuery<'_>) -> bool { false }
    pub fn shape_canvas_visible_text(
        &mut self,
        _parsed: Option<&ParsedRichText>,
        run: TextRun<'_>,
        _style: CanvasTextStyle<'_>,
        _overflow: CanvasVisibleOverflow,
    ) -> CanvasVisibleText {
        CanvasVisibleText { layout: Arc::new(CachedLayout::default()), rect: run.rect }
    }
    pub fn shape_canvas_rich_text(&mut self, _parsed: &ParsedRichText, _run: TextRun<'_>, _style: CanvasTextStyle<'_>) -> Arc<CachedLayout> {
        Arc::new(CachedLayout::default())
    }
    pub fn emit_shaped_canvas_rich_text(
        &mut self,
        _gpu: &GpuDevice,
        _atlas: &mut GlyphAtlas,
        _run: TextRun<'_>,
        _style: CanvasTextStyle<'_>,
        _layout: &CachedLayout,
        _out_quads: &mut Vec<TextQuadInstance>,
        _paint: impl FnMut(&RichTextGlyph, [f32; 4]) -> [f32; 4],
    ) {}
    pub fn emit_shaped_canvas_rich_items<'a>(
        &mut self,
        _gpu: &GpuDevice,
        _atlas: &mut GlyphAtlas,
        _parsed: &'a ParsedRichText,
        _run: TextRun<'_>,
        _style: CanvasTextStyle<'_>,
        _layout: &CachedLayout,
        _emit: impl FnMut(CanvasRichTextItem<'a>),
        _paint: impl FnMut(&RichTextGlyph, [f32; 4]) -> [f32; 4],
    ) {}
    pub fn emit_canvas_visible_items<'a>(
        &mut self,
        _gpu: &GpuDevice,
        _atlas: &mut GlyphAtlas,
        _parsed: &'a ParsedRichText,
        _run: TextRun<'_>,
        _style: CanvasTextStyle<'_>,
        _visible: &CanvasVisibleText,
        _raster_scale: f32,
        _emit: impl FnMut(CanvasRichTextItem<'a>),
        _paint: impl FnMut(&RichTextGlyph, [f32; 4]) -> [f32; 4],
    ) {}
    pub fn set_canvas_font_sdf_config(&mut self, _key: CanvasFontFaceKey, _glyph_size: u32, _spread: u32) {}
    pub fn layout_canvas_sdf_glyphs(
        &mut self,
        _gpu: &GpuDevice,
        _atlas: &mut GlyphAtlas,
        _run: TextRun<'_>,
        _style: CanvasTextStyle<'_>,
        _edit: bool,
        _out: &mut Vec<SdfGlyphQuad>,
    ) {}
    #[allow(clippy::too_many_arguments)]
    pub fn emit_shaped_canvas_sdf_glyphs(
        &mut self,
        _gpu: &GpuDevice,
        _atlas: &mut GlyphAtlas,
        _run: TextRun<'_>,
        _canvas: CanvasTextLayout,
        _layout: &CachedLayout,
        _raster_scale: f32,
        _out: &mut Vec<SdfGlyphQuad>,
        _paint: impl FnMut(&RichTextGlyph, [f32; 4]) -> [f32; 4],
    ) {}
}
