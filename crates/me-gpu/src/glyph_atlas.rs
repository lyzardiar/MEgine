//! Incremental Skyline dynamic glyph atlas backed by `etagere` (localized GPU sub-uploads,
//! zero full-atlas rebuilds or offscreen blit stalls).

use crate::GpuDevice;
use etagere::{size2, AllocId, AtlasAllocator};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ATLAS_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug)]
struct LiveSlot {
    alloc_id: AllocId,
    last_used_frame: u64,
    generation: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct GlyphRegion {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub uv_min: [f32; 2],
    pub uv_max: [f32; 2],
    generation: u64,
}

pub struct GlyphAtlas {
    width: u32,
    height: u32,
    // Frozen glyph atlases are sampled by the same draw path and cannot allocate regions.
    allocator: Option<AtlasAllocator>,
    frame_index: u64,
    next_slot_generation: u64,
    live_slots: HashMap<(u32, u32), LiveSlot>,
    evictions: u64,
    cache_stamp: (u64, u64),
    uploads: u64,
    allocation_failures: u64,
    upload_scratch: Vec<u8>,
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
}

impl GlyphAtlas {
    pub fn new(gpu: &GpuDevice, size: u32) -> Self {
        let size = size.clamp(512, 4096);
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-gpu-glyph-atlas"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            width: size,
            height: size,
            allocator: Some(AtlasAllocator::new(size2(size as i32, size as i32))),
            frame_index: 1,
            next_slot_generation: 1,
            live_slots: HashMap::new(),
            evictions: 0,
            cache_stamp: (NEXT_ATLAS_ID.fetch_add(1, Ordering::Relaxed), 0),
            uploads: 0,
            allocation_failures: 0,
            upload_scratch: Vec::new(),
            texture,
            view,
        }
    }

    /// Freeze the current texels for replay with the same UVs. Frozen atlases reject uploads.
    pub fn read_handle(&self) -> Self {
        Self { width: self.width, height: self.height, allocator: None, frame_index: 1, next_slot_generation: self.next_slot_generation, live_slots: HashMap::new(), evictions: self.evictions,
            cache_stamp: self.cache_stamp, uploads: self.uploads, allocation_failures: self.allocation_failures,
            upload_scratch: Vec::new(),
            texture: self.texture.clone(), view: self.view.clone() }
    }

    pub fn snapshot(&self, gpu: &GpuDevice) -> Self {
        let size = self.texture.size();
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-gpu-frozen-glyph-atlas"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.texture.format(),
            usage: self.texture.usage(),
            view_formats: &[],
        });
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("me-gpu-freeze-glyphs") });
        encoder.copy_texture_to_texture(self.texture.as_image_copy(), texture.as_image_copy(), size);
        // Flush existing glyph uploads ahead of the copy and order future live uploads after it.
        gpu.queue.submit(Some(encoder.finish()));
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self { width: self.width, height: self.height, allocator: None, frame_index: 1, next_slot_generation: self.next_slot_generation, live_slots: HashMap::new(), evictions: 0,
            uploads: 0, allocation_failures: 0, upload_scratch: Vec::new(), cache_stamp: (NEXT_ATLAS_ID.fetch_add(1, Ordering::Relaxed), 0), texture, view }
    }

    /// Advance the frame stamp used for automatic LRU eviction. No-op on frozen atlases.
    pub fn begin_frame(&mut self) {
        if self.allocator.is_some() {
            self.frame_index = self.frame_index.saturating_add(1);
        }
    }

    /// Returns true if `region` is still allocated in this atlas (always true on frozen atlases).
    pub fn is_region_live(&self, region: GlyphRegion) -> bool {
        if self.allocator.is_none() {
            return true;
        }
        self.live_slots
            .get(&(region.x, region.y))
            .is_some_and(|slot| slot.generation == region.generation)
    }

    /// Mark `region` as used in the current frame so LRU eviction skips it. No-op on frozen atlases.
    pub fn touch_region(&mut self, region: GlyphRegion) {
        if self.allocator.is_none() {
            return;
        }
        if let Some(slot) = self.live_slots.get_mut(&(region.x, region.y))
            && slot.generation == region.generation
        {
            slot.last_used_frame = self.frame_index;
        }
    }

    pub fn eviction_count(&self) -> u64 { self.evictions }

    pub fn allocate_and_upload(
        &mut self,
        gpu: &GpuDevice,
        w: u32,
        h: u32,
        rgba: &[u8],
    ) -> Option<GlyphRegion> {
        if w == 0 || h == 0 {
            return None;
        }
        if self.allocator.is_none() {
            return None;
        }
        let Some(required_bytes) = (w as usize).checked_mul(h as usize).and_then(|px| px.checked_mul(4)) else {
            self.allocation_failures += 1;
            return None;
        };
        if w.saturating_add(2) > self.width || h.saturating_add(2) > self.height || rgba.len() < required_bytes {
            self.allocation_failures += 1;
            return None;
        }
        let req_size = size2((w + 2) as i32, (h + 2) as i32);
        let allocator = self.allocator.as_mut().expect("checked allocator is Some");
        let alloc = match allocator.allocate(req_size) {
            Some(alloc) => alloc,
            None => {
                let mut stale: Vec<((u32, u32), u64)> = self
                    .live_slots
                    .iter()
                    .filter(|(_, slot)| slot.last_used_frame < self.frame_index)
                    .map(|(&key, slot)| (key, slot.last_used_frame))
                    .collect();
                stale.sort_unstable_by_key(|&(_, frame)| frame);
                let mut found = None;
                for (key, _) in stale {
                    if let Some(slot) = self.live_slots.remove(&key) {
                        allocator.deallocate(slot.alloc_id);
                        self.evictions += 1;
                        if let Some(alloc) = allocator.allocate(req_size) {
                            found = Some(alloc);
                            break;
                        }
                    }
                }
                match found {
                    Some(alloc) => alloc,
                    None => {
                        self.allocation_failures += 1;
                        return None;
                    }
                }
            }
        };
        let x = alloc.rectangle.min.x as u32 + 1;
        let y = alloc.rectangle.min.y as u32 + 1;
        let generation = self.next_slot_generation;
        self.next_slot_generation = self.next_slot_generation.wrapping_add(1).max(1);
        self.live_slots.insert((x, y), LiveSlot { alloc_id: alloc.id, last_used_frame: self.frame_index, generation });
        let pad_w = w + 2;
        let pad_h = h + 2;
        let row_bytes = (w as usize) * 4;
        let pad_row_bytes = (pad_w as usize) * 4;
        let padded_bytes = pad_row_bytes * (pad_h as usize);
        self.upload_scratch.clear();
        self.upload_scratch.resize(padded_bytes, 0);
        for row in 0..h as usize {
            let src_start = row * row_bytes;
            let dst_start = (row + 1) * pad_row_bytes + 4;
            self.upload_scratch[dst_start..dst_start + row_bytes]
                .copy_from_slice(&rgba[src_start..src_start + row_bytes]);
        }
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x: x - 1, y: y - 1, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            &self.upload_scratch,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(pad_w * 4),
                rows_per_image: Some(pad_h),
            },
            wgpu::Extent3d {
                width: pad_w,
                height: pad_h,
                depth_or_array_layers: 1,
            },
        );
        self.uploads += 1;
        let inv_w = 1.0 / self.width as f32;
        let inv_h = 1.0 / self.height as f32;
        Some(GlyphRegion {
            x,
            y,
            width: w,
            height: h,
            uv_min: [x as f32 * inv_w, y as f32 * inv_h],
            uv_max: [(x + w) as f32 * inv_w, (y + h) as f32 * inv_h],
            generation,
        })
    }

    pub fn upload_count(&self) -> u64 { self.uploads }

    /// Count rejected allocations in this mutable atlas lifetime.
    pub fn allocation_failures(&self) -> u64 { self.allocation_failures }

    pub fn clear(&mut self) {
        if let Some(allocator) = &mut self.allocator {
            allocator.clear();
            self.live_slots.clear();
            self.cache_stamp.1 += 1;
        }
    }

    /// Identifies the atlas and the current lifetime of allocated UV regions.
    pub fn cache_stamp(&self) -> (u64, u64) { self.cache_stamp }

    /// Discard live allocations and clear their texels before the next upload.
    pub fn reset(&mut self, gpu: &GpuDevice) {
        if self.allocator.is_none() { return; }
        self.clear();
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("me-gpu-reset-glyphs") });
        {
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("me-gpu-reset-glyphs"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
        }
        gpu.queue.submit(Some(encoder.finish()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GpuDeviceConfig, OffscreenCaptureTarget, TextQuadInstance, UiTextRenderer};

    #[test]
    fn glyph_atlas_reset_clears_live_texels_and_preserves_frozen_replay() {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
        let mut atlas = GlyphAtlas::new(&gpu, 512);
        let region = atlas.allocate_and_upload(&gpu, 8, 8, &[255; 8 * 8 * 4]).unwrap();
        let quad = TextQuadInstance {
            bounds: [0.0, 0.0, 8.0, 8.0],
            uv_rect: [region.uv_min[0], region.uv_min[1], region.uv_max[0], region.uv_max[1]],
            color: [1.0; 4],
            clip_rect: [0.0, 0.0, 8.0, 8.0],
        };
        let renderer = UiTextRenderer::new(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb, 1);
        let capture = |atlas: &GlyphAtlas| {
            let target = OffscreenCaptureTarget::new(&gpu, 8, 8);
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            renderer.render(&gpu, &mut encoder, &target.view, [8, 8], atlas, &[quad]);
            gpu.queue.submit(Some(encoder.finish()));
            target.readback_rgba8(&gpu).unwrap()
        };
        let before = capture(&atlas);
        assert!(before.chunks_exact(4).any(|rgba| rgba[3] == 255));
        let mut frozen = atlas.snapshot(&gpu);
        let frozen_stamp = frozen.cache_stamp();
        frozen.reset(&gpu);
        assert_eq!(frozen.cache_stamp(), frozen_stamp);
        assert!(frozen.allocate_and_upload(&gpu, 1, 1, &[255; 4]).is_none());
        atlas.reset(&gpu);
        assert!(capture(&atlas).into_iter().all(|component| component == 0));
        let reused = atlas.allocate_and_upload(&gpu, 8, 8, &[128; 8 * 8 * 4]).unwrap();
        assert_eq!((reused.x, reused.y), (region.x, region.y));
        assert!(capture(&frozen) == before, "frozen replay changed after a live reset and upload");
    }

    #[test]
    fn glyph_atlas_lru_evicts_stale_slots_and_rejects_oversized_requests() {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
        let mut atlas = GlyphAtlas::new(&gpu, 512);
        let tile = vec![255u8; 126 * 126 * 4];
        let mut regions = Vec::new();
        // 512x512 holds 4x4 slots of (126 + 2) = 128px.
        for _ in 0..16 {
            regions.push(atlas.allocate_and_upload(&gpu, 126, 126, &tile).expect("slot fits"));
        }
        let oldest = regions[0];
        atlas.begin_frame();
        for &r in &regions[1..] {
            atlas.touch_region(r);
        }
        let replacement = atlas.allocate_and_upload(&gpu, 126, 126, &tile).expect("evicts stale slot");
        assert!(atlas.eviction_count() >= 1);
        assert!(!atlas.is_region_live(oldest));
        assert!(atlas.is_region_live(replacement));
        assert!(atlas.is_region_live(regions[1]));

        let frozen = atlas.read_handle();
        assert!(frozen.is_region_live(oldest));

        let failures_before = atlas.allocation_failures();
        assert!(atlas.allocate_and_upload(&gpu, 2048, 2048, &[]).is_none());
        assert_eq!(atlas.allocation_failures(), failures_before + 1);
    }
}
