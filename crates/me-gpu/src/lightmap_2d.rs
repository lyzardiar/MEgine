//! Per-sorting-layer HDR point lighting and hard shadows for world 2D.

use crate::quad_batch::quad_primitive;
use crate::GpuDevice;
use bytemuck::{Pod, Zeroable};
use me_base::{Mat4, Vec4};
use std::ops::Range;

mod mrt;
pub use mrt::{LightMap2DDirectionalFrame, LightMap2DDirectionalPoint, LightMap2DDirectionalSlice};
pub(crate) use mrt::{DIRECTIONAL_BASIS_WGSL, MAX_DIRECTIONAL_SLICES};
use mrt::{DIRECTIONAL_STRIDE, color_attachments};

pub const LIGHTMAP_2D_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const STENCIL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;

/// World XY triangles already clipped or extruded by the caller to represent hard shadows.
#[derive(Clone, Copy, Debug, Default)]
pub enum LightMap2DShadow<'a> {
    #[default]
    None,
    FullyOccluded,
    Triangles(&'a [[[f32; 2]; 3]]),
}

#[derive(Clone, Copy, Debug)]
pub struct LightMap2DPoint<'a> {
    pub center: [f32; 2],
    pub inner_radius: f32,
    pub outer_radius: f32,
    pub linear_rgb: [f32; 3],
    pub falloff_exponent: f32,
    pub shadow_strength: f32,
    pub shadow: LightMap2DShadow<'a>,
}

#[derive(Clone, Copy, Debug)]
pub struct LightMap2DSlice<'a> {
    pub global_linear_rgb: [f32; 3],
    pub points: &'a [LightMap2DPoint<'a>],
}

/// Match the world quad target dimensions and its view-projection. Empty slices encode no passes.
#[derive(Clone, Copy, Debug)]
pub struct LightMap2DFrame<'a> {
    pub size: [u32; 2],
    pub view_proj: Mat4,
    pub slices: &'a [LightMap2DSlice<'a>],
}

pub struct LightMap2D {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    stride: u32,
    globals: [[f32; 4]; MAX_DIRECTIONAL_SLICES],
}

impl LightMap2D {
    fn new(gpu: &GpuDevice, size: wgpu::Extent3d) -> Self {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("lightmap_2d"), size, mip_level_count: 1, sample_count: 1,
            dimension: wgpu::TextureDimension::D2, format: LIGHTMAP_2D_FORMAT, view_formats: &[],
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default()
        });
        Self { texture, view, stride: 1, globals: [[0.0; 4]; MAX_DIRECTIONAL_SLICES] }
    }

    pub fn view(&self) -> &wgpu::TextureView { &self.view }
    /// Physical texture layers per logical sorting-layer class.
    pub fn layer_stride(&self) -> u32 { self.stride }
    pub(crate) fn globals(&self) -> [[f32; 4]; MAX_DIRECTIONAL_SLICES] { self.globals }

    /// Freeze the array in the current command buffer after lighting and before another frame writes it.
    /// Submit the encoder in frame order, as with any captured color attachment.
    pub fn snapshot(&self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder) -> Self {
        let snapshot = Self { stride: self.stride, globals: self.globals, ..Self::new(gpu, self.texture.size()) };
        encoder.copy_texture_to_texture(self.texture.as_image_copy(), snapshot.texture.as_image_copy(), self.texture.size());
        snapshot
    }
}

pub(crate) fn white_lightmap(gpu: &GpuDevice) -> LightMap2D {
    let size = lightmap_extent(gpu, 1, 1, 1);
    let map = LightMap2D::new(gpu, size);
    let white = [[0x3c00u16; 4]; 2]; // IEEE 754 binary16 1.0
    gpu.queue.write_texture(map.texture.as_image_copy(), bytemuck::cast_slice(&white[..size.depth_or_array_layers as usize]),
        wgpu::TexelCopyBufferLayout { bytes_per_row: Some(8), rows_per_image: Some(1), ..Default::default() }, size);
    map
}

fn lightmap_extent(gpu: &GpuDevice, width: u32, height: u32, layers: u32) -> wgpu::Extent3d {
    // GLES infers 2D and cubemap targets from the physical layer count.
    let pad = gpu.caps.backend == wgpu::Backend::Gl && (layers == 1 || layers.is_multiple_of(6));
    wgpu::Extent3d { width, height, depth_or_array_layers: layers + u32::from(pad) }
}

pub const LIGHTMAP_2D_PASS: &str = "lightmap_2d";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LightMap2DEventKind { Clear, ShadowStencil, Accumulate }

impl LightMap2DEventKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Clear => LIGHTMAP_2D_PASS,
            Self::ShadowStencil => "light_2d_shadow_stencil",
            Self::Accumulate => "light_2d_accumulate",
        }
    }
}

pub struct LightMap2DEvent {
    pub kind: LightMap2DEventKind,
    pub point_index: Option<usize>,
    pub vertices: Range<u32>,
    pub instances: Range<u32>,
    pub cpu_encode_us: f64,
}

pub struct LightMap2DPassInfo<'a> {
    pub color: &'a wgpu::TextureView,
    pub directional_colors: Option<[&'a wgpu::TextureView; 3]>,
    pub slice: u32,
    pub color_load: wgpu::LoadOp<wgpu::Color>,
}

/// Receives physical pass boundaries, including the continuation after stencil rollover.
pub trait LightMap2DObserver {
    fn captures_draw_events(&self) -> bool { true }
    fn begin_pass(&mut self, info: &LightMap2DPassInfo<'_>) -> Option<wgpu::RenderPassTimestampWrites<'_>>;
    /// Returns true to stop encoding immediately after the reported event, for replay.
    fn event(&mut self, event: LightMap2DEvent) -> bool;
    fn end_pass(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, info: &LightMap2DPassInfo<'_>);
}

struct Targets {
    map: LightMap2D,
    layers: Vec<wgpu::TextureView>,
    stencil: wgpu::TextureView,
}

impl Targets {
    fn new(gpu: &GpuDevice, size: wgpu::Extent3d, stencil: wgpu::TextureView) -> Self {
        let map = LightMap2D::new(gpu, size);
        let layers = (0..size.depth_or_array_layers).map(|base_array_layer| {
            map.texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2), base_array_layer, array_layer_count: Some(1), ..Default::default()
            })
        }).collect();
        Self { map, layers, stencil }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PointInstance {
    center_radii: [f32; 4],
    rgb_exponent: [f32; 4],
    transmission_height: [f32; 2],
}

struct PointDraw {
    point_index: usize,
    instance: u32,
    scissor: [u32; 4],
    stencil_vertices: Range<u32>,
    partial_shadow: bool,
}

struct Pipelines {
    stencil: wgpu::RenderPipeline,
    unshadowed: wgpu::RenderPipeline,
    lit: wgpu::RenderPipeline,
    shadowed: wgpu::RenderPipeline,
}

impl Pipelines {
    fn new(gpu: &GpuDevice, shader: &wgpu::ShaderModule, layout: &wgpu::PipelineLayout, directional: bool) -> Self {
        let pipeline = |label, compare, write_stencil| create_pipeline(gpu, shader, layout, label, compare, write_stencil, directional);
        Self {
            stencil: pipeline("light_2d_shadow_stencil", wgpu::CompareFunction::Always, true),
            unshadowed: pipeline("light_2d_accumulate", wgpu::CompareFunction::Always, false),
            lit: pipeline("light_2d_accumulate_lit", wgpu::CompareFunction::NotEqual, false),
            shadowed: pipeline("light_2d_accumulate_shadowed", wgpu::CompareFunction::Equal, false),
        }
    }
}

const FRAME_BANKS: usize = 3;
const LIGHTMAP_UPLOAD_SLOTS: usize = 8;

struct LightMapUploadBank {
    uniform_slots: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
    points_ring: Vec<Option<wgpu::Buffer>>,
    triangles_ring: Vec<Option<wgpu::Buffer>>,
    upload_cursor: usize,
    upload_epoch: u64,
}

impl Default for LightMapUploadBank {
    fn default() -> Self {
        Self {
            uniform_slots: Vec::new(),
            points_ring: Vec::new(),
            triangles_ring: Vec::new(),
            upload_cursor: 0,
            upload_epoch: u64::MAX,
        }
    }
}

struct PreparedSlice {
    base: usize,
    index: u32,
    global: [f32; 3],
    draws: Range<usize>,
    points: Range<usize>,
    triangles: Range<usize>,
}

pub struct LightMap2DRenderer {
    layout: wgpu::BindGroupLayout,
    shader: wgpu::ShaderModule,
    pipeline_layout: wgpu::PipelineLayout,
    flat: Pipelines,
    directional: Option<Pipelines>,
    targets: Option<Targets>,
    upload_banks: [LightMapUploadBank; FRAME_BANKS],
    scratch_slices: Vec<PreparedSlice>,
    scratch_draws: Vec<PointDraw>,
    scratch_points: Vec<PointInstance>,
    scratch_triangles: Vec<[f32; 2]>,
}

impl LightMap2DRenderer {
    pub fn new(gpu: &GpuDevice) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(LIGHTMAP_2D_PASS), source: wgpu::ShaderSource::Wgsl(format!("{DIRECTIONAL_BASIS_WGSL}\n{}", include_str!("lightmap_2d.wgsl")).into()),
        });
        let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lightmap_2d_view_proj"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0, visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let pipeline_layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(LIGHTMAP_2D_PASS), bind_group_layouts: &[Some(&layout)], immediate_size: 0,
        });
        let flat = Pipelines::new(gpu, &shader, &pipeline_layout, false);
        Self {
            layout, shader, pipeline_layout, flat, directional: None, targets: None,
            upload_banks: Default::default(),
            scratch_slices: Vec::new(), scratch_draws: Vec::new(),
            scratch_points: Vec::new(), scratch_triangles: Vec::new(),
        }
    }

    /// Encode lighting in the caller's command buffer and return the array for ordered quads.
    /// Slices may contain zero-energy lighting. Pass an empty slice list for full passthrough.
    /// If an observer stops early, the array may contain only a prefix of this frame's lighting.
    pub fn render(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, frame: LightMap2DFrame<'_>,
        observer: Option<&mut dyn LightMap2DObserver>,
    ) -> Option<&LightMap2D> {
        let slices = frame.slices.iter().map(|slice| (slice.global_linear_rgb, slice.points.iter().copied().map(|point| (point, 1.0))));
        self.render_slices(gpu, encoder, frame.size, frame.view_proj, 1, slices, observer)
    }

    /// Encode flat energy and three signed directional coefficients in the same stencil pass.
    /// Call only when a visible lit Sprite has an active normal map for this frame.
    pub fn render_directional(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, frame: LightMap2DDirectionalFrame<'_>,
        observer: Option<&mut dyn LightMap2DObserver>,
    ) -> Option<&LightMap2D> {
        assert!(frame.slices.len() <= MAX_DIRECTIONAL_SLICES, "directional Light2D supports up to five logical slices");
        let slices = frame.slices.iter().map(|slice| (slice.global_linear_rgb, slice.points.iter().map(|point| (point.light, point.height))));
        self.render_slices(gpu, encoder, frame.size, frame.view_proj, DIRECTIONAL_STRIDE, slices, observer)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_slices<'p>(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, dimensions: [u32; 2], view_proj: Mat4, stride: u32,
        slices: impl ExactSizeIterator<Item = ([f32; 3], impl Iterator<Item = (LightMap2DPoint<'p>, f32)>)>,
        mut observer: Option<&mut dyn LightMap2DObserver>,
    ) -> Option<&LightMap2D> {
        if slices.len() == 0 || dimensions.contains(&0) { return None; }
        let [width, height] = dimensions;
        let size = lightmap_extent(gpu, width, height, slices.len() as u32 * stride);
        if self.targets.as_ref().is_none_or(|targets| targets.map.texture.size() != size) {
            let reused_stencil = self.targets.as_ref().filter(|targets| {
                let prev = targets.map.texture.size();
                prev.width == width && prev.height == height
            }).map(|targets| targets.stencil.clone());
            let stencil = reused_stencil.unwrap_or_else(|| gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("lightmap_2d_stencil"),
                size: wgpu::Extent3d { depth_or_array_layers: 1, ..size },
                mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
                format: STENCIL_FORMAT, usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[],
            }).create_view(&wgpu::TextureViewDescriptor::default()));
            self.targets = Some(Targets::new(gpu, size, stencil));
        }
        let directional = stride == DIRECTIONAL_STRIDE;
        let pipelines = if directional {
            self.directional.get_or_insert_with(|| Pipelines::new(gpu, &self.shader, &self.pipeline_layout, true))
        } else { &self.flat };
        let targets = self.targets.as_mut().unwrap();
        targets.map.stride = stride;
        targets.map.globals.fill([0.0; 4]);
        let epoch = crate::device::current_submit_epoch();
        let bank = &mut self.upload_banks[(epoch as usize) % FRAME_BANKS];
        if bank.upload_epoch != epoch {
            bank.upload_epoch = epoch;
            bank.upload_cursor = 0;
        }
        let slot = bank.upload_cursor;
        bank.upload_cursor = slot + 1;
        let overflow_uniform;
        let uniform_bg = if slot < LIGHTMAP_UPLOAD_SLOTS {
            if slot >= bank.uniform_slots.len() {
                let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("me-gpu-quad-uniform"),
                    size: std::mem::size_of::<[[f32; 4]; 4]>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("me-gpu-quad-bg"), layout: &self.layout,
                    entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
                });
                bank.uniform_slots.push((buffer, bg));
                bank.points_ring.push(None);
                bank.triangles_ring.push(None);
            }
            let (uniform_buf, uniform_bg) = &bank.uniform_slots[slot];
            gpu.queue.write_buffer(uniform_buf, 0, bytemuck::bytes_of(&view_proj.to_cols_array_2d()));
            uniform_bg
        } else {
            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("me-gpu-quad-uniform"),
                size: std::mem::size_of::<[[f32; 4]; 4]>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            gpu.queue.write_buffer(&buffer, 0, bytemuck::bytes_of(&view_proj.to_cols_array_2d()));
            overflow_uniform = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("me-gpu-quad-bg"), layout: &self.layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
            });
            &overflow_uniform
        };

        self.scratch_slices.clear();
        self.scratch_draws.clear();
        self.scratch_points.clear();
        self.scratch_triangles.clear();
        for (index, (global, slice_points)) in slices.enumerate() {
            let base = index * stride as usize;
            if directional { targets.map.globals[index] = [global[0], global[1], global[2], 0.0]; }
            let (draws, points, triangles) = prepare_slice(
                dimensions, view_proj, slice_points,
                &mut self.scratch_draws, &mut self.scratch_points, &mut self.scratch_triangles,
            );
            self.scratch_slices.push(PreparedSlice { base, index: index as u32, global, draws, points, triangles });
        }
        let mut overflow_pts = None;
        let mut overflow_tris = None;
        let points_slot = if slot < LIGHTMAP_UPLOAD_SLOTS { &mut bank.points_ring[slot] } else { &mut overflow_pts };
        let triangles_slot = if slot < LIGHTMAP_UPLOAD_SLOTS { &mut bank.triangles_ring[slot] } else { &mut overflow_tris };
        let points_buf = upload_ring_buffer(gpu, points_slot, "lightmap_2d_points", bytemuck::cast_slice(&self.scratch_points));
        let triangles_buf = upload_ring_buffer(gpu, triangles_slot, "lightmap_2d_triangles", bytemuck::cast_slice(&self.scratch_triangles));
        let pt_bytes = std::mem::size_of::<PointInstance>() as u64;
        let tri_bytes = std::mem::size_of::<[f32; 2]>() as u64;
        for slice in &self.scratch_slices {
            let [r, g, b] = slice.global.map(f64::from);
            let mut info = LightMap2DPassInfo {
                color: &targets.layers[slice.base], slice: slice.index,
                directional_colors: directional.then(|| std::array::from_fn(|i| &targets.layers[slice.base + i + 1])),
                color_load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
            };
            let points = points_buf.filter(|_| !slice.points.is_empty())
                .map(|buf| (buf, (slice.points.start as u64 * pt_bytes)..(slice.points.end as u64 * pt_bytes)));
            let triangles = triangles_buf.filter(|_| !slice.triangles.is_empty())
                .map(|buf| (buf, (slice.triangles.start as u64 * tri_bytes)..(slice.triangles.end as u64 * tri_bytes)));
            let mut remaining = &self.scratch_draws[slice.draws.clone()];
            loop {
                let mut stencil_count = 0;
                let end = remaining.iter().position(|draw| {
                    stencil_count += usize::from(!draw.stencil_vertices.is_empty());
                    stencil_count > usize::from(u8::MAX)
                }).unwrap_or(remaining.len());
                let buffers = SliceBuffers { uniform: uniform_bg, points: points.as_ref().map(|(b, r)| (*b, r.clone())), triangles: triangles.as_ref().map(|(b, r)| (*b, r.clone())) };
                if Self::render_pass(gpu, encoder, &info, &targets.stencil, buffers, pipelines, &remaining[..end], &mut observer) {
                    return Some(&targets.map);
                }
                remaining = &remaining[end..];
                if remaining.is_empty() { break; }
                info.color_load = wgpu::LoadOp::Load;
            }
        }
        Some(&targets.map)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_pass(gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, info: &LightMap2DPassInfo<'_>,
        stencil: &wgpu::TextureView, buffers: SliceBuffers<'_>, pipelines: &Pipelines, draws: &[PointDraw], observer: &mut Option<&mut dyn LightMap2DObserver>,
    ) -> bool {
        let query = observer.as_deref_mut().and_then(|o| o.begin_pass(info))
            .map(|w| (w.query_set.clone(), w.beginning_of_pass_write_index, w.end_of_pass_write_index));
        let trace_draws = observer.as_ref().is_some_and(|o| o.captures_draw_events());
        let started = trace_draws.then(crate::time::Instant::now);
        let attachments = color_attachments(info);
        let attachment_count = if info.directional_colors.is_some() { DIRECTIONAL_STRIDE as usize } else { 1 };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(LIGHTMAP_2D_PASS),
            color_attachments: &attachments[..attachment_count],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: stencil, depth_ops: None,
                stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Discard }),
            }),
            timestamp_writes: query.as_ref().map(|(query_set, begin, end)| wgpu::RenderPassTimestampWrites {
                query_set, beginning_of_pass_write_index: *begin, end_of_pass_write_index: *end,
            }),
            occlusion_query_set: None, multiview_mask: None,
        });
        let mut stopped = trace_draws && report(observer, started, LightMap2DEventKind::Clear, None, 0..0, 0..0);
        if !stopped && !draws.is_empty() {
            pass.set_bind_group(0, buffers.uniform, &[]);
            let mut stencil_ref = 0;
            for draw in draws {
                let [x, y, w, h] = draw.scissor;
                pass.set_scissor_rect(x, y, w, h);
                let has_shadow = !draw.stencil_vertices.is_empty();
                if has_shadow {
                    stencil_ref += 1;
                    pass.set_stencil_reference(stencil_ref);
                    let started = trace_draws.then(crate::time::Instant::now);
                    pass.set_pipeline(&pipelines.stencil);
                    let (tri_buf, tri_range) = buffers.triangles.as_ref().unwrap();
                    pass.set_vertex_buffer(0, tri_buf.slice(tri_range.clone()));
                    if trace_draws { pass.insert_debug_marker(LightMap2DEventKind::ShadowStencil.label()); }
                    pass.draw(draw.stencil_vertices.clone(), 0..1);
                    stopped = trace_draws && report(observer, started, LightMap2DEventKind::ShadowStencil, Some(draw.point_index), draw.stencil_vertices.clone(), 0..1);
                    if stopped { break; }
                }
                let (pt_buf, pt_range) = buffers.points.as_ref().unwrap();
                pass.set_vertex_buffer(0, pt_buf.slice(pt_range.clone()));
                let pipeline = if has_shadow { &pipelines.lit } else { &pipelines.unshadowed };
                for pipeline in std::iter::once(pipeline).chain(draw.partial_shadow.then_some(&pipelines.shadowed)) {
                    let started = trace_draws.then(crate::time::Instant::now);
                    pass.set_pipeline(pipeline);
                    if trace_draws { pass.insert_debug_marker(LightMap2DEventKind::Accumulate.label()); }
                    let instances = draw.instance..draw.instance + 1;
                    pass.draw(0..4, instances.clone());
                    stopped = trace_draws && report(observer, started, LightMap2DEventKind::Accumulate, Some(draw.point_index), 0..4, instances);
                    if stopped { break; }
                }
                if stopped { break; }
            }
        }
        drop(pass);
        if let Some(observer) = observer { observer.end_pass(gpu, encoder, info); }
        stopped
    }
}

struct SliceBuffers<'a> {
    uniform: &'a wgpu::BindGroup,
    points: Option<(&'a wgpu::Buffer, Range<u64>)>,
    triangles: Option<(&'a wgpu::Buffer, Range<u64>)>,
}

fn upload_ring_buffer<'a>(gpu: &GpuDevice, slot: &'a mut Option<wgpu::Buffer>, label: &str, bytes: &[u8]) -> Option<&'a wgpu::Buffer> {
    if bytes.is_empty() { return None; }
    let needed = bytes.len() as u64;
    if slot.as_ref().is_none_or(|buf| buf.size() < needed) {
        let size = needed.max(256).next_power_of_two();
        *slot = Some(gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label), size,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
    }
    let buf = slot.as_ref().unwrap();
    gpu.queue.write_buffer(buf, 0, bytes);
    Some(buf)
}

fn report(observer: &mut Option<&mut dyn LightMap2DObserver>, started: Option<crate::time::Instant>, kind: LightMap2DEventKind,
    point_index: Option<usize>, vertices: Range<u32>, instances: Range<u32>,
) -> bool {
    observer.as_deref_mut().is_some_and(|o| o.event(LightMap2DEvent {
        kind, point_index, vertices, instances, cpu_encode_us: started.unwrap().elapsed().as_secs_f64() * 1_000_000.0,
    }))
}

fn prepare_slice<'a>(
    size: [u32; 2], view_proj: Mat4, inputs: impl Iterator<Item = (LightMap2DPoint<'a>, f32)>,
    draws: &mut Vec<PointDraw>, points: &mut Vec<PointInstance>, triangles: &mut Vec<[f32; 2]>,
) -> (Range<usize>, Range<usize>, Range<usize>) {
    let draws_start = draws.len();
    let points_start = points.len();
    let triangles_start = triangles.len();
    for (point_index, (point, height)) in inputs.enumerate() {
        if point.outer_radius <= 1e-5 || point.linear_rgb == [0.0; 3] { continue; }
        let Some(scissor) = point_scissor(size, view_proj, point.center, point.outer_radius) else { continue; };
        let strength = point.shadow_strength.clamp(0.0, 1.0);
        let mut rgb = point.linear_rgb;
        let start = (triangles.len() - triangles_start) as u32;
        if strength > 0.0 {
            match point.shadow {
                LightMap2DShadow::FullyOccluded => {
                    if strength == 1.0 { continue; }
                    rgb = rgb.map(|c| c * (1.0 - strength));
                }
                LightMap2DShadow::Triangles(geometry) => triangles.extend_from_slice(geometry.as_flattened()),
                LightMap2DShadow::None => {}
            }
        }
        let end = (triangles.len() - triangles_start) as u32;
        draws.push(PointDraw { point_index, instance: (points.len() - points_start) as u32, scissor, stencil_vertices: start..end, partial_shadow: start != end && strength < 1.0 });
        let [x, y] = point.center;
        points.push(PointInstance {
            center_radii: [x, y, point.inner_radius, point.outer_radius],
            rgb_exponent: [rgb[0], rgb[1], rgb[2], point.falloff_exponent],
            transmission_height: [1.0 - strength, if height.is_finite() { height.clamp(0.05, 256.0) } else { 1.0 }],
        });
    }
    (draws_start..draws.len(), points_start..points.len(), triangles_start..triangles.len())
}

fn point_scissor([width, height]: [u32; 2], view_proj: Mat4, [x, y]: [f32; 2], radius: f32) -> Option<[u32; 4]> {
    let corners = [[x - radius, y - radius], [x - radius, y + radius], [x + radius, y - radius], [x + radius, y + radius]]
        .map(|[x, y]| view_proj * Vec4::new(x, y, 0.0, 1.0));
    if corners.iter().any(|p| !p.is_finite()) || corners.iter().all(|p| p.w <= 0.0) { return None; }
    // A perspective quad crossing the eye plane can cover more than its projected corners.
    if corners.iter().any(|p| p.w <= 0.0) { return Some([0, 0, width, height]); }
    let pixels = corners.map(|p| [(p.x / p.w * 0.5 + 0.5) * width as f32, (0.5 - p.y / p.w * 0.5) * height as f32]);
    let bounds = |axis: usize, extent: u32| {
        let min = pixels.iter().map(|p| p[axis]).fold(f32::INFINITY, f32::min);
        let max = pixels.iter().map(|p| p[axis]).fold(f32::NEG_INFINITY, f32::max);
        (min.floor().clamp(0.0, extent as f32) as u32, max.ceil().clamp(0.0, extent as f32) as u32)
    };
    let (x0, x1) = bounds(0, width);
    let (y0, y1) = bounds(1, height);
    (x0 < x1 && y0 < y1).then(|| [x0, y0, x1 - x0, y1 - y0])
}

fn create_pipeline(gpu: &GpuDevice, shader: &wgpu::ShaderModule, layout: &wgpu::PipelineLayout, label: &str,
    compare: wgpu::CompareFunction, write_stencil: bool, directional: bool,
) -> wgpu::RenderPipeline {
    const STENCIL_ATTRS: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![0 => Float32x2];
    const POINT_ATTRS: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x2];
    let buffer = if write_stencil {
        wgpu::VertexBufferLayout { array_stride: 8, step_mode: wgpu::VertexStepMode::Vertex, attributes: &STENCIL_ATTRS }
    } else {
        wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<PointInstance>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &POINT_ATTRS }
    };
    let face = wgpu::StencilFaceState {
        compare, fail_op: wgpu::StencilOperation::Keep, depth_fail_op: wgpu::StencilOperation::Keep,
        pass_op: if write_stencil { wgpu::StencilOperation::Replace } else { wgpu::StencilOperation::Keep },
    };
    let add = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
    let constants = [("shadowed", f64::from(compare == wgpu::CompareFunction::Equal))];
    let targets = [(); 4].map(|()| Some(wgpu::ColorTargetState {
        format: LIGHTMAP_2D_FORMAT, blend: (!write_stencil).then_some(wgpu::BlendState { color: add, alpha: add }),
        write_mask: if write_stencil { wgpu::ColorWrites::empty() } else { wgpu::ColorWrites::COLOR },
    }));
    let fragment = match (write_stencil, directional) {
        (true, true) => "fs_stencil_directional",
        (true, false) => "fs_stencil",
        (false, true) => "fs_point_directional",
        (false, false) => "fs_point",
    };
    gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label), layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader, entry_point: Some(if write_stencil { "vs_stencil" } else { "vs_point" }),
            buffers: &[Some(buffer)], compilation_options: Default::default(),
        },
        primitive: if write_stencil { Default::default() } else { quad_primitive() },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: STENCIL_FORMAT, depth_write_enabled: Some(false), depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState { front: face, back: face, read_mask: 0xff, write_mask: if write_stencil { 0xff } else { 0 } },
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader, entry_point: Some(fragment),
            compilation_options: wgpu::PipelineCompilationOptions { constants: if write_stencil { &[] } else { &constants }, ..Default::default() },
            targets: &targets[..if directional { DIRECTIONAL_STRIDE as usize } else { 1 }],
        }),
        multiview_mask: None, cache: None,
    })
}

#[cfg(test)]
mod tests;
