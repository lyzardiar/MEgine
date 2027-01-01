use cosmic_text::{CacheKey, FontSystem, SwashCache, SwashContent, Weight};
use me_gpu::{GlyphAtlas, GlyphRegion, GpuDevice};
use std::collections::HashMap;

#[derive(Clone, Copy)]
pub(super) struct CachedGlyph {
    pub region: GlyphRegion,
    pub left: i32,
    pub top: i32,
}

pub(super) struct RasterCache {
    swash: SwashCache,
    glyphs: HashMap<CacheKey, CachedGlyph>,
    atlas_stamp: Option<(u64, u64)>,
    generation: u64,
}

impl RasterCache {
    pub fn new() -> Self {
        Self { swash: SwashCache::new(), glyphs: HashMap::new(), atlas_stamp: None, generation: 0 }
    }

    pub fn fetch_for_paint(&mut self, fonts: &mut FontSystem, gpu: &GpuDevice, atlas: &mut GlyphAtlas, key: CacheKey, x: f32, scale: f32) -> Option<(CachedGlyph, f32, f32)> {
        let size = f32::from_bits(key.font_size_bits) * scale;
        if scale > 1.0 && size <= atlas.texture.width().min(atlas.texture.height()) as f32 {
            // Keep the shaped glyph identity and re-bin its horizontal position in raster pixels.
            let position = (x + key.x_bin.as_float()) * scale;
            let (scaled, raster_x, _) = CacheKey::new(key.font_id, key.glyph_id, size, (position, 0.0), key.font_weight, key.flags);
            if let Some(glyph) = self.fetch_or_upload(fonts, gpu, atlas, scaled) {
                return Some((glyph, raster_x as f32 / scale, scale.recip()));
            }
        }
        self.fetch_or_upload(fonts, gpu, atlas, key).map(|glyph| (glyph, x, 1.0))
    }

    /// Invalidate both lookup paths on every switch, including A -> B -> A.
    pub(super) fn bind_atlas(&mut self, atlas: &GlyphAtlas) -> u64 {
        let stamp = atlas.cache_stamp();
        if self.atlas_stamp != Some(stamp) {
            self.glyphs.clear();
            self.atlas_stamp = Some(stamp);
            self.generation = self.generation.wrapping_add(1);
        }
        self.generation
    }

    pub(super) fn fetch_or_upload(&mut self, font_system: &mut FontSystem, gpu: &GpuDevice, atlas: &mut GlyphAtlas, key: CacheKey) -> Option<CachedGlyph> {
        self.bind_atlas(atlas);
        if let Some(&cached) = self.glyphs.get(&key) {
            if atlas.is_region_live(cached.region) {
                atlas.touch_region(cached.region);
                return Some(cached);
            }
            self.glyphs.remove(&key);
        }
        let img = self.swash.get_image(font_system, key).as_ref()?;
        let (mut w, h) = (img.placement.width, img.placement.height);
        if w == 0 || h == 0 { return None; }
        let rgba = match img.content {
            SwashContent::Mask => {
                let (width, rgba) = mask_rgba(font_system, key, w, &img.data);
                w = width;
                rgba
            }
            SwashContent::Color => img.data.clone(),
            SwashContent::SubpixelMask => {
                let mut out = Vec::with_capacity((w * h * 4) as usize);
                for rgb in img.data.as_chunks::<3>().0 {
                    let a = ((rgb[0] as u16 + rgb[1] as u16 + rgb[2] as u16) / 3) as u8;
                    out.extend_from_slice(&[255, 255, 255, a]);
                }
                out
            }
        };
        let region = atlas.allocate_and_upload(gpu, w, h, &rgba)?;
        let cached = CachedGlyph { region, left: img.placement.left, top: img.placement.top };
        self.glyphs.insert(key, cached);
        Some(cached)
    }
}

// Swash applies the weight axis of variable fonts. A static regular face has
// no such axis, so extend its monochrome coverage without changing the advance.
// CacheKey includes both requested weight and raster size, including scaled paints.
pub(super) fn is_synthetic_bold(fonts: &mut FontSystem, key: CacheKey) -> bool {
    key.font_weight.0 >= Weight::BOLD.0
        && fonts.db().face(key.font_id).is_some_and(|face| face.weight.0 < Weight::BOLD.0)
        && fonts.get_font(key.font_id, key.font_weight).is_some_and(|font| {
            font.as_swash().variations().find_by_tag(u32::from_be_bytes(*b"wght")).is_none()
        })
}

pub(super) fn mask_rgba(fonts: &mut FontSystem, key: CacheKey, width: u32, alpha: &[u8]) -> (u32, Vec<u8>) {
    if !is_synthetic_bold(fonts, key) {
        let mut rgba = Vec::with_capacity(alpha.len() * 4);
        for &a in alpha { rgba.extend_from_slice(&[255, 255, 255, a]); }
        return (width, rgba);
    }
    let spread = ((f32::from_bits(key.font_size_bits) / 24.0).round() as u32).clamp(1, 8);
    let out_width = width + spread;
    let mut rgba = Vec::with_capacity(alpha.len() / width as usize * out_width as usize * 4);
    for row in alpha.chunks_exact(width as usize) {
        for x in 0..out_width as usize {
            let range = x.saturating_sub(spread as usize)..(x + 1).min(row.len());
            let a = row[range].iter().copied().max().unwrap_or_default();
            rgba.extend_from_slice(&[255, 255, 255, a]);
        }
    }
    (out_width, rgba)
}
