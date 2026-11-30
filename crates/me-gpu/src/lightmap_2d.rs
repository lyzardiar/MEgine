//! Additive world-XY light maps and reusable 8-bit stencil for hard shadows.

use crate::{quad_batch::{quad_instances, quad_primitive, quad_uniform}, GpuDevice};
use bytemuck::{Pod, Zeroable};
use me_base::{Mat4, Vec2, Vec4};
use std::ops::Range;

pub const LIGHTMAP_2D_PASS: &str = "lightmap_2d";
pub const LIGHT_2D_SHADOW_STENCIL: &str = "light_2d_shadow_stencil";
pub const LIGHT_2D_ACCUMULATE: &str = "light_2d_accumulate";
pub(crate) const MAX_LIGHTMAP_SLICES: u32 = 5;
const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const STENCIL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;
const STENCIL_REFERENCES: usize = u8::MAX as usize;

#[derive(Clone, Copy)]
pub struct LightMap2DFrame<'a> {
    pub size: [u32; 2],
    /// World XY (z = 0) to WGPU clip space, shared with the world draw target.
    pub view_proj: Mat4,
    /// One entry per distinct lighting signature. Empty requests passthrough.
    pub slices: &'a [LightMap2DSlice<'a>],
}

pub struct LightMap2DSlice<'a> {
    /// Sum of this slice's global lights in linear RGB.
    pub ambient: [f32; 3],
    /// Points in deterministic scene order, filtered for this slice by the caller.
    pub points: &'a [LightMap2DPoint<'a>],
}

#[derive(Clone, Copy)]
pub struct LightMap2DPoint<'a> {
    pub position: Vec2,
    pub inner_radius: f32,
    pub outer_radius: f32,
    pub falloff_exponent: f32,
    /// Linear RGB already multiplied by intensity.
    pub radiance: [f32; 3],
    pub shadow_strength: f32,
    pub shadow: LightMap2DShadow<'a>,
}

#[derive(Clone, Copy, Default)]
pub enum LightMap2DShadow<'a> {
    #[default]
    None,
    /// Union of the caster volumes and any enabled self-shadow faces, in world XY.
    Triangles(&'a [[Vec2; 3]]),
    /// A self-shadowing caster contains the light; stamp the entire light quad.
    FullyOccluded,
}

#[derive(Clone, Copy)]
pub struct LightMap2DPass<'a> {
    pub label: &'static str,
    pub slice: u32,
    pub color: &'a wgpu::TextureView,
    pub color_load: wgpu::LoadOp<wgpu::Color>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LightMap2DDrawKind {
    ShadowStencil,
    Unoccluded,
    Transmitted,
}

#[derive(Clone, Debug)]
pub struct LightMap2DDraw {
    pub label: &'static str,
    pub kind: LightMap2DDrawKind,
    pub point_index: usize,
    pub scissor: [u32; 4],
    pub stencil_reference: Option<u8>,
    pub vertices: Range<u32>,
    pub instances: Range<u32>,
}

/// Callbacks reflect encoded passes and draws, including color-load continuations.
pub trait LightMap2DObserver {
    fn begin_pass(&mut self, pass: LightMap2DPass<'_>);
    fn draw(&mut self, draw: LightMap2DDraw);
    /// Runs after the pass closes, so the selected HDR layer can be copied here.
    fn end_pass(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, pass: LightMap2DPass<'_>);
    /// A replay can stop after any reported draw. Later passes are skipped.
    fn stopped(&self) -> bool { false }
}

pub struct LightMap2D {
    size: [u32; 2],
    array: wgpu::TextureView,
    slices: Vec<wgpu::TextureView>,
    stencil: wgpu::TextureView,
}

impl LightMap2D {
    fn new(gpu: &GpuDevice, [width, height]: [u32; 2], layers: u32) -> Self {
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: layers };
        let color = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(LIGHTMAP_2D_PASS), size, mip_level_count: 1, sample_count: 1,
            dimension: wgpu::TextureDimension::D2, format: COLOR_FORMAT, view_formats: &[],
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        });
        let array = color.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default()
        });
        let slices = (0..layers).map(|layer| color.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2), base_array_layer: layer, array_layer_count: Some(1), ..Default::default()
        })).collect();
        let stencil = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(LIGHT_2D_SHADOW_STENCIL), size: wgpu::Extent3d { depth_or_array_layers: 1, ..size },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: STENCIL_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[],
        }).create_view(&Default::default());
        Self { size: [width, height], array, slices, stencil }
    }

    /// Shader-visible array. Encode consumers before the next render overwrites these layers.
    pub fn array_view(&self) -> &wgpu::TextureView { &self.array }

    /// Single D2 HDR color attachment, in physical array order.
    pub fn slice_view(&self, slice: u32) -> Option<&wgpu::TextureView> { self.slices.get(slice as usize) }
}

#[derive(Default)]
pub struct LightMap2DRenderer {
    pipelines: Option<Pipelines>,
    target: Option<LightMap2D>,
}

impl LightMap2DRenderer {
    pub fn render(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, frame: LightMap2DFrame<'_>) -> Option<&LightMap2D> {
        self.encode(gpu, encoder, frame, None)
    }

    pub fn render_observed(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, frame: LightMap2DFrame<'_>, observer: &mut dyn LightMap2DObserver) -> Option<&LightMap2D> {
        self.encode(gpu, encoder, frame, Some(observer))
    }

    fn encode(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, frame: LightMap2DFrame<'_>, mut observer: Option<&mut dyn LightMap2DObserver>) -> Option<&LightMap2D> {
        if frame.slices.is_empty() || frame.size.contains(&0) || !frame.view_proj.is_finite() || stopped(&observer) { return None; }
        assert!(frame.slices.len() <= MAX_LIGHTMAP_SLICES as usize, "light map supports up to five sorting signatures");
        let pipelines = self.pipelines.get_or_insert_with(|| Pipelines::new(gpu));
        if self.target.as_ref().is_none_or(|target| target.size != frame.size || target.slices.len() != frame.slices.len()) {
            self.target = Some(LightMap2D::new(gpu, frame.size, frame.slices.len() as u32));
        }
        let target = self.target.as_ref().unwrap();
        let shared = quad_uniform(gpu, &pipelines.layout, &frame.view_proj.to_cols_array_2d());
        let ctx = EncodeContext { gpu, pipelines, target, shared: &shared };
        for (slice, input) in frame.slices.iter().enumerate() {
            let draws = SliceDraws::prepare(gpu, frame.size, frame.view_proj, input.points);
            let [r, g, b] = input.ambient.map(f64::from);
            let mut load = wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 });
            let mut lights = draws.lights.as_slice();
            loop {
                let split = lights.iter().enumerate().filter(|(_, point)| !point.shadow.is_empty())
                    .nth(STENCIL_REFERENCES).map_or(lights.len(), |(i, _)| i);
                let info = LightMap2DPass { label: LIGHTMAP_2D_PASS, slice: slice as u32, color: &target.slices[slice], color_load: load };
                ctx.encode_pass(encoder, info, &draws, &lights[..split], &mut observer);
                if stopped(&observer) { return Some(target); }
                lights = &lights[split..];
                if lights.is_empty() { break; }
                load = wgpu::LoadOp::Load;
            }
        }
        Some(target)
    }
}

struct EncodeContext<'a> {
    gpu: &'a GpuDevice,
    pipelines: &'a Pipelines,
    target: &'a LightMap2D,
    shared: &'a wgpu::BindGroup,
}

impl EncodeContext<'_> {
    fn encode_pass(&self, encoder: &mut wgpu::CommandEncoder, info: LightMap2DPass<'_>, draws: &SliceDraws, lights: &[PreparedPoint], observer: &mut Option<&mut dyn LightMap2DObserver>) {
        if let Some(observer) = observer.as_deref_mut() { observer.begin_pass(info); }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(info.label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: info.color, depth_slice: None, resolve_target: None,
                ops: wgpu::Operations { load: info.color_load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.target.stencil, depth_ops: None,
                stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Discard }),
            }),
            ..Default::default()
        });
        pass.set_bind_group(0, self.shared, &[]);
        let mut reference = 0;
        for light in lights {
            if stopped(observer) { break; }
            let [x, y, w, h] = light.scissor;
            pass.set_scissor_rect(x, y, w, h);
            if !light.shadow.is_empty() {
                reference += 1;
                pass.set_stencil_reference(u32::from(reference));
                pass.set_pipeline(&self.pipelines.stencil);
                pass.set_vertex_buffer(0, draws.shadows.as_ref().unwrap().slice(..));
                encode_draw(&mut pass, observer, light, LightMap2DDrawKind::ShadowStencil, Some(reference));
                if stopped(observer) { break; }
            }
            let stencil_reference = (!light.shadow.is_empty()).then_some(reference);
            pass.set_pipeline(if stencil_reference.is_some() { &self.pipelines.unoccluded } else { &self.pipelines.unmasked });
            pass.set_vertex_buffer(0, draws.points.as_ref().unwrap().slice(..));
            encode_draw(&mut pass, observer, light, LightMap2DDrawKind::Unoccluded, stencil_reference);
            if stencil_reference.is_some() && light.transmits && !stopped(observer) {
                pass.set_pipeline(&self.pipelines.transmitted);
                encode_draw(&mut pass, observer, light, LightMap2DDrawKind::Transmitted, stencil_reference);
            }
        }
        drop(pass);
        if let Some(observer) = observer.as_deref_mut() { observer.end_pass(self.gpu, encoder, info); }
    }
}

fn stopped(observer: &Option<&mut dyn LightMap2DObserver>) -> bool {
    observer.as_deref().is_some_and(LightMap2DObserver::stopped)
}

fn encode_draw(pass: &mut wgpu::RenderPass<'_>, observer: &mut Option<&mut dyn LightMap2DObserver>, light: &PreparedPoint, kind: LightMap2DDrawKind, stencil_reference: Option<u8>) {
    let (label, vertices, instances) = match kind {
        LightMap2DDrawKind::ShadowStencil => (LIGHT_2D_SHADOW_STENCIL, light.shadow.clone(), 0..1),
        _ => (LIGHT_2D_ACCUMULATE, 0..4, light.instance..light.instance + 1),
    };
    pass.insert_debug_marker(label);
    pass.draw(vertices.clone(), instances.clone());
    if let Some(observer) = observer.as_deref_mut() {
        observer.draw(LightMap2DDraw { label, kind, point_index: light.source, scissor: light.scissor, stencil_reference, vertices, instances });
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PointInstance {
    center_radii: [f32; 4],
    rgb_exponent: [f32; 4],
    transmission: f32,
}

struct PreparedPoint {
    source: usize,
    instance: u32,
    scissor: [u32; 4],
    shadow: Range<u32>,
    transmits: bool,
}

struct SliceDraws {
    points: Option<wgpu::Buffer>,
    shadows: Option<wgpu::Buffer>,
    lights: Vec<PreparedPoint>,
}

impl SliceDraws {
    fn prepare(gpu: &GpuDevice, size: [u32; 2], view_proj: Mat4, points: &[LightMap2DPoint<'_>]) -> Self {
        let mut lights = Vec::with_capacity(points.len());
        let mut instances = Vec::with_capacity(points.len());
        let mut vertices = Vec::new();
        for (source, point) in points.iter().enumerate() {
            if !point.outer_radius.is_finite() || point.outer_radius <= 1e-5 { continue; }
            let delta = Vec2::splat(point.outer_radius);
            let min = point.position - delta;
            let max = point.position + delta;
            let corners = [min, Vec2::new(max.x, min.y), Vec2::new(min.x, max.y), max];
            let Some(scissor) = point_scissor(size, view_proj, corners) else { continue; };
            let start = vertices.len() as u32;
            if point.shadow_strength > 0.0 {
                match point.shadow {
                    LightMap2DShadow::None => {}
                    LightMap2DShadow::Triangles(triangles) => vertices.extend(triangles.iter().flatten().map(|v| v.to_array())),
                    LightMap2DShadow::FullyOccluded => vertices.extend([0, 1, 2, 2, 1, 3].map(|i| corners[i].to_array())),
                }
            }
            let [x, y] = point.position.to_array();
            let [r, g, b] = point.radiance;
            lights.push(PreparedPoint {
                source, instance: instances.len() as u32, scissor, shadow: start..vertices.len() as u32,
                transmits: point.shadow_strength < 1.0,
            });
            instances.push(PointInstance {
                center_radii: [x, y, point.inner_radius, point.outer_radius],
                rgb_exponent: [r, g, b, point.falloff_exponent], transmission: 1.0 - point.shadow_strength,
            });
        }
        Self {
            points: (!instances.is_empty()).then(|| quad_instances(gpu, &instances)),
            shadows: (!vertices.is_empty()).then(|| quad_instances(gpu, &vertices)),
            lights,
        }
    }
}

fn point_scissor([width, height]: [u32; 2], view_proj: Mat4, corners: [Vec2; 4]) -> Option<[u32; 4]> {
    let clip = corners.map(|p| view_proj * p.extend(0.0).extend(1.0));
    let planes = [Vec4::W + Vec4::X, Vec4::W - Vec4::X, Vec4::W + Vec4::Y, Vec4::W - Vec4::Y, Vec4::Z, Vec4::W - Vec4::Z];
    if clip.iter().any(|p| !p.is_finite()) || planes.iter().any(|plane| clip.iter().all(|p| plane.dot(*p) < 0.0)) { return None; }
    // An edge crossing the eye plane can project beyond any finite corner bounds.
    if clip.iter().any(|p| p.w <= 0.0) { return Some([0, 0, width, height]); }
    let size = Vec2::new(width as f32, height as f32);
    let [min, max] = clip.iter().fold([size, Vec2::ZERO], |[min, max], p| {
        let ndc = Vec2::new(p.x, p.y) / p.w;
        let pixel = Vec2::new(ndc.x + 1.0, 1.0 - ndc.y) * size * 0.5;
        [min.min(pixel), max.max(pixel)]
    });
    let [left, top] = min.floor().clamp(Vec2::ZERO, size).as_uvec2().to_array();
    let [right, bottom] = max.ceil().clamp(Vec2::ZERO, size).as_uvec2().to_array();
    if right <= left || bottom <= top { return None; }
    Some([left, top, right - left, bottom - top])
}

struct Pipelines {
    layout: wgpu::BindGroupLayout,
    stencil: wgpu::RenderPipeline,
    unmasked: wgpu::RenderPipeline,
    unoccluded: wgpu::RenderPipeline,
    transmitted: wgpu::RenderPipeline,
}

impl Pipelines {
    fn new(gpu: &GpuDevice) -> Self {
        use wgpu::{CompareFunction, StencilOperation};
        let shader = gpu.device.create_shader_module(wgpu::include_wgsl!("lightmap_2d.wgsl"));
        let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lightmap_2d_view_projection"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0, visibility: wgpu::ShaderStages::VERTEX, count: None,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            }],
        });
        let pipeline_layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(LIGHTMAP_2D_PASS), bind_group_layouts: &[Some(&layout)], immediate_size: 0,
        });
        let build = |label, vertex, fragment, buffer, primitive, compare, write_stencil| {
            let face = wgpu::StencilFaceState {
                compare, pass_op: if write_stencil { StencilOperation::Replace } else { StencilOperation::Keep },
                ..Default::default()
            };
            let add = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
            gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label), layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some(vertex), buffers: &[Some(buffer)], compilation_options: Default::default() },
                primitive,
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: STENCIL_FORMAT, depth_write_enabled: Some(false), depth_compare: Some(CompareFunction::Always), bias: Default::default(),
                    stencil: wgpu::StencilState {
                        front: face, back: face, read_mask: u32::from(u8::MAX),
                        write_mask: if write_stencil { u32::from(u8::MAX) } else { 0 },
                    },
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader, entry_point: Some(fragment), compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: COLOR_FORMAT, blend: (!write_stencil).then_some(wgpu::BlendState { color: add, alpha: wgpu::BlendComponent::REPLACE }),
                        write_mask: if write_stencil { wgpu::ColorWrites::empty() } else { wgpu::ColorWrites::COLOR },
                    })],
                }),
                multiview_mask: None, cache: None,
            })
        };
        const SHADOW_ATTRS: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![0 => Float32x2];
        const POINT_ATTRS: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32];
        let stencil = build(LIGHT_2D_SHADOW_STENCIL, "vs_shadow", "fs_shadow", wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<[f32; 2]>() as u64, step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &SHADOW_ATTRS,
        }, Default::default(), CompareFunction::Always, true);
        let point = |compare, fragment| build(LIGHT_2D_ACCUMULATE, "vs_point", fragment, wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<PointInstance>() as u64, step_mode: wgpu::VertexStepMode::Instance,
            attributes: &POINT_ATTRS,
        }, quad_primitive(), compare, false);
        Self {
            layout, stencil, unmasked: point(CompareFunction::Always, "fs_point"),
            unoccluded: point(CompareFunction::NotEqual, "fs_point"), transmitted: point(CompareFunction::Equal, "fs_transmitted"),
        }
    }
}
