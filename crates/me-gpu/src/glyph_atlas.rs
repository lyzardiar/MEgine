//! Incremental Skyline dynamic glyph atlas backed by `etagere` (localized GPU sub-uploads,
//! zero full-atlas rebuilds or offscreen blit stalls).

use crate::GpuDevice;
use etagere::{size2, BucketedAtlasAllocator};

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
    allocator: BucketedAtlasAllocator,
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
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            width: size,
            height: size,
            allocator: BucketedAtlasAllocator::new(size2(size as i32, size as i32)),
            texture,
            view,
        }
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
        let alloc = self.allocator.allocate(size2((w + 2) as i32, (h + 2) as i32))?;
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

    pub fn clear(&mut self) {
        self.allocator.clear();
    }

    /// Copy the sampled texels in queue order. The frozen atlas is used only for drawing.
    pub fn snapshot(&self, gpu: &GpuDevice) -> Self {
        let size = self.texture.size();
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("frame debugger frozen glyph atlas"), size,
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: self.texture.format(), usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_texture(self.texture.as_image_copy(), texture.as_image_copy(), size);
        gpu.queue.submit(Some(encoder.finish()));
        let view = texture.create_view(&Default::default());
        Self { width: self.width, height: self.height, allocator: BucketedAtlasAllocator::new(size2(self.width as i32, self.height as i32)), texture, view }
    }
}
