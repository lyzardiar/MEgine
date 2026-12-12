//! Incremental Skyline dynamic glyph atlas backed by `etagere` (localized GPU sub-uploads,
//! zero full-atlas rebuilds or offscreen blit stalls).

use crate::GpuDevice;
use etagere::{size2, BucketedAtlasAllocator};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ATLAS_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug)]
pub struct GlyphRegion {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub uv_min: [f32; 2],
    pub uv_max: [f32; 2],
}

pub struct GlyphAtlas {
    width: u32,
    height: u32,
    // Frozen glyph atlases are sampled by the same draw path and cannot allocate regions.
    allocator: Option<BucketedAtlasAllocator>,
    cache_stamp: (u64, u64),
    uploads: u64,
    allocation_failures: u64,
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
            allocator: Some(BucketedAtlasAllocator::new(size2(size as i32, size as i32))),
            cache_stamp: (NEXT_ATLAS_ID.fetch_add(1, Ordering::Relaxed), 0),
            uploads: 0,
            allocation_failures: 0,
            texture,
            view,
        }
    }

    /// Freeze the current texels for replay with the same UVs. Frozen atlases reject uploads.
    pub fn read_handle(&self) -> Self {
        Self { width: self.width, height: self.height, allocator: None, cache_stamp: self.cache_stamp, uploads: self.uploads,
            allocation_failures: self.allocation_failures, texture: self.texture.clone(), view: self.view.clone() }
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
        Self { width: self.width, height: self.height, allocator: None, uploads: 0, allocation_failures: 0, cache_stamp: (NEXT_ATLAS_ID.fetch_add(1, Ordering::Relaxed), 0), texture, view }
    }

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
        let Some(alloc) = self.allocator.as_mut()?.allocate(size2((w + 2) as i32, (h + 2) as i32)) else {
            self.allocation_failures += 1;
            return None;
        };
        let x = alloc.rectangle.min.x as u32 + 1;
        let y = alloc.rectangle.min.y as u32 + 1;
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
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
        })
    }

    pub fn upload_count(&self) -> u64 { self.uploads }

    /// Count rejected allocations in this mutable atlas lifetime.
    pub fn allocation_failures(&self) -> u64 { self.allocation_failures }

    pub fn clear(&mut self) {
        if let Some(allocator) = &mut self.allocator {
            allocator.clear();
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
}
