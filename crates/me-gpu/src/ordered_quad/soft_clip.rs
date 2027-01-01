//! Variable-length Canvas clip chains in an unfiltered texture for GLES and WebGPU.

use super::{CanvasMask, CanvasStencilState, OrderedQuadRenderer, OrderedQuadStats, SharedBindings, draw_instances};
use crate::projected_quad::ProjectedTriangleInstance;
use crate::{BindlessTextureTable, CanvasSoftClip, GpuDevice, OrderedDrawObserver, ProjectedQuad, wgpu};
use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct SoftTriangle {
    triangle: ProjectedTriangleInstance,
    range: [u32; 3],
}

pub(super) fn texture_binding() -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, count: None,
        ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false } }
}

#[derive(Default)]
struct ParameterPage<'a> {
    rows: Vec<[f32; 4]>,
    last_chain: Option<(&'a [CanvasSoftClip], u32)>,
}

const FRAME_BANKS: usize = 3;
const MAX_SOFT_CLIP_SLOTS: usize = 32;
const MAX_UNIFORM_BIND_GROUPS: usize = 4;

struct SoftClipSlot {
    width: u32,
    height: u32,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    bind_groups: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
}

impl SoftClipSlot {
    fn capacity(&self) -> u64 { u64::from(self.width) * u64::from(self.height) }

    fn bind_group(&mut self, gpu: &GpuDevice, layout: &wgpu::BindGroupLayout, uniform: &wgpu::Buffer) -> wgpu::BindGroup {
        if let Some(pos) = self.bind_groups.iter().position(|(buf, _)| buf == uniform) {
            let entry = self.bind_groups.remove(pos);
            let bg = entry.1.clone();
            self.bind_groups.push(entry);
            return bg;
        }
        let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-gpu-canvas-soft-clips"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.view) },
            ],
        });
        if self.bind_groups.len() >= MAX_UNIFORM_BIND_GROUPS {
            self.bind_groups.remove(0);
        }
        self.bind_groups.push((uniform.clone(), bg.clone()));
        bg
    }
}

struct SoftClipBank {
    epoch: u64,
    slots: Vec<SoftClipSlot>,
    cursor: usize,
}

impl Default for SoftClipBank {
    fn default() -> Self {
        Self { epoch: u64::MAX, slots: Vec::new(), cursor: 0 }
    }
}

impl SoftClipBank {
    fn sync_epoch(&mut self, epoch: u64) {
        if self.epoch != epoch {
            self.epoch = epoch;
            self.cursor = 0;
        }
    }
}

#[derive(Default)]
pub(super) struct SoftClipPool {
    banks: [SoftClipBank; FRAME_BANKS],
    reuses: u64,
}

impl SoftClipPool {
    fn create_slot(gpu: &GpuDevice, rows_len: u32, max_dimension: u32) -> SoftClipSlot {
        let width = if rows_len >= max_dimension {
            max_dimension
        } else {
            rows_len.max(64).next_power_of_two().min(max_dimension)
        };
        let height = rows_len.div_ceil(width).max(1);
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-gpu-canvas-soft-clip-parameters"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        SoftClipSlot { width, height, texture, view, bind_groups: Vec::new() }
    }

    fn upload(
        &mut self,
        gpu: &GpuDevice,
        layout: &wgpu::BindGroupLayout,
        max_dimension: u32,
        uniform: &wgpu::Buffer,
        rows: &mut Vec<[f32; 4]>,
    ) -> wgpu::BindGroup {
        let required = rows.len() as u32;
        let required_u64 = u64::from(required);
        let epoch = crate::device::current_submit_epoch();
        let bank = &mut self.banks[(epoch as usize) % FRAME_BANKS];
        bank.sync_epoch(epoch);
        let slot_index = bank.cursor;
        bank.cursor += 1;

        let mut upload_to = |slot: &mut SoftClipSlot| -> wgpu::BindGroup {
            let upload_h = required.div_ceil(slot.width);
            rows.resize(slot.width as usize * upload_h as usize, [0.0; 4]);
            let copy_size = wgpu::Extent3d { width: slot.width, height: upload_h, depth_or_array_layers: 1 };
            gpu.queue.write_texture(
                slot.texture.as_image_copy(),
                bytemuck::cast_slice(rows),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(slot.width * 16),
                    rows_per_image: Some(upload_h),
                },
                copy_size,
            );
            slot.bind_group(gpu, layout, uniform)
        };

        if slot_index >= MAX_SOFT_CLIP_SLOTS {
            let mut transient = Self::create_slot(gpu, required, max_dimension);
            return upload_to(&mut transient);
        }
        if slot_index == bank.slots.len() {
            bank.slots.push(Self::create_slot(gpu, required, max_dimension));
        } else if bank.slots[slot_index].capacity() < required_u64 {
            bank.slots[slot_index] = Self::create_slot(gpu, required, max_dimension);
        } else {
            self.reuses += 1;
        }
        upload_to(&mut bank.slots[slot_index])
    }

    pub(super) fn reuses(&self) -> u64 { self.reuses }
}

impl<'a> ParameterPage<'a> {
    fn chain_offset(&self, clips: &[CanvasSoftClip]) -> Option<u32> {
        self.last_chain.filter(|(chain, _)| std::ptr::eq(*chain, clips)).map(|(_, offset)| offset)
    }

    fn fits(&self, clips: &[CanvasSoftClip], capacity: usize) -> bool {
        let new_clips = if self.chain_offset(clips).is_some() { 0 } else { clips.len() };
        new_clips < capacity.saturating_sub(self.rows.len()) / 2
    }

    fn push(&mut self, [[x, y], [xx, xy], [yx, yy]]: [[f32; 2]; 3], clips: &'a [CanvasSoftClip]) -> [u32; 3] {
        let transform = self.rows.len() as u32;
        self.rows.extend([[x, y, xx, xy], [yx, yy, 0.0, 0.0]]);
        let chain = self.chain_offset(clips).unwrap_or_else(|| {
            let offset = self.rows.len() as u32;
            self.rows.extend(clips.iter().flat_map(CanvasSoftClip::shader_rows));
            self.last_chain = Some((clips, offset));
            offset
        });
        [transform, chain, clips.len() as u32]
    }
}

impl OrderedQuadRenderer {
    /// Number of soft-clip parameter texture reuses served from this renderer's epoch-rotated pool.
    pub fn soft_clip_pool_reuses(&self) -> u64 {
        self.soft_clip_pool.lock().unwrap_or_else(|e| e.into_inner()).reuses()
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_projected<'a>(&self, gpu: &GpuDevice, textures: &mut BindlessTextureTable, pass: &mut wgpu::RenderPass<'_>, stats: &mut OrderedQuadStats,
        shared: &SharedBindings<'_>, quads: impl Iterator<Item = &'a ProjectedQuad>, light_slice: Option<u8>, mask: Option<&CanvasMask>,
        stencil: Option<CanvasStencilState>, pipeline: &wgpu::RenderPipeline, observer: &mut Option<&mut dyn OrderedDrawObserver>,
    ) -> bool {
        let writes_color = stencil.is_none_or(CanvasStencilState::writes_color);
        let is_soft = |quad: &ProjectedQuad| writes_color && quad.canvas_soft_clip_parameters().is_some();
        let triangles = |quad: &'a ProjectedQuad| quad.triangles().enumerate().map(move |(i, mut tri)| {
            if let Some(mask) = mask { mask.set_cutoff(&mut tri.material); }
            if let Some(slice) = light_slice { tri.material.set_light_slice(slice); }
            (tri, i == 0, quad.source)
        });
        let mut quads = quads.peekable();
        while let Some(first) = quads.next() {
            if !is_soft(first) {
                let rest = std::iter::from_fn(|| quads.next_if(|quad| !is_soft(quad)));
                let instances = std::iter::once(first).chain(rest).flat_map(triangles);
                if draw_instances(gpu, textures, &self.upload_pool, pass, stats, shared.normals, 3, instances, |tri| &mut tri.material, observer) { return true; }
                continue;
            }

            // Flush only between ordered quads. A long clip chain can span texture rows.
            let max_dimension = gpu.device.limits().max_texture_dimension_2d;
            let capacity = max_dimension.saturating_mul(max_dimension) as usize;
            let mut page = ParameterPage::default();
            let mut submissions = Vec::new();
            let mut quad = first;
            loop {
                let (plane, clips) = quad.canvas_soft_clip_parameters().expect("nonempty soft clip chain");
                assert!(page.fits(clips, capacity), "Canvas soft clip chain exceeds GPU texture capacity");
                submissions.push((quad, page.push(plane, clips)));
                let Some(next) = quads.next_if(|quad| quad.canvas_soft_clip_parameters().is_some_and(|(_, clips)| page.fits(clips, capacity))) else { break; };
                quad = next;
            }
            let group = self.soft_clip_pool.lock().unwrap_or_else(|e| e.into_inner())
                .upload(gpu, &self.soft_uniform_layout, max_dimension, &shared.uniform_buffer, &mut page.rows);
            pass.set_pipeline(self.soft_pipeline(gpu, stencil));
            pass.set_bind_group(0, &group, &[]);
            let instances = submissions.into_iter().flat_map(|(quad, range)| {
                triangles(quad).map(move |(triangle, starts_quad, source)| (SoftTriangle { triangle, range }, starts_quad, source))
            });
            let stop = draw_instances(gpu, textures, &self.upload_pool, pass, stats, shared.normals, 3, instances, |tri| &mut tri.triangle.material, observer);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &shared.uniform, &[]);
            if stop { return true; }
        }
        false
    }
}
