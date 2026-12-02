use cosmic_text::{CacheKey, FontSystem, SwashCache, SwashContent};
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
}

impl RasterCache {
    pub fn new() -> Self {
        Self { swash: SwashCache::new(), glyphs: HashMap::new(), atlas_stamp: None }
    }

    pub fn fetch_or_upload(&mut self, font_system: &mut FontSystem, gpu: &GpuDevice, atlas: &mut GlyphAtlas, key: CacheKey) -> Option<CachedGlyph> {
        let stamp = atlas.cache_stamp();
        if self.atlas_stamp != Some(stamp) {
            self.glyphs.clear();
            self.atlas_stamp = Some(stamp);
        }
        if let Some(&cached) = self.glyphs.get(&key) { return Some(cached); }
        let img = self.swash.get_image(font_system, key).as_ref()?;
        let (w, h) = (img.placement.width, img.placement.height);
        if w == 0 || h == 0 { return None; }
        let rgba = match img.content {
            SwashContent::Mask => {
                let mut out = Vec::with_capacity((w * h * 4) as usize);
                for &a in &img.data { out.extend_from_slice(&[255, 255, 255, a]); }
                out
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
