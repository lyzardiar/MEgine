//! Painter-ordered instancing for transient quads, persistent blocks and projected primitives.

use crate::lightmap_2d::{DIRECTIONAL_BASIS_WGSL, white_lightmap};
use crate::quad_batch::{begin_quad_pass, begin_quad_pass_with_attachment, begin_quad_pass_with_debug};
use crate::projected_quad::{ProjectedQuad, ProjectedTriangle, WorldProjectedTriangle};
use crate::{BindlessTextureTable, GlyphAtlas, GpuDevice, LightMap2D, OrderedDrawObserver};
use me_base::Mat4;

mod canvas_effect;
mod normal;
#[path = "ordered_mask.rs"]
mod ordered_mask;
mod primitive;
mod quad_material;
mod sdf_glyph;
mod soft_clip;
mod stream;
use crate::particle_compute::OrderedParticleIndirect;
pub use canvas_effect::{CanvasEffect, CanvasEffectSource, CanvasEffectStats, MAX_CANVAS_EFFECT_BYTES, MAX_CANVAS_EFFECT_SAMPLES};
use canvas_effect::{EffectPipelines, EffectScratch};
pub use normal::QuadNormal;
use normal::{DynamicQuadPool, NormalPages, flat_normal_group};
pub use ordered_mask::{CanvasMask, CanvasMaskStencil, CanvasStencilState};
use ordered_mask::{StencilPipelines, StencilPool};
pub use primitive::OrderedPrimitive;
pub use quad_material::{OrderedQuad, QuadFilter};
pub(crate) use quad_material::QuadMaterial;
use quad_material::QuadInstance;
pub use sdf_glyph::SdfGlyphParams;
use soft_clip::SoftClipPool;
pub use stream::OrderedQuadBuffer;
use stream::{create_ordered_pipeline, draw_instances};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug)]
pub enum OrderedQuadSpace {
    Screen([u32; 2]),
    World(Mat4),
}

impl OrderedQuadSpace {
    /// Matrix mapping this space to homogeneous WGPU clip coordinates.
    pub fn view_proj(self) -> Mat4 {
        match self {
            Self::Screen([w, h]) => Mat4::from_cols_array_2d(&[
                [2.0 / w.max(1) as f32, 0.0, 0.0, 0.0],
                [0.0, -2.0 / h.max(1) as f32, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [-1.0, 1.0, 0.0, 1.0],
            ]),
            Self::World(view_proj) => view_proj,
        }
    }
}

pub struct OrderedQuadPass<'a> {
    pub target: &'a wgpu::TextureView,
    pub space: OrderedQuadSpace,
    pub quads: &'a [OrderedQuad],
    pub glyph_atlas: Option<&'a GlyphAtlas>,
    pub clear: Option<wgpu::Color>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QuadBlend { Alpha, Additive }

#[derive(Clone, Copy)]
pub enum OrderedQuadDraw<'a> {
    Stream(&'a [OrderedQuad]),
    Additive(&'a [OrderedQuad]),
    Projected(&'a [WorldProjectedTriangle]),
    ProjectedAdditive(&'a [WorldProjectedTriangle]),
    Cached(&'a OrderedQuadBuffer),
    CachedRange { buffer: &'a OrderedQuadBuffer, start: usize, end: usize },
    Particle(OrderedParticleIndirect<'a>),
    Primitives { primitives: &'a [OrderedPrimitive], light_slice: Option<u8> },
}

impl<'a> OrderedQuadDraw<'a> {
    pub fn stream(quads: &'a [OrderedQuad], blend: QuadBlend) -> Self {
        match blend {
            QuadBlend::Alpha => Self::Stream(quads),
            QuadBlend::Additive => Self::Additive(quads),
        }
    }

    fn streamed(self) -> Option<(&'a [OrderedQuad], QuadBlend)> {
        match self {
            Self::Stream(quads) => Some((quads, QuadBlend::Alpha)),
            Self::Additive(quads) => Some((quads, QuadBlend::Additive)),
            _ => None,
        }
    }

    pub fn is_empty(&self) -> bool {
        match self {
            Self::Stream(quads) | Self::Additive(quads) => quads.is_empty(),
            Self::Projected(triangles) | Self::ProjectedAdditive(triangles) => triangles.is_empty(),
            Self::Cached(buffer) => buffer.is_empty(),
            Self::CachedRange { start, end, .. } => start == end,
            Self::Particle(_) => false,
            Self::Primitives { primitives, .. } => primitives.is_empty(),
        }
    }
}

pub struct OrderedQuadStreamPass<'a> {
    pub target: &'a wgpu::TextureView,
    pub space: OrderedQuadSpace,
    pub draws: &'a [OrderedQuadDraw<'a>],
    pub glyph_atlas: Option<&'a GlyphAtlas>,
    pub clear: Option<wgpu::Color>,
}

pub struct OrderedPassTrace<'a> {
    pub label: &'a str,
    pub writes: Option<wgpu::RenderPassTimestampWrites<'a>>,
    pub draws: &'a mut dyn OrderedDrawObserver,
}

pub struct OrderedPrimitivePass<'a> {
    pub target: &'a wgpu::TextureView,
    pub space: OrderedQuadSpace,
    pub primitives: &'a [OrderedPrimitive],
    pub glyph_atlas: Option<&'a GlyphAtlas>,
    pub clear: Option<wgpu::Color>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct OrderedQuadStats {
    /// Draw calls encoded for the pass, including texture-page and buffer splits.
    pub batches: usize,
    /// Source primitives encoded by those draw calls. A clipped quad polygon counts once.
    pub quads: usize,
}

pub struct OrderedQuadRenderer {
    pipeline: wgpu::RenderPipeline,
    projected_pipeline: wgpu::RenderPipeline,
    soft_projected_pipeline: OnceLock<wgpu::RenderPipeline>,
    additive_pipeline: OnceLock<wgpu::RenderPipeline>,
    particle_pipelines: [OnceLock<wgpu::RenderPipeline>; 2],
    additive_projected_pipeline: OnceLock<wgpu::RenderPipeline>,
    shader: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    soft_layout: wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    uniform_layout: wgpu::BindGroupLayout,
    soft_uniform_layout: wgpu::BindGroupLayout,
    glyph_layout: wgpu::BindGroupLayout,
    white_lightmap: LightMap2D,
    flat_normal: wgpu::BindGroup,
    effect_pipelines: OnceLock<EffectPipelines>,
    effect_scratch: std::sync::Mutex<Option<EffectScratch>>,
    upload_pool: std::sync::Mutex<DynamicQuadPool>,
    stencil_pool: std::sync::Mutex<StencilPool>,
    soft_clip_pool: std::sync::Mutex<SoftClipPool>,
    stencil_pipelines: StencilPipelines,
}

/// Whether an 8-bit presentation target requires manual sRGB encoding.
pub fn needs_srgb_encoding(format: wgpu::TextureFormat) -> bool {
    matches!(format, wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Bgra8Unorm)
}

fn gles_ordered_quad_shader(shader: &str) -> String {
    // GLES combines each texture view with one sampler, including explicit LOD samples.
    let shader = shader.replace("sprite_tex, nearest_clamp,", "sprite_nearest_tex, nearest_clamp,")
        .replace("normal_tex, nearest_clamp,", "normal_nearest_tex, nearest_clamp,");
    format!("{DIRECTIONAL_BASIS_WGSL}\n@group(1) @binding(4) var sprite_nearest_tex: texture_2d<f32>;\n@group(3) @binding(4) var normal_nearest_tex: texture_2d<f32>;\n{shader}")
}

const ORDERED_QUAD_WGSL: &str = include_str!("ordered_quad.wgsl");

impl OrderedQuadRenderer {
    pub fn new(gpu: &GpuDevice, format: wgpu::TextureFormat, textures: &BindlessTextureTable) -> Self {
        let shader = ORDERED_QUAD_WGSL;
        let shader = if textures.slots_per_page() > 1 {
            let bindless = shader.replace("sprite_tex: texture_2d<f32>", "sprite_tex: binding_array<texture_2d<f32>>")
                .replace("textureSampleGrad(sprite_tex,", "textureSampleGrad(sprite_tex[in.texture_slot],")
                .replace("textureSampleLevel(sprite_tex,", "textureSampleLevel(sprite_tex[in.texture_slot],")
                .replace("textureLoad(sprite_tex,", "textureLoad(sprite_tex[in.texture_slot],")
                .replace("normal_tex: texture_2d<f32>", "normal_tex: binding_array<texture_2d<f32>>")
                .replace("textureSampleGrad(normal_tex,", "textureSampleGrad(normal_tex[in.normal_params.x],")
                .replace("textureLoad(normal_tex,", "textureLoad(normal_tex[in.normal_params.x],");
            format!("enable wgpu_binding_array;\n{DIRECTIONAL_BASIS_WGSL}\n{bindless}")
        } else if textures.split_sampler_views {
            gles_ordered_quad_shader(shader)
        } else {
            format!("{DIRECTIONAL_BASIS_WGSL}\n{shader}")
        };
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-gpu-ordered-quad"), source: wgpu::ShaderSource::Wgsl(shader.into()),
        });
        let uniform_binding = wgpu::BindGroupLayoutEntry {
            binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None,
        };
        let uniform_layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-gpu-ordered-quad-uniform-layout"),
            entries: &[uniform_binding],
        });
        let soft_uniform_layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-gpu-ordered-soft-clip-layout"),
            entries: &[uniform_binding, soft_clip::texture_binding()],
        });
        let glyph_layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-gpu-ordered-quad-glyph-layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0, visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                count: None,
            }, wgpu::BindGroupLayoutEntry {
                binding: 1, visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false },
                count: None,
            }, effect_texture_binding(2), effect_texture_binding(3)],
        });
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-gpu-ordered-quad-layout"),
            bind_group_layouts: &[Some(&uniform_layout), Some(&textures.layout), Some(&glyph_layout), Some(&textures.layout)], immediate_size: 0,
        });
        let soft_layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-gpu-ordered-quad-soft-layout"),
            bind_group_layouts: &[Some(&soft_uniform_layout), Some(&textures.layout), Some(&glyph_layout), Some(&textures.layout)], immediate_size: 0,
        });
        let pipeline = create_ordered_pipeline(gpu, &shader, &layout, format, false, QuadBlend::Alpha);
        let projected_pipeline = create_ordered_pipeline(gpu, &shader, &layout, format, true, QuadBlend::Alpha);
        Self { pipeline, projected_pipeline, soft_projected_pipeline: OnceLock::new(), additive_pipeline: OnceLock::new(), particle_pipelines: Default::default(), additive_projected_pipeline: OnceLock::new(),
            shader, layout, soft_layout, format, uniform_layout, soft_uniform_layout, glyph_layout,
            white_lightmap: white_lightmap(gpu), flat_normal: flat_normal_group(gpu, textures),
            effect_pipelines: OnceLock::new(), effect_scratch: std::sync::Mutex::new(None),
            upload_pool: std::sync::Mutex::new(DynamicQuadPool::default()),
            stencil_pool: std::sync::Mutex::new(StencilPool::default()),
            soft_clip_pool: std::sync::Mutex::new(SoftClipPool::default()),
            stencil_pipelines: StencilPipelines::default() }
    }

    pub fn clear_target(encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, color: wgpu::Color, depth: Option<&wgpu::TextureView>) {
        begin_quad_pass(encoder, target, Some(color), depth);
    }

    pub fn clear_target_with_timing(encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, color: wgpu::Color, depth: Option<&wgpu::TextureView>, label: &str,
        writes: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) {
        let mut pass = begin_quad_pass_with_debug(encoder, target, Some(color), depth, label, writes);
        pass.insert_debug_marker(label);
    }

    /// Submit in slice order, splitting only at consecutive texture page boundaries.
    pub fn render(&self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, textures: &mut BindlessTextureTable, frame: OrderedQuadPass<'_>) -> OrderedQuadStats {
        self.render_with_trace(gpu, encoder, textures, frame, None)
    }

    pub fn render_with_trace(&self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, textures: &mut BindlessTextureTable, frame: OrderedQuadPass<'_>,
        trace: Option<OrderedPassTrace<'_>>,
    ) -> OrderedQuadStats {
        self.render_lit_with_trace(gpu, encoder, textures, frame, None, trace)
    }

    pub fn render_lit_with_trace(&self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, textures: &mut BindlessTextureTable, frame: OrderedQuadPass<'_>,
        lightmap: Option<&LightMap2D>, trace: Option<OrderedPassTrace<'_>>,
    ) -> OrderedQuadStats {
        if frame.quads.is_empty() && frame.clear.is_none() {
            return OrderedQuadStats::default();
        }
        let (mut pass, label, mut observer) = begin_traced_quad_pass(encoder, frame.target, frame.clear, None, trace);
        if frame.quads.is_empty() {
            return OrderedQuadStats::default();
        }
        if observer.is_some() { pass.push_debug_group(label); }
        let shared = self.bind_shared(gpu, textures, &mut pass, frame.space, frame.glyph_atlas, lightmap);
        pass.set_pipeline(&self.pipeline);
        let mut stats = OrderedQuadStats::default();
        let quads = frame.quads.iter().map(|quad| (quad.instance, true, quad.source));
        draw_instances(gpu, textures, &self.upload_pool, &mut pass, &mut stats, shared.normals, 4, quads, |quad| &mut quad.material, &mut observer);
        if observer.is_some() { pass.pop_debug_group(); }
        stats
    }

    /// Submit both geometry types in slice order, batching only consecutive compatible primitives.
    pub fn render_primitives(&self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, textures: &mut BindlessTextureTable, frame: OrderedPrimitivePass<'_>) -> OrderedQuadStats {
        self.render_primitives_with_trace(gpu, encoder, textures, frame, None)
    }

    pub fn render_primitives_with_trace(&self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, textures: &mut BindlessTextureTable, frame: OrderedPrimitivePass<'_>,
        trace: Option<OrderedPassTrace<'_>>,
    ) -> OrderedQuadStats {
        self.render_primitives_lit_with_trace(gpu, encoder, textures, frame, None, trace)
    }

    pub fn render_primitives_lit_with_trace(&self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, textures: &mut BindlessTextureTable, frame: OrderedPrimitivePass<'_>,
        lightmap: Option<&LightMap2D>, trace: Option<OrderedPassTrace<'_>>,
    ) -> OrderedQuadStats {
        self.render_canvas_primitives(gpu, encoder, textures, frame, lightmap, trace).0
    }

    fn bind_shared(&self, gpu: &GpuDevice, textures: &BindlessTextureTable, pass: &mut wgpu::RenderPass<'_>, space: OrderedQuadSpace, glyph_atlas: Option<&GlyphAtlas>, lightmap: Option<&LightMap2D>) -> SharedBindings<'_> {
        self.bind_shared_with_masks(gpu, textures, pass, space, glyph_atlas, lightmap, None)
    }

    #[allow(clippy::too_many_arguments)]
    fn bind_shared_with_masks(&self, gpu: &GpuDevice, textures: &BindlessTextureTable, pass: &mut wgpu::RenderPass<'_>, space: OrderedQuadSpace,
        glyph_atlas: Option<&GlyphAtlas>, lightmap: Option<&LightMap2D>, masks: Option<&(wgpu::TextureView, Option<wgpu::TextureView>)>,
    ) -> SharedBindings<'_> {
        let lightmap = lightmap.unwrap_or(&self.white_lightmap);
        let glyph_view = glyph_atlas.map_or_else(|| textures.white_view(), |atlas| &atlas.view);
        let mask0 = masks.map_or_else(|| textures.white_view(), |masks| &masks.0);
        let mask1 = masks.and_then(|masks| masks.1.as_ref()).unwrap_or_else(|| textures.white_view());
        let (uniform_buffer, uniform, glyphs) = {
            let mut pool = self.upload_pool.lock().unwrap_or_else(|e| e.into_inner());
            let (uniform_buffer, uniform) = pool.uniform(gpu, &self.uniform_layout, space.view_proj(), lightmap);
            let glyphs = pool.glyph_bind_group(gpu, &self.glyph_layout, [glyph_view, lightmap.view(), mask0, mask1]);
            (uniform_buffer, uniform, glyphs)
        };
        pass.set_bind_group(0, &uniform, &[]);
        pass.set_bind_group(2, &glyphs, &[]);
        let normals = NormalPages { directional: lightmap.layer_stride() == 4, fallback: &self.flat_normal };
        SharedBindings { uniform_buffer, uniform, normals }
    }
}

struct SharedBindings<'a> {
    uniform_buffer: wgpu::Buffer,
    uniform: wgpu::BindGroup,
    normals: NormalPages<'a>,
}

fn effect_texture_binding(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, count: None,
        ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false } }
}

fn begin_traced_quad_pass<'encoder, 'trace>(encoder: &'encoder mut wgpu::CommandEncoder, target: &wgpu::TextureView, clear: Option<wgpu::Color>,
    attachment: Option<wgpu::RenderPassDepthStencilAttachment<'_>>, trace: Option<OrderedPassTrace<'trace>>,
) -> (wgpu::RenderPass<'encoder>, &'trace str, Option<&'trace mut dyn OrderedDrawObserver>) {
    let Some(trace) = trace else {
        let label = "me-gpu-quad-batch-pass";
        return (begin_quad_pass_with_attachment(encoder, target, clear, attachment, label, None), label, None);
    };
    let writes = match trace.writes {
        Some(writes) => Some(writes),
        None => trace.draws.begin_pass(),
    };
    let pass = begin_quad_pass_with_attachment(encoder, target, clear, attachment, trace.label, writes);
    (pass, trace.label, trace.draws.captures_draw_events().then_some(trace.draws))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn ordered_quad_fragment_shaders_translate_to_gles_with_nearest_and_linear_samplers() {
    use wgpu::naga::{ShaderStage, back::{glsl, pipeline_constants::process_overrides}, front::wgsl, valid::{Capabilities, ValidationFlags, Validator}};

    let shader = gles_ordered_quad_shader(ORDERED_QUAD_WGSL);
    let module = wgsl::parse_str(&shader).expect("ordered quad WGSL");
    let info = Validator::new(ValidationFlags::all(), Capabilities::empty()).validate(&module).expect("valid ordered quad shader");
    let options = glsl::Options::default();
    for (stage, entry) in [(ShaderStage::Vertex, "vs_projected_soft"), (ShaderStage::Fragment, "fs_main"), (ShaderStage::Fragment, "fs_mask"),
        (ShaderStage::Fragment, "fs_main_soft"), (ShaderStage::Fragment, "fs_mask_soft")] {
        let (module, info) = process_overrides(&module, &info, Some((stage, entry)), &Default::default()).expect("resolve pipeline constants");
        let pipeline = glsl::PipelineOptions { shader_stage: stage, entry_point: entry.into(), multiview: None };
        glsl::Writer::new(String::new(), &module, &info, &options, &pipeline, Default::default()).unwrap()
            .write().unwrap_or_else(|error| panic!("{entry}: {error}"));
    }
}
