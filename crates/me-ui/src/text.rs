//! Multi-script CJK/Latin/Emoji text shaping + glyph rasterization via `cosmic-text`
//! uploading incrementally into `me_gpu::GlyphAtlas`.

use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache};
use me_gpu::{GlyphAtlas, GlyphRegion, GpuDevice};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug)]
pub struct ShapedTextMetrics {
    pub width: f32,
    pub height: f32,
    pub glyph_count: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
struct GlyphCacheKey {
    cache_key: cosmic_text::CacheKey,
}

pub struct TextEngine {
    font_system: FontSystem,
    swash_cache: SwashCache,
    glyph_cache: HashMap<GlyphCacheKey, GlyphRegion>,
}

impl Default for TextEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TextEngine {
    pub fn new() -> Self {
        // `FontSystem::new()` automatically loads system CJK / Latin / Emoji fallback chains on Windows.
        Self {
            font_system: FontSystem::new(),
            swash_cache: SwashCache::new(),
            glyph_cache: HashMap::new(),
        }
    }

    /// Measure shaped multi-script text (CJK + English + IME preedit) within `max_width`.
    pub fn measure(&mut self, text: &str, font_size: f32, max_width: f32) -> ShapedTextMetrics {
        let line_height = (font_size * 1.35).max(font_size + 2.0);
        let mut buffer = Buffer::new(&mut self.font_system, Metrics::new(font_size, line_height));
        buffer.set_size(Some(max_width.max(16.0)), None);
        buffer.set_text(
            text,
            &Attrs::new().family(Family::SansSerif),
            Shaping::Advanced,
            None,
        );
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
        }
    }

    /// Rasterize any uncached glyphs into `me_gpu::GlyphAtlas` (incremental Skyline packing).
    pub fn ensure_glyphs_in_atlas(
        &mut self,
        gpu: &GpuDevice,
        atlas: &mut GlyphAtlas,
        text: &str,
        font_size: f32,
        max_width: f32,
    ) -> usize {
        let line_height = (font_size * 1.35).max(font_size + 2.0);
        let mut buffer = Buffer::new(&mut self.font_system, Metrics::new(font_size, line_height));
        buffer.set_size(Some(max_width.max(16.0)), None);
        buffer.set_text(
            text,
            &Attrs::new().family(Family::SansSerif),
            Shaping::Advanced,
            None,
        );
        buffer.shape_until_scroll(&mut self.font_system, false);

        let mut uploaded = 0usize;
        for run in buffer.layout_runs() {
            for glyph in run.glyphs {
                let phys = glyph.physical((0.0, 0.0), 1.0);
                let key = GlyphCacheKey {
                    cache_key: phys.cache_key,
                };
                if self.glyph_cache.contains_key(&key) {
                    continue;
                }
                if let Some(img) = self
                    .swash_cache
                    .get_image(&mut self.font_system, phys.cache_key)
                {
                    let w = img.placement.width;
                    let h = img.placement.height;
                    if w == 0 || h == 0 {
                        continue;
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
                    if let Some(region) = atlas.allocate_and_upload(gpu, w, h, &rgba) {
                        self.glyph_cache.insert(key, region);
                        uploaded += 1;
                    }
                }
            }
        }
        uploaded
    }
}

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
}
