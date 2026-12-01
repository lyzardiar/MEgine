//! Multi-script CJK/Latin/Emoji text shaping + glyph rasterization via `cosmic-text`,
//! with layout-run caching so steady-state editor frames do ZERO re-shaping (<0.05ms/frame).
//!
//! Font roles (`FontKind`): UI sans (Segoe UI on Windows, CJK via system fallback), semibold
//! sans for headers, italic sans for secondary labels, monospace for data, and Lucide icons (ISC).

use crate::text_edit::{CharSpan, TextEditLayout, TextEditLine};
use crate::tree::UiRect;
use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Style, SwashCache, Weight, Wrap};
use me_gpu::{GlyphAtlas, GlyphRegion, GpuDevice, TextQuadInstance};
use std::collections::HashMap;
use std::sync::Arc;

const MAX_LAYOUT_CACHE_ENTRIES: usize = 4096;

/// Embedded Lucide icon font (ISC license, see `assets/fonts/LUCIDE-LICENSE.txt`).
static LUCIDE_TTF: &[u8] = include_bytes!("../assets/fonts/lucide.ttf");
const ICON_FAMILY: &str = "lucide";

/// Which font role a text run uses.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum FontKind {
    #[default]
    Sans,
    SansSemibold,
    SansItalic,
    Mono,
    Icon,
}

/// Horizontal text alignment inside the widget rect.
/// `Auto` keeps the legacy behaviour (labels left with a 6px inset, buttons centered).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum TextAlign {
    #[default]
    Auto,
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TextAlignV {
    Top,
    #[default]
    Middle,
    Bottom,
}

#[derive(Clone, Copy, Debug)]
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

/// Parameters for [`TextEngine::emit_text`].
#[derive(Clone, Copy, Debug)]
pub struct TextRun<'a> {
    pub text: &'a str,
    pub font_size: f32,
    pub font: FontKind,
    pub color: [f32; 4],
    pub rect: UiRect,
    pub clip: [f32; 4],
    pub align: TextAlign,
    /// Single line, truncated with `…` when wider than the rect.
    pub ellipsis: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
struct GlyphCacheKey {
    cache_key: cosmic_text::CacheKey,
}

#[derive(Clone, Copy, Debug)]
struct CachedGlyph {
    region: GlyphRegion,
    left: i32,
    top: i32,
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
struct LayoutKey {
    text: String,
    font_size_q: u32,
    max_width_q: u32,
    max_height_q: u32,
    font: FontKind,
    mode: LayoutMode,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
enum LayoutMode {
    Widget,
    Ellipsis,
    Canvas { line_height_bits: u32, wrap: bool, edit: bool },
}

#[derive(Debug)]
struct CachedRun {
    line_y: f32,
    line_w: f32,
    glyphs: Vec<(cosmic_text::CacheKey, f32, f32)>,
    edit_line: Option<TextEditLine>,
}

#[derive(Debug)]
struct CachedLayout {
    metrics: ShapedTextMetrics,
    runs: Vec<CachedRun>,
}

pub struct TextEngine {
    font_system: FontSystem,
    swash_cache: SwashCache,
    glyph_cache: HashMap<GlyphCacheKey, CachedGlyph>,
    layout_cache: HashMap<LayoutKey, Arc<CachedLayout>>,
}

impl Default for TextEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn attrs_for(font: FontKind) -> Attrs<'static> {
    match font {
        FontKind::Sans => Attrs::new().family(Family::SansSerif),
        FontKind::SansSemibold => Attrs::new().family(Family::SansSerif).weight(Weight::SEMIBOLD),
        FontKind::SansItalic => Attrs::new().family(Family::SansSerif).style(Style::Italic),
        FontKind::Mono => Attrs::new().family(Family::Monospace),
        FontKind::Icon => Attrs::new().family(Family::Name(ICON_FAMILY)),
    }
}

impl TextEngine {
    pub fn new() -> Self {
        let mut font_system = FontSystem::new();
        {
            let db = font_system.db_mut();
            db.load_font_data(LUCIDE_TTF.to_vec());
            let has = |db: &cosmic_text::fontdb::Database, fam: &str| {
                db.faces().any(|f| f.families.iter().any(|(n, _)| n == fam))
            };
            for fam in ["Segoe UI", "Inter", "Noto Sans", "DejaVu Sans"] {
                if has(db, fam) {
                    db.set_sans_serif_family(fam);
                    break;
                }
            }
            for fam in ["Cascadia Mono", "Consolas", "JetBrains Mono", "DejaVu Sans Mono"] {
                if has(db, fam) {
                    db.set_monospace_family(fam);
                    break;
                }
            }
        }
        Self {
            font_system,
            swash_cache: SwashCache::new(),
            glyph_cache: HashMap::new(),
            layout_cache: HashMap::new(),
        }
    }

    pub fn measure(&mut self, text: &str, font_size: f32, max_width: f32) -> ShapedTextMetrics {
        self.measure_with(text, font_size, FontKind::Sans, max_width)
    }

    pub fn measure_with(&mut self, text: &str, font_size: f32, font: FontKind, max_width: f32) -> ShapedTextMetrics {
        let line_height = (font_size * 1.35).max(font_size + 2.0);
        let mut buffer = Buffer::new(&mut self.font_system, Metrics::new(font_size, line_height));
        buffer.set_size(Some(max_width.max(16.0)), None);
        buffer.set_text(text, &attrs_for(font), Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.font_system, false);

        let mut max_w = 0.0f32;
        let mut lines = 0usize;
        let mut glyph_count = 0usize;
        for run in buffer.layout_runs() {
            max_w = max_w.max(run.line_w);
            lines += 1;
            glyph_count += run.glyphs.len();
        }
        ShapedTextMetrics {
            width: max_w,
            height: (lines.max(1) as f32) * line_height,
            glyph_count,
            line_count: lines,
            line_height,
        }
    }

    /// Measure plain Canvas text in logical units. A width only constrains text when wrapping is enabled.
    /// Empty text has zero size and zero lines.
    pub fn measure_canvas_text(&mut self, text: &str, font_size: f32, layout: CanvasTextLayout, max_width: Option<f32>) -> ShapedTextMetrics {
        if text.is_empty() || !font_size.is_finite() || font_size <= 0.0 {
            return ShapedTextMetrics::default();
        }
        self.shape_canvas_cached(text, font_size, FontKind::Sans, layout, max_width, false).metrics
    }

    fn fetch_or_upload(
        &mut self,
        gpu: &GpuDevice,
        atlas: &mut GlyphAtlas,
        cache_key: cosmic_text::CacheKey,
    ) -> Option<CachedGlyph> {
        let key = GlyphCacheKey { cache_key };
        if let Some(&cached) = self.glyph_cache.get(&key) {
            return Some(cached);
        }
        let img = self
            .swash_cache
            .get_image(&mut self.font_system, cache_key)
            .as_ref()?;
        let w = img.placement.width;
        let h = img.placement.height;
        if w == 0 || h == 0 {
            return None;
        }
        let rgba = match img.content {
            cosmic_text::SwashContent::Mask => {
                let mut out = Vec::with_capacity((w * h * 4) as usize);
                for &a in &img.data {
                    out.extend_from_slice(&[255, 255, 255, a]);
                }
                out
            }
            cosmic_text::SwashContent::Color => img.data.clone(),
            cosmic_text::SwashContent::SubpixelMask => {
                let mut out = Vec::with_capacity((w * h * 4) as usize);
                for rgb in img.data.as_chunks::<3>().0 {
                    let a = ((rgb[0] as u16 + rgb[1] as u16 + rgb[2] as u16) / 3) as u8;
                    out.extend_from_slice(&[255, 255, 255, a]);
                }
                out
            }
        };
        let region = atlas.allocate_and_upload(gpu, w, h, &rgba)?;
        let cached = CachedGlyph {
            region,
            left: img.placement.left,
            top: img.placement.top,
        };
        self.glyph_cache.insert(key, cached);
        Some(cached)
    }

    fn shape_raw(&mut self, text: &str, font_size: f32, font: FontKind, max_w: f32, max_h: f32, mode: LayoutMode) -> CachedLayout {
        let line_height = match mode {
            LayoutMode::Canvas { line_height_bits, .. } => f32::from_bits(line_height_bits),
            _ => (font_size * 1.35).max(font_size + 2.0),
        };
        let mut buffer = Buffer::new(&mut self.font_system, Metrics::new(font_size, line_height));
        match mode {
            LayoutMode::Ellipsis => {
                buffer.set_wrap(Wrap::None);
                buffer.set_size(None, Some(line_height * 1.5));
            }
            LayoutMode::Widget => buffer.set_size(Some(max_w.max(16.0)), Some(max_h.max(line_height))),
            LayoutMode::Canvas { wrap, .. } => {
                buffer.set_wrap(if wrap { Wrap::WordOrGlyph } else { Wrap::None });
                buffer.set_size(wrap.then_some(max_w), None);
            }
        }
        buffer.set_text(text, &attrs_for(font), Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.font_system, false);

        let edit_maps = matches!(mode, LayoutMode::Canvas { edit: true, .. }).then(|| {
            let mut offset = 0;
            buffer.lines.iter().map(|line| {
                let text = line.text();
                let bytes: Vec<_> = text.char_indices().map(|(i, _)| i).chain([text.len()]).collect();
                let start = offset;
                offset += bytes.len() - 1 + line.ending().as_str().len();
                (start, bytes)
            }).collect::<Vec<_>>()
        });
        let mut runs = Vec::new();
        let mut metrics = ShapedTextMetrics { line_height, ..Default::default() };
        for run in buffer.layout_runs() {
            metrics.width = metrics.width.max(run.line_w);
            metrics.glyph_count += run.glyphs.len();
            let mut glyphs = Vec::with_capacity(run.glyphs.len());
            for g in run.glyphs {
                let phys = g.physical((0.0, 0.0), 1.0);
                glyphs.push((phys.cache_key, phys.x as f32, phys.y as f32));
            }
            runs.push(CachedRun {
                line_y: run.line_y,
                line_w: run.line_w,
                glyphs,
                edit_line: edit_maps.as_ref().map(|maps| edit_line(&run, &maps[run.line_i])),
            });
            if mode == LayoutMode::Ellipsis {
                break;
            }
        }
        metrics.line_count = runs.len();
        metrics.height = metrics.line_count as f32 * line_height;
        CachedLayout { metrics, runs }
    }

    fn shape_cached(
        &mut self,
        text: &str,
        font_size: f32,
        font: FontKind,
        max_w: f32,
        max_h: f32,
        mode: LayoutMode,
    ) -> Arc<CachedLayout> {
        let canvas = matches!(mode, LayoutMode::Canvas { .. });
        let key = LayoutKey {
            text: text.to_owned(),
            font_size_q: if canvas { font_size.to_bits() } else { (font_size * 10.0).round() as u32 },
            max_width_q: if canvas { max_w.to_bits() } else { max_w.round() as u32 },
            max_height_q: if mode == LayoutMode::Widget { max_h.round() as u32 } else { 0 },
            font,
            mode,
        };
        if let Some(hit) = self.layout_cache.get(&key) {
            return hit.clone();
        }
        if self.layout_cache.len() >= MAX_LAYOUT_CACHE_ENTRIES {
            self.layout_cache.clear();
        }

        let mut layout = self.shape_raw(text, font_size, font, max_w, max_h, mode);
        if mode == LayoutMode::Ellipsis && layout.runs.first().is_some_and(|r| r.line_w > max_w) {
            // Binary-search the longest prefix that fits together with a trailing ellipsis.
            let chars: Vec<char> = text.chars().collect();
            let (mut lo, mut hi) = (0usize, chars.len());
            let mut best = self.shape_raw("…", font_size, font, max_w, max_h, mode);
            while lo < hi {
                let mid = (lo + hi).div_ceil(2);
                let candidate: String = chars[..mid].iter().collect::<String>().trim_end().to_owned() + "…";
                let l = self.shape_raw(&candidate, font_size, font, max_w, max_h, mode);
                if l.runs.first().is_none_or(|r| r.line_w <= max_w) {
                    best = l;
                    lo = mid;
                } else {
                    hi = mid - 1;
                }
            }
            layout = best;
        }
        let layout = Arc::new(layout);
        self.layout_cache.insert(key, layout.clone());
        layout
    }

    fn shape_canvas_cached(&mut self, text: &str, font_size: f32, font: FontKind, canvas: CanvasTextLayout, max_width: Option<f32>, edit: bool) -> Arc<CachedLayout> {
        let max_width = max_width.filter(|_| canvas.wrap).map(|width| width.max(1.0)).filter(|width| width.is_finite());
        let mode = canvas_mode(font_size, canvas, max_width.is_some(), edit);
        self.shape_cached(text, font_size, font, max_width.unwrap_or_default(), 0.0, mode)
    }

    /// Legacy entry point (sans font, `center_in_rect` → Center, otherwise Auto-left with 6px inset).
    #[allow(clippy::too_many_arguments)]
    pub fn emit_text_quads(
        &mut self,
        gpu: &GpuDevice,
        atlas: &mut GlyphAtlas,
        text: &str,
        font_size: f32,
        rect: UiRect,
        color: [f32; 4],
        clip: [f32; 4],
        center_in_rect: bool,
        out_quads: &mut Vec<TextQuadInstance>,
    ) {
        self.emit_text(
            gpu,
            atlas,
            TextRun {
                text,
                font_size,
                font: FontKind::Sans,
                color,
                rect,
                clip,
                align: if center_in_rect { TextAlign::Center } else { TextAlign::Auto },
                ellipsis: false,
            },
            out_quads,
        );
    }

    /// Shape text (O(1) cached after first frame), upload missing glyphs, and emit `TextQuadInstance`s.
    pub fn emit_text(&mut self, gpu: &GpuDevice, atlas: &mut GlyphAtlas, run: TextRun<'_>, out_quads: &mut Vec<TextQuadInstance>) {
        self.emit_run(gpu, atlas, run, None, false, out_quads);
    }

    pub fn emit_canvas_text(&mut self, gpu: &GpuDevice, atlas: &mut GlyphAtlas, run: TextRun<'_>, layout: CanvasTextLayout, out_quads: &mut Vec<TextQuadInstance>) {
        self.emit_run(gpu, atlas, run, Some(layout), false, out_quads);
    }

    /// Shape editable text via the same cache used by the caret and hit-test geometry.
    /// Pass an already-masked display string for password values.
    pub fn emit_canvas_edit_text(&mut self, gpu: &GpuDevice, atlas: &mut GlyphAtlas, run: TextRun<'_>, layout: CanvasTextLayout, out_quads: &mut Vec<TextQuadInstance>) {
        self.emit_run(gpu, atlas, run, Some(layout), true, out_quads);
    }

    /// Metrics share the draw call's text, origin, wrapping and alignment. Empty
    /// text still has one line so an empty focused field can position its caret.
    pub fn layout_canvas_edit_text(&mut self, run: TextRun<'_>, canvas: CanvasTextLayout) -> TextEditLayout {
        if ![run.rect.x, run.rect.y, run.rect.width, run.rect.height, run.font_size].into_iter().all(f32::is_finite)
            || run.rect.width < 1.0 || run.rect.height < 1.0 || run.font_size <= 0.0 {
            return TextEditLayout::default();
        }
        let layout = self.shape_canvas_cached(run.text, run.font_size, run.font, canvas, Some(line_width(run)), true);
        let y = block_y(run, &layout, Some(canvas));
        let lines = layout.runs.iter().filter_map(|line| {
            let x = line_x(run, line.line_w, true);
            let mut edit = line.edit_line.clone()?;
            edit.x += x;
            edit.top += y;
            edit.baseline += y;
            for span in &mut edit.spans {
                span.leading += x;
                span.trailing += x;
            }
            Some(edit)
        }).collect();
        TextEditLayout { lines }
    }

    pub fn supports_password_bullet(&mut self, font: FontKind) -> bool {
        let mode = LayoutMode::Canvas { line_height_bits: 16.0_f32.to_bits(), wrap: false, edit: false };
        self.shape_cached("•", 16.0, font, 64.0, 32.0, mode).runs.iter()
            .any(|line| line.glyphs.iter().any(|(key, _, _)| key.glyph_id != 0))
    }

    fn emit_run(&mut self, gpu: &GpuDevice, atlas: &mut GlyphAtlas, run: TextRun<'_>, canvas: Option<CanvasTextLayout>, edit: bool, out_quads: &mut Vec<TextQuadInstance>) {
        let rect = run.rect;
        let min_size = if canvas.is_some() { 1.0 } else { 4.0 };
        if run.text.is_empty() || rect.width < min_size || rect.height < min_size || !run.font_size.is_finite() || run.font_size <= 0.0 {
            return;
        }
        let width = line_width(run);
        let layout = match canvas {
            Some(canvas) => self.shape_canvas_cached(run.text, run.font_size, run.font, canvas, Some(width), edit),
            None => {
                let mode = if run.ellipsis { LayoutMode::Ellipsis } else { LayoutMode::Widget };
                self.shape_cached(run.text, run.font_size, run.font, width, rect.height, mode)
            }
        };
        let base_y = block_y(run, &layout, canvas);

        let snap = canvas.is_none_or(|layout| layout.pixel_perfect);
        for line in &layout.runs {
            let base_x = line_x(run, line.line_w, canvas.is_some());
            for &(cache_key, gx, gy) in &line.glyphs {
                if let Some(cached) = self.fetch_or_upload(gpu, atlas, cache_key) {
                    let x = base_x + gx + cached.left as f32;
                    let y = base_y + line.line_y + gy - cached.top as f32;
                    out_quads.push(TextQuadInstance {
                        bounds: [if snap { x.round() } else { x }, if snap { y.round() } else { y }, cached.region.width as f32, cached.region.height as f32],
                        uv_rect: [
                            cached.region.uv_min[0],
                            cached.region.uv_min[1],
                            cached.region.uv_max[0],
                            cached.region.uv_max[1],
                        ],
                        color: run.color,
                        clip_rect: run.clip,
                    });
                }
            }
        }
    }
}

fn canvas_mode(font_size: f32, canvas: CanvasTextLayout, wrap: bool, edit: bool) -> LayoutMode {
    let line_height = if edit {
        (font_size * canvas.line_height_scale.max(0.01)).max(1.0)
    } else {
        (font_size * canvas.line_height_scale.max(0.5)).max(font_size + 2.0)
    };
    LayoutMode::Canvas { line_height_bits: line_height.to_bits(), wrap, edit }
}

fn line_width(run: TextRun<'_>) -> f32 {
    if run.align == TextAlign::Auto { (run.rect.width - 4.0).max(16.0) } else { run.rect.width }
}

fn line_x(run: TextRun<'_>, width: f32, canvas: bool) -> f32 {
    let free = run.rect.width - width;
    let free = if canvas { free } else { free.max(0.0) };
    match run.align {
        TextAlign::Auto => run.rect.x + 6.0,
        TextAlign::Left => run.rect.x,
        TextAlign::Center => run.rect.x + free * 0.5,
        TextAlign::Right => run.rect.x + free,
    }
}

fn block_y(run: TextRun<'_>, layout: &CachedLayout, canvas: Option<CanvasTextLayout>) -> f32 {
    let total_h = layout.metrics.height.max(layout.metrics.line_height);
    run.rect.y + match canvas.map(|layout| layout.vertical) {
        Some(TextAlignV::Top) => 0.0,
        Some(TextAlignV::Middle) => (run.rect.height - total_h) * 0.5,
        Some(TextAlignV::Bottom) => run.rect.height - total_h,
        None if run.align == TextAlign::Auto => ((run.rect.height - total_h) * 0.5).clamp(2.0, 6.0),
        None => ((run.rect.height - total_h) * 0.5).max(0.0),
    }
}

fn edit_line(run: &cosmic_text::LayoutRun<'_>, (offset, bytes): &(usize, Vec<usize>)) -> TextEditLine {
    let mut spans = Vec::new();
    for cluster in run.glyphs.chunk_by(|a, b| a.start == b.start && a.end == b.end) {
        let glyph = &cluster[0];
        let start = bytes.partition_point(|&byte| byte < glyph.start);
        let end = bytes.partition_point(|&byte| byte < glyph.end);
        let left = cluster.iter().map(|g| g.x).fold(glyph.x, f32::min);
        let right = cluster.iter().map(|g| g.x + g.w).fold(glyph.x + glyph.w, f32::max);
        let (leading, trailing) = if glyph.level.is_rtl() { (right, left) } else { (left, right) };
        // A ligature or combining cluster can still contain several editable scalar boundaries.
        let advance = (trailing - leading) / end.saturating_sub(start).max(1) as f32;
        for index in start..end {
            let a = leading + (index - start) as f32 * advance;
            spans.push(CharSpan { index: offset + index, leading: a, trailing: a + advance });
        }
    }
    let start = spans.iter().map(|span| span.index).min().unwrap_or(*offset);
    let end = spans.iter().map(|span| span.index + 1).max().unwrap_or(offset + bytes.len() - 1);
    TextEditLine { x: 0.0, top: run.line_top, height: run.line_height, baseline: run.line_y, start, end, spans }
}

#[cfg(test)]
#[path = "text/canvas_tests.rs"]
mod canvas_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cosmic_text_shapes_cjk_and_latin() {
        let mut engine = TextEngine::new();
        let m = engine.measure("MEngine v2 原生编辑器", 14.0, 400.0);
        assert!(m.width > 20.0);
        assert!(m.glyph_count >= 10);
    }

    #[test]
    fn embedded_icon_font_shapes_lucide_glyph() {
        let mut engine = TextEngine::new();
        let m = engine.measure_with("\u{e154}", 16.0, FontKind::Icon, 64.0);
        assert_eq!(m.glyph_count, 1);
        assert!(m.width > 8.0, "lucide search glyph should have real advance, got {}", m.width);
    }

    #[test]
    fn ellipsis_truncates_to_fit_width() {
        let mut engine = TextEngine::new();
        let full = engine.shape_cached("sun-temple-very-long-asset-name.mscene", 12.0, FontKind::Sans, 1000.0, 20.0, LayoutMode::Ellipsis);
        let cut = engine.shape_cached("sun-temple-very-long-asset-name.mscene", 12.0, FontKind::Sans, 80.0, 20.0, LayoutMode::Ellipsis);
        assert!(full.runs[0].line_w > 80.0);
        assert!(cut.runs[0].line_w <= 80.0);
    }

    #[test]
    fn canvas_shaping_respects_wrap_explicit_lines_and_line_height() {
        let mut engine = TextEngine::new();
        let text = "Canvas layout with wrapping\n第二行";
        let mode = LayoutMode::Canvas { line_height_bits: 24.0f32.to_bits(), wrap: false, edit: false };
        let unwrapped = engine.shape_cached(text, 16.0, FontKind::Sans, 70.0, 10.0, mode);
        assert_eq!(unwrapped.runs.len(), 2);
        assert_eq!(unwrapped.metrics.line_height, 24.0);
        let mode = LayoutMode::Canvas { line_height_bits: 20.0f32.to_bits(), wrap: true, edit: false };
        let wrapped = engine.shape_cached(text, 16.0, FontKind::Sans, 70.0, 10.0, mode);
        assert!(wrapped.runs.len() > 2);
        assert_eq!(wrapped.metrics.line_height, 20.0);
    }
}
