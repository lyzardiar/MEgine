//! GPU resource pools: MegaBuffer (shared vertex/index allocator), StagingRing (per-frame upload budget),
//! BindlessTextureTable (DX12 TEXTURE_BINDING_ARRAY), and deterministic OffscreenCaptureTarget.

use crate::GpuDevice;
use me_base::{CookedTexture, CookedTextureFormat, CookedVertex};
use std::num::NonZeroU32;
pub use crate::capture::OffscreenCaptureTarget;

#[derive(Clone, Copy, Debug)]
pub struct MeshAllocation {
    pub vertex_offset_bytes: u64,
    pub vertex_count: u32,
    pub index_offset_bytes: u64,
    pub index_count: u32,
}

pub const SKIN_VERTEX_STRIDE: u64 = 24;
pub const UV2_VERTEX_STRIDE: u64 = 8;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Uv2MeshAllocation {
    pub vertex_offset_bytes: u64,
    pub vertex_count: u32,
}

impl Uv2MeshAllocation {
    pub fn byte_range(self) -> std::ops::Range<u64> {
        self.vertex_offset_bytes..self.vertex_offset_bytes + u64::from(self.vertex_count) * UV2_VERTEX_STRIDE
    }
}

/// Unified GPU Mega-Buffer so draws share one vertex/index binding without thrashing pipeline state.
pub struct MegaBuffer {
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    vertex_cursor: u64,
    initialized_cooked_vertex_end: Option<u64>,
    vertex_capacity: u64,
    index_cursor: u64,
    initialized_index_end: u64,
    index_capacity: u64,
    skin_vertex_buffer: Option<wgpu::Buffer>,
    skin_vertex_cursor: u64,
    uv2_vertex_buffer: Option<wgpu::Buffer>,
    uv2_vertex_cursor: u64,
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
        let shared_vertices = !cfg!(any(target_arch = "wasm32", target_os = "android"))
            && gpu.adapter.get_downlevel_capabilities().flags.contains(wgpu::DownlevelFlags::BASE_VERTEX);
        Self {
            vertex_buffer,
            index_buffer,
            vertex_cursor: 0,
            initialized_cooked_vertex_end: shared_vertices.then_some(0),
            vertex_capacity: vertex_bytes,
            index_cursor: 0,
            initialized_index_end: 0,
            index_capacity: index_bytes,
            skin_vertex_buffer: None,
            skin_vertex_cursor: 0,
            uv2_vertex_buffer: None,
            uv2_vertex_cursor: 0,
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
        // Pack u32 indices without gaps that a prefix binding would need to clear.
        let vertex_end = self.vertex_cursor.checked_add(v_len)?;
        let index_end = self.index_cursor.checked_add(i_bytes.len() as u64)?;
        if vertex_end > self.vertex_capacity || index_end > self.index_capacity {
            return None;
        }
        let alloc = MeshAllocation {
            vertex_offset_bytes: self.vertex_cursor,
            vertex_count: (vertices.len() / vertex_stride.max(1)) as u32,
            index_offset_bytes: self.index_cursor,
            index_count: indices.len() as u32,
        };
        if !vertices.is_empty() {
            gpu.queue
                .write_buffer(&self.vertex_buffer, self.vertex_cursor, vertices);
            let pad_len = (v_len - vertices.len() as u64) as usize;
            if pad_len > 0 {
                const ZEROS: [u8; 16] = [0; 16];
                gpu.queue.write_buffer(
                    &self.vertex_buffer,
                    self.vertex_cursor + vertices.len() as u64,
                    &ZEROS[..pad_len],
                );
            }
        }
        if !i_bytes.is_empty() {
            gpu.queue
                .write_buffer(&self.index_buffer, self.index_cursor, i_bytes);
        }
        self.vertex_cursor = vertex_end;
        // A widened binding must keep every local index inside its original mesh.
        if self.initialized_cooked_vertex_end == Some(alloc.vertex_offset_bytes) && v_len != 0
            && vertex_stride == size_of::<CookedVertex>() && vertices.len() as u64 == v_len
            && v_len == u64::from(alloc.vertex_count) * vertex_stride as u64
            && indices.iter().all(|&index| index < alloc.vertex_count)
        {
            self.initialized_cooked_vertex_end = Some(self.vertex_cursor);
        }
        if self.index_cursor <= self.initialized_index_end && self.index_cursor.is_multiple_of(size_of::<u32>() as u64) {
            self.initialized_index_end = self.initialized_index_end.max(index_end);
        }
        self.index_cursor = index_end;
        Some(alloc)
    }

    /// The contiguous CookedVertex range with mesh-local indices on backends using base vertex.
    pub fn initialized_cooked_vertex_prefix_bytes(&self) -> u64 {
        self.initialized_cooked_vertex_end.unwrap_or(0)
    }

    /// The contiguous uploaded index range inside the current allocation cursor.
    pub fn initialized_index_prefix_bytes(&self) -> u64 {
        self.index_cursor.min(self.initialized_index_end) & !3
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
        let v_bytes: &[u8] = bytemuck::cast_slice(vertices);
        let v_len = (v_bytes.len() as u64).next_multiple_of(16);
        let vertex_end = self.vertex_cursor.checked_add(v_len)?;
        let limit = (self.vertex_capacity / vertex_stride as u64 * SKIN_VERTEX_STRIDE).min(gpu.device.limits().max_buffer_size) & !3;
        let end = skin.byte_range().end;
        let index_bytes = std::mem::size_of_val(indices) as u64;
        let wire_bytes = std::mem::size_of_val(wire_indices) as u64;
        let index_end = self.index_cursor.checked_add(index_bytes)?.checked_add(wire_bytes)?;
        if end > limit || vertex_end > self.vertex_capacity || index_end > self.index_capacity {
            return None;
        }
        // Grow auxiliary stream BEFORE advancing MegaBuffer cursors so failed growth cannot corrupt them.
        if self.skin_vertex_buffer.as_ref().is_none_or(|buffer| end > buffer.size()) {
            let new_size = end.max(64 * 1024).next_power_of_two().min(limit);
            if new_size < end {
                return None;
            }
            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("me-gpu-mega-skin-vertex"),
                size: new_size,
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
        let mesh = self.allocate_mesh(gpu, v_bytes, vertex_stride, indices)?;
        let wire = self.allocate_mesh(gpu, &[], vertex_stride, wire_indices).expect("wire index capacity was reserved");
        let skin_buf = self.skin_vertex_buffer.as_ref()?;
        gpu.queue.write_buffer(skin_buf, skin.vertex_offset_bytes, skin_vertices);
        self.skin_vertex_cursor = end;
        Some((mesh, skin, wire))
    }

    pub fn skin_vertex_buffer(&self) -> Option<&wgpu::Buffer> {
        self.skin_vertex_buffer.as_ref()
    }

    pub fn skin_vertex_bytes_used(&self) -> u64 {
        self.skin_vertex_cursor
    }

    /// Allocate base vertices, optional UV2 lightmap stream, and both index ranges together.
    pub fn allocate_uv2_mesh(
        &mut self, gpu: &GpuDevice, vertices: &[CookedVertex], uv2: &[[f32; 2]], indices: &[u32], wire_indices: &[u32],
    ) -> Option<(MeshAllocation, Uv2MeshAllocation, MeshAllocation)> {
        let count = u32::try_from(vertices.len()).ok()?;
        if count == 0 || uv2.len() != vertices.len() { return None; }
        let uv2_alloc = Uv2MeshAllocation { vertex_offset_bytes: self.uv2_vertex_cursor, vertex_count: count };
        let vertex_stride = std::mem::size_of::<CookedVertex>();
        let v_bytes: &[u8] = bytemuck::cast_slice(vertices);
        let v_len = (v_bytes.len() as u64).next_multiple_of(16);
        let vertex_end = self.vertex_cursor.checked_add(v_len)?;
        let limit = (self.vertex_capacity / vertex_stride as u64 * UV2_VERTEX_STRIDE).min(gpu.device.limits().max_buffer_size) & !3;
        let end = uv2_alloc.byte_range().end;
        let index_end = self.index_cursor.checked_add(std::mem::size_of_val(indices) as u64)?.checked_add(std::mem::size_of_val(wire_indices) as u64)?;
        if end > limit || vertex_end > self.vertex_capacity || index_end > self.index_capacity { return None; }
        // Grow auxiliary stream BEFORE advancing MegaBuffer cursors so failed growth cannot corrupt them.
        if self.uv2_vertex_buffer.as_ref().is_none_or(|b| end > b.size()) {
            let new_size = end.max(16 * 1024).next_power_of_two().min(limit);
            if new_size < end {
                return None;
            }
            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("me-gpu-mega-uv2-vertex"),
                size: new_size,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            if let Some(old) = self.uv2_vertex_buffer.take() {
                let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("grow uv2 vertex buffer") });
                encoder.copy_buffer_to_buffer(&old, 0, &buffer, 0, self.uv2_vertex_cursor);
                gpu.queue.submit([encoder.finish()]);
            }
            self.uv2_vertex_buffer = Some(buffer);
        }
        let mesh = self.allocate_mesh(gpu, v_bytes, vertex_stride, indices)?;
        let wire = self.allocate_mesh(gpu, &[], vertex_stride, wire_indices).expect("wire index capacity was reserved");
        let uv2_buf = self.uv2_vertex_buffer.as_ref()?;
        gpu.queue.write_buffer(uv2_buf, uv2_alloc.vertex_offset_bytes, bytemuck::cast_slice(uv2));
        self.uv2_vertex_cursor = end;
        Some((mesh, uv2_alloc, wire))
    }

    pub fn uv2_vertex_buffer(&self) -> Option<&wgpu::Buffer> { self.uv2_vertex_buffer.as_ref() }
    pub fn uv2_vertex_bytes_used(&self) -> u64 { self.uv2_vertex_cursor }
    pub fn clear_uv2_vertices(&mut self) { self.uv2_vertex_buffer = None; self.uv2_vertex_cursor = 0; }
    pub fn rewind_uv2_allocations(&mut self, uv2_cursor: u64) { self.uv2_vertex_cursor = self.uv2_vertex_cursor.min(uv2_cursor); }

    /// All auxiliary streams are custom assets.
    pub fn clear_skin_vertices(&mut self) {
        self.skin_vertex_buffer = None;
        self.skin_vertex_cursor = 0;
    }

    pub fn reset_cursors(&mut self, vertex_cursor: u64, index_cursor: u64) {
        self.vertex_cursor = vertex_cursor.min(self.vertex_capacity);
        self.index_cursor = index_cursor.min(self.index_capacity);
        if let Some(end) = &mut self.initialized_cooked_vertex_end {
            let stride = size_of::<CookedVertex>() as u64;
            *end = (*end).min(self.vertex_cursor / stride * stride);
        }
    }

    /// Return the offsets reserved by an unpublished mesh upload batch.
    pub fn rewind_mesh_allocations(&mut self, cursors: (u64, u64), skin_cursor: u64) {
        self.reset_cursors(self.vertex_cursor.min(cursors.0), self.index_cursor.min(cursors.1));
        self.skin_vertex_cursor = self.skin_vertex_cursor.min(skin_cursor);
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
    pub(crate) split_sampler_views: bool,
    slots_per_page: u32,
    textures: Vec<(wgpu::Texture, wgpu::TextureView)>,
    pub layout: wgpu::BindGroupLayout,
    pub sampler: wgpu::Sampler,
    pub linear_clamp: wgpu::Sampler,
    pub nearest_clamp: wgpu::Sampler,
    groups: Vec<Option<wgpu::BindGroup>>,
    external_slots: std::collections::BTreeSet<u16>,
    free_external_slots: std::collections::BTreeSet<u16>,
}

impl BindlessTextureTable {
    /// Share the texture handles while isolating slot replacement and bind groups.
    pub fn fork(&self) -> Self {
        Self { identity: std::sync::Arc::new(()), normal_format_revision: self.normal_format_revision,
            split_sampler_views: self.split_sampler_views, slots_per_page: self.slots_per_page, textures: self.textures.clone(),
            layout: self.layout.clone(), sampler: self.sampler.clone(), linear_clamp: self.linear_clamp.clone(),
            nearest_clamp: self.nearest_clamp.clone(), groups: vec![None; self.groups.len()],
            external_slots: self.external_slots.clone(), free_external_slots: self.free_external_slots.clone() }
    }

    pub fn resident_slots(&self) -> impl Iterator<Item = u16> + '_ {
        self.textures.iter().enumerate().skip(1)
            .filter(|(_, (texture, _))| texture != &self.textures[0].0)
            .map(|(slot, _)| slot as u16)
    }

    pub fn retain_slots(&mut self, used: &std::collections::HashSet<u16>) -> Vec<u16> {
        let white = self.textures[0].clone();
        let mut free = Vec::new();
        for (slot, texture) in self.textures.iter_mut().enumerate().skip(1) {
            if used.contains(&(slot as u16)) || self.external_slots.contains(&(slot as u16)) { continue; }
            *texture = white.clone();
            free.push(slot as u16);
        }
        if !free.is_empty() {
            self.groups.fill(None);
            self.normal_format_revision += 1;
        }
        free
    }

    pub fn new(gpu: &GpuDevice, max_textures: u32) -> Self {
        let count = if !gpu.caps.is_software && gpu.caps.supports_bindless_textures && gpu.caps.supports_non_uniform_indexing {
            // Two texture pages share the stage with glyphs, lights, two effect masks and soft clip parameters.
            max_textures.min(gpu.caps.max_binding_array_elements.saturating_sub(5) / 2).max(1)
        } else {
            1
        };

        // GLSL associates each image binding with a single sampler.
        let split_sampler_views = gpu.caps.backend == wgpu::Backend::Gl && count == 1;
        let texture_entry = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: NonZeroU32::new(count).filter(|count| count.get() > 1),
        };
        let mut entries = vec![texture_entry, clamp_sampler_entry(1), clamp_sampler_entry(2), clamp_sampler_entry(3)];
        if split_sampler_views { entries.push(wgpu::BindGroupLayoutEntry { binding: 4, ..texture_entry }); }
        let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-gpu-bindless-tex-layout"), entries: &entries,
        });

        use crate::{SamplerAddressMode as Wrap, SamplerCache, SamplerFilterMode as Filter, SamplerKey};
        let mut samplers = SamplerCache::new();
        let sampler = samplers.get_or_create(gpu, SamplerKey { wrap_u: Wrap::Repeat, wrap_v: Wrap::Repeat, wrap_w: Wrap::Repeat, filter: Filter::Linear, mip_filter: Filter::Linear, anisotropy: 8 });
        let linear_clamp = samplers.get_or_create(gpu, SamplerKey { wrap_u: Wrap::ClampToEdge, wrap_v: Wrap::ClampToEdge, wrap_w: Wrap::ClampToEdge, filter: Filter::Linear, mip_filter: Filter::Linear, anisotropy: 1 });
        let nearest_clamp = samplers.get_or_create(gpu, SamplerKey { wrap_u: Wrap::ClampToEdge, wrap_v: Wrap::ClampToEdge, wrap_w: Wrap::ClampToEdge, filter: Filter::Nearest, mip_filter: Filter::Nearest, anisotropy: 1 });
        let mut table = Self {
            identity: std::sync::Arc::new(()),
            normal_format_revision: 0,
            split_sampler_views,
            slots_per_page: count,
            textures: Vec::new(),
            layout,
            sampler,
            linear_clamp,
            nearest_clamp,
            groups: Vec::new(),
            external_slots: Default::default(),
            free_external_slots: Default::default(),
        };
        // Slot 0 is always 1x1 opaque white fallback.
        table.upload_rgba8(gpu, 1, 1, &[255, 255, 255, 255], true);
        table
    }

    pub fn upload_rgba8(&mut self, gpu: &GpuDevice, width: u32, height: u32, rgba: &[u8], srgb: bool) -> u16 {
        let w = width.max(1);
        let h = height.max(1);
        let format = if srgb {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };
        let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-gpu-rgba8-tex"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let Some(expected) = (w as usize).checked_mul(h as usize).and_then(|n| n.checked_mul(4)) else {
            tracing::warn!(width, height, "upload_rgba8 dimensions overflow");
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            return self.push_texture(tex, view);
        };
        let padded;
        let data: &[u8] = if rgba.len() >= expected {
            &rgba[..expected]
        } else {
            tracing::warn!(width = w, height = h, got = rgba.len(), expected, "upload_rgba8 buffer too short; zero-padding");
            let mut buf = vec![0u8; expected];
            buf[..rgba.len()].copy_from_slice(rgba);
            padded = buf;
            &padded
        };
        gpu.queue.write_texture(
            tex.as_image_copy(),
            data,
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
            CookedTextureFormat::Etc2Rgba8Srgb => (wgpu::TextureFormat::Etc2Rgba8UnormSrgb, 16),
            CookedTextureFormat::Etc2Rgba8Unorm => (wgpu::TextureFormat::Etc2Rgba8Unorm, 16),
            CookedTextureFormat::Astc4x4RgbaSrgb => (wgpu::TextureFormat::Astc { block: wgpu::AstcBlock::B4x4, channel: wgpu::AstcChannel::UnormSrgb }, 16),
            CookedTextureFormat::Astc4x4RgbaUnorm => (wgpu::TextureFormat::Astc { block: wgpu::AstcBlock::B4x4, channel: wgpu::AstcChannel::Unorm }, 16),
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
            let Some(end) = start.checked_add(mip.byte_len as usize) else {
                tracing::warn!(mip_level, offset = mip.offset, byte_len = mip.byte_len, "cooked texture mip range overflow");
                continue;
            };
            if end > cooked.data.len() || mip.width == 0 || mip.height == 0 {
                tracing::warn!(mip_level, start, end, data_len = cooked.data.len(), width = mip.width, height = mip.height, "cooked texture mip out of bounds; skipping");
                continue;
            }
            let bytes_per_row = if block_bytes == 16 {
                mip.width.div_ceil(4) * 16
            } else {
                mip.width * 4
            };
            let rows = if block_bytes == 16 {
                mip.height.div_ceil(4)
            } else {
                mip.height
            };
            let min_bytes = (bytes_per_row as usize).saturating_mul(rows as usize);
            if end - start < min_bytes {
                tracing::warn!(mip_level, got = end - start, min_bytes, "cooked texture mip shorter than row layout; skipping");
                continue;
            }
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
                    rows_per_image: Some(rows),
                },
                // BC, ETC2 and ASTC copies span whole blocks, including the 2x2 and 1x1 mip tail.
                wgpu::Extent3d { width: mip.width, height: mip.height, depth_or_array_layers: 1 }.physical_size(format),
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

    /// Bind a resident texture individually, with the same fallback as a binding page.
    pub fn texture_view(&self, handle: u16) -> &wgpu::TextureView {
        self.textures.get(usize::from(handle)).map_or_else(|| self.white_view(), |(_, view)| view)
    }

    pub fn register_external(&mut self, texture: wgpu::Texture, view: wgpu::TextureView) -> Option<u16> {
        if let Some(slot) = self.free_external_slots.pop_first() {
            self.replace_external(slot, texture, view);
            return Some(slot);
        }
        u16::try_from(self.textures.len()).ok()?;
        let slot = self.push_texture(texture, view);
        self.external_slots.insert(slot);
        Some(slot)
    }

    pub fn replace_external(&mut self, slot: u16, texture: wgpu::Texture, view: wgpu::TextureView) {
        assert_ne!(slot, 0);
        self.textures[usize::from(slot)] = (texture, view);
        let page = self.binding_page(slot);
        self.groups[page] = None;
        self.normal_format_revision += 1;
    }

    pub fn park_external(&mut self, slot: u16) {
        let (white, view) = self.textures[0].clone();
        self.replace_external(slot, white, view);
    }

    pub fn release_external(&mut self, slot: u16) {
        self.park_external(slot);
        self.free_external_slots.insert(slot);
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

    pub(crate) fn page_entries<'a>(&'a self, resource: wgpu::BindingResource<'a>) -> Vec<wgpu::BindGroupEntry<'a>> {
        texture_page_entries(resource, &self.sampler, &self.linear_clamp, &self.nearest_clamp, self.split_sampler_views)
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
                entries: &texture_page_entries(binding, &self.sampler, &self.linear_clamp, &self.nearest_clamp, self.split_sampler_views),
            })
        })
    }
}

fn texture_page_entries<'a>(resource: wgpu::BindingResource<'a>, default: &'a wgpu::Sampler, linear: &'a wgpu::Sampler,
    nearest: &'a wgpu::Sampler, split_sampler_views: bool) -> Vec<wgpu::BindGroupEntry<'a>> {
    let alias = split_sampler_views.then(|| resource.clone());
    let mut entries = vec![
        wgpu::BindGroupEntry { binding: 0, resource },
        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(default) },
        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(linear) },
        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(nearest) },
    ];
    if let Some(resource) = alias { entries.push(wgpu::BindGroupEntry { binding: 4, resource }); }
    entries
}

fn clamp_sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None }
}
