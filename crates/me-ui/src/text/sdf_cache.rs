//! Size-independent MTSDF glyph cache and Canvas SDF glyph layout API.

use super::{
    block_y, line_width, line_x, CachedLayout, CanvasTextLayout, CanvasTextStyle, RichTextGlyph,
    TextEngine, TextRun,
};
#[cfg(feature = "font")]
use super::msdf::{CANONICAL_EM_HEIGHT, SDF_PX_RANGE, generate_mtsdf_glyph_with_config};
#[cfg(feature = "font")]
use super::raster::is_synthetic_bold;
#[cfg(feature = "font")]
use cosmic_text::{fontdb, FontSystem};
use me_gpu::{GlyphAtlas, GlyphRegion, GpuDevice};
#[cfg(feature = "font")]
use std::collections::HashMap;

/// Positioned Canvas glyph ready for either `OrderedQuad::sdf_glyph` (`is_sdf == true`)
/// or bitmap `OrderedQuad::glyph` fallback (`is_sdf == false`).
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

#[inline]
fn region_uv_and_clamp(region: GlyphRegion) -> ([f32; 4], [f32; 4]) {
    let [u0, v0] = region.uv_min;
    let [u1, v1] = region.uv_max;
    let du = 0.5 * (u1 - u0) / region.width.max(1) as f32;
    let dv = 0.5 * (v1 - v0) / region.height.max(1) as f32;
    ([u0, v0, u1, v1], [u0 + du, v0 + dv, u1 - du, v1 - dv])
}

#[cfg(feature = "font")]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct SdfGlyphKey {
    font_id: fontdb::ID,
    glyph_id: u16,
    synthetic_bold: bool,
    font_weight: u16,
}

#[cfg(feature = "font")]
#[derive(Clone, Copy, Debug)]
struct CachedSdfGlyph {
    region: GlyphRegion,
    left_em: f32,
    top_em: f32,
    width_em: f32,
    height_em: f32,
    em_scale: f32,
    px_range: f32,
}

/// Separate from `RasterCache` so keys never collide with bitmap `CacheKey` entries.
#[cfg(feature = "font")]
pub(super) struct SdfGlyphCache {
    glyphs: HashMap<SdfGlyphKey, Option<CachedSdfGlyph>>,
    atlas_stamp: Option<(u64, u64)>,
}

#[cfg(feature = "font")]
impl SdfGlyphCache {
    pub(super) fn new() -> Self {
        Self { glyphs: HashMap::new(), atlas_stamp: None }
    }

    fn bind_atlas(&mut self, atlas: &GlyphAtlas) {
        let stamp = atlas.cache_stamp();
        if self.atlas_stamp != Some(stamp) {
            self.glyphs.clear();
            self.atlas_stamp = Some(stamp);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fetch_or_upload(
        &mut self,
        fonts: &mut FontSystem,
        gpu: &GpuDevice,
        atlas: &mut GlyphAtlas,
        font_id: fontdb::ID,
        glyph_id: u16,
        synthetic_bold: bool,
        font_weight: u16,
        em_height: f32,
        px_range: f32,
    ) -> Option<CachedSdfGlyph> {
        self.bind_atlas(atlas);
        let key = SdfGlyphKey { font_id, glyph_id, synthetic_bold, font_weight };
        if let Some(&cached) = self.glyphs.get(&key) {
            match cached {
                Some(entry) => {
                    if atlas.is_region_live(entry.region) {
                        atlas.touch_region(entry.region);
                        return Some(entry);
                    }
                    self.glyphs.remove(&key);
                }
                None => return None,
            }
        }
        let bitmap = fonts
            .db()
            .with_face_data(font_id, |bytes, face_index| {
                generate_mtsdf_glyph_with_config(bytes, face_index, glyph_id, synthetic_bold, font_weight, em_height, px_range)
            })
            .flatten();
        let Some(bitmap) = bitmap else {
            // Permanent miss (whitespace, color emoji, SVG, missing/oversized outline).
            self.glyphs.insert(key, None);
            return None;
        };
        let Some(region) = atlas.allocate_and_upload(gpu, bitmap.width, bitmap.height, &bitmap.rgba) else {
            // Atlas full or frozen: do not cache failure permanently so a future reset recovers.
            return None;
        };
        let inv_em = 1.0 / bitmap.em_scale;
        let cached = CachedSdfGlyph {
            region,
            left_em: bitmap.left,
            top_em: bitmap.top,
            width_em: bitmap.width as f32 * inv_em,
            height_em: bitmap.height as f32 * inv_em,
            em_scale: bitmap.em_scale,
            px_range: bitmap.px_range,
        };
        self.glyphs.insert(key, Some(cached));
        Some(cached)
    }
}

impl TextEngine {
    /// Override canonical SDF generation metrics `(glyph_size, spread)` for one registered Canvas font face.
    /// Zero values fall back to the defaults `(48, 8)`. Clears cached SDF entries so subsequent draws regenerate.
    #[cfg(feature = "font")]
    pub fn set_canvas_font_sdf_config(&mut self, key: crate::CanvasFontFaceKey, glyph_size: u32, spread: u32) {
        self.canvas_registry.set_sdf_config(key, glyph_size, spread);
        self.canvas_sdf.glyphs.clear();
        if let Some(scene) = self.scene_rasters.as_mut() {
            scene.registered_sdf.glyphs.clear();
        }
    }

    /// Layout Canvas text and emit size-independent MTSDF glyph quads when vector
    /// outlines are available, falling back automatically to bitmap quads (`is_sdf: false`)
    /// for color emoji, missing outlines, or builds without SFNT data (`browser-font`).
    pub fn layout_canvas_sdf_glyphs(
        &mut self,
        gpu: &GpuDevice,
        atlas: &mut GlyphAtlas,
        run: TextRun<'_>,
        style: CanvasTextStyle<'_>,
        edit: bool,
        out: &mut Vec<SdfGlyphQuad>,
    ) {
        let rect = run.rect;
        if run.text.is_empty()
            || ![rect.x, rect.y, rect.width, rect.height].into_iter().all(f32::is_finite)
            || rect.width < 1.0
            || rect.height < 1.0
            || !run.font_size.is_finite()
            || run.font_size <= 0.0
        {
            return;
        }
        let width = line_width(run);
        let layout = self.shape_canvas_text(run.text, run.font_size, run.font, style, Some(width), edit);
        self.emit_shaped_canvas_sdf_glyphs(gpu, atlas, run, style.layout, &layout, 1.0, out, |_, color| color);
    }

    /// Emit size-independent MTSDF glyph quads (or bitmap fallback quads when vector outlines
    /// are unavailable) from an already shaped Canvas layout. Mirrors `emit_shaped_canvas_rich_text`:
    /// `paint` receives each glyph's authored color (already tinted by `run.color` alpha).
    #[allow(clippy::too_many_arguments)]
    pub fn emit_shaped_canvas_sdf_glyphs(
        &mut self,
        gpu: &GpuDevice,
        atlas: &mut GlyphAtlas,
        run: TextRun<'_>,
        canvas: CanvasTextLayout,
        layout: &CachedLayout,
        raster_scale: f32,
        out: &mut Vec<SdfGlyphQuad>,
        mut paint: impl FnMut(&RichTextGlyph, [f32; 4]) -> [f32; 4],
    ) {
        let rect = run.rect;
        if ![rect.x, rect.y, rect.width, rect.height].into_iter().all(f32::is_finite)
            || rect.width < 1.0
            || rect.height < 1.0
            || !run.font_size.is_finite()
            || run.font_size <= 0.0
        {
            return;
        }
        let base_y = block_y(run, layout, Some(canvas));
        let scene = self.scene_rasters.as_mut().filter(|scene| scene.atlas_id == atlas.cache_stamp().0);
        #[cfg(feature = "font")]
        let (sdf, raster, fonts, sdf_configs) = if layout.registered_fonts {
            let configs = Some(&self.canvas_registry.sdf_configs_by_id);
            if let Some(scene) = scene {
                (&mut scene.registered_sdf, &mut scene.registered, &mut self.canvas_registry.system, configs)
            } else {
                (&mut self.canvas_sdf, &mut self.canvas_raster, &mut self.canvas_registry.system, configs)
            }
        } else if let Some(scene) = scene {
            (&mut scene.legacy_sdf, &mut scene.legacy, &mut self.legacy_canvas_font_system, None)
        } else {
            (&mut self.legacy_canvas_sdf, &mut self.legacy_canvas_raster, &mut self.legacy_canvas_font_system, None)
        };
        #[cfg(not(feature = "font"))]
        let raster = scene.map_or(&mut self.legacy_canvas_raster, |s| &mut s.legacy);

        for line in &layout.runs {
            let base_x = line_x(run, line.line_w, true);
            for (index, &(ref key, gx, gy)) in line.glyphs.iter().enumerate() {
                let color = line.rich_glyphs.get(index).map_or(run.color, |g| paint(g, g.authored_color(run.color)));
                #[cfg(feature = "font")]
                {
                    let glyph_size = {
                        let s = f32::from_bits(key.font_size_bits);
                        if s.is_finite() && s > 0.0 { s } else { run.font_size }
                    };
                    let (em_height, px_range) = sdf_configs
                        .and_then(|map| map.get(&key.font_id).copied())
                        .map_or((CANONICAL_EM_HEIGHT, SDF_PX_RANGE), |(g, s)| (g as f32, s as f32));
                    let synthetic_bold = is_synthetic_bold(fonts, *key);
                    if let Some(cached) = sdf.fetch_or_upload(
                        fonts, gpu, atlas, key.font_id, key.glyph_id, synthetic_bold, key.font_weight.0, em_height, px_range,
                    ) {
                        let (uv_rect, uv_clamp) = region_uv_and_clamp(cached.region);
                        out.push(SdfGlyphQuad {
                            bounds: [
                                base_x + gx + key.x_bin.as_float() + cached.left_em * glyph_size,
                                base_y + line.line_y + gy + key.y_bin.as_float() - cached.top_em * glyph_size,
                                cached.width_em * glyph_size,
                                cached.height_em * glyph_size,
                            ],
                            uv_rect,
                            uv_clamp,
                            color,
                            clip_rect: run.clip,
                            px_range: cached.px_range,
                            font_size: glyph_size,
                            em_scale: cached.em_scale,
                            is_sdf: true,
                        });
                        continue;
                    }
                    if let Some((cached, gx, logical_per_texel)) = raster.fetch_for_paint(fonts, gpu, atlas, *key, gx, raster_scale) {
                        let (uv_rect, uv_clamp) = region_uv_and_clamp(cached.region);
                        out.push(SdfGlyphQuad {
                            bounds: [
                                base_x + gx + cached.left as f32 * logical_per_texel,
                                base_y + line.line_y + gy - cached.top as f32 * logical_per_texel,
                                cached.region.width as f32 * logical_per_texel,
                                cached.region.height as f32 * logical_per_texel,
                            ],
                            uv_rect,
                            uv_clamp,
                            color,
                            clip_rect: run.clip,
                            px_range: 0.0,
                            font_size: glyph_size,
                            em_scale: 1.0,
                            is_sdf: false,
                        });
                    }
                }
                #[cfg(not(feature = "font"))]
                {
                    if let Some((cached, gx, logical_per_texel)) = raster.fetch_for_paint(gpu, atlas, key, gx, raster_scale) {
                        let (uv_rect, uv_clamp) = region_uv_and_clamp(cached.region);
                        out.push(SdfGlyphQuad {
                            bounds: [
                                base_x + gx + cached.left as f32 * logical_per_texel,
                                base_y + line.line_y + gy - cached.top as f32 * logical_per_texel,
                                cached.region.width as f32 * logical_per_texel,
                                cached.region.height as f32 * logical_per_texel,
                            ],
                            uv_rect,
                            uv_clamp,
                            color,
                            clip_rect: run.clip,
                            px_range: 0.0,
                            font_size: run.font_size,
                            em_scale: 1.0,
                            is_sdf: false,
                        });
                    }
                }
            }
        }
    }
}

#[cfg(all(test, feature = "font"))]
mod tests {
    use super::*;
    use crate::{CanvasFontQuery, CanvasTextLayout, FontKind, TextAlign, UiRect};

    #[test]
    fn sdf_glyph_cache_is_size_independent_and_resets_with_atlas() {
        let Ok(gpu) = GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default()) else { return; };
        let mut atlas = GlyphAtlas::new(&gpu, 512);
        let mut engine = TextEngine::new();
        let style = CanvasTextStyle {
            layout: CanvasTextLayout {
                line_height_scale: 1.25,
                vertical: Default::default(),
                wrap: false,
                pixel_perfect: false,
            },
            fonts: CanvasFontQuery::default(),
        };
        let run_at = |font_size: f32| TextRun {
            text: "ME",
            font_size,
            font: FontKind::Sans,
            color: [1.0; 4],
            rect: UiRect { x: 0.0, y: 0.0, width: 400.0, height: 120.0 },
            clip: [0.0, 0.0, 400.0, 120.0],
            align: TextAlign::Left,
            ellipsis: false,
        };

        let mut small = Vec::new();
        engine.layout_canvas_sdf_glyphs(&gpu, &mut atlas, run_at(16.0), style, false, &mut small);
        assert_eq!(small.len(), 2);
        assert!(small.iter().all(|g| g.is_sdf && g.px_range > 0.0));
        let uploads_after_small = atlas.upload_count();
        assert_eq!(uploads_after_small, 2);

        // Rendering at 4x font size must reuse the exact same SDF atlas entries (zero new uploads).
        let mut large = Vec::new();
        engine.layout_canvas_sdf_glyphs(&gpu, &mut atlas, run_at(64.0), style, false, &mut large);
        assert_eq!(large.len(), 2);
        assert_eq!(atlas.upload_count(), uploads_after_small);
        assert_eq!(small[0].uv_rect, large[0].uv_rect);
        assert!((large[0].bounds[2] / small[0].bounds[2] - 4.0).abs() < 1e-4);

        // Resetting the atlas invalidates cached SDF entries and re-uploads cleanly.
        atlas.reset(&gpu);
        let mut after_reset = Vec::new();
        engine.layout_canvas_sdf_glyphs(&gpu, &mut atlas, run_at(24.0), style, false, &mut after_reset);
        assert_eq!(after_reset.len(), 2);
        assert!(atlas.upload_count() > uploads_after_small);
    }
}
