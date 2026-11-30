//! Painter-ordered instancing for transient quads, persistent blocks and projected primitives.

use crate::lightmap_2d::white_lightmap;
use crate::quad_batch::{begin_quad_pass, begin_quad_pass_with_debug, quad_uniform};
use crate::projected_quad::ProjectedQuad;
use crate::{BindlessTextureTable, GlyphAtlas, GpuDevice, LightMap2D, OrderedDrawObserver, OrderedQuadKind, OrderedQuadSource};
use bytemuck::{Pod, Zeroable};
use me_base::Mat4;

mod stream;
use stream::{InstanceBuffer, create_ordered_pipeline, draw_instances, gather_instances, upload_instances};
use std::ops::Range;
use std::sync::{Arc, OnceLock};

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
    pub(super) source: Option<OrderedQuadSource>,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(super) struct QuadInstance {
    pub(super) origin: [f32; 3],
    pub(super) axis_x: [f32; 3],
    pub(super) axis_y: [f32; 3],
    pub(super) material: QuadMaterial,
    // Keep the GPU stride at 128 bytes without shifting any attribute offsets.
    _padding: u32,
}

const _: () = assert!(std::mem::size_of::<QuadInstance>() == 128);

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(super) struct QuadMaterial {
    color: [f32; 4],
    uv_rect: [f32; 4],
    pub(super) clip_edges: [f32; 4],
    rect_size_radius: [f32; 3],
    kind_texture_filter: [u32; 3],
    uv_clamp: [f32; 4],
}

impl QuadMaterial {
    const SPRITE: u32 = 1;
    const GLYPH: u32 = 2;
    const MISSING_SPRITE: u32 = 3;
    const NEAREST_TEXEL: u32 = 2;
    const FILTER_MASK: u32 = 0xff;
    pub(super) const UNCLIPPED: [f32; 4] = [f32::MIN, f32::MIN, f32::MAX, f32::MAX];
    const FULL_UV: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

    pub(super) fn rect_edges([x, y, w, h]: [f32; 4]) -> [f32; 4] { [x, y, x + w, y + h] }

    fn texture(&self) -> Option<u16> {
        (self.kind_texture_filter[0] == Self::SPRITE).then_some(self.kind_texture_filter[1] as u16)
    }
    pub(super) fn is_glyph(&self) -> bool { self.kind_texture_filter[0] == Self::GLYPH }

    fn kind(&self) -> OrderedQuadKind {
        match self.kind_texture_filter[0] {
            Self::SPRITE => OrderedQuadKind::Sprite,
            Self::GLYPH => OrderedQuadKind::Glyph,
            Self::MISSING_SPRITE => OrderedQuadKind::Missing,
            _ => OrderedQuadKind::Solid,
        }
    }
}

impl OrderedQuad {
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
        self.source = Some(source);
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
        let filter = &mut self.instance.material.kind_texture_filter[2];
        *filter = (*filter & QuadMaterial::FILTER_MASK) | (1 << 8) | (u32::from(slice) << 16);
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

/// Immutable GPU instances for a block of consecutive quads. Reuse the buffer across
/// viewports and replace it when the source geometry or texture addresses change.
/// Encoded commands retain the old buffers until execution completes.
pub struct OrderedQuadBuffer {
    texture_table: Arc<()>,
    buffers: Vec<InstanceBuffer>,
    len: usize,
    light_slice: Option<u8>,
}

impl OrderedQuadBuffer {
    /// Resolve texture handles to GPU binding addresses and upload the instance data once.
    /// Unavailable handles resolve to white at upload time. Re-upload if one becomes resident.
    pub fn upload(gpu: &GpuDevice, textures: &BindlessTextureTable, quads: &[OrderedQuad]) -> Self {
        let mut source = quads.iter().copied();
        let buffers = std::iter::from_fn(|| upload_instances(gpu, textures, &mut source)).collect();
        Self { texture_table: Arc::clone(&textures.identity), buffers, len: quads.len(), light_slice: None }
    }

    /// Pack ordered subranges of persistent buffers on the GPU. Adjacent texture-page
    /// runs become one Draw, including runs that cross source-buffer boundaries.
    pub fn gather<'a>(gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, textures: &BindlessTextureTable,
        ranges: impl IntoIterator<Item = (&'a Self, Range<usize>)>,
    ) -> Self {
        let mut len = 0;
        let slices = ranges.into_iter().flat_map(|(source, range)| {
            assert!(source.is_compatible(textures) && range.start <= range.end && range.end <= source.len);
            len += range.len();
            source.buffers.iter().scan(0, move |offset, buffer| {
                let start = range.start.saturating_sub(*offset);
                let end = range.end.saturating_sub(*offset).min(buffer.len());
                *offset += buffer.len();
                Some((buffer, start..end))
            }).filter(|(_, range)| !range.is_empty())
        });
        let buffers = gather_instances(gpu, encoder, slices);
        Self { texture_table: Arc::clone(&textures.identity), buffers, len, light_slice: None }
    }

    /// Apply the frame's lightmap slice to sampled Sprites in this buffer at draw time.
    pub fn set_sprite_light_slice(&mut self, slice: Option<u8>) { self.light_slice = slice; }

    pub fn len(&self) -> usize { self.len }

    /// Number of draw calls encoded when this nonempty block is submitted.
    pub fn batches(&self) -> usize { self.buffers.iter().map(|buffer| buffer.batches()).sum() }

    pub fn is_empty(&self) -> bool { self.len == 0 }

    /// Replacing a texture in its existing slot preserves the mapping.
    pub fn is_compatible(&self, textures: &BindlessTextureTable) -> bool {
        Arc::ptr_eq(&self.texture_table, &textures.identity)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QuadBlend { Alpha, Additive }

#[derive(Clone, Copy)]
pub enum OrderedQuadDraw<'a> {
    Stream(&'a [OrderedQuad]),
    Additive(&'a [OrderedQuad]),
    Cached(&'a OrderedQuadBuffer),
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
            Self::Cached(_) => None,
        }
    }

    pub fn is_empty(&self) -> bool {
        match self {
            Self::Stream(quads) | Self::Additive(quads) => quads.is_empty(),
            Self::Cached(buffer) => buffer.is_empty(),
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

#[derive(Clone, Debug)]
pub enum OrderedPrimitive {
    Quad(OrderedQuad),
    Projected(ProjectedQuad),
}

impl OrderedPrimitive {
    pub fn uses_glyph_atlas(&self) -> bool {
        match self { Self::Quad(quad) => quad.instance.material.is_glyph(), Self::Projected(quad) => quad.uses_glyph_atlas() }
    }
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
    /// Source quads encoded by those draw calls. A clipped polygon counts once.
    pub quads: usize,
}

pub struct OrderedQuadRenderer {
    pipeline: wgpu::RenderPipeline,
    projected_pipeline: wgpu::RenderPipeline,
    additive_pipeline: OnceLock<wgpu::RenderPipeline>,
    shader: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    uniform_layout: wgpu::BindGroupLayout,
    glyph_layout: wgpu::BindGroupLayout,
    white_lightmap: LightMap2D,
}

/// Whether an 8-bit presentation target requires manual sRGB encoding.
pub fn needs_srgb_encoding(format: wgpu::TextureFormat) -> bool {
    matches!(format, wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Bgra8Unorm)
}

impl OrderedQuadRenderer {
    pub fn new(gpu: &GpuDevice, format: wgpu::TextureFormat, textures: &BindlessTextureTable) -> Self {
        let shader = include_str!("ordered_quad.wgsl");
        let shader = if textures.slots_per_page() > 1 {
            let bindless = shader.replace("sprite_tex: texture_2d<f32>", "sprite_tex: binding_array<texture_2d<f32>>")
                .replace("textureSampleGrad(sprite_tex,", "textureSampleGrad(sprite_tex[in.texture_slot],")
                .replace("textureLoad(sprite_tex,", "textureLoad(sprite_tex[in.texture_slot],");
            format!("enable wgpu_binding_array;\n{bindless}")
        } else {
            shader.to_owned()
        };
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-gpu-ordered-quad"), source: wgpu::ShaderSource::Wgsl(shader.into()),
        });
        let uniform_layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-gpu-ordered-quad-uniform-layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0, visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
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
            }],
        });
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-gpu-ordered-quad-layout"),
            bind_group_layouts: &[Some(&uniform_layout), Some(&textures.layout), Some(&glyph_layout)], immediate_size: 0,
        });
        let pipeline = create_ordered_pipeline(gpu, &shader, &layout, format, false, QuadBlend::Alpha);
        let projected_pipeline = create_ordered_pipeline(gpu, &shader, &layout, format, true, QuadBlend::Alpha);
        Self { pipeline, projected_pipeline, additive_pipeline: OnceLock::new(), shader, layout, format, uniform_layout, glyph_layout, white_lightmap: white_lightmap(gpu) }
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
        let (label, writes, mut observer) = trace_parts(trace);
        let mut pass = begin_quad_pass_with_debug(encoder, frame.target, frame.clear, None, label, writes);
        if frame.quads.is_empty() {
            return OrderedQuadStats::default();
        }
        if observer.is_some() { pass.push_debug_group(label); }
        self.bind_shared(gpu, textures, &mut pass, frame.space, frame.glyph_atlas, lightmap);
        pass.set_pipeline(&self.pipeline);
        let mut stats = OrderedQuadStats::default();
        let quads = frame.quads.iter().map(|quad| (quad.instance, true, quad.source));
        draw_instances(gpu, textures, &mut pass, &mut stats, 4, quads, |quad| &mut quad.material, &mut observer);
        if observer.is_some() { pass.pop_debug_group(); }
        stats
    }

    /// Draw streamed geometry and persistent buffers in slice order. Consecutive transient
    /// slices with the same blend state share uploads and page runs. A persistent buffer keeps its own page runs.
    ///
    /// # Panics
    /// A nonempty cached buffer belongs to a different texture table.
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
            if let OrderedQuadDraw::Cached(buffer) = draw {
                assert!(buffer.is_empty() || buffer.is_compatible(textures), "cached quads belong to a different texture table");
            }
        }
        let (label, writes, mut observer) = trace_parts(trace);
        let mut pass = begin_quad_pass_with_debug(encoder, frame.target, frame.clear, None, label, writes);
        if draws.peek().is_none() { return OrderedQuadStats::default(); }
        if observer.is_some() { pass.push_debug_group(label); }
        let uniform = self.bind_shared(gpu, textures, &mut pass, frame.space, frame.glyph_atlas, lightmap);
        let mut stats = OrderedQuadStats::default();
        let mut active_slice = None;
        while let Some(draw) = draws.next() {
            let slice = match draw { OrderedQuadDraw::Cached(buffer) => buffer.light_slice, _ => None };
            if active_slice != slice {
                if let Some(slice) = slice {
                    let lit = self.quad_view_uniform(gpu, frame.space, Some(slice));
                    pass.set_bind_group(0, &lit, &[]);
                } else { pass.set_bind_group(0, &uniform, &[]); }
                active_slice = slice;
            }
            if let Some((first, blend)) = draw.streamed() {
                let pipeline = match blend {
                    QuadBlend::Alpha => &self.pipeline,
                    QuadBlend::Additive => self.additive_pipeline.get_or_init(|| create_ordered_pipeline(gpu, &self.shader, &self.layout, self.format, false, blend)),
                };
                pass.set_pipeline(pipeline);
                let rest = std::iter::from_fn(|| draws.next_if(|draw| draw.streamed().is_some_and(|(_, next_blend)| next_blend == blend)));
                let quads = first.iter().chain(rest.flat_map(|draw| draw.streamed().expect("compatible stream").0));
                if draw_instances(gpu, textures, &mut pass, &mut stats, 4, quads.map(|quad| (quad.instance, true, quad.source)), |quad| &mut quad.material, &mut observer) { break; }
            } else if let OrderedQuadDraw::Cached(buffer) = draw {
                pass.set_pipeline(&self.pipeline);
                if buffer.buffers.iter().any(|instances| instances.draw(gpu, textures, &mut pass, &mut stats, &mut observer)) { break; }
            }
        }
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
        if frame.primitives.is_empty() && frame.clear.is_none() { return OrderedQuadStats::default(); }
        let (label, writes, mut observer) = trace_parts(trace);
        let mut pass = begin_quad_pass_with_debug(encoder, frame.target, frame.clear, None, label, writes);
        if frame.primitives.is_empty() { return OrderedQuadStats::default(); }
        if observer.is_some() { pass.push_debug_group(label); }
        self.bind_shared(gpu, textures, &mut pass, frame.space, frame.glyph_atlas, lightmap);
        let mut stats = OrderedQuadStats::default();
        for run in frame.primitives.chunk_by(|a, b| std::mem::discriminant(a) == std::mem::discriminant(b)) {
            let stopped = match &run[0] {
                OrderedPrimitive::Quad(_) => {
                    pass.set_pipeline(&self.pipeline);
                    let quads = run.iter().map(|item| match item {
                        OrderedPrimitive::Quad(quad) => (quad.instance, true, quad.source),
                        _ => unreachable!(),
                    });
                    draw_instances(gpu, textures, &mut pass, &mut stats, 4, quads, |quad| &mut quad.material, &mut observer)
                }
                OrderedPrimitive::Projected(_) => {
                    pass.set_pipeline(&self.projected_pipeline);
                    let triangles = run.iter().flat_map(|item| match item {
                        OrderedPrimitive::Projected(quad) => quad.triangles().enumerate().map(|(i, tri)| (tri, i == 0, quad.source)),
                        _ => unreachable!(),
                    });
                    draw_instances(gpu, textures, &mut pass, &mut stats, 3, triangles, |tri| &mut tri.material, &mut observer)
                }
            };
            if stopped { break; }
        }
        if observer.is_some() { pass.pop_debug_group(); }
        stats
    }

    fn quad_view_uniform(&self, gpu: &GpuDevice, space: OrderedQuadSpace, sprite_light_slice: Option<u8>) -> wgpu::BindGroup {
        #[derive(Clone, Copy, Pod, Zeroable)]
        #[repr(C)]
        struct QuadUniform { view_proj: [[f32; 4]; 4], sprite_light: [u32; 4] }
        let sprite_light = sprite_light_slice.map_or(0, |slice| 0x100 | (u32::from(slice) << 16));
        quad_uniform(gpu, &self.uniform_layout, &QuadUniform { view_proj: space.view_proj().to_cols_array_2d(), sprite_light: [sprite_light, 0, 0, 0] })
    }

    fn bind_shared(&self, gpu: &GpuDevice, textures: &BindlessTextureTable, pass: &mut wgpu::RenderPass<'_>, space: OrderedQuadSpace, glyph_atlas: Option<&GlyphAtlas>, lightmap: Option<&LightMap2D>) -> wgpu::BindGroup {
        let uniform = self.quad_view_uniform(gpu, space, None);
        let glyph_view = glyph_atlas.map_or_else(|| textures.white_view(), |atlas| &atlas.view);
        let glyphs = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-gpu-ordered-quad-glyphs"), layout: &self.glyph_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(glyph_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(lightmap.unwrap_or(&self.white_lightmap).view()) },
            ],
        });
        pass.set_bind_group(0, &uniform, &[]);
        pass.set_bind_group(2, &glyphs, &[]);
        uniform
    }
}

fn trace_parts(trace: Option<OrderedPassTrace<'_>>) -> (&str, Option<wgpu::RenderPassTimestampWrites<'_>>, Option<&mut dyn OrderedDrawObserver>) {
    trace.map_or(("me-gpu-quad-batch-pass", None, None), |trace| (trace.label, trace.writes, Some(trace.draws)))
}
