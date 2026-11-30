//! One painter-ordered stream for world sprites and pixel-space Canvas primitives.

use crate::lightmap_2d::MAX_LIGHTMAP_SLICES;
use crate::quad_batch::{begin_quad_pass, quad_instances, quad_primitive, quad_uniform};
use crate::projected_quad::{ProjectedQuad, ProjectedTriangle};
use crate::{BindlessTextureTable, GlyphAtlas, GpuDevice};
use bytemuck::{Pod, Zeroable};
use me_base::Mat4;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u32)]
pub enum QuadFilter {
    #[default]
    Linear,
    Nearest,
}

/// Straight-alpha sRGB tint. Texture and glyph UV endpoints use a top-left origin.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct OrderedQuad {
    pub(super) origin: [f32; 3],
    pub(super) axis_x: [f32; 3],
    pub(super) axis_y: [f32; 3],
    pub(super) material: QuadMaterial,
    // Keep the documented instance stride without changing any attribute offsets.
    _padding: u32,
}

const _: () = assert!(std::mem::size_of::<OrderedQuad>() == 128);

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
    const LIGHT_ENABLED: u32 = 1 << 8;
    const LIGHT_SLICE_SHIFT: u32 = 16;
    pub(super) const UNCLIPPED: [f32; 4] = [f32::MIN, f32::MIN, f32::MAX, f32::MAX];
    const FULL_UV: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

    pub(super) fn rect_edges([x, y, w, h]: [f32; 4]) -> [f32; 4] { [x, y, x + w, y + h] }

    fn texture(&self) -> Option<u16> {
        (self.kind_texture_filter[0] == Self::SPRITE).then_some(self.kind_texture_filter[1] as u16)
    }
}

impl OrderedQuad {
    /// `bounds` and `clip` are pixel-space `[x, y, width, height]`. An empty clip suppresses the quad.
    fn screen(bounds: [f32; 4], color: [f32; 4], clip: Option<[f32; 4]>) -> Self {
        let [x, y, w, h] = bounds;
        Self {
            origin: [x, y, 0.0], axis_x: [w, 0.0, 0.0], axis_y: [0.0, h, 0.0], _padding: 0,
            material: QuadMaterial {
                color, clip_edges: clip.map_or(QuadMaterial::UNCLIPPED, QuadMaterial::rect_edges),
                rect_size_radius: [w, h, 0.0], uv_clamp: QuadMaterial::FULL_UV, ..QuadMaterial::zeroed()
            },
        }
    }

    pub fn solid(bounds: [f32; 4], color: [f32; 4], corner_radius: f32, clip: Option<[f32; 4]>) -> Self {
        let mut quad = Self::screen(bounds, color, clip);
        quad.material.rect_size_radius[2] = corner_radius;
        quad
    }

    pub fn sprite(bounds: [f32; 4], uv_rect: [f32; 4], color: [f32; 4], texture: u16, filter: QuadFilter, clip: Option<[f32; 4]>) -> Self {
        let mut quad = Self::screen(bounds, color, clip);
        quad.material.uv_rect = uv_rect;
        quad.material.kind_texture_filter = [QuadMaterial::SPRITE, u32::from(texture), filter as u32];
        quad
    }

    /// Limit interpolation to texel centers within a sprite or tile, keeping derivatives continuous.
    pub fn with_uv_clamp(mut self, bounds: [f32; 4]) -> Self {
        self.material.uv_clamp = bounds;
        self
    }

    /// Interpolate in source-local texels so moving the region to a page cannot change rounding.
    pub fn with_nearest_texels(mut self, edges: [f32; 4], bounds: [f32; 4], origin: [u32; 2]) -> Self {
        self.material.uv_rect = edges;
        self.material.uv_clamp = bounds;
        // Sprite quads use this field for the texture origin instead of a rounded rectangle.
        self.material.rect_size_radius = [origin[0] as f32, origin[1] as f32, 0.0];
        let flags = &mut self.material.kind_texture_filter[2];
        *flags = (*flags & !QuadMaterial::FILTER_MASK) | QuadMaterial::NEAREST_TEXEL;
        self
    }

    /// Opt a world quad into lighting from this physical array slice. Canvas quads
    /// retain their default unlit material, and missing sprites always bypass lighting.
    pub fn with_light_slice(mut self, slice: u32) -> Self {
        assert!(slice < MAX_LIGHTMAP_SLICES, "invalid 2D lighting slice");
        if self.material.kind_texture_filter[0] <= QuadMaterial::SPRITE {
            let flags = &mut self.material.kind_texture_filter[2];
            *flags = (*flags & QuadMaterial::FILTER_MASK) | QuadMaterial::LIGHT_ENABLED | (slice << QuadMaterial::LIGHT_SLICE_SHIFT);
        }
        self
    }

    pub fn missing_sprite(bounds: [f32; 4], clip: Option<[f32; 4]>) -> Self {
        let mut quad = Self::screen(bounds, [1.0; 4], clip);
        quad.material.kind_texture_filter[0] = QuadMaterial::MISSING_SPRITE;
        quad
    }

    pub fn glyph(bounds: [f32; 4], uv_rect: [f32; 4], color: [f32; 4], clip: Option<[f32; 4]>) -> Self {
        let mut quad = Self::screen(bounds, color, clip);
        quad.material.uv_rect = uv_rect;
        quad.material.kind_texture_filter[0] = QuadMaterial::GLYPH;
        quad
    }

    /// Place screen quads laid out in a local viewport into the enclosing render target.
    pub fn offset_screen(&mut self, [x, y]: [f32; 2]) {
        self.origin[0] += x;
        self.origin[1] += y;
        if self.material.clip_edges != QuadMaterial::UNCLIPPED {
            self.material.clip_edges[0] += x;
            self.material.clip_edges[1] += y;
            self.material.clip_edges[2] += x;
            self.material.clip_edges[3] += y;
        }
    }

    /// World-space top-left corner and full right/down edge vectors after the entity transform.
    pub fn world_sprite(origin: [f32; 3], [axis_x, axis_y]: [[f32; 3]; 2], uv_rect: [f32; 4], color: [f32; 4], texture: u16, filter: QuadFilter) -> Self {
        Self {
            origin, axis_x, axis_y, _padding: 0,
            material: QuadMaterial {
                color, uv_rect, clip_edges: QuadMaterial::UNCLIPPED, uv_clamp: QuadMaterial::FULL_UV,
                kind_texture_filter: [QuadMaterial::SPRITE, u32::from(texture), filter as u32], ..QuadMaterial::zeroed()
            },
        }
    }

    pub fn world_missing_sprite(origin: [f32; 3], [axis_x, axis_y]: [[f32; 3]; 2]) -> Self {
        Self {
            origin, axis_x, axis_y, _padding: 0,
            material: QuadMaterial { clip_edges: QuadMaterial::UNCLIPPED, kind_texture_filter: [QuadMaterial::MISSING_SPRITE, 0, 0], ..QuadMaterial::zeroed() },
        }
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

#[derive(Clone, Debug)]
pub enum OrderedPrimitive {
    Quad(OrderedQuad),
    Projected(ProjectedQuad),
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
    uniform_layout: wgpu::BindGroupLayout,
    glyph_layout: wgpu::BindGroupLayout,
    white_lightmap: wgpu::TextureView,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct OrderedQuadUniform {
    view_proj: [[f32; 4]; 4],
    use_lightmap: [u32; 4],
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
                binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let glyph_layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-gpu-ordered-quad-glyph-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0, visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1, visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false },
                    count: None,
                },
            ],
        });
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-gpu-ordered-quad-layout"),
            bind_group_layouts: &[Some(&uniform_layout), Some(&textures.layout), Some(&glyph_layout)], immediate_size: 0,
        });
        const ATTRS: [wgpu::VertexAttribute; 9] = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x4,
            4 => Float32x4, 5 => Float32x4, 6 => Float32x3, 7 => Uint32x3, 8 => Float32x4
        ];
        const PROJECTED_ATTRS: [wgpu::VertexAttribute; 12] = wgpu::vertex_attr_array![
            0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 9 => Float32x2, 10 => Float32x2, 11 => Float32x2,
            3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x3, 7 => Uint32x3, 8 => Float32x4
        ];
        let constants = [("encode_srgb", f64::from(needs_srgb_encoding(format)))];
        let pipeline_for = |label, entry_point, array_stride, attributes, primitive| gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label), layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader, entry_point: Some(entry_point), compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride, step_mode: wgpu::VertexStepMode::Instance, attributes })],
            },
            primitive, depth_stencil: None, multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader, entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions { constants: &constants, ..Default::default() },
                targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None, cache: None,
        });
        let pipeline = pipeline_for("me-gpu-ordered-quad-pipeline", "vs_main", std::mem::size_of::<OrderedQuad>() as u64, &ATTRS, quad_primitive());
        let projected_pipeline = pipeline_for("me-gpu-ordered-projected-pipeline", "vs_projected", std::mem::size_of::<ProjectedTriangle>() as u64, &PROJECTED_ATTRS, Default::default());
        Self { pipeline, projected_pipeline, uniform_layout, glyph_layout, white_lightmap: textures.white_array_view() }
    }

    pub fn clear_target(encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, color: wgpu::Color, depth: Option<&wgpu::TextureView>) {
        begin_quad_pass(encoder, target, Some(color), depth);
    }

    /// Submit in slice order, splitting only at consecutive texture page boundaries.
    pub fn render(&self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, textures: &mut BindlessTextureTable, frame: OrderedQuadPass<'_>) -> OrderedQuadStats {
        self.render_with_lightmap(gpu, encoder, textures, frame, None)
    }

    /// Draw the world stream with a same-size LightMap2D array. None preserves the
    /// source colors even when the inputs carry slice flags from a previous frame.
    pub fn render_with_lightmap(&self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, textures: &mut BindlessTextureTable, frame: OrderedQuadPass<'_>, lightmap: Option<&wgpu::TextureView>) -> OrderedQuadStats {
        if frame.quads.is_empty() && frame.clear.is_none() {
            return OrderedQuadStats::default();
        }
        let mut pass = begin_quad_pass(encoder, frame.target, frame.clear, None);
        if frame.quads.is_empty() {
            return OrderedQuadStats::default();
        }
        self.bind_shared(gpu, textures, &mut pass, frame.space, frame.glyph_atlas, lightmap);
        pass.set_pipeline(&self.pipeline);
        let mut stats = OrderedQuadStats::default();
        draw_instances(gpu, textures, &mut pass, &mut stats, 4, frame.quads.iter().map(|&quad| (quad, 1)), |quad| &mut quad.material);
        stats
    }

    /// Submit both geometry types in slice order, batching only consecutive compatible primitives.
    pub fn render_primitives(&self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, textures: &mut BindlessTextureTable, frame: OrderedPrimitivePass<'_>) -> OrderedQuadStats {
        if frame.primitives.is_empty() && frame.clear.is_none() { return OrderedQuadStats::default(); }
        let mut pass = begin_quad_pass(encoder, frame.target, frame.clear, None);
        if frame.primitives.is_empty() { return OrderedQuadStats::default(); }
        self.bind_shared(gpu, textures, &mut pass, frame.space, frame.glyph_atlas, None);
        let mut stats = OrderedQuadStats::default();
        for run in frame.primitives.chunk_by(|a, b| std::mem::discriminant(a) == std::mem::discriminant(b)) {
            match &run[0] {
                OrderedPrimitive::Quad(_) => {
                    pass.set_pipeline(&self.pipeline);
                    let quads = run.iter().map(|item| match item {
                        OrderedPrimitive::Quad(quad) => (*quad, 1),
                        _ => unreachable!(),
                    });
                    draw_instances(gpu, textures, &mut pass, &mut stats, 4, quads, |quad| &mut quad.material);
                }
                OrderedPrimitive::Projected(_) => {
                    pass.set_pipeline(&self.projected_pipeline);
                    let triangles = run.iter().flat_map(|item| match item {
                        OrderedPrimitive::Projected(quad) => quad.triangles().enumerate().map(|(i, tri)| (tri, usize::from(i == 0))),
                        _ => unreachable!(),
                    });
                    draw_instances(gpu, textures, &mut pass, &mut stats, 3, triangles, |tri| &mut tri.material);
                }
            }
        }
        stats
    }

    fn bind_shared(&self, gpu: &GpuDevice, textures: &BindlessTextureTable, pass: &mut wgpu::RenderPass<'_>, space: OrderedQuadSpace, glyph_atlas: Option<&GlyphAtlas>, lightmap: Option<&wgpu::TextureView>) {
        let uniform = quad_uniform(gpu, &self.uniform_layout, &OrderedQuadUniform {
            view_proj: space.view_proj().to_cols_array_2d(), use_lightmap: [u32::from(lightmap.is_some()), 0, 0, 0],
        });
        let glyph_view = glyph_atlas.map_or_else(|| textures.white_view(), |atlas| &atlas.view);
        let glyphs = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-gpu-ordered-quad-glyphs"), layout: &self.glyph_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(glyph_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(lightmap.unwrap_or(&self.white_lightmap)) },
            ],
        });
        pass.set_bind_group(0, &uniform, &[]);
        pass.set_bind_group(2, &glyphs, &[]);
    }
}

fn draw_instances<T: Pod>(gpu: &GpuDevice, textures: &mut BindlessTextureTable, pass: &mut wgpu::RenderPass<'_>, stats: &mut OrderedQuadStats,
    vertices: u32, mut source: impl Iterator<Item = (T, usize)>, material: impl Fn(&mut T) -> &mut QuadMaterial,
) {
    let chunk_limit = (gpu.device.limits().max_buffer_size as usize / std::mem::size_of::<T>()).min(u32::MAX as usize);
    let mut instances = Vec::new();
    let mut runs = Vec::new();
    loop {
        instances.clear();
        runs.clear();
        for (mut instance, quads) in source.by_ref().take(chunk_limit) {
            let material = material(&mut instance);
            if let Some(texture) = material.texture() {
                let page = textures.batch_key(texture);
                if runs.last().is_none_or(|&(last, _)| last != page) {
                    runs.push((page, instances.len() as u32));
                }
                material.kind_texture_filter[1] = textures.batch_slot(texture);
            }
            instances.push(instance);
            stats.quads += quads;
        }
        if instances.is_empty() { break; }
        if let Some(first) = runs.first_mut() { first.1 = 0; } else { runs.push((0, 0)); }
        let buffer = quad_instances(gpu, &instances);
        pass.set_vertex_buffer(0, buffer.slice(..));
        for (i, &(page, start)) in runs.iter().enumerate() {
            let end = runs.get(i + 1).map_or(instances.len() as u32, |&(_, start)| start);
            pass.set_bind_group(1, textures.page_bind_group(gpu, page), &[]);
            pass.draw(0..vertices, start..end);
            stats.batches += 1;
        }
    }
}
