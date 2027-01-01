//! Persistent ordered quads retain GPU page runs and CPU draw identities.

use super::{OrderedPassTrace, OrderedQuad, OrderedQuadDraw, OrderedQuadRenderer, OrderedQuadStats, OrderedQuadStreamPass, QuadBlend, QuadInstance, QuadMaterial,
    begin_traced_quad_pass, needs_srgb_encoding};
use super::normal::{DynamicQuadPool, NormalPages};
use crate::quad_batch::{quad_instances, quad_primitive};
use crate::projected_quad::ProjectedTriangleInstance;
use crate::draw_truncate::OrderedQuadDebugSource;
use crate::{BindlessTextureTable, GpuDevice, LightMap2D, OrderedDrawInfo, OrderedDrawObserver, OrderedDrawSource, OrderedQuadKind};
use bytemuck::Pod;
use std::ops::Range;
use std::sync::Arc;

/// Persistent painter-ordered world quads. Encoded draws retain their uploaded buffers.
pub struct OrderedQuadBuffer {
    texture_table: Arc<()>,
    normal_format_revision: Option<u64>,
    pub(super) buffers: Vec<InstanceBuffer>,
    len: usize,
}

impl OrderedQuadBuffer {
    /// Resolve texture handles for the current table. Re-upload if an absent handle becomes resident.
    pub fn upload(gpu: &GpuDevice, textures: &BindlessTextureTable, quads: &[OrderedQuad]) -> Self {
        let mut source = quads.iter().copied();
        let buffers = std::iter::from_fn(|| upload_instances(gpu, textures, &mut source)).collect();
        let normal_format_revision = quads.iter().any(OrderedQuad::has_active_normal).then_some(textures.normal_format_revision);
        Self { texture_table: Arc::clone(&textures.identity), normal_format_revision, buffers, len: quads.len() }
    }

    pub fn len(&self) -> usize { self.len }

    /// Draws in directional mode. Flat frames may coalesce adjacent runs of the same albedo page.
    pub fn batches(&self) -> usize { self.buffers.iter().map(|buffer| buffer.runs.len()).sum() }

    /// Count directional draw runs intersecting a contiguous instance range.
    pub fn range_batches(&self, range: Range<usize>) -> usize {
        self.instance_ranges(range).map(|(buffer, range)| runs_in_range(&buffer.runs, range).len()).sum()
    }

    fn instance_ranges(&self, range: Range<usize>) -> impl Iterator<Item = (&InstanceBuffer, Range<u32>)> {
        let (start, end) = if range.start > range.end || range.end > self.len {
            tracing::warn!(start = range.start, end = range.end, len = self.len, "cached quad range out of bounds; clamping");
            let s = range.start.min(self.len);
            (s, range.end.min(self.len).max(s))
        } else {
            (range.start, range.end)
        };
        let range = start..end;
        self.buffers.iter().scan(0, move |offset, buffer| {
            let start = *offset;
            *offset += buffer.contributions.len();
            let first = range.start.max(start);
            let end = range.end.min(*offset);
            Some((first < end).then(|| (buffer, (first - start) as u32..(end - start) as u32)))
        }).flatten()
    }

    pub fn is_empty(&self) -> bool { self.len == 0 }

    pub fn is_compatible(&self, textures: &BindlessTextureTable) -> bool {
        Arc::ptr_eq(&self.texture_table, &textures.identity)
            && self.normal_format_revision.is_none_or(|revision| revision == textures.normal_format_revision)
    }
}

impl<'a> OrderedQuadDraw<'a> {
    fn cached(self) -> Option<(&'a OrderedQuadBuffer, Range<usize>)> {
        match self {
            Self::Cached(buffer) => Some((buffer, 0..buffer.len())),
            Self::CachedRange { buffer, start, end } => Some((buffer, start..end)),
            _ => None,
        }
    }

    pub fn triangles(triangles: &'a [crate::WorldProjectedTriangle], blend: QuadBlend) -> Self {
        match blend { QuadBlend::Alpha => Self::Projected(triangles), QuadBlend::Additive => Self::ProjectedAdditive(triangles) }
    }

    fn streamed_triangles(self) -> Option<(&'a [crate::WorldProjectedTriangle], QuadBlend)> {
        match self {
            Self::Projected(triangles) => Some((triangles, QuadBlend::Alpha)),
            Self::ProjectedAdditive(triangles) => Some((triangles, QuadBlend::Additive)),
            _ => None,
        }
    }
}

impl OrderedQuadRenderer {
    /// Draw streamed geometry and persistent buffers in slice order. Consecutive transient
    /// slices with the same blend state share uploads and page runs. A persistent buffer keeps its own page runs.
    ///
    /// # Panics
    /// A nonempty cached buffer refers to a different texture table or stale normal formats.
    pub fn render_stream(&self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, textures: &mut BindlessTextureTable, frame: OrderedQuadStreamPass<'_>) -> OrderedQuadStats {
        self.render_stream_with_trace(gpu, encoder, textures, frame, None)
    }

    pub fn render_stream_with_trace(&self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, textures: &mut BindlessTextureTable, frame: OrderedQuadStreamPass<'_>,
        trace: Option<OrderedPassTrace<'_>>,
    ) -> OrderedQuadStats {
        self.render_stream_lit_with_trace(gpu, encoder, textures, frame, None, trace)
    }

    pub fn render_stream_lit_with_trace(&self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, textures: &mut BindlessTextureTable, frame: OrderedQuadStreamPass<'_>,
        lightmap: Option<&LightMap2D>, trace: Option<OrderedPassTrace<'_>>,
    ) -> OrderedQuadStats {
        let mut draws = frame.draws.iter().copied().filter(|draw| !draw.is_empty()).peekable();
        if draws.peek().is_none() && frame.clear.is_none() { return OrderedQuadStats::default(); }
        for draw in frame.draws {
            if let Some((buffer, _)) = draw.cached() {
                if !buffer.is_empty() && !buffer.is_compatible(textures) {
                    tracing::warn!("cached quads require upload for this texture table or normal format revision; skipping stream");
                    return OrderedQuadStats::default();
                }
            } else if let OrderedQuadDraw::Particle(particle) = draw {
                if !Arc::ptr_eq(particle.table, &textures.identity) {
                    tracing::warn!("particle quads belong to a different texture table; skipping stream");
                    return OrderedQuadStats::default();
                }
            }
        }
        let (mut pass, label, mut observer) = begin_traced_quad_pass(encoder, frame.target, frame.clear, None, trace);
        if draws.peek().is_none() { return OrderedQuadStats::default(); }
        if observer.is_some() { pass.push_debug_group(label); }
        let shared = self.bind_shared(gpu, textures, &mut pass, frame.space, frame.glyph_atlas, lightmap);
        let normals = shared.normals;
        let mut stats = OrderedQuadStats::default();
        while let Some(draw) = draws.next() {
            if let Some((first, blend)) = draw.streamed() {
                let pipeline = match blend {
                    QuadBlend::Alpha => &self.pipeline,
                    QuadBlend::Additive => self.additive_pipeline.get_or_init(|| create_ordered_pipeline(gpu, &self.shader, &self.layout, self.format, false, blend)),
                };
                pass.set_pipeline(pipeline);
                let rest = std::iter::from_fn(|| draws.next_if(|draw| draw.streamed().is_some_and(|(_, next_blend)| next_blend == blend)));
                let quads = first.iter().chain(rest.flat_map(|draw| draw.streamed().expect("compatible stream").0));
                if draw_instances(gpu, textures, &self.upload_pool, &mut pass, &mut stats, normals, 4, quads.map(|quad| (quad.instance, true, quad.source)), |quad| &mut quad.material, &mut observer) { break; }
            } else if let Some((first, blend)) = draw.streamed_triangles() {
                let pipeline = match blend {
                    QuadBlend::Alpha => &self.projected_pipeline,
                    QuadBlend::Additive => self.additive_projected_pipeline.get_or_init(|| create_ordered_pipeline(gpu, &self.shader, &self.layout, self.format, true, blend)),
                };
                pass.set_pipeline(pipeline);
                let rest = std::iter::from_fn(|| draws.next_if(|draw| draw.streamed_triangles().is_some_and(|(_, next_blend)| next_blend == blend)));
                let triangles = first.iter().chain(rest.flat_map(|draw| draw.streamed_triangles().expect("compatible stream").0))
                    .map(|triangle| (triangle.0.instance, true, triangle.0.source));
                if draw_instances(gpu, textures, &self.upload_pool, &mut pass, &mut stats, normals, 3, triangles, |triangle| &mut triangle.material, &mut observer) { break; }
            } else if let Some((buffer, range)) = draw.cached() {
                pass.set_pipeline(&self.pipeline);
                if buffer.instance_ranges(range).any(|(instances, range)| instances.draw(gpu, textures, &mut pass, &mut stats, normals, &mut observer, range)) { break; }
            } else if let OrderedQuadDraw::Particle(particle) = draw {
                let index = usize::from(particle.blend == QuadBlend::Additive);
                let pipeline = self.particle_pipelines[index].get_or_init(|| create_pipeline(gpu, &self.shader, &self.layout, self.format, Geometry::Particle, particle.blend, None, false));
                pass.set_pipeline(pipeline);
                normals.bind(gpu, textures, &mut pass, None);
                if draw_particle(gpu, textures, &mut pass, &mut stats, particle, &mut observer) { break; }
            } else if let OrderedQuadDraw::Primitives { primitives, light_slice } = draw
                && self.draw_primitives(gpu, textures, &mut pass, &mut stats, &shared, primitives, light_slice, false, &mut observer)
            {
                break;
            }
        }
        if observer.is_some() { pass.pop_debug_group(); }
        stats
    }
}

fn draw_particle(gpu: &GpuDevice, textures: &mut BindlessTextureTable, pass: &mut wgpu::RenderPass<'_>, stats: &mut OrderedQuadStats,
    particle: crate::particle_compute::OrderedParticleIndirect<'_>, observer: &mut Option<&mut dyn OrderedDrawObserver>,
) -> bool {
    pass.set_vertex_buffer(0, particle.instances.slice(particle.instance_buffer_range()));
    pass.set_bind_group(1, textures.page_bind_group(gpu, particle.page), &[]);
    let started = observer.as_ref().map(|_| crate::time::Instant::now());
    pass.draw_indirect(particle.args, particle.offset);
    stats.batches += 1;
    observer.as_deref_mut().is_some_and(|observer| observer.draw_particle_indirect(crate::OrderedParticleDrawInfo {
        indirect_offset: particle.offset, first_instance: particle.first_instance, capacity: particle.capacity,
        texture_page: particle.page, blend: particle.blend, source: particle.source,
        cpu_encode_us: started.unwrap().elapsed().as_secs_f64() * 1_000_000.0,
    }))
}

enum Geometry { Quad, Projected, Particle }

pub(super) fn create_ordered_pipeline(gpu: &GpuDevice, shader: &wgpu::ShaderModule, layout: &wgpu::PipelineLayout, format: wgpu::TextureFormat, projected: bool, blend: QuadBlend) -> wgpu::RenderPipeline {
    create_ordered_pipeline_with_stencil(gpu, shader, layout, format, projected, blend, None, false)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn create_ordered_pipeline_with_stencil(gpu: &GpuDevice, shader: &wgpu::ShaderModule, layout: &wgpu::PipelineLayout, format: wgpu::TextureFormat,
    projected: bool, blend: QuadBlend, stencil: Option<super::CanvasStencilState>, soft: bool,
) -> wgpu::RenderPipeline {
    let geometry = if projected { Geometry::Projected } else { Geometry::Quad };
    create_pipeline(gpu, shader, layout, format, geometry, blend, stencil, soft)
}

#[allow(clippy::too_many_arguments)]
fn create_pipeline(gpu: &GpuDevice, shader: &wgpu::ShaderModule, layout: &wgpu::PipelineLayout, format: wgpu::TextureFormat,
    geometry: Geometry, blend: QuadBlend, stencil: Option<super::CanvasStencilState>, soft: bool,
) -> wgpu::RenderPipeline {
    const PARTICLE_ATTRS: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![
        0 => Float32x4, 1 => Float32x4, 3 => Float32x4, 4 => Float32x4, 8 => Float32x4, 7 => Uint32x4
    ];
    const ATTRS: [wgpu::VertexAttribute; 12] = wgpu::vertex_attr_array![
        0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x4,
        4 => Float32x4, 5 => Float32x4, 6 => Float32x3, 7 => Uint32x3, 8 => Float32x4,
        12 => Float32x4, 13 => Float32x4, 14 => Uint32x4
    ];
    const PROJECTED_ATTRS: [wgpu::VertexAttribute; 15] = wgpu::vertex_attr_array![
        0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 9 => Float32x2, 10 => Float32x2, 11 => Float32x2,
        3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x3, 7 => Uint32x3, 8 => Float32x4,
        12 => Float32x4, 13 => Float32x4, 14 => Uint32x4
    ];
    const SOFT_ATTRS: [wgpu::VertexAttribute; 16] = {
        let mut attrs = [wgpu::VertexAttribute { format: wgpu::VertexFormat::Uint32x3, offset: std::mem::size_of::<ProjectedTriangleInstance>() as u64, shader_location: 15 }; 16];
        let mut i = 0;
        while i < PROJECTED_ATTRS.len() {
            attrs[i] = PROJECTED_ATTRS[i];
            i += 1;
        }
        attrs
    };
    let projected = matches!(geometry, Geometry::Projected);
    let particle = matches!(geometry, Geometry::Particle);
    let (entry_point, array_stride, attributes, primitive) = if particle {
        ("vs_particle", 96, PARTICLE_ATTRS.as_slice(), wgpu::PrimitiveState::default())
    } else if soft {
        ("vs_projected_soft", std::mem::size_of::<super::soft_clip::SoftTriangle>() as u64, SOFT_ATTRS.as_slice(), wgpu::PrimitiveState::default())
    } else if projected {
        ("vs_projected", std::mem::size_of::<ProjectedTriangleInstance>() as u64, PROJECTED_ATTRS.as_slice(), wgpu::PrimitiveState::default())
    } else {
        ("vs_main", std::mem::size_of::<QuadInstance>() as u64, ATTRS.as_slice(), quad_primitive())
    };
    let (label, blend) = match blend {
        QuadBlend::Alpha if particle => ("me-gpu-ordered-particle-pipeline", wgpu::BlendState::ALPHA_BLENDING),
        QuadBlend::Alpha if projected => ("me-gpu-ordered-projected-pipeline", wgpu::BlendState::ALPHA_BLENDING),
        QuadBlend::Alpha => ("me-gpu-ordered-quad-pipeline", wgpu::BlendState::ALPHA_BLENDING),
        QuadBlend::Additive => (if particle { "me-gpu-ordered-particle-additive-pipeline" } else { "me-gpu-ordered-additive-pipeline" }, wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::SrcAlpha, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
        }),
    };
    let label = stencil.map_or(label, super::CanvasStencilState::pipeline_label);
    let fragment = match (stencil.is_some_and(super::CanvasStencilState::writes), soft) {
        (false, false) => "fs_main",
        (false, true) => "fs_main_soft",
        (true, false) => "fs_mask",
        (true, true) => "fs_mask_soft",
    };
    let constants = [("encode_srgb", f64::from(needs_srgb_encoding(format)))];
    gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label), layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader, entry_point: Some(entry_point), compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout { array_stride, step_mode: wgpu::VertexStepMode::Instance, attributes })],
        },
        primitive, depth_stencil: stencil.map(super::CanvasStencilState::depth_stencil), multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader, entry_point: Some(fragment),
            compilation_options: wgpu::PipelineCompilationOptions { constants: &constants, ..Default::default() },
            targets: &[Some(wgpu::ColorTargetState { format, blend: Some(blend),
                write_mask: if stencil.is_some_and(|state| !state.writes_color()) { wgpu::ColorWrites::empty() } else { wgpu::ColorWrites::ALL } })],
        }),
        multiview_mask: None, cache: None,
    })
}

pub(super) struct InstanceBuffer {
    buffer: wgpu::Buffer,
    runs: Vec<PageRun>,
    contributions: Vec<QuadContribution>,
}

#[derive(Default)]
pub(super) struct StreamScratch {
    instance_bytes: Vec<u8>,
    runs: Vec<PageRun>,
    contributions: Vec<QuadContribution>,
}

#[derive(Clone, Copy)]
struct PageRun {
    albedo: Option<usize>,
    normal: Option<usize>,
    start: u32,
}

impl PageRun {
    fn color(self) -> usize { self.albedo.unwrap_or(0) }
}

fn runs_in_range(runs: &[PageRun], range: Range<u32>) -> &[PageRun] {
    let first = runs.partition_point(|run| run.start <= range.start).saturating_sub(1);
    let end = runs.partition_point(|run| run.start < range.end);
    &runs[first..end]
}

fn push_pages(runs: &mut Vec<PageRun>, material: &mut QuadMaterial, textures: &BindlessTextureTable, directional: bool, start: u32) {
    let albedo = material.texture().map(|texture| {
        material.kind_texture_filter[1] = textures.batch_slot(texture);
        textures.binding_page(texture)
    });
    let normal = if directional { material.resolve_normal_page(textures) } else { None };
    let conflicts = |current: Option<usize>, required: Option<usize>| current.zip(required).is_some_and(|(a, b)| a != b);
    if let Some(run) = runs.last_mut() && !conflicts(run.albedo, albedo) && !conflicts(run.normal, normal) {
        run.albedo = run.albedo.or(albedo);
        run.normal = run.normal.or(normal);
    } else {
        runs.push(PageRun { albedo, normal, start });
    }
}

impl InstanceBuffer {
    pub(super) fn draw(&self, gpu: &GpuDevice, textures: &mut BindlessTextureTable, pass: &mut wgpu::RenderPass<'_>, stats: &mut OrderedQuadStats,
        normals: NormalPages<'_>, observer: &mut Option<&mut dyn OrderedDrawObserver>, range: Range<u32>,
    ) -> bool {
        pass.set_vertex_buffer(0, self.buffer.slice(..));
        let mut runs = runs_in_range(&self.runs, range.clone()).iter().peekable();
        let mut bound_color: Option<usize> = None;
        let mut bound_normal: Option<Option<usize>> = None;
        while let Some(run) = runs.next() {
            let page = run.color();
            if !normals.directional { while runs.next_if(|next| next.color() == page).is_some() {} }
            let range = run.start.max(range.start)..runs.peek().map_or(range.end, |next| next.start);
            let normal = run.normal.filter(|_| normals.directional);
            if bound_color != Some(page) {
                pass.set_bind_group(1, textures.page_bind_group(gpu, page), &[]);
                bound_color = Some(page);
            }
            if bound_normal != Some(normal) {
                normals.bind(gpu, textures, pass, normal);
                bound_normal = Some(normal);
            }
            let started = observer.as_ref().map(|_| crate::time::Instant::now());
            pass.draw(0..4, range.clone());
            stats.batches += 1;
            stats.quads += range.len();
            if let Some(observer) = observer.as_deref_mut() {
                let mut draw = OrderedDrawInfo { vertices: 0..4, instances: range.clone(), texture_page: page, normal_texture_page: normal, quads_by_kind: [0; 4],
                    sources: Vec::new(), cpu_encode_us: started.unwrap().elapsed().as_secs_f64() * 1_000_000.0, stencil: None };
                for index in range.clone() { self.contributions[index as usize].report(&mut draw, index + 1); }
                if observer.draw(draw) { return true; }
            }
        }
        false
    }
}

fn upload_instances(gpu: &GpuDevice, textures: &BindlessTextureTable, source: &mut impl Iterator<Item = OrderedQuad>) -> Option<InstanceBuffer> {
    let chunk_limit = (gpu.device.limits().max_buffer_size / std::mem::size_of::<QuadInstance>() as u64).min(u64::from(u32::MAX)) as usize;
    let mut instances = Vec::new();
    let mut contributions = Vec::new();
    let mut runs = Vec::new();
    for quad in source.take(chunk_limit) {
        let mut instance = quad.instance;
        let material = &mut instance.material;
        let index = instances.len() as u32;
        contributions.push(QuadContribution { start: index, starts_quad: true, kind: material.kind(), source: quad.source, lightmap_slice: material.lightmap_slice() });
        push_pages(&mut runs, material, textures, true, index);
        instances.push(instance);
    }
    if instances.is_empty() { return None; }
    Some(InstanceBuffer { buffer: quad_instances(gpu, &instances), runs, contributions })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_instances<T: Pod>(gpu: &GpuDevice, textures: &mut BindlessTextureTable, upload_pool: &std::sync::Mutex<DynamicQuadPool>,
    pass: &mut wgpu::RenderPass<'_>, stats: &mut OrderedQuadStats,
    normals: NormalPages<'_>, vertices: u32, mut source: impl Iterator<Item = (T, bool, Option<OrderedQuadDebugSource>)>, material: impl Fn(&mut T) -> &mut QuadMaterial,
    observer: &mut Option<&mut dyn OrderedDrawObserver>,
) -> bool {
    let elem_size = std::mem::size_of::<T>();
    if elem_size == 0 { return false; }
    let chunk_limit = (gpu.device.limits().max_buffer_size as usize / elem_size).min(u32::MAX as usize);
    struct ScratchGuard<'a> {
        pool: &'a std::sync::Mutex<DynamicQuadPool>,
        scratch: StreamScratch,
    }
    impl Drop for ScratchGuard<'_> {
        fn drop(&mut self) {
            self.pool.lock().unwrap_or_else(|e| e.into_inner()).scratch = std::mem::take(&mut self.scratch);
        }
    }
    let initial = std::mem::take(&mut upload_pool.lock().unwrap_or_else(|e| e.into_inner()).scratch);
    let mut guard = ScratchGuard { pool: upload_pool, scratch: initial };
    let StreamScratch { instance_bytes, runs, contributions } = &mut guard.scratch;
    let mut bound_color: Option<usize> = None;
    let mut bound_normal: Option<Option<usize>> = None;
    loop {
        instance_bytes.clear();
        runs.clear();
        contributions.clear();
        let mut count = 0u32;
        for (mut instance, starts_quad, source) in source.by_ref().take(chunk_limit) {
            let material = material(&mut instance);
            if observer.is_some() && (starts_quad || count == 0) {
                contributions.push(QuadContribution { start: count, starts_quad, kind: material.kind(), source, lightmap_slice: material.lightmap_slice() });
            }
            push_pages(runs, material, textures, normals.directional, count);
            instance_bytes.extend_from_slice(bytemuck::bytes_of(&instance));
            count += 1;
            if observer.is_none() { stats.quads += usize::from(starts_quad); }
        }
        if count == 0 { break; }
        let (buffer, byte_range) = upload_pool.lock().unwrap_or_else(|e| e.into_inner()).upload_instances(gpu, instance_bytes);
        pass.set_vertex_buffer(0, buffer.slice(byte_range));
        let mut contribs = contributions.iter().peekable();
        for (i, &run) in runs.iter().enumerate() {
            let (page, start) = (run.color(), run.start);
            let end = runs.get(i + 1).map_or(count, |next| next.start);
            let normal = run.normal.filter(|_| normals.directional);
            if bound_color != Some(page) {
                pass.set_bind_group(1, textures.page_bind_group(gpu, page), &[]);
                bound_color = Some(page);
            }
            if bound_normal != Some(normal) {
                normals.bind(gpu, textures, pass, normal);
                bound_normal = Some(normal);
            }
            let started = observer.as_ref().map(|_| crate::time::Instant::now());
            pass.draw(0..vertices, start..end);
            stats.batches += 1;
            if let Some(observer) = observer.as_deref_mut() {
                let cpu_encode_us = started.unwrap().elapsed().as_secs_f64() * 1_000_000.0;
                let mut info = OrderedDrawInfo { vertices: 0..vertices, instances: start..end, texture_page: page, normal_texture_page: normal, quads_by_kind: [0; 4],
                    sources: Vec::new(), cpu_encode_us, stencil: None };
                while let Some(contribution) = contribs.next_if(|quad| quad.start < end) {
                    let stop = contribs.peek().map_or(end, |next| next.start.min(end));
                    stats.quads += usize::from(contribution.starts_quad);
                    contribution.report(&mut info, stop);
                }
                if observer.draw(info) { return true; }
            }
        }
    }
    false
}

struct QuadContribution {
    start: u32,
    starts_quad: bool,
    kind: OrderedQuadKind,
    source: Option<OrderedQuadDebugSource>,
    lightmap_slice: Option<u8>,
}

impl QuadContribution {
    fn report(&self, draw: &mut OrderedDrawInfo, end: u32) {
        let stats_kind = match self.kind {
            OrderedQuadKind::Trail | OrderedQuadKind::LineRenderer2D => OrderedQuadKind::Solid,
            kind => kind,
        };
        draw.quads_by_kind[stats_kind as usize] += 1;
        if let Some(OrderedQuadDebugSource { quad: source, particle_2d }) = self.source {
            if particle_2d.is_none() && let Some(last) = draw.sources.last_mut() && last.particle_2d.is_none()
                && last.source == source && last.kind == self.kind && last.instances.end == self.start && last.lightmap_slice == self.lightmap_slice
            {
                last.instances.end = end;
            } else {
                draw.sources.push(OrderedDrawSource { instances: self.start..end, kind: self.kind, source, particle_2d, lightmap_slice: self.lightmap_slice });
            }
        }
    }
}
