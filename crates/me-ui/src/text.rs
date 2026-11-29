//! Multi-script CJK/Latin/Emoji text shaping + glyph rasterization via `cosmic-text`,
//! with layout-run caching so steady-state editor frames do ZERO re-shaping (<0.05ms/frame).

use crate::tree::UiRect;
use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache};
use me_gpu::{GlyphAtlas, GlyphRegion, GpuDevice, TextQuadInstance};
use std::collections::HashMap;

const MAX_LAYOUT_CACHE_ENTRIES: usize = 2048;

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
}

#[derive(Clone, Debug)]
struct CachedRun {
    line_y: f32,
    line_w: f32,
    glyphs: Vec<(cosmic_text::CacheKey, f32, f32)>,
}

#[derive(Clone, Debug)]
struct CachedLayout {
    line_height: f32,
    runs: Vec<CachedRun>,
}

pub struct TextEngine {
    font_system: FontSystem,
    swash_cache: SwashCache,
    glyph_cache: HashMap<GlyphCacheKey, CachedGlyph>,
    layout_cache: HashMap<LayoutKey, CachedLayout>,
}

impl Default for TextEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TextEngine {
    pub fn new() -> Self {
        Self {
            font_system: FontSystem::new(),
            swash_cache: SwashCache::new(),
            glyph_cache: HashMap::new(),
            layout_cache: HashMap::new(),
        }
    }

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

    fn shape_cached(
        &mut self,
        text: &str,
        font_size: f32,
        max_w: f32,
        max_h: f32,
    ) -> CachedLayout {
        let key = LayoutKey {
            text: text.to_owned(),
            font_size_q: (font_size * 10.0).round() as u32,
            max_width_q: max_w.round() as u32,
            max_height_q: max_h.round() as u32,
        };
        if let Some(hit) = self.layout_cache.get(&key) {
            return hit.clone();
        }
        if self.layout_cache.len() >= MAX_LAYOUT_CACHE_ENTRIES {
            self.layout_cache.clear();
        }

        let line_height = (font_size * 1.35).max(font_size + 2.0);
        let mut buffer = Buffer::new(&mut self.font_system, Metrics::new(font_size, line_height));
        buffer.set_size(Some(max_w.max(16.0)), Some(max_h.max(line_height)));
        buffer.set_text(
            text,
            &Attrs::new().family(Family::SansSerif),
            Shaping::Advanced,
            None,
        );
        buffer.shape_until_scroll(&mut self.font_system, false);

        let mut runs = Vec::new();
        for run in buffer.layout_runs() {
            let mut glyphs = Vec::with_capacity(run.glyphs.len());
            for g in run.glyphs {
                let phys = g.physical((0.0, 0.0), 1.0);
                glyphs.push((phys.cache_key, phys.x as f32, phys.y as f32));
            }
            runs.push(CachedRun {
                line_y: run.line_y,
                line_w: run.line_w,
                glyphs,
            });
        }
        let layout = CachedLayout { line_height, runs };
        self.layout_cache.insert(key, layout.clone());
        layout
    }

    /// Shape text (O(1) cached after first frame), upload missing glyphs, and emit `TextQuadInstance`s.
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
        if text.is_empty() || rect.width < 4.0 || rect.height < 4.0 {
            return;
        }
        let layout = self.shape_cached(text, font_size, (rect.width - 4.0).max(16.0), rect.height);
        let total_h = (layout.runs.len().max(1) as f32) * layout.line_height;
        let base_y = if center_in_rect {
            rect.y + ((rect.height - total_h) * 0.5).max(0.0)
        } else {
            rect.y + ((rect.height - total_h) * 0.5).clamp(2.0, 6.0)
        };

        for run in &layout.runs {
            let base_x = if center_in_rect {
                rect.x + ((rect.width - run.line_w) * 0.5).max(2.0)
            } else {
                rect.x + 6.0
            };
            for &(cache_key, gx, gy) in &run.glyphs {
                if let Some(cached) = self.fetch_or_upload(gpu, atlas, cache_key) {
                    let x = (base_x + gx + cached.left as f32).round();
                    let y = (base_y + run.line_y + gy - cached.top as f32).round();
                    out_quads.push(TextQuadInstance {
                        bounds: [x, y, cached.region.width as f32, cached.region.height as f32],
                        uv_rect: [
                            cached.region.uv_min[0],
                            cached.region.uv_min[1],
                            cached.region.uv_max[0],
                            cached.region.uv_max[1],
                        ],
                        color,
                        clip_rect: clip,
                    });
                }
            }
        }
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
