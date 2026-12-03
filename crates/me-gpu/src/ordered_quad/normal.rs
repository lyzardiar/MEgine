//! Independent linear normal sampling and the bind group used by wildcard draws.

use super::{OrderedQuad, QuadFilter, QuadMaterial};
use crate::lightmap_2d::MAX_DIRECTIONAL_SLICES;
use crate::{BindlessTextureTable, GpuDevice, LightMap2D};
use bytemuck::{Pod, Zeroable};
use me_base::{Mat4, Vec3};
use wgpu::util::DeviceExt;

const ENABLED: u32 = 1 << 8;
const FLIP_X: u32 = 1 << 9;
const FLIP_Y: u32 = 1 << 10;

/// A resolved linear Sprite normal sample. UV endpoints already include any sampling flip.
/// With a texel origin, the endpoints and clamp are in local texels instead of normalized UV.
#[derive(Clone, Copy, Debug)]
pub struct QuadNormal {
    pub texture: u16,
    pub uv_rect: [f32; 4],
    pub uv_clamp: [f32; 4],
    pub filter: QuadFilter,
    pub texel_origin: Option<[u32; 2]>,
    pub scale: f32,
    /// UV flip signs for the tangent basis. The geometry already includes transform mirrors.
    pub flip: [bool; 2],
}

impl OrderedQuad {
    /// Attach independent normal geometry. Directional sampling also requires a light slice.
    pub fn with_sprite_normal(mut self, normal: QuadNormal) -> Self {
        let material = &mut self.instance.material;
        material.normal_params = [0; 4];
        if normal.texture != 0 && normal.scale.is_finite() && normal.scale > 0.0 {
            let (filter, origin) = match normal.texel_origin {
                Some([x, y]) if x <= u16::MAX.into() && y <= u16::MAX.into() => (QuadMaterial::NEAREST_TEXEL, x | (y << 16)),
                Some(_) => return self,
                None => (normal.filter as u32, 0),
            };
            let [flip_x, flip_y] = normal.flip;
            let flags = filter | ENABLED | (u32::from(flip_x) * FLIP_X) | (u32::from(flip_y) * FLIP_Y);
            material.normal_uv_rect = normal.uv_rect;
            material.normal_uv_clamp = normal.uv_clamp;
            material.normal_params = [u32::from(normal.texture), flags, origin, normal.scale.min(2.0).to_bits()];
        }
        self
    }

    /// Whether this lit Sprite requests directional lighting from a resolved normal sample.
    pub fn has_active_normal(&self) -> bool { self.instance.material.normal_texture().is_some() }

    /// Candidate geometry for choosing the world light field, before a light slice is assigned.
    pub fn normal_world_bounds(&self, textures: &BindlessTextureTable) -> Option<(Vec3, [Vec3; 2])> {
        let instance = &self.instance;
        let material = &instance.material;
        (material.texture().is_some_and(|slot| slot != 0) && material.color[3] > 0.0
            && material.normal_params[1] & ENABLED != 0 && textures.is_linear_normal(material.normal_params[0] as u16))
            .then(|| (instance.origin.into(), [instance.axis_x.into(), instance.axis_y.into()]))
    }
}

impl QuadMaterial {
    fn normal_texture(&self) -> Option<u16> {
        (self.texture().is_some() && self.kind_texture_filter[2] & Self::LIGHT_ENABLED != 0 && self.normal_params[1] & ENABLED != 0)
            .then_some(self.normal_params[0] as u16)
    }

    pub(super) fn resolve_normal_page(&mut self, textures: &BindlessTextureTable) -> Option<usize> {
        let handle = self.normal_texture()?;
        if !textures.is_linear_normal(handle) {
            self.normal_params[1] &= !ENABLED;
            return None;
        }
        self.normal_params[0] = textures.batch_slot(handle);
        Some(textures.binding_page(handle))
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct OrderedUniform {
    view_proj: [[f32; 4]; 4],
    light_stride: [u32; 4],
    slice_global: [[f32; 4]; MAX_DIRECTIONAL_SLICES],
}

pub(super) fn ordered_uniform(gpu: &GpuDevice, layout: &wgpu::BindGroupLayout, view_proj: Mat4, lightmap: &LightMap2D) -> (wgpu::Buffer, wgpu::BindGroup) {
    let uniform = OrderedUniform { view_proj: view_proj.to_cols_array_2d(), light_stride: [lightmap.layer_stride(), 0, 0, 0], slice_global: lightmap.globals() };
    let buffer = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("me-gpu-quad-uniform"), contents: bytemuck::bytes_of(&uniform), usage: wgpu::BufferUsages::UNIFORM,
    });
    let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("me-gpu-quad-bg"), layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
    });
    (buffer, group)
}

#[derive(Clone, Copy)]
pub(super) struct NormalPages<'a> {
    pub directional: bool,
    pub fallback: &'a wgpu::BindGroup,
}

impl NormalPages<'_> {
    pub(super) fn bind(self, gpu: &GpuDevice, textures: &mut BindlessTextureTable, pass: &mut wgpu::RenderPass<'_>, page: Option<usize>) {
        let group = page.filter(|_| self.directional).map_or(self.fallback, |page| textures.page_bind_group(gpu, page));
        pass.set_bind_group(3, group, &[]);
    }
}

pub(super) fn flat_normal_group(gpu: &GpuDevice, textures: &BindlessTextureTable) -> wgpu::BindGroup {
    let size = wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 };
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("me-gpu-flat-sprite-normal"), size, mip_level_count: 1, sample_count: 1,
        dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8Unorm, view_formats: &[],
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
    });
    gpu.queue.write_texture(texture.as_image_copy(), &[128, 128, 255, 255], wgpu::TexelCopyBufferLayout::default(), size);
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let array = (textures.slots_per_page() > 1).then(|| vec![&view; textures.slots_per_page() as usize]);
    let resource = array.as_deref().map_or(wgpu::BindingResource::TextureView(&view), wgpu::BindingResource::TextureViewArray);
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("me-gpu-flat-sprite-normal"), layout: &textures.layout,
        entries: &textures.page_entries(resource),
    })
}
