//! Painter-ordered instancing for transient quads, persistent blocks and projected primitives.

use crate::draw_truncate::OrderedQuadDebugSource;
use crate::lightmap_2d::{DIRECTIONAL_BASIS_WGSL, white_lightmap};
use crate::quad_batch::{begin_quad_pass, begin_quad_pass_with_attachment, begin_quad_pass_with_debug};
use crate::projected_quad::{ProjectedQuad, ProjectedTriangle, WorldProjectedTriangle};
use crate::{BindlessTextureTable, GlyphAtlas, GpuDevice, LightMap2D, OrderedDrawObserver, OrderedParticleQuad2D, OrderedQuadKind, OrderedQuadSource};
use bytemuck::{Pod, Zeroable};
use me_base::Mat4;

mod canvas_effect;
mod normal;
#[path = "ordered_mask.rs"]
mod ordered_mask;
mod primitive;
mod sdf_glyph;
mod soft_clip;
mod stream;
use crate::particle_compute::OrderedParticleIndirect;
pub use canvas_effect::{CanvasEffect, CanvasEffectSource, CanvasEffectStats, MAX_CANVAS_EFFECT_BYTES, MAX_CANVAS_EFFECT_SAMPLES};
use canvas_effect::{EffectPipelines, EffectScratch};
pub use normal::QuadNormal;
use normal::{DynamicQuadPool, NormalPages, flat_normal_group};
pub use ordered_mask::{CanvasMask, CanvasMaskStencil, CanvasStencilState};
use ordered_mask::StencilPipelines;
pub use primitive::OrderedPrimitive;
pub use sdf_glyph::SdfGlyphParams;
pub use stream::OrderedQuadBuffer;
use stream::{create_ordered_pipeline, draw_instances};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u32)]
pub enum QuadFilter {
    #[default]
    Linear,
    Nearest,
}

/// Straight-alpha sRGB tint. Texture and glyph UV endpoints use a top-left origin.
#[derive(Clone, Copy, Debug)]
pub struct OrderedQuad {
    pub(super) instance: QuadInstance,
    pub(super) source: Option<OrderedQuadDebugSource>,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(super) struct QuadInstance {
    pub(super) origin: [f32; 3],
    pub(super) axis_x: [f32; 3],
    pub(super) axis_y: [f32; 3],
    pub(super) material: QuadMaterial,
    // Keep the GPU stride at 176 bytes without shifting the existing attribute offsets.
    _padding: u32,
}

const _: () = assert!(std::mem::size_of::<QuadInstance>() == 176);

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(super) struct QuadMaterial {
    color: [f32; 4],
    pub(super) uv_rect: [f32; 4],
    pub(super) clip_edges: [f32; 4],
    pub(super) rect_size_radius: [f32; 3],
    pub(super) kind_texture_filter: [u32; 3],
    pub(super) uv_clamp: [f32; 4],
    normal_uv_rect: [f32; 4],
    normal_uv_clamp: [f32; 4],
    normal_params: [u32; 4],
}

impl QuadMaterial {
    pub(super) const WORLD_TRAIL: u32 = 6;
    const WORLD_LINE: u32 = 7;
    const SDF_GLYPH: u32 = 8;
    const SPRITE: u32 = 1;
    const GLYPH: u32 = 2;
    const MISSING_SPRITE: u32 = 3;
    const NEAREST_TEXEL: u32 = 2;
    const FILTER_MASK: u32 = 0xff;
    const LIGHT_ENABLED: u32 = 1 << 8;
    const CANVAS_COVERAGE: u32 = 1 << 9;
    const CANVAS_GRADIENT: u32 = 1 << 10;
    const WORLD_TRIANGLE: u32 = 1 << 11;
    const ALPHA_PREVIEW: u32 = 1 << 12;
    const LIGHT_SLICE_SHIFT: u32 = 16;
    pub(super) const UNCLIPPED: [f32; 4] = [f32::MIN, f32::MIN, f32::MAX, f32::MAX];
    const FULL_UV: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

    pub(super) fn rect_edges([x, y, w, h]: [f32; 4]) -> [f32; 4] { [x, y, x + w, y + h] }

    pub(super) fn use_effect_atlas(&mut self, [x0, y0, x1, y1]: [u32; 4], [w, h]: [u32; 2], outline: bool) {
        let [w, h] = [w as f32, h as f32];
        let [x0, y0, x1, y1] = [x0 as f32, y0 as f32, x1 as f32, y1 as f32];
        self.uv_rect = [x0 / w, y0 / h, x1 / w, y1 / h];
        self.uv_clamp = [(x0 + 0.5) / w, (y0 + 0.5) / h, (x1 - 0.5) / w, (y1 - 0.5) / h];
        self.kind_texture_filter = [if outline { 5 } else { 4 }, 0, 0];
    }

    fn set_light_slice(&mut self, slice: u8) {
        let filter = &mut self.kind_texture_filter[2];
        if *filter & Self::CANVAS_GRADIENT != 0 { return; }
        *filter = (*filter & (Self::FILTER_MASK | 0xff00_0000)) | Self::LIGHT_ENABLED | (u32::from(slice) << Self::LIGHT_SLICE_SHIFT);
    }

    fn lightmap_slice(&self) -> Option<u8> {
        let flags = self.kind_texture_filter[2];
        (flags & Self::LIGHT_ENABLED != 0).then_some((flags >> Self::LIGHT_SLICE_SHIFT) as u8)
    }

    pub(super) fn texture(&self) -> Option<u16> {
        (self.kind_texture_filter[0] == Self::SPRITE).then_some(self.kind_texture_filter[1] as u16)
    }
    pub(super) fn is_glyph(&self) -> bool {
        matches!(self.kind_texture_filter[0], Self::GLYPH | Self::SDF_GLYPH)
    }

    fn kind(&self) -> OrderedQuadKind {
        match self.kind_texture_filter[0] {
            Self::SPRITE => OrderedQuadKind::Sprite,
            Self::GLYPH | Self::SDF_GLYPH => OrderedQuadKind::Glyph,
            Self::MISSING_SPRITE => OrderedQuadKind::Missing,
            Self::WORLD_TRAIL => OrderedQuadKind::Trail,
            Self::WORLD_LINE => OrderedQuadKind::LineRenderer2D,
            _ => OrderedQuadKind::Solid,
        }
    }
}

impl OrderedQuad {
    pub(crate) fn world_line_material(color: [f32; 4]) -> Self {
        let mut quad = Self::solid([0.0; 4], color, 0.0, None);
        // The shader's solid fallback uses this color directly with the radius left at zero.
        quad.instance.material.kind_texture_filter[0] = QuadMaterial::WORLD_LINE;
        quad
    }

    pub(crate) fn world_trail_material(start: [f32; 4], end: [f32; 4], world_space: bool) -> Self {
        let mut quad = Self::solid([0.0; 4], start, 0.0, None);
        quad.instance.material.kind_texture_filter[0] = QuadMaterial::WORLD_TRAIL;
        if world_space { quad.instance.material.kind_texture_filter[2] |= QuadMaterial::WORLD_TRIANGLE; }
        quad.instance.material.normal_uv_rect = end;
        quad
    }

    /// Whether a Canvas color quad has zero tint alpha across all its vertices.
    /// Texture and glyph coverage are applied later and do not affect this test.
    pub fn canvas_vertices_transparent(&self) -> bool {
        let material = &self.instance.material;
        if material.kind_texture_filter[0] == QuadMaterial::SDF_GLYPH {
            let outline_a = if f32::from_bits(material.normal_params[0]) > 0.0 { material.normal_uv_rect[3] } else { 0.0 };
            let shadow_a = material.normal_uv_clamp[3];
            return material.color[3] <= 0.0 && outline_a <= 0.0 && shadow_a <= 0.0;
        }
        if material.color[3] <= 0.0 { return true; }
        if material.kind_texture_filter[2] & QuadMaterial::CANVAS_GRADIENT == 0 { return false; }
        let (start, end) = if material.normal_params[2] & 2 == 0 {
            (material.normal_uv_rect[3], material.normal_uv_clamp[3])
        } else {
            (material.normal_uv_clamp[3], material.normal_uv_rect[3])
        };
        // The shader interpolates this coordinate, then clamps it to the gradient range.
        let first = f32::from_bits(material.normal_params[0]);
        let last = first + f32::from_bits(material.normal_params[1]);
        (start == 0.0 && end == 0.0)
            || (start == 0.0 && first.max(last) <= 0.0)
            || (end == 0.0 && first.min(last) >= 1.0)
    }

    /// Paint-space bounds of a Canvas source, including its own clip.
    pub fn canvas_coverage_bounds(&self) -> Option<[f32; 4]> {
        let q = self.instance;
        if q.material.kind() == OrderedQuadKind::Missing || !(q.material.color[3] > 0.0) { return None; }
        let [left, top, right, bottom] = q.material.clip_edges;
        let x = q.origin[0].max(left);
        let y = q.origin[1].max(top);
        let r = (q.origin[0] + q.axis_x[0]).min(right);
        let b = (q.origin[1] + q.axis_y[1]).min(bottom);
        (r > x && b > y && [x, y, r, b].into_iter().all(f32::is_finite)).then_some([x, y, r, b])
    }

    fn for_canvas_coverage(mut self) -> Self {
        let material = &mut self.instance.material;
        material.kind_texture_filter[2] = (material.kind_texture_filter[2] & (QuadMaterial::FILTER_MASK | QuadMaterial::CANVAS_GRADIENT)) | QuadMaterial::CANVAS_COVERAGE;
        self
    }

    /// Apply an unlit Canvas gradient on one axis of the entire Image paint rect.
    /// Endpoint colors are straight-alpha linear RGBA.
    pub fn with_canvas_gradient(mut self, axis: usize, [origin, size]: [f32; 2], reverse: bool, start: [f32; 4], end: [f32; 4]) -> Self {
        let quad = &mut self.instance;
        let (position, span) = if axis == 0 { (quad.origin[0], quad.axis_x[0]) } else { (quad.origin[1], quad.axis_y[1]) };
        let offset = (position - origin) / size;
        let scale = span / size;
        let material = &mut quad.material;
        if size > 0.0 && offset.is_finite() && scale.is_finite() {
            // Canvas never binds a normal map. Reuse its vertex attributes to keep the GLES layout within 16 slots.
            material.kind_texture_filter[2] |= QuadMaterial::CANVAS_GRADIENT;
            material.normal_uv_rect = start;
            material.normal_uv_clamp = end;
            material.normal_params[..3].copy_from_slice(&[offset.to_bits(), scale.to_bits(), (axis != 0) as u32 | ((reverse as u32) << 1)]);
        }
        self
    }
    /// `bounds` and `clip` are pixel-space `[x, y, width, height]`. An empty clip suppresses the quad.
    fn screen(bounds: [f32; 4], color: [f32; 4], clip: Option<[f32; 4]>) -> Self {
        let [x, y, w, h] = bounds;
        Self { instance: QuadInstance { _padding: 0,
            origin: [x, y, 0.0], axis_x: [w, 0.0, 0.0], axis_y: [0.0, h, 0.0],
            material: QuadMaterial {
                color, clip_edges: clip.map_or(QuadMaterial::UNCLIPPED, QuadMaterial::rect_edges),
                rect_size_radius: [w, h, 0.0], uv_clamp: QuadMaterial::FULL_UV, ..QuadMaterial::zeroed()
            },
        }, source: None }
    }

    pub fn with_debug_source(mut self, source: OrderedQuadSource) -> Self {
        self.source = Some(OrderedQuadDebugSource { quad: source, particle_2d: None });
        self
    }

    pub fn with_particle_2d_debug_source(mut self, source: OrderedQuadSource, ordinal: u64, frame_index: Option<u8>) -> Self {
        self.source = Some(OrderedQuadDebugSource { quad: source, particle_2d: Some(OrderedParticleQuad2D { ordinal, frame_index }) });
        self
    }

    pub fn solid(bounds: [f32; 4], color: [f32; 4], corner_radius: f32, clip: Option<[f32; 4]>) -> Self {
        let mut quad = Self::screen(bounds, color, clip);
        quad.instance.material.rect_size_radius[2] = corner_radius;
        quad
    }

    pub fn sprite(bounds: [f32; 4], uv_rect: [f32; 4], color: [f32; 4], texture: u16, filter: QuadFilter, clip: Option<[f32; 4]>) -> Self {
        let mut quad = Self::screen(bounds, color, clip);
        quad.instance.material.uv_rect = uv_rect;
        quad.instance.material.kind_texture_filter = [QuadMaterial::SPRITE, u32::from(texture), filter as u32];
        quad
    }

    /// Display the sampled opacity as an opaque grayscale image. Applies only
    /// to this screen-space sprite, without changing the shared texture.
    pub fn sprite_alpha_preview(bounds: [f32; 4], texture: u16, filter: QuadFilter) -> Self {
        let mut quad = Self::sprite(bounds, [0.0, 0.0, 1.0, 1.0], [1.0; 4], texture, filter, None);
        quad.instance.material.kind_texture_filter[2] |= QuadMaterial::ALPHA_PREVIEW;
        quad
    }

    /// Limit interpolation to texel centers within a sprite or tile, keeping derivatives continuous.
    pub fn with_uv_clamp(mut self, bounds: [f32; 4]) -> Self {
        self.instance.material.uv_clamp = bounds;
        self
    }

    /// Interpolate in source-local texels so moving the region to a page cannot change rounding.
    pub fn with_nearest_texels(mut self, edges: [f32; 4], bounds: [f32; 4], origin: [u32; 2]) -> Self {
        let material = &mut self.instance.material;
        material.uv_rect = edges;
        material.uv_clamp = bounds;
        // Sprite quads use this field for the texture origin instead of a rounded rectangle.
        material.rect_size_radius = [origin[0] as f32, origin[1] as f32, 0.0];
        material.kind_texture_filter[2] = (material.kind_texture_filter[2] & !QuadMaterial::FILTER_MASK) | QuadMaterial::NEAREST_TEXEL;
        self
    }

    /// Opt this world quad into a 2D lightmap array slice. Missing sprites always bypass lighting.
    pub fn with_light_slice(mut self, slice: u8) -> Self {
        self.instance.material.set_light_slice(slice);
        self
    }

    pub fn with_opacity(mut self, opacity: f32) -> Self {
        self.instance.material.color[3] *= opacity;
        self
    }

    pub fn missing_sprite(bounds: [f32; 4], clip: Option<[f32; 4]>) -> Self {
        let mut quad = Self::screen(bounds, [1.0; 4], clip);
        quad.instance.material.kind_texture_filter[0] = QuadMaterial::MISSING_SPRITE;
        quad
    }

    pub fn glyph(bounds: [f32; 4], uv_rect: [f32; 4], color: [f32; 4], clip: Option<[f32; 4]>) -> Self {
        let mut quad = Self::screen(bounds, color, clip);
        quad.instance.material.uv_rect = uv_rect;
        quad.instance.material.kind_texture_filter[0] = QuadMaterial::GLYPH;
        quad
    }

    /// Place screen quads laid out in a local viewport into the enclosing render target.
    pub fn offset_screen(&mut self, [x, y]: [f32; 2]) {
        self.instance.origin[0] += x;
        self.instance.origin[1] += y;
        let edges = &mut self.instance.material.clip_edges;
        if *edges != QuadMaterial::UNCLIPPED {
            edges[0] += x;
            edges[1] += y;
            edges[2] += x;
            edges[3] += y;
        }
    }

    /// World-space top-left corner and full right/down edge vectors after the entity transform.
    pub fn world_sprite(origin: [f32; 3], [axis_x, axis_y]: [[f32; 3]; 2], uv_rect: [f32; 4], color: [f32; 4], texture: u16, filter: QuadFilter) -> Self {
        Self { instance: QuadInstance { _padding: 0,
            origin, axis_x, axis_y,
            material: QuadMaterial {
                color, uv_rect, clip_edges: QuadMaterial::UNCLIPPED, uv_clamp: QuadMaterial::FULL_UV,
                kind_texture_filter: [QuadMaterial::SPRITE, u32::from(texture), filter as u32], ..QuadMaterial::zeroed()
            },
        }, source: None }
    }

    pub fn world_solid(origin: [f32; 3], [axis_x, axis_y]: [[f32; 3]; 2], color: [f32; 4]) -> Self {
        Self { instance: QuadInstance { _padding: 0, origin, axis_x, axis_y, material: QuadMaterial { color, clip_edges: QuadMaterial::UNCLIPPED, ..QuadMaterial::zeroed() } }, source: None }
    }

    pub fn world_missing_sprite(origin: [f32; 3], [axis_x, axis_y]: [[f32; 3]; 2]) -> Self {
        Self { instance: QuadInstance { _padding: 0,
            origin, axis_x, axis_y,
            material: QuadMaterial { color: [1.0; 4], clip_edges: QuadMaterial::UNCLIPPED, kind_texture_filter: [QuadMaterial::MISSING_SPRITE, 0, 0], ..QuadMaterial::zeroed() },
        }, source: None }
    }
}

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
