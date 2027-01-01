//! Multi-script text shaping and rasterization via cosmic-text or browser Canvas 2D,
//! with bounded layout-run caches for editor and Canvas text.
//!
//! Font roles (`FontKind`): UI sans (Segoe UI on Windows, CJK via system fallback), semibold
//! sans for headers, italic sans for secondary labels, monospace for data, and Lucide icons (ISC).

mod autosize;
mod canvas;
pub(crate) mod characters;
mod inline;
mod layout_cache;
#[cfg(feature = "font")]
mod msdf;
mod overflow;
#[cfg_attr(not(feature = "font"), path = "text/browser.rs")]
mod raster;
mod rich;
mod sdf_cache;
mod widget;

pub use canvas::CanvasTextStyle;
pub use inline::{CanvasInlineSprite, CanvasRichTextItem};
pub use overflow::{CanvasVisibleAtom, CanvasVisibleAtomKind, CanvasVisibleLine, CanvasVisibleOverflow, CanvasVisibleText};
pub use rich::RichTextGlyph;
pub use sdf_cache::SdfGlyphQuad;
#[cfg(feature = "font")]
pub use msdf::{CANONICAL_EM_HEIGHT, SDF_PADDING, SDF_PX_RANGE, SdfGlyphBitmap, generate_mtsdf_glyph};
pub(crate) use rich::RichShape;
use self::raster::RasterCache;
#[cfg(feature = "font")]
use crate::canvas_font::{CanvasFontCatalog, CanvasFontRegistry};
use crate::text_edit::{TextEditLayout, TextEditLine};
#[cfg(feature = "font")]
use crate::text_edit::CharSpan;
#[cfg(not(feature = "font"))]
use raster::CacheKey;
use crate::tree::UiRect;
#[cfg(feature = "font")]
use cosmic_text::{Attrs, AttrsList, Buffer, CacheKey, Family, FontSystem, Metrics, Shaping, Style, Weight, Wrap};
use me_gpu::{GlyphAtlas, GpuDevice, TextQuadInstance};
use self::layout_cache::{EllipsisLayout, LayoutCache, MeasureCache, MeasureKey};
use std::{borrow::Borrow, sync::Arc};

const MAX_LAYOUT_CACHE_ENTRIES: usize = 4096;

/// Embedded Lucide icon font (ISC license, see `assets/fonts/LUCIDE-LICENSE.txt`).
#[cfg(feature = "font")]
static LUCIDE_TTF: &[u8] = include_bytes!("../assets/fonts/lucide.ttf");
#[cfg(feature = "font")]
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

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
struct LayoutKey<'a> {
    text: std::borrow::Cow<'a, str>,
    font_size_q: u32,
    max_width_q: u32,
    max_height_q: u32,
    font: FontKind,
    mode: LayoutMode,
    canvas_stack: Option<(u64, u64)>,
    rich: Option<(u32, bool, rich::RichLayoutKey)>,
    inline: Vec<(usize, u32, u32)>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
enum LayoutMode {
    Widget,
    Ellipsis,
    Canvas { line_height_bits: u32, wrap: bool, edit: bool },
}

#[derive(Clone, Debug)]
struct CachedRun {
    line_y: f32,
    line_w: f32,
    source_bytes: std::ops::Range<usize>,
    rtl: bool,
    glyphs: Vec<(CacheKey, f32, f32)>,
    edit_line: Option<TextEditLine>,
    rich_glyphs: Vec<RichTextGlyph>,
    inline: Vec<inline::CachedSprite>,
}

#[derive(Debug)]
pub struct CachedLayout {
    metrics: ShapedTextMetrics,
    preferred_width: Option<f32>,
    runs: Vec<CachedRun>,
    missing: Vec<char>,
    registered_fonts: bool,
}

struct SceneRasters {
    atlas_id: u64,
    #[cfg(feature = "font")]
    registered: RasterCache,
    #[cfg(feature = "font")]
    registered_sdf: sdf_cache::SdfGlyphCache,
    legacy: RasterCache,
    #[cfg(feature = "font")]
    legacy_sdf: sdf_cache::SdfGlyphCache,
}

pub struct TextEngine {
    #[cfg(feature = "font")]
    editor_font_system: FontSystem,
    #[cfg(feature = "font")]
    legacy_canvas_font_system: FontSystem,
    #[cfg(feature = "font")]
    canvas_registry: CanvasFontRegistry,
    registry_epoch: u64,
    editor_raster: RasterCache,
    legacy_canvas_raster: RasterCache,
    #[cfg(feature = "font")]
    legacy_canvas_sdf: sdf_cache::SdfGlyphCache,
    #[cfg(feature = "font")]
    canvas_raster: RasterCache,
    #[cfg(feature = "font")]
    canvas_sdf: sdf_cache::SdfGlyphCache,
    scene_rasters: Option<Box<SceneRasters>>,
    layout_cache: LayoutCache,
    measure_cache: MeasureCache,
    canvas_cache_hits: u64,
    canvas_shapes: u64,
    auto_size_cache: autosize::SizeCache,
    visible_canvas_cache: overflow::VisibleCanvasCache,
}

impl Default for TextEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "font")]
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
    #[cfg(feature = "font")]
    fn font_systems() -> (FontSystem, FontSystem, CanvasFontRegistry) {
        let mut font_system = crate::font_loader::font_system();
        {
            const SANS_PREFS: [&str; 4] = ["Segoe UI", "Inter", "Noto Sans", "DejaVu Sans"];
            const MONO_PREFS: [&str; 4] = ["Cascadia Mono", "Consolas", "JetBrains Mono", "DejaVu Sans Mono"];
            let db = font_system.db_mut();
            db.load_font_data(LUCIDE_TTF.to_vec());
            let mut best_sans: Option<usize> = None;
            let mut best_mono: Option<usize> = None;
            for face in db.faces() {
                for (name, _) in &face.families {
                    if best_sans != Some(0) && let Some(idx) = SANS_PREFS.iter().position(|&p| p == name) {
                        best_sans = Some(best_sans.map_or(idx, |cur| cur.min(idx)));
                    }
                    if best_mono != Some(0) && let Some(idx) = MONO_PREFS.iter().position(|&p| p == name) {
                        best_mono = Some(best_mono.map_or(idx, |cur| cur.min(idx)));
                    }
                }
                if best_sans == Some(0) && best_mono == Some(0) {
                    break;
                }
            }
            if let Some(idx) = best_sans {
                db.set_sans_serif_family(SANS_PREFS[idx]);
            }
            if let Some(idx) = best_mono {
                db.set_monospace_family(MONO_PREFS[idx]);
            }
        }
        let legacy_canvas_font_system = FontSystem::new_with_locale_and_db(font_system.locale().into(), font_system.db().clone());
        let canvas_registry = CanvasFontRegistry::new(CanvasFontCatalog { allow_system_fallback: true, ..Default::default() }, font_system.db());
        (font_system, legacy_canvas_font_system, canvas_registry)
    }

    #[cfg(all(target_arch = "wasm32", feature = "font"))]
    pub fn font_backend_available() -> bool { true }

    pub fn new() -> Self {
        #[cfg(feature = "font")]
        let (editor_font_system, legacy_canvas_font_system, canvas_registry) = Self::font_systems();
        Self {
            #[cfg(feature = "font")]
            editor_font_system,
            #[cfg(feature = "font")]
            legacy_canvas_font_system,
            #[cfg(feature = "font")]
            canvas_registry,
            registry_epoch: 0,
            editor_raster: RasterCache::new(),
            legacy_canvas_raster: RasterCache::new(),
            #[cfg(feature = "font")]
            legacy_canvas_sdf: sdf_cache::SdfGlyphCache::new(),
            #[cfg(feature = "font")]
            canvas_raster: RasterCache::new(),
            #[cfg(feature = "font")]
            canvas_sdf: sdf_cache::SdfGlyphCache::new(),
            scene_rasters: None,
            layout_cache: LayoutCache::default(),
            measure_cache: MeasureCache::default(),
            canvas_cache_hits: 0,
            canvas_shapes: 0,
            auto_size_cache: Default::default(),
            visible_canvas_cache: Default::default(),
        }
    }

    pub fn measure(&mut self, text: &str, font_size: f32, max_width: f32) -> ShapedTextMetrics {
        self.measure_with(text, font_size, FontKind::Sans, max_width)
    }

    pub fn measure_with(&mut self, text: &str, font_size: f32, font: FontKind, max_width: f32) -> ShapedTextMetrics {
        let clamped_width = max_width.max(16.0);
        let key = MeasureKey {
            text: std::borrow::Cow::Borrowed(text),
            font_size_bits: font_size.to_bits(),
            max_width_bits: clamped_width.to_bits(),
            font,
        };
        if let Some(cached) = self.measure_cache.get(&key) {
            return cached;
        }
        let metrics = self.measure_uncached(text, font_size, font, clamped_width);
        self.measure_cache.insert(key, metrics);
        metrics
    }

    #[cfg(feature = "font")]
    fn measure_uncached(&mut self, text: &str, font_size: f32, font: FontKind, clamped_width: f32) -> ShapedTextMetrics {
        let line_height = (font_size * 1.35).max(font_size + 2.0);
        let mut buffer = Buffer::new(&mut self.editor_font_system, Metrics::new(font_size, line_height));
        buffer.set_size(Some(clamped_width), None);
        buffer.set_text(text, &attrs_for(font), Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.editor_font_system, false);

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

    fn shape_raw(&mut self, text: &str, font_size: f32, font: FontKind, max_w: f32, max_h: f32, mode: LayoutMode) -> CachedLayout {
        self.shape_raw_with_styles(text, font_size, font, max_w, max_h, mode, None)
    }

    #[cfg(feature = "font")]
    fn shape_raw_with_styles(&mut self, text: &str, font_size: f32, font: FontKind, max_w: f32, max_h: f32, mode: LayoutMode, rich: Option<RichShape<'_>>) -> CachedLayout {
        let line_height = match mode {
            LayoutMode::Canvas { line_height_bits, .. } => f32::from_bits(line_height_bits),
            _ => (font_size * 1.35).max(font_size + 2.0),
        };
        let canvas = matches!(mode, LayoutMode::Canvas { .. });
        let font_system = if canvas { &mut self.legacy_canvas_font_system } else { &mut self.editor_font_system };
        let mut buffer = Buffer::new(font_system, Metrics::new(font_size, line_height));
        match mode {
            LayoutMode::Ellipsis => {
                buffer.set_wrap(Wrap::None);
                buffer.set_size(None, Some(line_height * 1.5));
            }
            LayoutMode::Widget => buffer.set_size(Some(max_w.max(16.0)), Some(max_h.max(line_height))),
            LayoutMode::Canvas { wrap, .. } => {
                buffer.set_wrap(rich::canvas_wrap(wrap, rich));
                buffer.set_size(wrap.then_some(max_w), None);
            }
        }
        let attrs = attrs_for(font);
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        if let Some(rich) = rich {
            let mut offset = 0;
            for line in &mut buffer.lines {
                let mut list = AttrsList::new(&attrs);
                rich.apply(&mut list, 0..line.text().len(), offset, &attrs);
                offset += line.text().len() + line.ending().as_str().len();
                line.set_attrs_list(list);
            }
        }
        buffer.shape_until_scroll(font_system, false);

        let edit_maps = (rich.is_some() || matches!(mode, LayoutMode::Canvas { edit: true, .. })).then(|| {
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
        let canvas_offsets = canvas.then(|| {
            let mut offset = 0;
            buffer.lines.iter().map(|line| {
                let start = offset;
                offset += line.text().len() + line.ending().as_str().len();
                start
            }).collect::<Vec<_>>()
        });
        for run in buffer.layout_runs() {
            metrics.width = metrics.width.max(run.line_w);
            metrics.glyph_count += run.glyphs.len();
            metrics.height = run.line_top + run.line_height;
            let mut glyphs = Vec::with_capacity(run.glyphs.len());
            for g in run.glyphs {
                let phys = g.physical((0.0, 0.0), 1.0);
                glyphs.push((phys.cache_key, phys.x as f32, phys.y as f32));
            }
            runs.push(CachedRun {
                line_y: run.line_y,
                line_w: run.line_w,
                source_bytes: canvas_offsets.as_ref().map_or(0..0, |offsets| canvas::source_bytes(&run, offsets[run.line_i])),
                rtl: run.rtl,
                glyphs,
                edit_line: edit_maps.as_ref().map(|maps| edit_line(&run, &maps[run.line_i])),
                rich_glyphs: if let (Some(_), Some(maps)) = (rich, &edit_maps) {
                    run.glyphs.iter().map(|glyph| RichTextGlyph::from_glyph(glyph, &maps[run.line_i])).collect()
                } else { Vec::new() },
                inline: Vec::new(),
            });
            if mode == LayoutMode::Ellipsis {
                break;
            }
        }
        metrics.line_count = runs.len();
        if rich.is_none() { metrics.height = metrics.line_count as f32 * line_height; }
        CachedLayout { metrics, preferred_width: None, runs, missing: Vec::new(), registered_fonts: false }
    }

    fn shape_ellipsis_unwrapped(&mut self, text: &str, font_size: f32, font: FontKind, kind: EllipsisLayout) -> Arc<CachedLayout> {
        // Ellipsis's unwrapped shaping ignores width and height. The final layout cache still keys by width.
        let key = LayoutKey {
            text: text.into(), font_size_q: font_size.to_bits(), max_width_q: 0, max_height_q: 0,
            font, mode: LayoutMode::Ellipsis, canvas_stack: None, rich: None, inline: Vec::new(),
        };
        if let Some(hit) = self.layout_cache.get_ellipsis(&key, kind) { return hit; }
        let layout = Arc::new(self.shape_raw(text, font_size, font, 0.0, 0.0, LayoutMode::Ellipsis));
        self.layout_cache.insert_ellipsis(key, Arc::clone(&layout), kind);
        layout
    }

    fn fit_ellipsis<T: Borrow<CachedLayout>>(text: &str, max_w: f32, mut shape: impl FnMut(&str) -> T) -> T {
        // Binary-search the longest prefix that fits together with a trailing ellipsis.
        // Keep the scalar iterator at the known-fitting boundary so each
        // probe scans at most half the remaining range without a char Vec.
        let mut lower = text.char_indices();
        let (mut lo, mut hi) = (0usize, text.chars().count());
        let mut best = shape("…");
        let mut candidate = String::new();
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            let mut probe = lower.clone();
            let (byte, ch) = probe.nth(mid - lo - 1).expect("mid is within the original text");
            candidate.clear();
            candidate.push_str(text[..byte + ch.len_utf8()].trim_end());
            candidate.push('…');
            let l = shape(&candidate);
            if l.borrow().runs.first().is_none_or(|r| r.line_w <= max_w) {
                best = l;
                lo = mid;
                lower = probe;
            } else {
                hi = mid - 1;
            }
        }
        best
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
            text: text.into(),
            font_size_q: font_size.to_bits(),
            max_width_q: max_w.to_bits(),
            max_height_q: if mode == LayoutMode::Widget { max_h.to_bits() } else { 0 },
            font,
            mode,
            canvas_stack: canvas.then_some((0, self.registry_epoch)),
            rich: None,
            inline: Vec::new(),
        };
        if let Some(hit) = self.layout_cache.get(&key) {
            self.canvas_cache_hits += u64::from(canvas);
            return hit;
        }

        self.canvas_shapes += u64::from(canvas);
        // Leave room for the suffix in every cached candidate.
        let layout = if mode == LayoutMode::Ellipsis && text.len() <= 128 - "…".len() {
            let full = self.shape_ellipsis_unwrapped(text, font_size, font, EllipsisLayout::Full);
            if full.runs.first().is_some_and(|r| r.line_w > max_w) {
                Self::fit_ellipsis(text, max_w, |candidate| self.shape_ellipsis_unwrapped(candidate, font_size, font, EllipsisLayout::Candidate))
            } else {
                full
            }
        } else {
            let full = self.shape_raw(text, font_size, font, max_w, max_h, mode);
            if mode == LayoutMode::Ellipsis && full.runs.first().is_some_and(|r| r.line_w > max_w) {
                Arc::new(Self::fit_ellipsis(text, max_w, |candidate| self.shape_raw(candidate, font_size, font, max_w, max_h, mode)))
            } else {
                Arc::new(full)
            }
        };
        self.layout_cache.insert(key, layout.clone());
        layout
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
        self.emit_run(gpu, atlas, run, None, false, 1.0, out_quads);
    }

    pub fn emit_canvas_text(&mut self, gpu: &GpuDevice, atlas: &mut GlyphAtlas, run: TextRun<'_>, layout: CanvasTextLayout, out_quads: &mut Vec<TextQuadInstance>) {
        self.emit_canvas_text_with_fonts(gpu, atlas, run, layout.into(), false, out_quads);
    }

    /// Shape editable text via the same cache used by the caret and hit-test geometry.
    /// Pass an already-masked display string for password values.
    pub fn emit_canvas_edit_text(&mut self, gpu: &GpuDevice, atlas: &mut GlyphAtlas, run: TextRun<'_>, layout: CanvasTextLayout, out_quads: &mut Vec<TextQuadInstance>) {
        self.emit_canvas_text_with_fonts(gpu, atlas, run, layout.into(), true, out_quads);
    }

    /// Metrics share the draw call's text, origin, wrapping and alignment. Empty
    /// text still has one line so an empty focused field can position its caret.
    pub fn layout_canvas_edit_text(&mut self, run: TextRun<'_>, canvas: CanvasTextLayout) -> TextEditLayout {
        self.layout_canvas_edit_text_with_fonts(run, canvas.into())
    }

    pub fn supports_password_bullet(&mut self, font: FontKind) -> bool {
        self.supports_canvas_password_bullet(font, Default::default())
    }

    fn emit_run(&mut self, gpu: &GpuDevice, atlas: &mut GlyphAtlas, run: TextRun<'_>, style: Option<CanvasTextStyle<'_>>,
        edit: bool, raster_scale: f32, out_quads: &mut Vec<TextQuadInstance>,
    ) {
        let canvas = style.map(|style| style.layout);
        let rect = run.rect;
        let min_size = if canvas.is_some() { 1.0 } else { 4.0 };
        if run.text.is_empty() || rect.width < min_size || rect.height < min_size || !run.font_size.is_finite() || run.font_size <= 0.0 {
            return;
        }
        let width = line_width(run);
        let layout = match style {
            Some(style) => self.shape_canvas_text(run.text, run.font_size, run.font, style, Some(width), edit),
            None => {
                let mode = if run.ellipsis { LayoutMode::Ellipsis } else { LayoutMode::Widget };
                self.shape_cached(run.text, run.font_size, run.font, width, rect.height, mode)
            }
        };
        if canvas.is_none() && self.emit_widget_line(gpu, atlas, run, &layout, out_quads) { return; }
        self.emit_layout_items(gpu, atlas, run, canvas, &layout, None, raster_scale, |item| {
            if let CanvasRichTextItem::Glyph(quad) = item { out_quads.push(quad); }
        }, |_| run.color);
    }

    fn emit_layout(&mut self, gpu: &GpuDevice, atlas: &mut GlyphAtlas, run: TextRun<'_>, canvas: Option<CanvasTextLayout>, layout: &CachedLayout,
        out_quads: &mut Vec<TextQuadInstance>, color: impl FnMut(Option<&RichTextGlyph>) -> [f32; 4],
    ) {
        self.emit_layout_items(gpu, atlas, run, canvas, layout, None, 1.0, |item| {
            if let CanvasRichTextItem::Glyph(quad) = item { out_quads.push(quad); }
        }, color);
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_layout_items<'a>(&mut self, gpu: &GpuDevice, atlas: &mut GlyphAtlas, run: TextRun<'_>, canvas: Option<CanvasTextLayout>, layout: &CachedLayout,
        parsed: Option<&'a crate::ParsedRichText>, raster_scale: f32, mut emit: impl FnMut(CanvasRichTextItem<'a>), mut color: impl FnMut(Option<&RichTextGlyph>) -> [f32; 4],
    ) {
        let base_y = block_y(run, layout, canvas);
        let scene = self.scene_rasters.as_mut().filter(|scene| canvas.is_some() && scene.atlas_id == atlas.cache_stamp().0);
        #[cfg(not(feature = "font"))]
        let raster = if canvas.is_some() { scene.map_or(&mut self.legacy_canvas_raster, |s| &mut s.legacy) } else { &mut self.editor_raster };
        #[cfg(feature = "font")]
        let (raster, fonts) = if layout.registered_fonts {
            let raster = scene.map_or(&mut self.canvas_raster, |scene| &mut scene.registered);
            (raster, &mut self.canvas_registry.system)
        } else if canvas.is_some() {
            let raster = scene.map_or(&mut self.legacy_canvas_raster, |scene| &mut scene.legacy);
            (raster, &mut self.legacy_canvas_font_system)
        } else {
            (&mut self.editor_raster, &mut self.editor_font_system)
        };

        let snap = canvas.is_none_or(|layout| layout.pixel_perfect);
        for (line_index, line) in layout.runs.iter().enumerate() {
            let base_x = line_x(run, line.line_w, canvas.is_some());
            let mut sprites = line.inline.iter().peekable();
            for (index, glyph) in line.glyphs.iter().map(Some).chain([None]).enumerate() {
                if let Some(parsed) = parsed {
                    while let Some(sprite) = sprites.next_if(|sprite| sprite.glyph_offset == index) {
                        if let Some(item) = sprite.aligned(parsed, line_index, base_x, base_y) { emit(CanvasRichTextItem::InlineSprite(item)); }
                    }
                }
                let Some((key, gx, gy)) = glyph else { break; };
                #[cfg(feature = "font")]
                let paint = raster.fetch_for_paint(fonts, gpu, atlas, *key, *gx, raster_scale);
                #[cfg(not(feature = "font"))]
                let paint = raster.fetch_for_paint(gpu, atlas, key, *gx, raster_scale);
                if let Some((cached, gx, logical_per_texel)) = paint {
                    let x = base_x + gx + cached.left as f32 * logical_per_texel;
                    let y = base_y + line.line_y + gy - cached.top as f32 * logical_per_texel;
                    emit(CanvasRichTextItem::Glyph(TextQuadInstance {
                        bounds: [if snap { x.round() } else { x }, if snap { y.round() } else { y }, cached.region.width as f32 * logical_per_texel, cached.region.height as f32 * logical_per_texel],
                        uv_rect: [
                            cached.region.uv_min[0],
                            cached.region.uv_min[1],
                            cached.region.uv_max[0],
                            cached.region.uv_max[1],
                        ],
                        color: color(line.rich_glyphs.get(index)),
                        clip_rect: run.clip,
                    }));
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

#[cfg(feature = "font")]
fn edit_line(run: &cosmic_text::LayoutRun<'_>, (offset, bytes): &(usize, Vec<usize>)) -> TextEditLine {
    let mut spans = Vec::new();
    for cluster in run.glyphs.chunk_by(|a, b| a.start == b.start && a.end == b.end) {
        let glyph = &cluster[0];
        let start = bytes.partition_point(|&byte| byte < glyph.start);
        let end = bytes.partition_point(|&byte| byte < glyph.end);
        let left = cluster.iter().map(|g| g.x).fold(glyph.x, f32::min);
        let right = cluster.iter().map(|g| g.x + g.w).fold(glyph.x + glyph.w, f32::max);
        let (leading, trailing) = if glyph.level.is_rtl() { (right, left) } else { (left, right) };
        // Keep scalar geometry inside a shaped cluster for IME and rich text.
        let advance = (trailing - leading) / end.saturating_sub(start).max(1) as f32;
        for index in start..end {
            let a = leading + (index - start) as f32 * advance;
            let b = if index + 1 == end { trailing } else { leading + (index + 1 - start) as f32 * advance };
            spans.push(CharSpan { index: offset + index, leading: a, trailing: b });
        }
    }
    let start = spans.iter().map(|span| span.index).min().unwrap_or(*offset);
    let end = spans.iter().map(|span| span.index + 1).max().unwrap_or(offset + bytes.len() - 1);
    TextEditLine { x: 0.0, top: run.line_top, height: run.line_height, baseline: run.line_y, start, end, spans }
}

#[cfg(all(test, feature = "font"))]
mod cache_probe;

#[cfg(all(test, feature = "font"))]
#[path = "text/canvas_tests.rs"]
mod canvas_tests;

#[cfg(all(test, feature = "font"))]
mod canvas_font_tests;

#[cfg(all(test, feature = "font"))]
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
    fn editor_ellipsis_layout_tracks_fractional_width_at_fit_boundary() {
        let mut engine = TextEngine::new();
        let text = "sun-temple-very-long-asset-name.mscene";
        let font = FontKind::Sans;
        let mode = LayoutMode::Ellipsis;
        let (size, wide) = [12.0, 12.1, 12.2].into_iter().find_map(|size| {
            let width = engine.shape_raw(text, size, font, 0.0, 0.0, mode).runs[0].line_w;
            (width.next_down().round() == width.round()).then_some((size, width))
        }).expect("a font size with the full-text boundary inside the old width bucket");
        let narrow = wide.next_down();
        let full = engine.shape_cached(text, size, font, wide, 20.0, mode);
        engine.layout_cache.clear();
        let cut = engine.shape_cached(text, size, font, narrow, 20.0, mode);
        assert!(cut.runs[0].line_w <= narrow);
        assert_eq!(full.runs[0].line_w, wide);
        assert_ne!(full.runs[0].glyphs, cut.runs[0].glyphs);

        for order in [[(wide, &full), (narrow, &cut)], [(narrow, &cut), (wide, &full)]] {
            engine.layout_cache.clear();
            for (width, expected) in order.into_iter().chain(order) {
                let layout = engine.shape_cached(text, size, font, width, 20.0, mode);
                assert_eq!(layout.runs[0].line_w, expected.runs[0].line_w);
                assert_eq!(layout.runs[0].glyphs, expected.runs[0].glyphs);
            }
        }
    }

    #[test]
    fn editor_widget_layout_tracks_fractional_font_size() {
        let mut engine = TextEngine::new();
        let font = FontKind::Sans;
        let text = "Editor text";
        for mode in [LayoutMode::Widget, LayoutMode::Ellipsis] {
            for sizes in [[12.01, 12.04, 12.01], [12.04, 12.01, 12.04]] {
                engine.layout_cache.clear();
                for size in sizes {
                    let expected = engine.shape_raw(text, size, font, 300.0, 40.0, mode);
                    let layout = engine.shape_cached(text, size, font, 300.0, 40.0, mode);
                    assert_eq!(layout.metrics.line_height, expected.metrics.line_height);
                    assert_eq!(layout.runs[0].glyphs, expected.runs[0].glyphs);
                }
            }
        }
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
