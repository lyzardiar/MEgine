//! GPU resource pools: MegaBuffer (shared vertex/index allocator), StagingRing (per-frame upload budget),
//! BindlessTextureTable (DX12 TEXTURE_BINDING_ARRAY), and deterministic OffscreenCaptureTarget.

use crate::{GpuDevice, GpuError};
use me_asset::{CookedTexture, CookedTextureFormat, CookedVertex};
use std::num::NonZeroU32;
use std::sync::mpsc;

#[derive(Clone, Copy, Debug)]
pub struct MeshAllocation {
    pub vertex_offset_bytes: u64,
    pub vertex_count: u32,
    pub index_offset_bytes: u64,
    pub index_count: u32,
}

pub const SKIN_VERTEX_STRIDE: u64 = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkinMeshAllocation {
    pub vertex_offset_bytes: u64,
    pub vertex_count: u32,
}

impl SkinMeshAllocation {
    pub fn byte_range(self) -> std::ops::Range<u64> {
        self.vertex_offset_bytes..self.vertex_offset_bytes + u64::from(self.vertex_count) * SKIN_VERTEX_STRIDE
    }
}

/// Unified GPU Mega-Buffer so draws share one vertex/index binding without thrashing pipeline state.
pub struct MegaBuffer {
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    vertex_cursor: u64,
    vertex_capacity: u64,
    index_cursor: u64,
    index_capacity: u64,
    skin_vertex_buffer: Option<wgpu::Buffer>,
    skin_vertex_cursor: u64,
}

impl MegaBuffer {
    pub fn new(gpu: &GpuDevice, vertex_bytes: u64, index_bytes: u64) -> Self {
        let vertex_buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-gpu-mega-vertex"),
            size: vertex_bytes,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let index_buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-gpu-mega-index"),
            size: index_bytes,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            vertex_buffer,
            index_buffer,
            vertex_cursor: 0,
            vertex_capacity: vertex_bytes,
            index_cursor: 0,
            index_capacity: index_bytes,
            skin_vertex_buffer: None,
            skin_vertex_cursor: 0,
        }
    }

    pub fn allocate_mesh(
        &mut self,
        gpu: &GpuDevice,
        vertices: &[u8],
        vertex_stride: usize,
        indices: &[u32],
    ) -> Option<MeshAllocation> {
        let v_len = (vertices.len() as u64).next_multiple_of(16);
        let i_bytes = bytemuck::cast_slice(indices);
        let i_len = (i_bytes.len() as u64).next_multiple_of(16);

        if self.vertex_cursor + v_len > self.vertex_capacity
            || self.index_cursor + i_len > self.index_capacity
        {
            return None;
        }
        let alloc = MeshAllocation {
            vertex_offset_bytes: self.vertex_cursor,
            vertex_count: (vertices.len() / vertex_stride.max(1)) as u32,
            index_offset_bytes: self.index_cursor,
            index_count: indices.len() as u32,
        };
        gpu.queue
            .write_buffer(&self.vertex_buffer, self.vertex_cursor, vertices);
        gpu.queue
            .write_buffer(&self.index_buffer, self.index_cursor, i_bytes);
        self.vertex_cursor += v_len;
        self.index_cursor += i_len;
        Some(alloc)
    }

    pub fn cursors(&self) -> (u64, u64) {
        (self.vertex_cursor, self.index_cursor)
    }

    /// Allocate both vertex streams and both index ranges together. No cursor advances on failure.
    pub fn allocate_skinned_mesh(
        &mut self, gpu: &GpuDevice, vertices: &[CookedVertex], skin_vertices: &[u8], indices: &[u32], wire_indices: &[u32],
    ) -> Option<(MeshAllocation, SkinMeshAllocation, MeshAllocation)> {
        let count = u32::try_from(vertices.len()).ok()?;
        if count == 0 || skin_vertices.len() as u64 != u64::from(count) * SKIN_VERTEX_STRIDE {
            return None;
        }
        let skin = SkinMeshAllocation { vertex_offset_bytes: self.skin_vertex_cursor, vertex_count: count };
        let vertex_stride = std::mem::size_of::<CookedVertex>();
        let limit = (self.vertex_capacity / vertex_stride as u64 * SKIN_VERTEX_STRIDE).min(gpu.device.limits().max_buffer_size) & !3;
        let end = skin.byte_range().end;
        let index_bytes = (std::mem::size_of_val(indices) as u64).next_multiple_of(16);
        let wire_bytes = (std::mem::size_of_val(wire_indices) as u64).next_multiple_of(16);
        if end > limit || self.index_cursor + index_bytes + wire_bytes > self.index_capacity {
            return None;
        }
        let mesh = self.allocate_mesh(gpu, bytemuck::cast_slice(vertices), vertex_stride, indices)?;
        let wire = self.allocate_mesh(gpu, &[], vertex_stride, wire_indices).expect("wire index capacity was reserved");
        if self.skin_vertex_buffer.as_ref().is_none_or(|buffer| end > buffer.size()) {
            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("me-gpu-mega-skin-vertex"),
                size: end.max(64 * 1024).next_power_of_two().min(limit),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            if let Some(old) = self.skin_vertex_buffer.take() {
                let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("grow skin vertex buffer") });
                encoder.copy_buffer_to_buffer(&old, 0, &buffer, 0, self.skin_vertex_cursor);
                gpu.queue.submit([encoder.finish()]);
            }
            self.skin_vertex_buffer = Some(buffer);
        }
        gpu.queue.write_buffer(self.skin_vertex_buffer.as_ref().unwrap(), skin.vertex_offset_bytes, skin_vertices);
        self.skin_vertex_cursor = end;
        Some((mesh, skin, wire))
    }

    pub fn skin_vertex_buffer(&self) -> Option<&wgpu::Buffer> {
        self.skin_vertex_buffer.as_ref()
    }

    pub fn skin_vertex_bytes_used(&self) -> u64 {
        self.skin_vertex_cursor
    }

    /// All auxiliary streams are custom assets.
    pub fn clear_skin_vertices(&mut self) {
        self.skin_vertex_buffer = None;
        self.skin_vertex_cursor = 0;
    }

    pub fn reset_cursors(&mut self, vertex_cursor: u64, index_cursor: u64) {
        self.vertex_cursor = vertex_cursor.min(self.vertex_capacity);
        self.index_cursor = index_cursor.min(self.index_capacity);
    }
}

/// Enforces a strict per-frame GPU streaming upload budget (default 16 MiB/frame) to prevent hitches.
pub struct StagingRing {
    budget_bytes_per_frame: u64,
    uploaded_this_frame: u64,
}

impl StagingRing {
    pub fn new(budget_bytes_per_frame: u64) -> Self {
        Self {
            budget_bytes_per_frame,
            uploaded_this_frame: 0,
        }
    }

    pub fn begin_frame(&mut self) {
        self.uploaded_this_frame = 0;
    }

    pub fn remaining_budget(&self) -> u64 {
        self.budget_bytes_per_frame
            .saturating_sub(self.uploaded_this_frame)
    }

    pub fn try_consume_budget(&mut self, bytes: u64) -> bool {
        if self.uploaded_this_frame + bytes > self.budget_bytes_per_frame && self.uploaded_this_frame > 0 {
            return false;
        }
        self.uploaded_this_frame += bytes;
        true
    }
}

/// Manages resident GPU textures & exposes a DX12 `TEXTURE_BINDING_ARRAY` bind group (slot 0 = white fallback).
pub struct BindlessTextureTable {
    pub(crate) identity: std::sync::Arc<()>,
    pub(crate) normal_format_revision: u64,
    slots_per_page: u32,
    textures: Vec<(wgpu::Texture, wgpu::TextureView)>,
    pub layout: wgpu::BindGroupLayout,
    pub sampler: wgpu::Sampler,
    pub linear_clamp: wgpu::Sampler,
    pub nearest_clamp: wgpu::Sampler,
    groups: Vec<Option<wgpu::BindGroup>>,
}

impl BindlessTextureTable {
    pub fn new(gpu: &GpuDevice, max_textures: u32) -> Self {
        let count = if !gpu.caps.is_software && gpu.caps.supports_bindless_textures && gpu.caps.supports_non_uniform_indexing {
            // Two texture pages share the stage with the glyph atlas and light array.
            max_textures.min(gpu.caps.max_binding_array_elements.saturating_sub(2) / 2).max(1)
        } else {
            1
        };

        let layout = gpu
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("me-gpu-bindless-tex-layout"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: if count > 1 {
                            NonZeroU32::new(count)
                        } else {
                            None
                        },
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    clamp_sampler_entry(2),
                    clamp_sampler_entry(3),
                ],
            });

        let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("me-gpu-default-sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });

        let clamp = |label, filter, mipmap_filter| gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some(label), mag_filter: filter, min_filter: filter, mipmap_filter, ..Default::default()
        });
        let mut table = Self {
            identity: std::sync::Arc::new(()),
            normal_format_revision: 0,
            slots_per_page: count,
            textures: Vec::new(),
            layout,
            sampler,
            linear_clamp: clamp("me-gpu-linear-clamp", wgpu::FilterMode::Linear, wgpu::MipmapFilterMode::Linear),
            nearest_clamp: clamp("me-gpu-nearest-clamp", wgpu::FilterMode::Nearest, wgpu::MipmapFilterMode::Nearest),
            groups: Vec::new(),
        };
        // Slot 0 is always 1x1 opaque white fallback.
        table.upload_rgba8(gpu, 1, 1, &[255, 255, 255, 255], true);
        table
    }

    pub fn upload_rgba8(&mut self, gpu: &GpuDevice, width: u32, height: u32, rgba: &[u8], srgb: bool) -> u16 {
        let format = if srgb {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };
        let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-gpu-rgba8-tex"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue.write_texture(
            tex.as_image_copy(),
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        self.push_texture(tex, view)
    }

    pub fn upload_cooked(&mut self, gpu: &GpuDevice, cooked: &CookedTexture) -> u16 {
        let (texture, view) = Self::cooked_texture(gpu, cooked);
        self.push_texture(texture, view)
    }

    /// Refresh an existing asset while preserving the slot referenced by draw packets.
    pub fn replace_cooked(&mut self, gpu: &GpuDevice, slot: u16, cooked: &CookedTexture) -> bool {
        let index = usize::from(slot);
        if slot == 0 || index >= self.textures.len() { return false; }
        let was_linear = self.is_linear_normal(slot);
        self.textures[index] = Self::cooked_texture(gpu, cooked);
        if was_linear != self.is_linear_normal(slot) { self.normal_format_revision += 1; }
        let page = self.binding_page(slot);
        self.groups[page] = None;
        true
    }

    fn cooked_texture(gpu: &GpuDevice, cooked: &CookedTexture) -> (wgpu::Texture, wgpu::TextureView) {
        let (format, block_bytes) = match cooked.format {
            CookedTextureFormat::Bc7RgbaSrgb => (wgpu::TextureFormat::Bc7RgbaUnormSrgb, 16u32),
            CookedTextureFormat::Bc7RgbaUnorm => (wgpu::TextureFormat::Bc7RgbaUnorm, 16u32),
            CookedTextureFormat::Bc5RgUnorm => (wgpu::TextureFormat::Bc5RgUnorm, 16u32),
            CookedTextureFormat::Rgba8Srgb => (wgpu::TextureFormat::Rgba8UnormSrgb, 4u32),
            CookedTextureFormat::Rgba8Unorm => (wgpu::TextureFormat::Rgba8Unorm, 4u32),
        };
        let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-gpu-cooked-tex"),
            size: wgpu::Extent3d {
                width: if block_bytes == 16 { cooked.width.max(4) } else { cooked.width.max(1) },
                height: if block_bytes == 16 { cooked.height.max(4) } else { cooked.height.max(1) },
                depth_or_array_layers: 1,
            },
            mip_level_count: cooked.mips.len().max(1) as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (mip_level, mip) in cooked.mips.iter().enumerate() {
            let start = mip.offset as usize;
            let end = start + mip.byte_len as usize;
            let bytes_per_row = if block_bytes == 16 {
                mip.width.div_ceil(4) * 16
            } else {
                mip.width * 4
            };
            gpu.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: mip_level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &cooked.data[start..end],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(if block_bytes == 16 {
                        mip.height.div_ceil(4)
                    } else {
                        mip.height
                    }),
                },
                wgpu::Extent3d {
                    width: mip.width,
                    height: mip.height,
                    depth_or_array_layers: 1,
                },
            );
        }
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        (tex, view)
    }

    fn push_texture(&mut self, texture: wgpu::Texture, view: wgpu::TextureView) -> u16 {
        let Ok(id) = u16::try_from(self.textures.len()) else {
            tracing::warn!("quad texture table is full");
            return 0;
        };
        self.textures.push((texture, view));
        let page = self.binding_page(id);
        if self.groups.len() <= page {
            self.groups.resize_with(page + 1, || None);
        }
        self.groups[page] = None;
        id
    }

    pub fn slots_per_page(&self) -> u32 {
        self.slots_per_page
    }

    pub(crate) fn white_view(&self) -> &wgpu::TextureView {
        &self.textures[0].1
    }

    pub(crate) fn is_linear_normal(&self, handle: u16) -> bool {
        self.textures.get(usize::from(handle)).is_some_and(|(texture, _)| texture.format() == wgpu::TextureFormat::Rgba8Unorm)
    }

    /// GPU binding page for a texture handle. Missing handles resolve to the white fallback.
    pub fn binding_page(&self, texture: u16) -> usize {
        let id = usize::from(texture);
        if id >= self.textures.len() {
            return 0;
        }
        if self.slots_per_page == 1 { id } else { id.saturating_sub(1) / (self.slots_per_page as usize - 1) }
    }

    pub(crate) fn batch_slot(&self, texture: u16) -> u32 {
        if texture == 0 || usize::from(texture) >= self.textures.len() || self.slots_per_page == 1 {
            0
        } else {
            1 + (u32::from(texture) - 1) % (self.slots_per_page - 1)
        }
    }

    pub fn bind_group(&mut self, gpu: &GpuDevice) -> &wgpu::BindGroup {
        self.page_bind_group(gpu, 0)
    }

    pub(crate) fn page_bind_group(&mut self, gpu: &GpuDevice, page: usize) -> &wgpu::BindGroup {
        self.groups[page].get_or_insert_with(|| {
            let fallback = &self.textures[0].1;
            let views;
            let binding = if self.slots_per_page > 1 {
                let page_len = self.slots_per_page as usize - 1;
                views = std::iter::once(fallback).chain((1 + page * page_len..1 + (page + 1) * page_len)
                    .map(|i| self.textures.get(i).map_or(fallback, |t| &t.1))).collect::<Vec<_>>();
                wgpu::BindingResource::TextureViewArray(&views)
            } else {
                wgpu::BindingResource::TextureView(&self.textures[page].1)
            };
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("me-gpu-quad-texture-page"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: binding },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.linear_clamp) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.nearest_clamp) },
                ],
            })
        })
    }
}

fn clamp_sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None }
}

/// Offscreen render target ONLY for explicit headless `render.capture` & golden verification
/// (live editor viewports NEVER read pixels back to CPU!).
pub struct OffscreenCaptureTarget {
    pub width: u32,
    pub height: u32,
    pub format: wgpu::TextureFormat,
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    padded_bytes_per_row: u32,
    readback_buffer: wgpu::Buffer,
}

impl OffscreenCaptureTarget {
    pub fn new(gpu: &GpuDevice, width: u32, height: u32) -> Self {
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-gpu-capture-target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let padded_bytes_per_row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let readback_buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-gpu-capture-readback"),
            size: padded_bytes_per_row as u64 * height as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self {
            width,
            height,
            format,
            texture,
            view,
            padded_bytes_per_row,
            readback_buffer,
        }
    }

    pub fn readback_rgba8(&self, gpu: &GpuDevice) -> Result<Vec<u8>, GpuError> {
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("me-gpu-capture-copy"),
            });
        enc.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &self.readback_buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.padded_bytes_per_row),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        gpu.queue.submit(Some(enc.finish()));

        let slice = self.readback_buffer.slice(..);
        let (tx, rx) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        rx.recv()
            .map_err(|e| GpuError::Readback(e.to_string()))?
            .map_err(|e| GpuError::Readback(format!("{e:?}")))?;

        let mapped = slice
            .get_mapped_range()
            .map_err(|e| GpuError::Readback(e.to_string()))?;
        let row_bytes = (self.width * 4) as usize;
        let mut rgba = Vec::with_capacity(row_bytes * self.height as usize);
        for y in 0..self.height as usize {
            let start = y * self.padded_bytes_per_row as usize;
            rgba.extend_from_slice(&mapped[start..start + row_bytes]);
        }
        drop(mapped);
        self.readback_buffer.unmap();
        Ok(rgba)
    }
}
