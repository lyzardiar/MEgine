//! GPU runtime support for baked `Rgba16Float` lightmap arrays and `BakedLightmap3D`.

use me_ecs::Component;
use me_gpu::{GpuDevice, wgpu};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

/// Per-entity lightmap reference into the renderer's `Rgba16Float` lightmap texture array.
#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct BakedLightmap3D {
    pub enabled: bool,
    pub slice: u32,
    pub uv_scale: [f32; 2],
    pub uv_offset: [f32; 2],
    pub intensity: f32,
    /// `0 = IndirectOnly`, `1 = FullBaked`.
    pub mode: u8,
}

impl Default for BakedLightmap3D {
    fn default() -> Self {
        Self {
            enabled: true,
            slice: 0,
            uv_scale: [1.0, 1.0],
            uv_offset: [0.0, 0.0],
            intensity: 1.0,
            mode: 0,
        }
    }
}

impl BakedLightmap3D {
    pub fn gpu_uv_st(&self) -> [f32; 4] {
        [self.uv_scale[0], self.uv_scale[1], self.uv_offset[0], self.uv_offset[1]]
    }

    pub fn gpu_params(&self, max_slices: u32) -> [f32; 4] {
        let active = self.enabled && max_slices > 0 && self.slice < max_slices;
        [
            if active { 1.0 } else { 0.0 },
            self.slice as f32,
            if self.mode >= 1 { 1.0 } else { 0.0 },
            if self.intensity.is_finite() { self.intensity.max(0.0) } else { 1.0 },
        ]
    }
}

/// Manages the renderer's resident `Rgba16Float` `texture_2d_array` bound at `@binding(19)`.
pub struct LightmapTextureBank {
    _default_tex: wgpu::Texture,
    default_view: wgpu::TextureView,
    atlas_tex: Option<wgpu::Texture>,
    atlas_view: Option<wgpu::TextureView>,
    resolution: u32,
    slice_count: u32,
    generation: u64,
}

impl LightmapTextureBank {
    pub fn new(gpu: &GpuDevice) -> Self {
        let tex = create_array_tex(gpu, "me-render-lightmap-default", 1, 1);
        let zero_rgba16f = [0u16; 4];
        gpu.queue.write_texture(
            tex.as_image_copy(),
            bytemuck::cast_slice(&zero_rgba16f),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(8), rows_per_image: Some(1) },
            wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        );
        let view = tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        Self {
            _default_tex: tex,
            default_view: view,
            atlas_tex: None,
            atlas_view: None,
            resolution: 1,
            slice_count: 0,
            generation: 0,
        }
    }

    pub fn view(&self) -> &wgpu::TextureView {
        self.atlas_view.as_ref().unwrap_or(&self.default_view)
    }

    pub fn resolution(&self) -> u32 { self.resolution }
    pub fn slice_count(&self) -> u32 { self.slice_count }
    pub fn generation(&self) -> u64 { self.generation }

    pub fn upload_rgba16f(&mut self, gpu: &GpuDevice, resolution: u32, slices: &[Vec<u16>]) {
        if resolution == 0 || slices.is_empty() {
            self.clear();
            return;
        }
        let max_dim = gpu.device.limits().max_texture_dimension_2d.max(1);
        let res = resolution.min(max_dim);
        let expected = (res as usize) * (res as usize) * 4;
        if slices.iter().any(|s| s.len() != expected) {
            tracing::warn!(resolution = res, expected, "lightmap slice length mismatch; skipping upload");
            return;
        }
        let count = slices.len() as u32;
        let tex = create_array_tex(gpu, "me-render-lightmap-atlas", res, count);
        for (layer, pixels) in slices.iter().enumerate() {
            gpu.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: 0, y: 0, z: layer as u32 },
                    aspect: wgpu::TextureAspect::All,
                },
                bytemuck::cast_slice(pixels),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(res * 8),
                    rows_per_image: Some(res),
                },
                wgpu::Extent3d { width: res, height: res, depth_or_array_layers: 1 },
            );
        }
        let view = tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        self.atlas_tex = Some(tex);
        self.atlas_view = Some(view);
        self.resolution = res;
        self.slice_count = count;
        self.generation = self.generation.wrapping_add(1);
    }

    pub fn clear(&mut self) {
        if self.atlas_tex.is_some() || self.slice_count != 0 {
            self.atlas_tex = None;
            self.atlas_view = None;
            self.resolution = 1;
            self.slice_count = 0;
            self.generation = self.generation.wrapping_add(1);
        }
    }
}

fn create_array_tex(gpu: &GpuDevice, label: &str, resolution: u32, layers: u32) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: resolution, height: resolution, depth_or_array_layers: layers.max(1) },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}
