//! GPU 2D-Array material texture bank (`albedo` sRGB + `normal` linear) for `me-render`.
//!
//! Layer 0 is pre-initialized to solid white albedo `(255,255,255,255)` and flat tangent normal
//! `(128,128,255,255)` so untextured draws sample cleanly with zero shader branching.

use me_gpu::{wgpu, GpuDevice};

pub const MAT_TEX_SIZE: u32 = 512;
pub const MAT_TEX_MAX_LAYERS: u32 = 64;

pub struct MaterialTextureBank {
    pub albedo_texture: wgpu::Texture,
    pub albedo_view: wgpu::TextureView,
    pub normal_texture: wgpu::Texture,
    pub normal_view: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
    next_albedo_layer: u32,
    next_normal_layer: u32,
}

impl MaterialTextureBank {
    pub fn new(gpu: &GpuDevice) -> Self {
        let size = wgpu::Extent3d {
            width: MAT_TEX_SIZE,
            height: MAT_TEX_SIZE,
            depth_or_array_layers: MAT_TEX_MAX_LAYERS,
        };
        let albedo_texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-render-albedo-array"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let normal_texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-render-normal-array"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view_desc = wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        };
        let albedo_view = albedo_texture.create_view(&view_desc);
        let normal_view = normal_texture.create_view(&view_desc);

        let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("me-render-material-sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let white = vec![255u8; (MAT_TEX_SIZE * MAT_TEX_SIZE * 4) as usize];
        upload_layer(gpu, &albedo_texture, 0, &white);

        let mut flat_n = Vec::with_capacity((MAT_TEX_SIZE * MAT_TEX_SIZE * 4) as usize);
        for _ in 0..(MAT_TEX_SIZE * MAT_TEX_SIZE) {
            flat_n.extend_from_slice(&[128, 128, 255, 255]);
        }
        upload_layer(gpu, &normal_texture, 0, &flat_n);

        Self {
            albedo_texture,
            albedo_view,
            normal_texture,
            normal_view,
            sampler,
            next_albedo_layer: 1,
            next_normal_layer: 1,
        }
    }

    pub fn upload_albedo_rgba(&mut self, gpu: &GpuDevice, w: u32, h: u32, rgba: &[u8]) -> u32 {
        if self.next_albedo_layer >= MAT_TEX_MAX_LAYERS || w == 0 || h == 0 {
            return 0;
        }
        let layer = self.next_albedo_layer;
        self.next_albedo_layer += 1;
        let resized = resample_rgba_to_square(w, h, rgba, MAT_TEX_SIZE);
        upload_layer(gpu, &self.albedo_texture, layer, &resized);
        layer
    }

    pub fn upload_normal_rgba(&mut self, gpu: &GpuDevice, w: u32, h: u32, rgba: &[u8]) -> u32 {
        if self.next_normal_layer >= MAT_TEX_MAX_LAYERS || w == 0 || h == 0 {
            return 0;
        }
        let layer = self.next_normal_layer;
        self.next_normal_layer += 1;
        let resized = resample_rgba_to_square(w, h, rgba, MAT_TEX_SIZE);
        upload_layer(gpu, &self.normal_texture, layer, &resized);
        layer
    }

    pub fn albedo_count(&self) -> u32 {
        self.next_albedo_layer
    }

    pub fn normal_count(&self) -> u32 {
        self.next_normal_layer
    }
}

fn upload_layer(gpu: &GpuDevice, texture: &wgpu::Texture, layer: u32, rgba: &[u8]) {
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: 0,
                y: 0,
                z: layer,
            },
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(MAT_TEX_SIZE * 4),
            rows_per_image: Some(MAT_TEX_SIZE),
        },
        wgpu::Extent3d {
            width: MAT_TEX_SIZE,
            height: MAT_TEX_SIZE,
            depth_or_array_layers: 1,
        },
    );
}

fn resample_rgba_to_square(sw: u32, sh: u32, src: &[u8], dst: u32) -> Vec<u8> {
    let expected = (sw * sh * 4) as usize;
    if sw == dst && sh == dst && src.len() >= expected {
        return src[..expected].to_vec();
    }
    let mut out = vec![255u8; (dst * dst * 4) as usize];
    if src.len() < expected {
        return out;
    }
    for y in 0..dst {
        let sy = ((y as u64 * sh as u64) / dst as u64).min((sh - 1) as u64) as u32;
        for x in 0..dst {
            let sx = ((x as u64 * sw as u64) / dst as u64).min((sw - 1) as u64) as u32;
            let si = ((sy * sw + sx) * 4) as usize;
            let di = ((y * dst + x) * 4) as usize;
            out[di..di + 4].copy_from_slice(&src[si..si + 4]);
        }
    }
    out
}
