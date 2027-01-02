//! Independent linear normal sampling and the bind group used by wildcard draws.

use super::{OrderedQuad, QuadFilter, QuadMaterial};
use crate::lightmap_2d::MAX_DIRECTIONAL_SLICES;
use crate::{BindlessTextureTable, GpuDevice, LightMap2D, LruCache};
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

const FRAME_BANKS: usize = 3;
const MAX_UNIFORM_SLOTS: usize = 16;
const MAX_GLYPH_BG_CACHE: usize = 4;
const INITIAL_INSTANCE_BYTES: u64 = 256 * 1024;
const MAX_ARENA_BYTES: u64 = 16 * 1024 * 1024;

struct FrameUploadBank {
    uniforms: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
    uniform_cursor: usize,
    instance_buf: Option<wgpu::Buffer>,
    instance_cap: u64,
    instance_cursor: u64,
    epoch: u64,
}

impl Default for FrameUploadBank {
    fn default() -> Self {
        Self {
            uniforms: Vec::new(),
            uniform_cursor: 0,
            instance_buf: None,
            instance_cap: 0,
            instance_cursor: 0,
            epoch: u64::MAX,
        }
    }
}

impl FrameUploadBank {
    fn sync_epoch(&mut self, epoch: u64) {
        if self.epoch != epoch {
            self.epoch = epoch;
            self.uniform_cursor = 0;
            self.instance_cursor = 0;
        }
    }
}

pub(super) struct DynamicQuadPool {
    banks: [FrameUploadBank; FRAME_BANKS],
    glyph_bgs: LruCache<[wgpu::TextureView; 4], wgpu::BindGroup>,
    pub(super) scratch: super::stream::StreamScratch,
}

impl Default for DynamicQuadPool {
    fn default() -> Self {
        Self {
            banks: Default::default(),
            glyph_bgs: LruCache::new(MAX_GLYPH_BG_CACHE),
            scratch: Default::default(),
        }
    }
}

impl DynamicQuadPool {
    pub(super) fn uniform(&mut self, gpu: &GpuDevice, layout: &wgpu::BindGroupLayout, view_proj: Mat4, lightmap: &LightMap2D) -> (wgpu::Buffer, wgpu::BindGroup) {
        let uniform = OrderedUniform { view_proj: view_proj.to_cols_array_2d(), light_stride: [lightmap.layer_stride(), 0, 0, 0], slice_global: lightmap.globals() };
        let epoch = crate::device::current_submit_epoch();
        let bank = &mut self.banks[(epoch as usize) % FRAME_BANKS];
        bank.sync_epoch(epoch);
        let slot = bank.uniform_cursor;
        let allocate = || {
            // Keep uniform slots aligned so replacing an adjacent texture cannot change its allocator padding.
            let alignment = u64::from(gpu.device.limits().min_uniform_buffer_offset_alignment);
            let size = std::mem::size_of::<OrderedUniform>() as u64;
            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("me-gpu-quad-uniform"),
                size: size.next_multiple_of(alignment),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let binding = wgpu::BufferBinding { buffer: &buffer, offset: 0, size: wgpu::BufferSize::new(size) };
            let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("me-gpu-quad-bg"), layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(binding) }],
            });
            (buffer, group)
        };
        if slot >= MAX_UNIFORM_SLOTS {
            let (buffer, group) = allocate();
            gpu.queue.write_buffer(&buffer, 0, bytemuck::bytes_of(&uniform));
            return (buffer, group);
        }
        if slot == bank.uniforms.len() { bank.uniforms.push(allocate()); }
        bank.uniform_cursor = slot + 1;
        let (buffer, group) = &bank.uniforms[slot];
        gpu.queue.write_buffer(buffer, 0, bytemuck::bytes_of(&uniform));
        (buffer.clone(), group.clone())
    }

    pub(super) fn glyph_bind_group(&mut self, gpu: &GpuDevice, layout: &wgpu::BindGroupLayout, views: [&wgpu::TextureView; 4]) -> wgpu::BindGroup {
        self.glyph_bgs
            .get_or_insert_by(
                |cached| cached.iter().zip(views).all(|(a, b)| a == b),
                || {
                    let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("me-gpu-ordered-quad-glyphs"), layout,
                        entries: &[
                            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(views[0]) },
                            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(views[1]) },
                            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(views[2]) },
                            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(views[3]) },
                        ],
                    });
                    (views.map(Clone::clone), bg)
                },
            )
            .clone()
    }

    pub(super) fn upload_instances(&mut self, gpu: &GpuDevice, bytes: &[u8]) -> (wgpu::Buffer, std::ops::Range<u64>) {
        let len = bytes.len() as u64;
        let aligned = (len + 15) & !15;
        let epoch = crate::device::current_submit_epoch();
        let bank = &mut self.banks[(epoch as usize) % FRAME_BANKS];
        bank.sync_epoch(epoch);
        if let Some(buf) = &bank.instance_buf && bank.instance_cursor + len <= bank.instance_cap {
            let offset = bank.instance_cursor;
            bank.instance_cursor += aligned;
            gpu.queue.write_buffer(buf, offset, bytes);
            return (buf.clone(), offset..offset + len);
        }
        if len <= MAX_ARENA_BYTES && bank.instance_cursor + len <= MAX_ARENA_BYTES {
            let cap = (bank.instance_cursor + len).max(INITIAL_INSTANCE_BYTES).next_power_of_two().min(MAX_ARENA_BYTES);
            let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("me-gpu-quad-instances-arena"),
                size: cap,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            gpu.queue.write_buffer(&buf, 0, bytes);
            bank.instance_cap = cap;
            bank.instance_cursor = aligned;
            bank.instance_buf = Some(buf.clone());
            return (buf, 0..len);
        }
        let buf = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("me-gpu-quad-instances"), contents: bytes, usage: wgpu::BufferUsages::VERTEX,
        });
        (buf, 0..len)
    }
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
