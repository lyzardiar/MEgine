//! Per-sorting-layer HDR 2D lighting (Point, Spot, Freeform) with hard stencil and geometric soft shadows.

use crate::GpuDevice;
use me_base::Mat4;
use std::ops::Range;

mod encode;
mod freeform;
mod mrt;
mod pipelines;
mod soft_shadow;

use encode::{encode_hard_pass, encode_soft_lights, upload_ring_buffer};
pub use freeform::{LightMap2DFreeform, LightMap2DFreeformVertex};
pub use mrt::{LightMap2DDirectionalFrame, LightMap2DDirectionalPoint, LightMap2DDirectionalSlice};
pub(crate) use mrt::{DIRECTIONAL_BASIS_WGSL, MAX_DIRECTIONAL_SLICES};
use mrt::DIRECTIONAL_STRIDE;
#[cfg(test)]
use pipelines::point_scissor;
use pipelines::{FreeformDraw, Pipelines, PointDraw, PointInstance, prepare_point_draws};
pub use soft_shadow::LightMap2DSoftVertex;
use soft_shadow::{SoftShadowResources, create_soft_point_pipeline};
use freeform::{FreeformGpuVertex, FreeformPipelines, bounds_scissor, create_soft_freeform_pipeline};

pub const LIGHTMAP_2D_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const STENCIL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;

/// World XY shadow geometry: hard stencil triangles or geometric penumbra soft-shadow triangles.
#[derive(Clone, Copy, Debug, Default)]
pub enum LightMap2DShadow<'a> {
    #[default]
    None,
    FullyOccluded,
    Triangles(&'a [[[f32; 2]; 3]]),
    Soft(&'a [[LightMap2DSoftVertex; 3]]),
}

#[derive(Clone, Copy, Debug)]
pub struct LightMap2DPoint<'a> {
    pub center: [f32; 2],
    pub inner_radius: f32,
    pub outer_radius: f32,
    pub linear_rgb: [f32; 3],
    pub falloff_exponent: f32,
    pub shadow_strength: f32,
    pub shadow_softness: f32,
    pub shadow: LightMap2DShadow<'a>,
    /// Spot cone `[dir_x, dir_y, cos_outer_half, cos_inner_half]`. Point lights pass `[1.0, 0.0, -2.0, -2.0]`.
    pub spot_dir_cos: [f32; 4],
}

#[derive(Clone, Copy, Debug)]
pub struct LightMap2DSlice<'a> {
    pub global_linear_rgb: [f32; 3],
    pub points: &'a [LightMap2DPoint<'a>],
}

/// Extended slice carrying Point/Spot, Freeform, soft shadows, and accumulated directional global basis.
#[derive(Clone, Copy, Debug)]
pub struct LightMap2DSliceExt<'a> {
    pub global_linear_rgb: [f32; 3],
    pub directional_global_flat_rgb: [f32; 3],
    pub global_basis_rgb: [[f32; 3]; 3],
    pub points: &'a [LightMap2DPoint<'a>],
    pub point_heights: &'a [f32],
    pub freeforms: &'a [LightMap2DFreeform<'a>],
}

/// Match the world quad target dimensions and its view-projection. Empty slices encode no passes.
#[derive(Clone, Copy, Debug)]
pub struct LightMap2DFrame<'a> {
    pub size: [u32; 2],
    pub view_proj: Mat4,
    pub slices: &'a [LightMap2DSlice<'a>],
}

#[derive(Clone, Copy, Debug)]
pub struct LightMap2DFrameExt<'a> {
    pub size: [u32; 2],
    pub view_proj: Mat4,
    pub directional: bool,
    pub slices: &'a [LightMap2DSliceExt<'a>],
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
    pub fn layer_stride(&self) -> u32 { self.stride }
    pub(crate) fn globals(&self) -> [[f32; 4]; MAX_DIRECTIONAL_SLICES] { self.globals }

    pub fn snapshot(&self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder) -> Self {
        let snapshot = Self { stride: self.stride, globals: self.globals, ..Self::new(gpu, self.texture.size()) };
        encoder.copy_texture_to_texture(self.texture.as_image_copy(), snapshot.texture.as_image_copy(), self.texture.size());
        snapshot
    }
}

pub(crate) fn white_lightmap(gpu: &GpuDevice) -> LightMap2D {
    let size = lightmap_extent(gpu, 1, 1, 1);
    let map = LightMap2D::new(gpu, size);
    let white = [[0x3c00u16; 4]; 2];
    gpu.queue.write_texture(map.texture.as_image_copy(), bytemuck::cast_slice(&white[..size.depth_or_array_layers as usize]),
        wgpu::TexelCopyBufferLayout { bytes_per_row: Some(8), rows_per_image: Some(1), ..Default::default() }, size);
    map
}

fn lightmap_extent(gpu: &GpuDevice, width: u32, height: u32, layers: u32) -> wgpu::Extent3d {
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
    pub basis_clear: Option<[[f64; 3]; 3]>,
}

pub trait LightMap2DObserver {
    fn captures_draw_events(&self) -> bool { true }
    fn begin_pass(&mut self, info: &LightMap2DPassInfo<'_>) -> Option<wgpu::RenderPassTimestampWrites<'_>>;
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

const FRAME_BANKS: usize = 3;
const LIGHTMAP_UPLOAD_SLOTS: usize = 8;

#[derive(Default)]
struct LightMapUploadBank {
    uniform_slots: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
    points_ring: Vec<Option<wgpu::Buffer>>,
    triangles_ring: Vec<Option<wgpu::Buffer>>,
    freeform_ring: Vec<Option<wgpu::Buffer>>,
    soft_ring: Vec<Option<wgpu::Buffer>>,
    upload_cursor: usize,
    upload_epoch: u64,
}

struct PreparedSlice {
    base: usize,
    index: u32,
    flat_clear: [f32; 3],
    basis_clear: Option<[[f64; 3]; 3]>,
    draws: Range<usize>,
    freeform_draws: Range<usize>,
    points: Range<usize>,
    triangles: Range<usize>,
    freeform_verts: Range<usize>,
    soft_verts: Range<usize>,
}

struct SoftPipelines {
    point_flat: wgpu::RenderPipeline,
    point_dir: wgpu::RenderPipeline,
    freeform_flat: wgpu::RenderPipeline,
    freeform_dir: wgpu::RenderPipeline,
}

pub struct LightMap2DRenderer {
    layout: wgpu::BindGroupLayout,
    shader: wgpu::ShaderModule,
    pipeline_layout: wgpu::PipelineLayout,
    flat: Pipelines,
    directional: Option<Pipelines>,
    freeform_flat: Option<FreeformPipelines>,
    freeform_dir: Option<FreeformPipelines>,
    soft: Option<SoftShadowResources>,
    soft_pipelines: Option<SoftPipelines>,
    targets: Option<Targets>,
    upload_banks: [LightMapUploadBank; FRAME_BANKS],
    scratch_slices: Vec<PreparedSlice>,
    scratch_draws: Vec<PointDraw>,
    scratch_ff_draws: Vec<FreeformDraw>,
    scratch_points: Vec<PointInstance>,
    scratch_triangles: Vec<[f32; 2]>,
    scratch_ff_verts: Vec<FreeformGpuVertex>,
    scratch_soft_verts: Vec<LightMap2DSoftVertex>,
}

impl LightMap2DRenderer {
    pub fn new(gpu: &GpuDevice) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(LIGHTMAP_2D_PASS),
            source: wgpu::ShaderSource::Wgsl(format!("{DIRECTIONAL_BASIS_WGSL}\n{}", include_str!("lightmap_2d.wgsl")).into()),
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
            layout, shader, pipeline_layout, flat, directional: None,
            freeform_flat: None, freeform_dir: None, soft: None, soft_pipelines: None, targets: None,
            upload_banks: Default::default(),
            scratch_slices: Vec::new(), scratch_draws: Vec::new(), scratch_ff_draws: Vec::new(),
            scratch_points: Vec::new(), scratch_triangles: Vec::new(),
            scratch_ff_verts: Vec::new(), scratch_soft_verts: Vec::new(),
        }
    }

    pub fn render(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, frame: LightMap2DFrame<'_>,
        observer: Option<&mut dyn LightMap2DObserver>,
    ) -> Option<&LightMap2D> {
        let ext: Vec<LightMap2DSliceExt<'_>> = frame.slices.iter().map(|s| LightMap2DSliceExt {
            global_linear_rgb: s.global_linear_rgb, directional_global_flat_rgb: [0.0; 3], global_basis_rgb: [[0.0; 3]; 3],
            points: s.points, point_heights: &[], freeforms: &[],
        }).collect();
        self.render_ext(gpu, encoder, LightMap2DFrameExt { size: frame.size, view_proj: frame.view_proj, directional: false, slices: &ext }, observer)
    }

    pub fn render_directional(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, frame: LightMap2DDirectionalFrame<'_>,
        observer: Option<&mut dyn LightMap2DObserver>,
    ) -> Option<&LightMap2D> {
        let mut all_pts = Vec::new();
        let mut all_h = Vec::new();
        let mut ranges = Vec::with_capacity(frame.slices.len());
        for s in frame.slices {
            let start = all_pts.len();
            for p in s.points { all_pts.push(p.light); all_h.push(p.height); }
            ranges.push((s.global_linear_rgb, start..all_pts.len()));
        }
        let ext: Vec<LightMap2DSliceExt<'_>> = ranges.into_iter().map(|(global_linear_rgb, r)| LightMap2DSliceExt {
            global_linear_rgb, directional_global_flat_rgb: [0.0; 3], global_basis_rgb: [[0.0; 3]; 3],
            points: &all_pts[r.clone()], point_heights: &all_h[r], freeforms: &[],
        }).collect();
        self.render_ext(gpu, encoder, LightMap2DFrameExt { size: frame.size, view_proj: frame.view_proj, directional: true, slices: &ext }, observer)
    }

    pub fn render_ext(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, frame: LightMap2DFrameExt<'_>,
        mut observer: Option<&mut dyn LightMap2DObserver>,
    ) -> Option<&LightMap2D> {
        if frame.slices.is_empty() || frame.size.contains(&0) { return None; }
        let directional = frame.directional;
        let stride = if directional { DIRECTIONAL_STRIDE } else { 1 };
        if directional {
            assert!(frame.slices.len() <= MAX_DIRECTIONAL_SLICES, "directional Light2D supports up to five logical slices");
        }
        let [width, height] = frame.size;
        let size = lightmap_extent(gpu, width, height, frame.slices.len() as u32 * stride);
        if self.targets.as_ref().is_none_or(|t| t.map.texture.size() != size) {
            let reused_stencil = self.targets.as_ref().filter(|t| {
                let prev = t.map.texture.size();
                prev.width == width && prev.height == height
            }).map(|t| t.stencil.clone());
            let stencil = reused_stencil.unwrap_or_else(|| gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("lightmap_2d_stencil"), size: wgpu::Extent3d { depth_or_array_layers: 1, ..size },
                mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
                format: STENCIL_FORMAT, usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[],
            }).create_view(&wgpu::TextureViewDescriptor::default()));
            self.targets = Some(Targets::new(gpu, size, stencil));
        }

        if directional && self.directional.is_none() {
            self.directional = Some(Pipelines::new(gpu, &self.shader, &self.pipeline_layout, true));
        }
        let has_freeform = frame.slices.iter().any(|s| !s.freeforms.is_empty());
        if has_freeform {
            if directional && self.freeform_dir.is_none() {
                self.freeform_dir = Some(FreeformPipelines::new(gpu, &self.shader, &self.pipeline_layout, true));
            } else if !directional && self.freeform_flat.is_none() {
                self.freeform_flat = Some(FreeformPipelines::new(gpu, &self.shader, &self.pipeline_layout, false));
            }
        }

        self.scratch_slices.clear();
        self.scratch_draws.clear();
        self.scratch_ff_draws.clear();
        self.scratch_points.clear();
        self.scratch_triangles.clear();
        self.scratch_ff_verts.clear();
        self.scratch_soft_verts.clear();

        let targets = self.targets.as_mut().unwrap();
        targets.map.stride = stride;
        targets.map.globals.fill([0.0; 4]);
        for (index, slice) in frame.slices.iter().enumerate() {
            let base = index * stride as usize;
            let flat_clear = [
                slice.global_linear_rgb[0] + slice.directional_global_flat_rgb[0],
                slice.global_linear_rgb[1] + slice.directional_global_flat_rgb[1],
                slice.global_linear_rgb[2] + slice.directional_global_flat_rgb[2],
            ];
            let basis_clear = if directional {
                targets.map.globals[index] = [slice.global_linear_rgb[0], slice.global_linear_rgb[1], slice.global_linear_rgb[2], 0.0];
                (slice.global_basis_rgb != [[0.0; 3]; 3]).then(|| slice.global_basis_rgb.map(|c| c.map(f64::from)))
            } else { None };
            let pts_start = self.scratch_points.len();
            let tri_start = self.scratch_triangles.len();
            let ff_start = self.scratch_ff_verts.len();
            let sv_start = self.scratch_soft_verts.len();
            let iter = slice.points.iter().enumerate().map(|(i, &p)| (p, slice.point_heights.get(i).copied().unwrap_or(1.0)));
            let (draws, points) = prepare_point_draws(
                frame.size, frame.view_proj, iter, &mut self.scratch_draws, &mut self.scratch_points,
                &mut self.scratch_triangles, &mut self.scratch_soft_verts, pts_start, tri_start, sv_start,
            );
            let ff_draws_start = self.scratch_ff_draws.len();
            for (li, ff) in slice.freeforms.iter().enumerate() {
                if ff.vertices.is_empty() || ff.linear_rgb == [0.0; 3] { continue; }
                let Some(scissor) = bounds_scissor(frame.size, frame.view_proj, ff.bounds) else { continue; };
                let strength = ff.shadow_strength.clamp(0.0, 1.0);
                let mut rgb = ff.linear_rgb;
                let st_start = (self.scratch_triangles.len() - tri_start) as u32;
                let sv_s = (self.scratch_soft_verts.len() - sv_start) as u32;
                if strength > 0.0 {
                    match ff.shadow {
                        LightMap2DShadow::FullyOccluded => {
                            if strength == 1.0 { continue; }
                            rgb = rgb.map(|c| c * (1.0 - strength));
                        }
                        LightMap2DShadow::Triangles(geo) => self.scratch_triangles.extend_from_slice(geo.as_flattened()),
                        LightMap2DShadow::Soft(geo) => {
                            if ff.shadow_softness > 1e-4 { self.scratch_soft_verts.extend_from_slice(geo.as_flattened()); }
                            else { for tri in geo { self.scratch_triangles.extend(tri.map(|v| v.position)); } }
                        }
                        LightMap2DShadow::None => {}
                    }
                }
                let st_end = (self.scratch_triangles.len() - tri_start) as u32;
                let sv_e = (self.scratch_soft_verts.len() - sv_start) as u32;
                let v_start = (self.scratch_ff_verts.len() - ff_start) as u32;
                let h = if ff.height.is_finite() { ff.height.clamp(0.05, 256.0) } else { 1.0 };
                let trans = 1.0 - strength;
                for v in ff.vertices {
                    self.scratch_ff_verts.push(FreeformGpuVertex {
                        position: v.position, dir_hint: v.dir_hint,
                        rgb_exponent: [rgb[0], rgb[1], rgb[2], ff.falloff_exponent],
                        falloff_trans_height: [v.falloff, trans, h],
                    });
                }
                let v_end = (self.scratch_ff_verts.len() - ff_start) as u32;
                self.scratch_ff_draws.push(FreeformDraw {
                    light_index: li, vertices: v_start..v_end, scissor,
                    stencil_vertices: st_start..st_end, partial_shadow: st_start != st_end && strength < 1.0,
                    soft_vertices: sv_s..sv_e,
                });
            }
            self.scratch_slices.push(PreparedSlice {
                base, index: index as u32, flat_clear, basis_clear, draws,
                freeform_draws: ff_draws_start..self.scratch_ff_draws.len(), points,
                triangles: tri_start..self.scratch_triangles.len(),
                freeform_verts: ff_start..self.scratch_ff_verts.len(),
                soft_verts: sv_start..self.scratch_soft_verts.len(),
            });
        }

        let has_soft = !self.scratch_soft_verts.is_empty();
        if has_soft && self.soft.is_none() {
            let sr = SoftShadowResources::new(gpu, &self.shader, &self.layout);
            self.soft_pipelines = Some(SoftPipelines {
                point_flat: create_soft_point_pipeline(gpu, &self.shader, &sr.soft_pipeline_layout, false),
                point_dir: create_soft_point_pipeline(gpu, &self.shader, &sr.soft_pipeline_layout, true),
                freeform_flat: create_soft_freeform_pipeline(gpu, &self.shader, &sr.soft_pipeline_layout, false),
                freeform_dir: create_soft_freeform_pipeline(gpu, &self.shader, &sr.soft_pipeline_layout, true),
            });
            self.soft = Some(sr);
        }

        let epoch = crate::device::current_submit_epoch();
        let bank = &mut self.upload_banks[(epoch as usize) % FRAME_BANKS];
        if bank.upload_epoch != epoch { bank.upload_epoch = epoch; bank.upload_cursor = 0; }
        let slot = bank.upload_cursor;
        bank.upload_cursor = slot + 1;
        let overflow_uniform;
        let uniform_bg = if slot < LIGHTMAP_UPLOAD_SLOTS {
            if slot >= bank.uniform_slots.len() {
                let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("me-gpu-quad-uniform"), size: std::mem::size_of::<[[f32; 4]; 4]>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
                });
                let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("me-gpu-quad-bg"), layout: &self.layout,
                    entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
                });
                bank.uniform_slots.push((buffer, bg));
                bank.points_ring.push(None);
                bank.triangles_ring.push(None);
                bank.freeform_ring.push(None);
                bank.soft_ring.push(None);
            }
            gpu.queue.write_buffer(&bank.uniform_slots[slot].0, 0, bytemuck::bytes_of(&frame.view_proj.to_cols_array_2d()));
            &bank.uniform_slots[slot].1
        } else {
            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("me-gpu-quad-uniform"), size: std::mem::size_of::<[[f32; 4]; 4]>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
            });
            gpu.queue.write_buffer(&buffer, 0, bytemuck::bytes_of(&frame.view_proj.to_cols_array_2d()));
            overflow_uniform = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("me-gpu-quad-bg"), layout: &self.layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
            });
            &overflow_uniform
        };

        let (mut op, mut ot, mut of, mut os) = (None, None, None, None);
        let (ps, ts, fs, ss) = if slot < LIGHTMAP_UPLOAD_SLOTS {
            (&mut bank.points_ring[slot], &mut bank.triangles_ring[slot], &mut bank.freeform_ring[slot], &mut bank.soft_ring[slot])
        } else { (&mut op, &mut ot, &mut of, &mut os) };
        let points_buf = upload_ring_buffer(gpu, ps, "lightmap_2d_points", bytemuck::cast_slice(&self.scratch_points));
        let triangles_buf = upload_ring_buffer(gpu, ts, "lightmap_2d_triangles", bytemuck::cast_slice(&self.scratch_triangles));
        let freeform_buf = upload_ring_buffer(gpu, fs, "lightmap_2d_freeform", bytemuck::cast_slice(&self.scratch_ff_verts));
        let soft_buf = upload_ring_buffer(gpu, ss, "lightmap_2d_soft", bytemuck::cast_slice(&self.scratch_soft_verts));

        let pt_bytes = std::mem::size_of::<PointInstance>() as u64;
        let tri_bytes = std::mem::size_of::<[f32; 2]>() as u64;
        let ff_bytes = std::mem::size_of::<FreeformGpuVertex>() as u64;
        let pipelines = if directional { self.directional.as_ref().unwrap() } else { &self.flat };
        let ff_pipelines = if directional { self.freeform_dir.as_ref() } else { self.freeform_flat.as_ref() };
        let targets = self.targets.as_ref().unwrap();

        for slice in &self.scratch_slices {
            let [r, g, b] = slice.flat_clear.map(f64::from);
            let mut info = LightMap2DPassInfo {
                color: &targets.layers[slice.base], slice: slice.index,
                directional_colors: directional.then(|| std::array::from_fn(|i| &targets.layers[slice.base + i + 1])),
                color_load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
                basis_clear: None,
            };
            let pt_range = points_buf.filter(|_| !slice.points.is_empty()).map(|buf| (buf, (slice.points.start as u64 * pt_bytes)..(slice.points.end as u64 * pt_bytes)));
            let tri_range = triangles_buf.filter(|_| !slice.triangles.is_empty()).map(|buf| (buf, (slice.triangles.start as u64 * tri_bytes)..(slice.triangles.end as u64 * tri_bytes)));
            let ff_range = freeform_buf.filter(|_| !slice.freeform_verts.is_empty()).map(|buf| (buf, (slice.freeform_verts.start as u64 * ff_bytes)..(slice.freeform_verts.end as u64 * ff_bytes)));

            let hard_pts: Vec<&PointDraw> = self.scratch_draws[slice.draws.clone()].iter().filter(|d| d.soft_vertices.is_empty()).collect();
            let soft_pts: Vec<&PointDraw> = self.scratch_draws[slice.draws.clone()].iter().filter(|d| !d.soft_vertices.is_empty()).collect();
            let hard_ffs: Vec<&FreeformDraw> = self.scratch_ff_draws[slice.freeform_draws.clone()].iter().filter(|d| d.soft_vertices.is_empty()).collect();
            let soft_ffs: Vec<&FreeformDraw> = self.scratch_ff_draws[slice.freeform_draws.clone()].iter().filter(|d| !d.soft_vertices.is_empty()).collect();

            let mut remaining = hard_pts.as_slice();
            let mut ff_pending = hard_ffs.as_slice();
            let mut first_pass = true;
            loop {
                let mut stencil_count = 0;
                let end = remaining.iter().position(|d| {
                    stencil_count += usize::from(!d.stencil_vertices.is_empty());
                    stencil_count > usize::from(u8::MAX)
                }).unwrap_or(remaining.len());
                let ff_end = if end == remaining.len() {
                    ff_pending.iter().position(|d| {
                        stencil_count += usize::from(!d.stencil_vertices.is_empty());
                        stencil_count > usize::from(u8::MAX)
                    }).unwrap_or(ff_pending.len())
                } else { 0 };
                info.basis_clear = first_pass.then_some(slice.basis_clear).flatten();
                first_pass = false;
                let stopped = encode_hard_pass(gpu, encoder, &info, &targets.stencil, uniform_bg,
                    pt_range.as_ref().map(|(b, r)| (*b, r.clone())), tri_range.as_ref().map(|(b, r)| (*b, r.clone())),
                    ff_range.as_ref().map(|(b, r)| (*b, r.clone())), pipelines, ff_pipelines,
                    &remaining[..end], &ff_pending[..ff_end], &mut observer);
                if stopped { return Some(&targets.map); }
                remaining = &remaining[end..];
                ff_pending = &ff_pending[ff_end..];
                if remaining.is_empty() && ff_pending.is_empty() { break; }
                info.color_load = wgpu::LoadOp::Load;
                info.basis_clear = None;
            }

            if !soft_pts.is_empty() || !soft_ffs.is_empty() {
                info.color_load = wgpu::LoadOp::Load;
                info.basis_clear = None;
                let stopped = encode_soft_lights(
                    gpu, encoder, self.soft.as_mut().unwrap(), self.soft_pipelines.as_ref().unwrap(),
                    [width, height], stride, directional, &info, uniform_bg, soft_buf.unwrap(),
                    slice.soft_verts.start as u32,
                    pt_range.as_ref().map(|(b, r)| (*b, r.clone())),
                    ff_range.as_ref().map(|(b, r)| (*b, r.clone())),
                    &soft_pts, &soft_ffs, &mut observer,
                );
                if stopped { return Some(&targets.map); }
            }
        }
        Some(&targets.map)
    }
}

#[cfg(test)]
mod tests;
