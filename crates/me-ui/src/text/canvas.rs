use super::{block_y, canvas_mode, line_width, line_x, CachedLayout, LayoutKey, RasterCache, RichShape, TextEngine, TextRun, CanvasTextLayout, FontKind, ShapedTextMetrics};
#[cfg(feature = "font")]
use super::{edit_line, CachedRun, LayoutMode, RichTextGlyph};
use crate::canvas_font::{CanvasFontCatalog, CanvasFontQuery};
#[cfg(feature = "font")]
use crate::canvas_font::{CanvasFontRegistry, MissingGlyphDiagnostic, ResolvedStack};
#[cfg(feature = "font")]
use crate::font_fallback;
use crate::text_edit::TextEditLayout;
#[cfg(feature = "font")]
use cosmic_text::{fontdb, Hinting, LayoutRun, LineIter};
use me_gpu::{GlyphAtlas, GpuDevice, TextQuadInstance};
#[cfg(feature = "font")]
use std::collections::HashSet;
use std::ops::Range;
use std::sync::{Arc, OnceLock};

static EMPTY_LAYOUT: OnceLock<Arc<CachedLayout>> = OnceLock::new();

/// The same Canvas text style is accepted by measurement, draw and edit geometry.
#[derive(Clone, Copy, Debug)]
pub struct CanvasTextStyle<'a> {
    pub layout: CanvasTextLayout,
    pub fonts: CanvasFontQuery<'a>,
}

impl From<CanvasTextLayout> for CanvasTextStyle<'_> {
    fn from(layout: CanvasTextLayout) -> Self { Self { layout, fonts: CanvasFontQuery::default() } }
}

impl CachedLayout {
    pub fn metrics(&self) -> ShapedTextMetrics { self.metrics }
    pub fn missing_codepoints(&self) -> &[char] { &self.missing }

    /// UTF-8 byte range in the queried text, logical line width, and block-local baseline.
    pub fn lines(&self) -> impl ExactSizeIterator<Item = (Range<usize>, f32, f32)> + '_ {
        self.runs.iter().map(|line| (line.source_bytes.clone(), line.line_w, line.line_y))
    }

    /// Visit nonempty visual lines with the same alignment and baselines as glyph emission.
    /// Rich scalar advances are local to the left edge of each returned line. Plain text
    /// can use the line width directly without allocating editable geometry.
    pub fn visit_canvas_lines(&self, run: TextRun<'_>, canvas: CanvasTextLayout,
        mut visit: impl FnMut(usize, crate::UiRect, f32, &[crate::CharSpan])) {
        let y = block_y(run, self, Some(canvas));
        for (i, line) in self.runs.iter().enumerate() {
            if line.line_w <= 0.0 || line.glyphs.is_empty() && line.inline.is_empty() { continue; }
            let edit = line.edit_line.as_ref();
            let height = edit.map_or(self.metrics.line_height, |line| line.height);
            let top = edit.map_or(i as f32 * height, |line| line.top);
            let rect = crate::UiRect { x: line_x(run, line.line_w, true), y: y + top, width: line.line_w, height };
            visit(i, rect, y + line.line_y, edit.map_or(&[][..], |line| line.spans.as_slice()));
        }
    }

    /// Scalar geometry in the same aligned coordinate space as the Canvas draw.
    /// Available on rich and editable layouts.
    pub fn canvas_geometry(&self, run: TextRun<'_>, canvas: CanvasTextLayout) -> TextEditLayout {
        let y = block_y(run, self, Some(canvas));
        let lines = self.runs.iter().filter_map(|line| {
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
        TextEditLayout::new(lines, run.text)
    }
}

impl TextEngine {
    /// Publish a resolved catalog onto a newly constructed engine without needing a GPU atlas reset.
    #[doc(hidden)]
    #[cfg(feature = "font")]
    pub fn init_canvas_font_catalog(&mut self, mut catalog: CanvasFontCatalog) -> bool {
        me_base::sort::sort_by_key(&mut catalog.faces, |face| face.key);
        catalog.faces.dedup_by_key(|face| face.key);
        if self.canvas_registry.snapshot == catalog { return false; }
        let registry = CanvasFontRegistry::new(catalog, self.editor_font_system.db());
        self.registry_epoch += 1;
        self.canvas_registry = registry;
        self.layout_cache.clear_canvas();
        self.auto_size_cache = Default::default();
        self.visible_canvas_cache.clear();
        self.legacy_canvas_raster = RasterCache::new();
        self.canvas_raster = RasterCache::new();
        #[cfg(feature = "font")]
        {
            self.legacy_canvas_sdf = super::sdf_cache::SdfGlyphCache::new();
            self.canvas_sdf = super::sdf_cache::SdfGlyphCache::new();
        }
        self.scene_rasters = None;
        true
    }

    /// Publish one resolved snapshot between frames. The atlas must be the live
    /// Canvas atlas. Separate shell and Canvas atlases preserve uploaded shell glyphs.
    pub fn set_canvas_font_catalog(&mut self, catalog: CanvasFontCatalog, gpu: &GpuDevice, atlas: &mut GlyphAtlas) -> bool {
        if !self.init_canvas_font_catalog(catalog) { return false; }
        atlas.reset(gpu);
        true
    }

    /// Actual project faces used by the raster glyphs on each line, in visual order.
    /// The layout must have been shaped by the current Canvas font catalog.
    #[cfg(feature = "font")]
    pub fn canvas_project_faces_by_line(&self, layout: &CachedLayout) -> Vec<Vec<crate::CanvasFontFaceKey>> {
        let by_id: std::collections::HashMap<_, _> = self.canvas_registry.project_face_ids().collect();
        layout.runs.iter().map(|line| {
            let mut faces = Vec::new();
            if layout.registered_fonts {
                for (glyph, _, _) in &line.glyphs {
                    if let Some(&face) = by_id.get(&glyph.font_id) && !faces.contains(&face) { faces.push(face); }
                }
            }
            faces
        }).collect()
    }

    /// Effective project stack in resolution order, after deduplication.
    #[cfg(feature = "font")]
    pub fn canvas_project_stack(&mut self, fonts: CanvasFontQuery<'_>) -> Arc<[crate::CanvasFontFaceKey]> {
        self.canvas_registry.resolve(fonts.stack).keys.clone()
    }

    /// Return cumulative Canvas layout cache hits and shapes.
    pub fn canvas_layout_counts(&self) -> [u64; 2] { [self.canvas_cache_hits, self.canvas_shapes] }

    pub fn canvas_font_epoch(&self) -> u64 { self.registry_epoch }

    #[cfg(feature = "font")]
    pub fn take_canvas_missing_glyph_diagnostics(&mut self) -> Vec<MissingGlyphDiagnostic> {
        std::mem::take(&mut self.canvas_registry.diagnostics)
    }

    pub fn shape_canvas_text(&mut self, text: &str, font_size: f32, font: FontKind, style: CanvasTextStyle<'_>, max_width: Option<f32>, edit: bool) -> Arc<CachedLayout> {
        self.shape_canvas_cached(text, font_size, font, style, max_width, edit)
    }

    pub(super) fn shape_canvas_cached<'a>(&mut self, text: &str, font_size: f32, font: FontKind, style: impl Into<CanvasTextStyle<'a>>, max_width: Option<f32>, edit: bool) -> Arc<CachedLayout> {
        self.shape_canvas_impl(text, font_size, font, style.into(), max_width, edit, None, None)
    }

    pub(super) fn shape_canvas_impl(&mut self, text: &str, font_size: f32, font: FontKind, style: CanvasTextStyle<'_>, max_width: Option<f32>,
        edit: bool, rich: Option<RichShape<'_>>, inline: Option<&crate::ParsedRichText>,
    ) -> Arc<CachedLayout> {
        if (!edit && text.is_empty()) || !font_size.is_finite() || font_size <= 0.0 {
            return EMPTY_LAYOUT.get_or_init(|| Arc::new(CachedLayout {
                metrics: ShapedTextMetrics::default(), preferred_width: None, runs: Vec::new(), missing: Vec::new(), registered_fonts: false,
            })).clone();
        }
        let canvas = style.layout;
        let max_width = max_width.filter(|width| canvas.wrap && width.is_finite()).map(|width| width.max(1.0));
        let mode = canvas_mode(font_size, canvas, max_width.is_some(), edit);
        #[cfg(feature = "font")]
        let (stack, legacy, stack_id) = {
            let stack = self.canvas_registry.resolve(style.fonts.stack);
            let legacy = self.uses_legacy_canvas_fonts(&stack);
            let id = stack.id;
            (stack, legacy, id)
        };
        #[cfg(not(feature = "font"))]
        let (legacy, stack_id) = (true, 0);
        if legacy && rich.is_none() {
            return self.shape_cached(text, font_size, font, max_width.unwrap_or_default(), 0.0, mode);
        }

        let key = LayoutKey {
            text: text.into(), font_size_q: font_size.to_bits(),
            max_width_q: max_width.unwrap_or_default().to_bits(), max_height_q: 0,
            font: if legacy { font } else { FontKind::Sans }, mode, canvas_stack: Some((stack_id, self.registry_epoch)),
            rich: rich.map(|rich| (canvas.line_height_scale.to_bits(), rich.explicit_visible, rich.key(inline))),
            inline: inline.map_or_else(Vec::new, |parsed| parsed.inline_sprites().iter()
                .map(|sprite| (sprite.logical_index, sprite.width_em.to_bits(), sprite.height_em.to_bits())).collect()),
        };
        if let Some(cached) = self.layout_cache.get(&key) {
            self.canvas_cache_hits += 1;
            #[cfg(feature = "font")]
            if !legacy { self.canvas_registry.report(&stack, style.fonts, &cached.missing); }
            return cached;
        }
        self.canvas_shapes += 1;
        #[cfg(feature = "font")]
        let layout = self.shape_resolved_canvas(text, font_size, font, &stack, legacy, mode, max_width, rich, inline);
        #[cfg(feature = "font")]
        if !legacy { self.canvas_registry.report(&stack, style.fonts, &layout.missing); }
        #[cfg(not(feature = "font"))]
        let layout = super::raster::shape(text, font_size, font, max_width, f32::INFINITY, mode, rich, inline);
        let layout = Arc::new(match rich {
            Some(rich) if !rich.paragraph_gaps.is_empty() => with_paragraph_gaps(layout, rich.paragraph_gaps),
            _ => layout,
        });
        self.layout_cache.insert(key, layout.clone());
        layout
    }

    #[cfg(feature = "font")]
    pub(super) fn uses_legacy_canvas_fonts(&self, stack: &ResolvedStack) -> bool {
        stack.indices.is_empty() && self.canvas_registry.has_system_fonts()
    }

    #[cfg(feature = "font")]
    pub(super) fn shape_resolved_canvas(&mut self, text: &str, font_size: f32, font: FontKind, stack: &ResolvedStack, legacy: bool, mode: LayoutMode,
        max_width: Option<f32>, rich: Option<RichShape<'_>>, inline: Option<&crate::ParsedRichText>,
    ) -> CachedLayout {
        let LayoutMode::Canvas { line_height_bits, edit, .. } = mode else { unreachable!() };
        if let Some(parsed) = inline.filter(|parsed| legacy || !parsed.inline_sprites().is_empty()) {
            self.shape_canvas_inline(parsed, font_size, font, stack, legacy, f32::from_bits(line_height_bits), max_width, rich.unwrap())
        } else if legacy {
            self.shape_raw_with_styles(text, font_size, font, max_width.unwrap_or_default(), 0.0, mode, rich)
        } else {
            shape_registered(&mut self.canvas_registry, self.editor_font_system.db(), stack, text, font_size, f32::from_bits(line_height_bits), max_width, edit, rich)
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn emit_canvas_text_with_fonts(&mut self, gpu: &GpuDevice, atlas: &mut GlyphAtlas, run: TextRun<'_>, style: CanvasTextStyle<'_>, edit: bool, out_quads: &mut Vec<TextQuadInstance>) {
        self.emit_run(gpu, atlas, run, Some(style), edit, 1.0, out_quads);
    }

    /// Keep the editor Scene atlas from invalidating Game's glyph cache.
    pub fn set_scene_canvas_atlas(&mut self, atlas: Option<&GlyphAtlas>) {
        let atlas_id = atlas.map(|atlas| atlas.cache_stamp().0);
        if self.scene_rasters.as_ref().map(|scene| scene.atlas_id) == atlas_id { return; }
        self.scene_rasters = atlas_id.map(|atlas_id| Box::new(super::SceneRasters {
            atlas_id,
            #[cfg(feature = "font")]
            registered: RasterCache::new(),
            #[cfg(feature = "font")]
            registered_sdf: super::sdf_cache::SdfGlyphCache::new(),
            legacy: RasterCache::new(),
            #[cfg(feature = "font")]
            legacy_sdf: super::sdf_cache::SdfGlyphCache::new(),
        }));
    }

    pub fn is_scene_canvas_atlas(&self, atlas: &GlyphAtlas) -> bool {
        self.scene_rasters.as_ref().is_some_and(|scene| scene.atlas_id == atlas.cache_stamp().0)
    }

    /// Rasterize at the Scene target's density while retaining logical advances, wrapping and alignment.
    pub fn emit_scene_canvas_text(&mut self, gpu: &GpuDevice, atlas: &mut GlyphAtlas, run: TextRun<'_>, style: CanvasTextStyle<'_>,
        edit: bool, raster_scale: f32, out_quads: &mut Vec<TextQuadInstance>,
    ) {
        debug_assert!(self.is_scene_canvas_atlas(atlas));
        self.emit_run(gpu, atlas, run, Some(style), edit, raster_scale, out_quads);
    }

    pub fn layout_canvas_edit_text_with_fonts(&mut self, run: TextRun<'_>, style: CanvasTextStyle<'_>) -> TextEditLayout {
        if ![run.rect.x, run.rect.y, run.rect.width, run.rect.height, run.font_size].into_iter().all(f32::is_finite)
            || run.rect.width < 1.0 || run.rect.height < 1.0 || run.font_size <= 0.0 {
            return TextEditLayout::default();
        }
        let layout = self.shape_canvas_cached(run.text, run.font_size, run.font, style, Some(line_width(run)), true);
        layout.canvas_geometry(run, style.layout)
    }

    #[cfg(feature = "font")]
    pub fn supports_canvas_password_bullet(&mut self, font: FontKind, fonts: CanvasFontQuery<'_>) -> bool {
        let stack = self.canvas_registry.resolve(fonts.stack);
        if self.uses_legacy_canvas_fonts(&stack) {
            let mode = LayoutMode::Canvas { line_height_bits: 16.0_f32.to_bits(), wrap: false, edit: false };
            return self.shape_cached("•", 16.0, font, 64.0, 32.0, mode).runs.iter()
                .any(|line| line.glyphs.iter().any(|(key, _, _)| key.glyph_id != 0));
        }
        font_fallback::supports_char(&mut self.canvas_registry, self.editor_font_system.db(), &stack, '•')
    }
}

fn with_paragraph_gaps(mut layout: CachedLayout, gaps: &[(usize, f32)]) -> CachedLayout {
    let mut gaps = gaps.iter().peekable();
    let mut offset = 0.0;
    for line in &mut layout.runs {
        while let Some(&(_, px)) = gaps.next_if(|&&(byte, _)| byte <= line.source_bytes.start) { offset += px; }
        line.line_y += offset;
        if let Some(edit) = &mut line.edit_line {
            edit.top += offset;
            edit.baseline += offset;
        }
        for sprite in &mut line.inline { sprite.rect.y += offset; }
    }
    layout.metrics.height += offset;
    layout
}

#[cfg(feature = "font")]
pub(super) fn source_bytes(run: &LayoutRun<'_>, offset: usize) -> Range<usize> {
    let start = run.glyphs.iter().map(|g| g.start).min().unwrap_or(0);
    let end = run.glyphs.iter().map(|g| g.end).max().unwrap_or(start);
    (offset + start)..(offset + end)
}

#[cfg(feature = "font")]
fn shape_registered(registry: &mut CanvasFontRegistry, host: &fontdb::Database, stack: &ResolvedStack, text: &str, font_size: f32, line_height: f32, width: Option<f32>,
    edit: bool, rich: Option<RichShape<'_>>,
) -> CachedLayout {
    let primary = &registry.faces[stack.indices.first().copied().unwrap_or(registry.builtin)];
    let baseline_offset = (line_height - (primary.ascender + primary.descender) * font_size) * 0.5 + primary.ascender * font_size;
    let mut runs = Vec::new();
    let mut missing = Vec::new();
    let mut metrics = ShapedTextMetrics { line_height, ..Default::default() };
    let mut scalar_offset = 0;
    let mut lines = LineIter::new(text).map(|(bytes, ending)| (bytes, ending.as_str().len())).collect::<Vec<_>>();
    // Keep logical lines and real ending lengths before rich shaping. This is
    // also what preserves the final empty caret line and CRLF scalar offsets.
    if text.is_empty() || text.ends_with(['\r', '\n']) { lines.push((text.len()..text.len(), 0)); }
    for (bytes, ending_len) in lines {
        let mut byte_offset = bytes.start;
        // ShapeLine expects a single BiDi paragraph. Treat Unicode paragraph
        // breaks like other explicit line breaks while keeping source offsets.
        for (part_index, part) in text[bytes].split(['\u{000c}', '\u{001c}', '\u{001d}', '\u{001e}', '\u{0085}', '\u{2028}', '\u{2029}']).enumerate() {
            if part_index > 0 {
                byte_offset += text[byte_offset..].chars().next().map_or(0, char::len_utf8);
                scalar_offset += 1;
            }
            let shaped = font_fallback::shape_line(registry, host, stack, part, &mut missing, rich.map(|rich| (rich, byte_offset)));
            let wrap = super::rich::canvas_wrap(width.is_some(), rich);
            let maps = (edit || rich.is_some()).then(|| (scalar_offset, part.char_indices().map(|(i, _)| i).chain([part.len()]).collect()));
            let mut layout = shaped.layout(font_size, width, wrap, None, None, Hinting::Disabled);
            // On an exactly filled mixed-script line, prefer moving its final
            // space-delimited Han word intact if that balances a two-line block.
            if let Some(limit) = width.filter(|limit| layout.len() == 2 && !edit && !shaped.rtl && (layout[0].w - limit).abs() < 0.001) {
                let first = &layout[0];
                let end = first.glyphs.iter().map(|glyph| glyph.end).max().unwrap_or(0);
                if let Some((prefix, word)) = part[..end].rsplit_once(' ') {
                    let start = prefix.len() + 1;
                    if prefix.bytes().any(|b| b.is_ascii_alphabetic()) && !word.is_empty()
                        && word.chars().all(|ch| ('㐀'..='鿿').contains(&ch))
                        && let Some(glyph) = first.glyphs.iter().find(|glyph| glyph.start == start)
                    {
                        let boundary = glyph.x;
                        let mut candidate = shaped.layout(font_size, Some(boundary + glyph.w - 0.001), wrap, None, None, Hinting::Disabled);
                        if candidate.len() == 2 && candidate[1].glyphs.first().is_some_and(|glyph| glyph.start == start)
                            && candidate[1].w <= limit && (boundary - candidate[1].w).abs() < first.w - layout[1].w
                        {
                            // The wrap separator still advances to the boundary.
                            candidate[0].w = boundary;
                            layout = candidate;
                        }
                    }
                }
            }
            for line in layout {
                let line_top = if rich.is_some() { metrics.height } else { runs.len() as f32 * line_height };
                let height = line.line_height_opt.unwrap_or(line_height).max(line_height);
                let baseline = if line.line_height_opt.is_some() { (height - line.max_ascent - line.max_descent) * 0.5 + line.max_ascent } else { baseline_offset };
                let run = LayoutRun {
                    line_i: part_index, text: part, rtl: shaped.rtl, glyphs: &line.glyphs, decorations: &line.decorations,
                    line_y: line_top + baseline, line_top, line_height: height, line_w: line.w,
                };
                let mut glyphs = Vec::new();
                let mut rich_glyphs = Vec::new();
                for glyph in line.glyphs.iter().filter(|g| part[g.start..g.end].chars().any(font_fallback::is_visible)) {
                    let p = glyph.physical((0.0, 0.0), 1.0);
                    glyphs.push((p.cache_key, p.x as f32, p.y as f32));
                    if let (Some(_), Some(maps)) = (rich, &maps) { rich_glyphs.push(RichTextGlyph::from_glyph(glyph, maps)); }
                }
                metrics.height = line_top + height;
                metrics.width = metrics.width.max(line.w);
                metrics.glyph_count += glyphs.len();
                runs.push(CachedRun {
                    line_y: run.line_y, line_w: line.w, source_bytes: source_bytes(&run, byte_offset),
                    rtl: run.rtl, glyphs, edit_line: maps.as_ref().map(|maps| edit_line(&run, maps)), rich_glyphs, inline: Vec::new(),
                });
            }
            byte_offset += part.len();
            scalar_offset += part.chars().count();
        }
        scalar_offset += ending_len;
    }
    metrics.line_count = runs.len();
    let mut seen = HashSet::new();
    missing.retain(|ch| seen.insert(*ch));
    CachedLayout { metrics, preferred_width: None, runs, missing, registered_fonts: true }
}

#[cfg(all(test, feature = "font"))]
mod scene_text_raster_tests {
    use super::*;

    #[test]
    fn scene_glyph_raster_keeps_game_atlas_and_logical_layout_stable() {
        let Ok(gpu) = GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default()) else { return; };
        let mut game_atlas = GlyphAtlas::new(&gpu, 512);
        let mut scene_atlas = GlyphAtlas::new(&gpu, 512);
        let mut engine = TextEngine::new();
        let style = CanvasTextStyle { layout: CanvasTextLayout { line_height_scale: 1.3, vertical: Default::default(), wrap: false, pixel_perfect: false }, fonts: CanvasFontQuery::default() };
        let run = TextRun { text: "Enter text...", font_size: 18.0, font: FontKind::Sans, color: [1.0; 4],
            rect: crate::UiRect { x: 0.25, y: 0.5, width: 120.0, height: 24.0 }, clip: [0.0, 0.0, 120.0, 24.0],
            align: crate::TextAlign::Left, ellipsis: false };
        let before = engine.shape_canvas_cached(run.text, run.font_size, run.font, style, Some(line_width(run)), false);
        let mut game = Vec::new();
        engine.emit_canvas_text_with_fonts(&gpu, &mut game_atlas, run, style, false, &mut game);
        let uploads = game_atlas.upload_count();
        assert!(uploads > 0 && !game.is_empty());

        engine.set_scene_canvas_atlas(Some(&scene_atlas));
        let mut scene = Vec::new();
        engine.emit_scene_canvas_text(&gpu, &mut scene_atlas, run, style, false, 1.25, &mut scene);
        assert_eq!(scene.len(), game.len());
        assert!(scene.iter().zip(&game).any(|(a, b)| a.bounds != b.bounds));
        let scene_uploads = scene_atlas.upload_count();
        let after = engine.shape_canvas_cached(run.text, run.font_size, run.font, style, Some(line_width(run)), false);
        assert!(Arc::ptr_eq(&before, &after));

        let mut game_again = Vec::new();
        engine.emit_canvas_text_with_fonts(&gpu, &mut game_atlas, run, style, false, &mut game_again);
        assert_eq!(game_atlas.upload_count(), uploads);
        for (a, b) in game_again.iter().zip(&game) {
            assert_eq!(a.bounds, b.bounds);
            assert_eq!(a.uv_rect, b.uv_rect);
            assert_eq!(a.clip_rect, b.clip_rect);
        }
        assert_eq!(game_again.len(), game.len());
        scene.clear();
        engine.set_scene_canvas_atlas(Some(&scene_atlas));
        engine.emit_scene_canvas_text(&gpu, &mut scene_atlas, run, style, false, 1.25, &mut scene);
        assert_eq!(scene_atlas.upload_count(), scene_uploads);
        engine.set_scene_canvas_atlas(None);
        assert!(!engine.is_scene_canvas_atlas(&scene_atlas));
    }
}
