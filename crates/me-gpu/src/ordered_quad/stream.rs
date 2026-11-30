//! Persistent ordered quads retain GPU page runs and CPU draw identities.

use super::{OrderedQuad, OrderedQuadStats, QuadBlend, QuadInstance, QuadMaterial, needs_srgb_encoding};
use crate::quad_batch::{quad_instances, quad_primitive};
use crate::projected_quad::ProjectedTriangle;
use crate::{BindlessTextureTable, GpuDevice, OrderedDrawInfo, OrderedDrawObserver, OrderedDrawSource, OrderedQuadKind, OrderedQuadSource};
use bytemuck::Pod;
use std::ops::Range;
use wgpu::util::DeviceExt;

pub(super) fn create_ordered_pipeline(gpu: &GpuDevice, shader: &wgpu::ShaderModule, layout: &wgpu::PipelineLayout, format: wgpu::TextureFormat, projected: bool, blend: QuadBlend) -> wgpu::RenderPipeline {
    const ATTRS: [wgpu::VertexAttribute; 9] = wgpu::vertex_attr_array![
        0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x4,
        4 => Float32x4, 5 => Float32x4, 6 => Float32x3, 7 => Uint32x3, 8 => Float32x4
    ];
    const PROJECTED_ATTRS: [wgpu::VertexAttribute; 12] = wgpu::vertex_attr_array![
        0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 9 => Float32x2, 10 => Float32x2, 11 => Float32x2,
        3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x3, 7 => Uint32x3, 8 => Float32x4
    ];
    let (entry_point, array_stride, attributes, primitive) = if projected {
        ("vs_projected", std::mem::size_of::<ProjectedTriangle>() as u64, PROJECTED_ATTRS.as_slice(), wgpu::PrimitiveState::default())
    } else {
        ("vs_main", std::mem::size_of::<QuadInstance>() as u64, ATTRS.as_slice(), quad_primitive())
    };
    let (label, blend) = match blend {
        QuadBlend::Alpha if projected => ("me-gpu-ordered-projected-pipeline", wgpu::BlendState::ALPHA_BLENDING),
        QuadBlend::Alpha => ("me-gpu-ordered-quad-pipeline", wgpu::BlendState::ALPHA_BLENDING),
        QuadBlend::Additive => ("me-gpu-ordered-additive-pipeline", wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::SrcAlpha, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
        }),
    };
    let constants = [("encode_srgb", f64::from(needs_srgb_encoding(format)))];
    gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label), layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader, entry_point: Some(entry_point), compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout { array_stride, step_mode: wgpu::VertexStepMode::Instance, attributes })],
        },
        primitive, depth_stencil: None, multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader, entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions { constants: &constants, ..Default::default() },
            targets: &[Some(wgpu::ColorTargetState { format, blend: Some(blend), write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None, cache: None,
    })
}

pub(super) struct InstanceBuffer {
    buffer: wgpu::Buffer,
    runs: Vec<(usize, Range<u32>)>,
    contributions: Vec<QuadContribution>,
}

impl InstanceBuffer {
    pub(super) fn len(&self) -> usize { self.contributions.len() }
    pub(super) fn batches(&self) -> usize { self.runs.len() }

    pub(super) fn draw(&self, gpu: &GpuDevice, textures: &mut BindlessTextureTable, pass: &mut wgpu::RenderPass<'_>, stats: &mut OrderedQuadStats,
        observer: &mut Option<&mut dyn OrderedDrawObserver>,
    ) -> bool {
        pass.set_vertex_buffer(0, self.buffer.slice(..));
        for (page, range) in &self.runs {
            pass.set_bind_group(1, textures.page_bind_group(gpu, *page), &[]);
            let started = observer.as_ref().map(|_| std::time::Instant::now());
            pass.draw(0..4, range.clone());
            stats.batches += 1;
            stats.quads += range.len();
            if let Some(observer) = observer.as_deref_mut() {
                let mut draw = OrderedDrawInfo { vertices: 0..4, instances: range.clone(), texture_page: *page, quads_by_kind: [0; 4],
                    sources: Vec::new(), cpu_encode_us: started.unwrap().elapsed().as_secs_f64() * 1_000_000.0 };
                for index in range.clone() { self.contributions[index as usize].report(&mut draw, index + 1); }
                if observer.draw(draw) { return true; }
            }
        }
        false
    }
}

pub(super) fn upload_instances(gpu: &GpuDevice, textures: &BindlessTextureTable, source: &mut impl Iterator<Item = OrderedQuad>) -> Option<InstanceBuffer> {
    let mut instances = Vec::new();
    let mut contributions = Vec::new();
    for quad in source.take(instance_limit(gpu)) {
        let mut instance = quad.instance;
        let material = &mut instance.material;
        let index = instances.len() as u32;
        let page = material.texture().map(|texture| textures.binding_page(texture));
        contributions.push(QuadContribution { start: index, starts_quad: true, kind: material.kind(), source: quad.source, page });
        if let Some(texture) = material.texture() {
            material.kind_texture_filter[1] = textures.batch_slot(texture);
        }
        instances.push(instance);
    }
    if instances.is_empty() { return None; }
    let buffer = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("me-gpu-cached-quad-instances"), contents: bytemuck::cast_slice(&instances),
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_SRC,
    });
    Some(InstanceBuffer { buffer, runs: page_runs(&contributions), contributions })
}

const INSTANCE_SIZE: u64 = std::mem::size_of::<QuadInstance>() as u64;

fn instance_limit(gpu: &GpuDevice) -> usize {
    (gpu.device.limits().max_buffer_size / INSTANCE_SIZE).min(u64::from(u32::MAX)) as usize
}

pub(super) fn gather_instances<'a>(gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder,
    slices: impl Iterator<Item = (&'a InstanceBuffer, Range<usize>)>,
) -> Vec<InstanceBuffer> {
    let mut buffers = Vec::new();
    let mut copies = Vec::new();
    let mut contributions = Vec::new();
    let limit = instance_limit(gpu);
    let mut finish = |copies: &mut Vec<(&InstanceBuffer, Range<usize>)>, contributions: &mut Vec<QuadContribution>| {
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-gpu-gathered-quad-instances"), size: contributions.len() as u64 * INSTANCE_SIZE,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let mut offset = 0;
        for (source, range) in copies.drain(..) {
            let bytes = range.len() as u64 * INSTANCE_SIZE;
            encoder.copy_buffer_to_buffer(&source.buffer, range.start as u64 * INSTANCE_SIZE, &buffer, offset, bytes);
            offset += bytes;
        }
        buffers.push(InstanceBuffer { buffer, runs: page_runs(contributions), contributions: std::mem::take(contributions) });
    };
    for (source, range) in slices {
        let mut start = range.start;
        while start < range.end {
            let count = (range.end - start).min(limit - contributions.len());
            let range = start..start + count;
            let offset = contributions.len() as u32;
            contributions.extend(source.contributions[range.clone()].iter().enumerate().map(|(index, quad)| QuadContribution { start: offset + index as u32, ..*quad }));
            copies.push((source, range));
            start += count;
            if contributions.len() == limit { finish(&mut copies, &mut contributions); }
        }
    }
    if !contributions.is_empty() { finish(&mut copies, &mut contributions); }
    buffers
}

fn page_runs(contributions: &[QuadContribution]) -> Vec<(usize, Range<u32>)> {
    let mut runs: Vec<(usize, Range<u32>)> = Vec::new();
    for quad in contributions {
        if let Some(page) = quad.page && runs.last().is_none_or(|&(last, _)| last != page) {
            let start = runs.last().map_or(0, |_| quad.start);
            runs.push((page, start..start));
        }
    }
    let mut end = contributions.len() as u32;
    if runs.is_empty() { runs.push((0, 0..end)); }
    for (_, range) in runs.iter_mut().rev() {
        range.end = end;
        end = range.start;
    }
    runs
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_instances<T: Pod>(gpu: &GpuDevice, textures: &mut BindlessTextureTable, pass: &mut wgpu::RenderPass<'_>, stats: &mut OrderedQuadStats,
    vertices: u32, mut source: impl Iterator<Item = (T, bool, Option<OrderedQuadSource>)>, material: impl Fn(&mut T) -> &mut QuadMaterial,
    observer: &mut Option<&mut dyn OrderedDrawObserver>,
) -> bool {
    let chunk_limit = (gpu.device.limits().max_buffer_size as usize / std::mem::size_of::<T>()).min(u32::MAX as usize);
    let mut instances = Vec::new();
    let mut runs = Vec::new();
    let mut contributions = Vec::new();
    loop {
        instances.clear();
        runs.clear();
        contributions.clear();
        for (mut instance, starts_quad, source) in source.by_ref().take(chunk_limit) {
            let material = material(&mut instance);
            if observer.is_some() && (starts_quad || instances.is_empty()) {
                contributions.push(QuadContribution { start: instances.len() as u32, starts_quad, kind: material.kind(), source, page: None });
            }
            if let Some(texture) = material.texture() {
                let page = textures.binding_page(texture);
                if runs.last().is_none_or(|&(last, _)| last != page) {
                    runs.push((page, instances.len() as u32));
                }
                material.kind_texture_filter[1] = textures.batch_slot(texture);
            }
            instances.push(instance);
            if observer.is_none() { stats.quads += usize::from(starts_quad); }
        }
        if instances.is_empty() { break; }
        if let Some(first) = runs.first_mut() { first.1 = 0; } else { runs.push((0, 0)); }
        let buffer = quad_instances(gpu, &instances);
        pass.set_vertex_buffer(0, buffer.slice(..));
        let mut contributions = contributions.iter().peekable();
        for (i, &(page, start)) in runs.iter().enumerate() {
            let end = runs.get(i + 1).map_or(instances.len() as u32, |&(_, start)| start);
            pass.set_bind_group(1, textures.page_bind_group(gpu, page), &[]);
            let started = observer.as_ref().map(|_| std::time::Instant::now());
            pass.draw(0..vertices, start..end);
            stats.batches += 1;
            if let Some(observer) = observer.as_deref_mut() {
                let cpu_encode_us = started.unwrap().elapsed().as_secs_f64() * 1_000_000.0;
                let mut info = OrderedDrawInfo { vertices: 0..vertices, instances: start..end, texture_page: page, quads_by_kind: [0; 4],
                    sources: Vec::new(), cpu_encode_us };
                while let Some(contribution) = contributions.next_if(|quad| quad.start < end) {
                    let stop = contributions.peek().map_or(end, |next| next.start.min(end));
                    stats.quads += usize::from(contribution.starts_quad);
                    contribution.report(&mut info, stop);
                }
                if observer.draw(info) { return true; }
            }
        }
    }
    false
}

#[derive(Clone, Copy)]
struct QuadContribution {
    start: u32,
    starts_quad: bool,
    kind: OrderedQuadKind,
    source: Option<OrderedQuadSource>,
    page: Option<usize>,
}

impl QuadContribution {
    fn report(&self, draw: &mut OrderedDrawInfo, end: u32) {
        draw.quads_by_kind[self.kind as usize] += 1;
        if let Some(source) = self.source {
            if let Some(last) = draw.sources.last_mut()
                && last.source == source && last.kind == self.kind && last.instances.end == self.start
            {
                last.instances.end = end;
            } else {
                draw.sources.push(OrderedDrawSource { instances: self.start..end, kind: self.kind, source });
            }
        }
    }
}
