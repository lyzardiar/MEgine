//! Per-target coverage atlas and separable square dilation for shared Canvas paint.

use super::{CanvasMaskStencil, OrderedPassTrace, OrderedPrimitive, OrderedPrimitivePass, OrderedQuad, OrderedQuadRenderer, OrderedQuadSpace, OrderedQuadStats,
    QuadBlend, begin_traced_quad_pass, create_ordered_pipeline, draw_instances};
use crate::quad_batch::{begin_quad_pass, quad_instances, quad_primitive};
use crate::{BindlessTextureTable, GlyphAtlas, GpuDevice, LightMap2D, OrientedClip, ProjectedQuad};
use bytemuck::{Pod, Zeroable};
use me_base::{Mat4, UnitPolygonList, Vec3};

pub const MAX_CANVAS_EFFECT_SAMPLES: u64 = 4_194_304;
pub const MAX_CANVAS_EFFECT_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CanvasEffectStats {
    pub coverage_samples: u64,
    pub temporary_bytes: u64,
    pub coverage_hosts: u32,
    pub empty_hosts: u32,
    pub budget_bypassed_hosts: u32,
    pub color_layers: u32,
    pub passes: u32,
}

#[derive(Clone, Debug)]
pub struct CanvasEffectSource {
    pub quad: OrderedQuad,
    pub sectors: Option<UnitPolygonList>,
}

#[derive(Clone, Debug)]
pub struct CanvasEffect {
    /// Padded coverage rectangle in the node's top-down logical grid.
    pub origin: [f32; 2],
    pub size: [u32; 2],
    pub paint_to_grid: Mat4,
    pub source: Vec<CanvasEffectSource>,
    /// Each polygon's unit corners refer to the entire padded coverage rectangle.
    pub shadow: Option<ProjectedQuad>,
    pub outline: Option<(ProjectedQuad, f32)>,
}

#[derive(Default)]
struct AtlasLayout {
    row_width: u32,
    row_x: u32,
    row_y: u32,
    row_height: u32,
    extent: [u32; 2],
    placements: Vec<[u32; 4]>,
}

impl AtlasLayout {
    fn place(&mut self, [width, height]: [u32; 2], texture_limit: u32, bytes_per_sample: u64, filter_bytes: u64) -> bool {
        if width == 0 || height == 0 || width > self.row_width || height > texture_limit { return false; }
        let new_row = self.row_x + width > self.row_width;
        let x = if new_row { 0 } else { self.row_x };
        let y = if new_row { self.row_y + self.row_height } else { self.row_y };
        let end = [x + width, y + height];
        let extent = [self.extent[0].max(end[0]), self.extent[1].max(end[1])];
        if end[1] > texture_limit || area(extent) * bytes_per_sample + filter_bytes > MAX_CANVAS_EFFECT_BYTES { return false; }
        self.row_x = end[0];
        self.row_y = y;
        self.row_height = if new_row { height } else { self.row_height.max(height) };
        self.extent = extent;
        self.placements.push([x, y, end[0], end[1]]);
        true
    }
}

fn area([w, h]: [u32; 2]) -> u64 { u64::from(w) * u64::from(h) }

struct Accepted<'a> {
    index: usize,
    effect: &'a CanvasEffect,
    edges: [u32; 4],
}

struct EffectPlan<'a> {
    atlas: AtlasLayout,
    accepted: Vec<Accepted<'a>>,
    has_outline: bool,
    stats: CanvasEffectStats,
}

fn align_scratch_extent(size: [u32; 2], limit: u32) -> [u32; 2] {
    size.map(|dim| dim.max(1).saturating_add(63) & !63).map(|dim| dim.min(limit))
}

impl<'a> EffectPlan<'a> {
    fn new(primitives: &'a [OrderedPrimitive], texture_limit: u32) -> Option<Self> {
        let mut effects = primitives.iter().enumerate().filter_map(|(index, primitive)| primitive.effect().map(|(effect, _)| (index, effect))).peekable();
        effects.peek()?;
        let mut layouts = Vec::new();
        for width in [512, 1024, 2048, 4096, texture_limit].map(|width| width.min(texture_limit)) {
            if layouts.last().is_some_and(|layout: &AtlasLayout| layout.row_width == width) { continue; }
            layouts.push(AtlasLayout { row_width: width, ..Default::default() });
        }
        let mut accepted = Vec::new();
        let mut stats = CanvasEffectStats::default();
        let mut filter_bytes = 0;
        for (index, effect) in effects {
            if effect.source.is_empty() {
                stats.empty_hosts += 1;
                continue;
            }
            let samples = area(effect.size);
            let next_filter_bytes = filter_bytes + if effect.outline.is_some() { std::mem::size_of::<FilterRect>() as u64 } else { 0 };
            let bytes_per_sample = if next_filter_bytes != 0 { 4 } else { 1 };
            let mut fits = false;
            if stats.coverage_samples.saturating_add(samples) <= MAX_CANVAS_EFFECT_SAMPLES {
                for layout in &mut layouts {
                    fits |= layout.place(effect.size, texture_limit, bytes_per_sample, next_filter_bytes);
                }
            }
            if !fits { stats.budget_bypassed_hosts += 1; continue; }
            accepted.push((index, effect));
            layouts.retain(|layout| layout.placements.len() == accepted.len());
            filter_bytes = next_filter_bytes;
            stats.coverage_samples += samples;
            stats.coverage_hosts += 1;
            stats.color_layers += u32::from(effect.shadow.is_some()) + u32::from(effect.outline.is_some());
        }
        let mut atlas = layouts.into_iter().min_by_key(|layout| area(layout.extent)).unwrap();
        let has_outline = filter_bytes != 0;
        let accepted: Vec<_> = accepted.into_iter().zip(std::mem::take(&mut atlas.placements))
            .map(|((index, effect), edges)| Accepted { index, effect, edges }).collect();
        stats.temporary_bytes = area(atlas.extent) * if has_outline { 4 } else { 1 } + filter_bytes;
        stats.passes = if accepted.is_empty() { 0 } else if has_outline { 3 } else { 1 };
        Some(Self { atlas, accepted, has_outline, stats })
    }

    fn has_work(&self) -> bool { !self.accepted.is_empty() }

    fn compose<'p>(&self, primitives: &'p [OrderedPrimitive], atlas_extent: [u32; 2]) -> std::borrow::Cow<'p, [OrderedPrimitive]> {
        if !self.has_work() && !primitives.iter().any(|primitive| primitive.effect().is_some()) {
            return std::borrow::Cow::Borrowed(primitives);
        }
        let mut accepted = self.accepted.iter().peekable();
        let mut composed = Vec::with_capacity(primitives.len() + self.stats.color_layers as usize);
        for (index, primitive) in primitives.iter().enumerate() {
            let Some((_, stencil_ref)) = primitive.effect() else {
                composed.push(primitive.clone());
                continue;
            };
            let Some(job) = accepted.next_if(|job| job.index == index) else { continue; };
            let effect = job.effect;
            if let Some(shadow) = &effect.shadow {
                composed.push(OrderedPrimitive::Projected(shadow.clone().with_effect_atlas(job.edges, atlas_extent, false)).with_stencil_depth(stencil_ref));
            }
            if let Some((outline, _)) = &effect.outline {
                composed.push(OrderedPrimitive::Projected(outline.clone().with_effect_atlas(job.edges, atlas_extent, true)).with_stencil_depth(stencil_ref));
            }
        }
        std::borrow::Cow::Owned(composed)
    }
}

pub(super) struct EffectScratch {
    size: [u32; 2],
    coverage: wgpu::TextureView,
    outline: Option<OutlineScratch>,
}

struct OutlineScratch {
    horizontal: wgpu::TextureView,
    vertical: wgpu::TextureView,
    horizontal_bg: wgpu::BindGroup,
    vertical_bg: wgpu::BindGroup,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FilterRect {
    edges: [u32; 4],
    width: f32,
}

pub(super) struct EffectPipelines {
    coverage: wgpu::RenderPipeline,
    filter_layout: wgpu::BindGroupLayout,
    horizontal: wgpu::RenderPipeline,
    vertical: wgpu::RenderPipeline,
}

impl EffectPipelines {
    fn new(gpu: &GpuDevice, renderer: &OrderedQuadRenderer) -> Self {
        use wgpu::{TextureFormat, TextureSampleType, TextureViewDimension};
        let coverage = create_ordered_pipeline(gpu, &renderer.shader, &renderer.layout, TextureFormat::R8Unorm, true, QuadBlend::Alpha);
        let sampled_texture = |binding, visibility| wgpu::BindGroupLayoutEntry {
            binding, visibility,
            ty: wgpu::BindingType::Texture { sample_type: TextureSampleType::Float { filterable: false },
                view_dimension: TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let filter_layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("canvas-effect-filter-textures"),
            entries: &[sampled_texture(0, wgpu::ShaderStages::VERTEX_FRAGMENT), sampled_texture(1, wgpu::ShaderStages::FRAGMENT)],
        });
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("canvas-effect-filter-layout"), bind_group_layouts: &[Some(&filter_layout)], immediate_size: 0,
        });
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("canvas-effect-filter"), source: wgpu::ShaderSource::Wgsl(include_str!("canvas_effect_filter.wgsl").into()),
        });
        let pipeline = |label, entry_point, format| gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label), layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader, entry_point: Some("vs_filter"), compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<FilterRect>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance, attributes: &wgpu::vertex_attr_array![0 => Uint32x4, 1 => Float32] })],
            },
            primitive: quad_primitive(), depth_stencil: None, multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some(entry_point), compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            multiview_mask: None, cache: None,
        });
        let horizontal = pipeline("canvas-effect-horizontal", "fs_horizontal", TextureFormat::Rg8Unorm);
        let vertical = pipeline("canvas-effect-vertical", "fs_vertical", TextureFormat::R8Unorm);
        Self { coverage, filter_layout, horizontal, vertical }
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare(&self, renderer: &OrderedQuadRenderer, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder,
        textures: &mut BindlessTextureTable, glyph_atlas: Option<&GlyphAtlas>, plan: &EffectPlan<'_>, scratch: &mut Option<EffectScratch>,
    ) -> ([u32; 2], wgpu::TextureView, Option<wgpu::TextureView>) {
        let limit = gpu.device.limits().max_texture_dimension_2d;
        let aligned = align_scratch_extent(plan.atlas.extent, limit);
        let fits = |current: &EffectScratch| current.size[0] >= plan.atlas.extent[0] && current.size[1] >= plan.atlas.extent[1];
        let create_target = |label, format, size: [u32; 2]| gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label), size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[],
        }).create_view(&Default::default());
        if scratch.as_ref().is_none_or(|current| !fits(current)) {
            let size = match scratch.as_ref() {
                Some(current) => {
                    let merged = [current.size[0].max(aligned[0]), current.size[1].max(aligned[1])];
                    let bytes_per_sample = if plan.has_outline { 4u64 } else { 1u64 };
                    let merged_area = area(merged);
                    if merged_area.saturating_mul(bytes_per_sample) > MAX_CANVAS_EFFECT_BYTES
                        || merged_area > area(aligned).saturating_mul(2)
                    {
                        aligned
                    } else {
                        merged
                    }
                }
                None => aligned,
            };
            *scratch = Some(EffectScratch { size, coverage: create_target("canvas-source-coverage", wgpu::TextureFormat::R8Unorm, size), outline: None });
        }
        let scratch = scratch.as_mut().unwrap();
        let size = scratch.size;
        let space = OrderedQuadSpace::Screen(size);
        let mut quads = Vec::new();
        for job in &plan.accepted {
            let effect = job.effect;
            let [x, y, _, _] = job.edges;
            let rect = [x as f32, y as f32, effect.size[0] as f32, effect.size[1] as f32];
            let shift = Mat4::from_translation(Vec3::new(rect[0] - effect.origin[0], rect[1] - effect.origin[1], 0.0));
            let local_to_atlas = shift * effect.paint_to_grid;
            let clip = [OrientedClip::new(rect, Mat4::IDENTITY)];
            let to_clip = space.view_proj();
            for source in &effect.source {
                let quad = source.quad.for_canvas_coverage();
                if let Some(sectors) = &source.sectors {
                    quads.extend(sectors.iter().filter_map(|sector| ProjectedQuad::from_unit_corners(quad, sector.as_slice(), local_to_atlas, to_clip, &clip, Some(rect))));
                } else if let Some(quad) = ProjectedQuad::new(quad, local_to_atlas, to_clip, &clip, Some(rect)) {
                    quads.push(quad);
                }
            }
        }
        renderer.render_canvas_coverage(gpu, encoder, textures, space, glyph_atlas, &scratch.coverage, &self.coverage, &quads);
        if !plan.has_outline {
            return (size, scratch.coverage.clone(), None);
        }
        let extra = scratch.outline.get_or_insert_with(|| {
            let horizontal = create_target("canvas-outline-horizontal", wgpu::TextureFormat::Rg8Unorm, size);
            let vertical = create_target("canvas-outline-coverage", wgpu::TextureFormat::R8Unorm, size);
            let bind_group = |input: &wgpu::TextureView| gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("canvas-effect-filter-bindings"), layout: &self.filter_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&scratch.coverage) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(input) },
                ],
            });
            let horizontal_bg = bind_group(&scratch.coverage);
            let vertical_bg = bind_group(&horizontal);
            OutlineScratch { horizontal, vertical, horizontal_bg, vertical_bg }
        });
        let rects: Vec<_> = plan.accepted.iter().filter_map(|job| job.effect.outline.as_ref()
            .map(|(_, width)| FilterRect { edges: job.edges, width: *width })).collect();
        let instances = quad_instances(gpu, &rects);
        for (pipeline, bindings, output) in [
            (&self.horizontal, &extra.horizontal_bg, &extra.horizontal),
            (&self.vertical, &extra.vertical_bg, &extra.vertical),
        ] {
            let mut pass = begin_quad_pass(encoder, output, Some(wgpu::Color::TRANSPARENT), None);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bindings, &[]);
            pass.set_vertex_buffer(0, instances.slice(..));
            pass.draw(0..4, 0..rects.len() as u32);
        }
        (size, scratch.coverage.clone(), Some(extra.vertical.clone()))
    }
}

impl OrderedQuadRenderer {
    /// Encode Canvas coverage and then the original paint stream with effects in place.
    pub fn render_canvas_primitives(&self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, textures: &mut BindlessTextureTable, frame: OrderedPrimitivePass<'_>,
        lightmap: Option<&LightMap2D>, trace: Option<OrderedPassTrace<'_>>,
    ) -> (OrderedQuadStats, CanvasEffectStats) {
        let stencil = self.acquire_mask_stencil(gpu, frame.target, frame.primitives, trace.is_some());
        self.render_canvas_primitives_with_stencil(gpu, encoder, textures, frame, lightmap, stencil.as_ref(), trace)
    }

    /// Use the Canvas pass attachment also held by the caller for Frame Debugger inspection.
    #[allow(clippy::too_many_arguments)]
    pub fn render_canvas_primitives_with_stencil(&self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, textures: &mut BindlessTextureTable,
        frame: OrderedPrimitivePass<'_>, lightmap: Option<&LightMap2D>, stencil: Option<&CanvasMaskStencil>, trace: Option<OrderedPassTrace<'_>>,
    ) -> (OrderedQuadStats, CanvasEffectStats) {
        let plan = EffectPlan::new(frame.primitives, gpu.device.limits().max_texture_dimension_2d);
        let effects = plan.as_ref().map_or_else(CanvasEffectStats::default, |plan| plan.stats);
        let active_plan = plan.as_ref().filter(|plan| plan.has_work());
        let prepared = active_plan.map(|plan| {
            let mut scratch = self.effect_scratch.lock().unwrap_or_else(|e| e.into_inner());
            self.effect_pipelines.get_or_init(|| EffectPipelines::new(gpu, self))
                .prepare(self, gpu, encoder, textures, frame.glyph_atlas, plan, &mut scratch)
        });
        let (atlas_extent, masks) = match prepared {
            Some((size, coverage, outline)) => (size, Some((coverage, outline))),
            None => ([1, 1], None),
        };
        let composed = active_plan.map_or(std::borrow::Cow::Borrowed(frame.primitives), |plan| plan.compose(frame.primitives, atlas_extent));
        let primitives = composed.as_ref();
        if primitives.iter().all(|item| item.effect().is_some()) && frame.clear.is_none() {
            return (OrderedQuadStats::default(), effects);
        }
        let (mut pass, label, mut observer) = begin_traced_quad_pass(encoder, frame.target, frame.clear, stencil.map(CanvasMaskStencil::attachment), trace);
        if primitives.is_empty() { return (OrderedQuadStats::default(), effects); }
        if observer.is_some() { pass.push_debug_group(label); }
        let shared = self.bind_shared_with_masks(gpu, textures, &mut pass, frame.space, frame.glyph_atlas, lightmap, masks.as_ref());
        let mut stats = OrderedQuadStats::default();
        self.draw_primitives(gpu, textures, &mut pass, &mut stats, &shared, primitives, None, stencil.is_some(), &mut observer);
        if observer.is_some() { pass.pop_debug_group(); }
        (stats, effects)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_canvas_coverage(&self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, textures: &mut BindlessTextureTable,
        space: OrderedQuadSpace, glyph_atlas: Option<&GlyphAtlas>, target: &wgpu::TextureView, pipeline: &wgpu::RenderPipeline, quads: &[ProjectedQuad],
    ) {
        // The atlas stores source coverage. The composed shadow and outline carry the Canvas clip chain.
        let mut pass = begin_quad_pass(encoder, target, Some(wgpu::Color::TRANSPARENT), None);
        let shared = self.bind_shared(gpu, textures, &mut pass, space, glyph_atlas, None);
        pass.set_pipeline(pipeline);
        let triangles = quads.iter().flat_map(|quad| quad.triangles().enumerate().map(|(i, tri)| (tri, i == 0, None)));
        draw_instances(gpu, textures, &self.upload_pool, &mut pass, &mut OrderedQuadStats::default(), shared.normals, 3, triangles, |tri| &mut tri.material, &mut None);
    }
}
