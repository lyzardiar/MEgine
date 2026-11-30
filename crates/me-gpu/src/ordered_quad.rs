//! One painter-ordered stream for world sprites and pixel-space Canvas primitives.

use crate::quad_batch::{begin_quad_pass, quad_instances, quad_primitive, quad_uniform};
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
    origin: [f32; 3],
    axis_x: [f32; 3],
    axis_y: [f32; 3],
    color: [f32; 4],
    uv_rect: [f32; 4],
    clip_edges: [f32; 4],
    rect_size_radius: [f32; 3],
    kind_texture_filter: [u32; 3],
    uv_clamp: [f32; 4],
}

impl OrderedQuad {
    const SPRITE: u32 = 1;
    const GLYPH: u32 = 2;
    const MISSING_SPRITE: u32 = 3;
    const NEAREST_TEXEL: u32 = 2;
    const UNCLIPPED: [f32; 4] = [f32::MIN, f32::MIN, f32::MAX, f32::MAX];
    const FULL_UV: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

    /// `bounds` and `clip` are pixel-space `[x, y, width, height]`. An empty clip suppresses the quad.
    fn screen(bounds: [f32; 4], color: [f32; 4], clip: Option<[f32; 4]>) -> Self {
        let [x, y, w, h] = bounds;
        Self {
            origin: [x, y, 0.0], axis_x: [w, 0.0, 0.0], axis_y: [0.0, h, 0.0], color,
            clip_edges: clip.map_or(Self::UNCLIPPED, |[x, y, w, h]| [x, y, x + w, y + h]),
            rect_size_radius: [w, h, 0.0], uv_clamp: Self::FULL_UV, ..Self::zeroed()
        }
    }

    pub fn solid(bounds: [f32; 4], color: [f32; 4], corner_radius: f32, clip: Option<[f32; 4]>) -> Self {
        let mut quad = Self::screen(bounds, color, clip);
        quad.rect_size_radius[2] = corner_radius;
        quad
    }

    pub fn sprite(bounds: [f32; 4], uv_rect: [f32; 4], color: [f32; 4], texture: u16, filter: QuadFilter, clip: Option<[f32; 4]>) -> Self {
        Self { uv_rect, kind_texture_filter: [Self::SPRITE, u32::from(texture), filter as u32], ..Self::screen(bounds, color, clip) }
    }

    /// Limit interpolation to texel centers within a sprite or tile, keeping derivatives continuous.
    pub fn with_uv_clamp(mut self, bounds: [f32; 4]) -> Self {
        self.uv_clamp = bounds;
        self
    }

    /// Interpolate in source-local texels so moving the region to a page cannot change rounding.
    pub fn with_nearest_texels(mut self, edges: [f32; 4], bounds: [f32; 4], origin: [u32; 2]) -> Self {
        self.uv_rect = edges;
        self.uv_clamp = bounds;
        // Sprite quads use this field for the texture origin instead of a rounded rectangle.
        self.rect_size_radius = [origin[0] as f32, origin[1] as f32, 0.0];
        self.kind_texture_filter[2] = Self::NEAREST_TEXEL;
        self
    }

    pub fn missing_sprite(bounds: [f32; 4], clip: Option<[f32; 4]>) -> Self {
        Self { kind_texture_filter: [Self::MISSING_SPRITE, 0, 0], ..Self::screen(bounds, [1.0; 4], clip) }
    }

    pub fn glyph(bounds: [f32; 4], uv_rect: [f32; 4], color: [f32; 4], clip: Option<[f32; 4]>) -> Self {
        Self { uv_rect, kind_texture_filter: [Self::GLYPH, 0, 0], ..Self::screen(bounds, color, clip) }
    }

    /// Place screen quads laid out in a local viewport into the enclosing render target.
    pub fn offset_screen(&mut self, [x, y]: [f32; 2]) {
        self.origin[0] += x;
        self.origin[1] += y;
        if self.clip_edges != Self::UNCLIPPED {
            self.clip_edges[0] += x;
            self.clip_edges[1] += y;
            self.clip_edges[2] += x;
            self.clip_edges[3] += y;
        }
    }

    /// World-space top-left corner and full right/down edge vectors after the entity transform.
    pub fn world_sprite(origin: [f32; 3], [axis_x, axis_y]: [[f32; 3]; 2], uv_rect: [f32; 4], color: [f32; 4], texture: u16, filter: QuadFilter) -> Self {
        Self {
            origin, axis_x, axis_y, color, uv_rect, clip_edges: Self::UNCLIPPED, uv_clamp: Self::FULL_UV,
            kind_texture_filter: [Self::SPRITE, u32::from(texture), filter as u32], ..Self::zeroed()
        }
    }

    pub fn world_missing_sprite(origin: [f32; 3], [axis_x, axis_y]: [[f32; 3]; 2]) -> Self {
        Self { origin, axis_x, axis_y, clip_edges: Self::UNCLIPPED, kind_texture_filter: [Self::MISSING_SPRITE, 0, 0], ..Self::zeroed() }
    }

    fn texture(&self) -> Option<u16> {
        (self.kind_texture_filter[0] == Self::SPRITE).then_some(self.kind_texture_filter[1] as u16)
    }
}

#[derive(Clone, Copy, Debug)]
pub enum OrderedQuadSpace {
    Screen([u32; 2]),
    World(Mat4),
}

impl OrderedQuadSpace {
    fn view_proj(self) -> Mat4 {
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

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct OrderedQuadStats {
    /// Draw calls encoded for the pass, including texture-page and buffer splits.
    pub batches: usize,
    /// Quad instances encoded by those draw calls.
    pub quads: usize,
}

pub struct OrderedQuadRenderer {
    pipeline: wgpu::RenderPipeline,
    uniform_layout: wgpu::BindGroupLayout,
    glyph_layout: wgpu::BindGroupLayout,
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
            }],
        });
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-gpu-ordered-quad-layout"),
            bind_group_layouts: &[Some(&uniform_layout), Some(&textures.layout), Some(&glyph_layout)], immediate_size: 0,
        });
        const ATTRS: [wgpu::VertexAttribute; 9] = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x4,
            4 => Float32x4, 5 => Float32x4, 6 => Float32x3, 7 => Uint32x3, 8 => Float32x4
        ];
        let constants = [("encode_srgb", f64::from(needs_srgb_encoding(format)))];
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("me-gpu-ordered-quad-pipeline"), layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader, entry_point: Some("vs_main"), compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<OrderedQuad>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &ATTRS })],
            },
            primitive: quad_primitive(), depth_stencil: None, multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader, entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions { constants: &constants, ..Default::default() },
                targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None, cache: None,
        });
        Self { pipeline, uniform_layout, glyph_layout }
    }

    pub fn clear_target(encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, color: wgpu::Color, depth: Option<&wgpu::TextureView>) {
        begin_quad_pass(encoder, target, Some(color), depth);
    }

    /// Submit in slice order, splitting only at consecutive texture page boundaries.
    pub fn render(&self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, textures: &mut BindlessTextureTable, frame: OrderedQuadPass<'_>) -> OrderedQuadStats {
        if frame.quads.is_empty() && frame.clear.is_none() {
            return OrderedQuadStats::default();
        }
        let mut pass = begin_quad_pass(encoder, frame.target, frame.clear, None);
        if frame.quads.is_empty() {
            return OrderedQuadStats::default();
        }
        let uniform = quad_uniform(gpu, &self.uniform_layout, &frame.space.view_proj().to_cols_array_2d());
        let glyph_view = frame.glyph_atlas.map_or_else(|| textures.white_view(), |atlas| &atlas.view);
        let glyphs = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-gpu-ordered-quad-glyphs"), layout: &self.glyph_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(glyph_view) }],
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &uniform, &[]);
        pass.set_bind_group(2, &glyphs, &[]);
        let chunk_limit = (gpu.device.limits().max_buffer_size as usize / std::mem::size_of::<OrderedQuad>()).min(u32::MAX as usize);
        let mut instances = Vec::new();
        let mut runs = Vec::new();
        let mut stats = OrderedQuadStats::default();
        for chunk in frame.quads.chunks(chunk_limit) {
            instances.clear();
            runs.clear();
            for quad in chunk {
                let mut instance = *quad;
                if let Some(texture) = quad.texture() {
                    let page = textures.batch_key(texture);
                    if runs.last().is_none_or(|&(last, _)| last != page) {
                        runs.push((page, instances.len() as u32));
                    }
                    instance.kind_texture_filter[1] = textures.batch_slot(texture);
                }
                instances.push(instance);
            }
            if let Some(first) = runs.first_mut() { first.1 = 0; } else { runs.push((0, 0)); }
            let buffer = quad_instances(gpu, &instances);
            pass.set_vertex_buffer(0, buffer.slice(..));
            for (i, &(page, start)) in runs.iter().enumerate() {
                let end = runs.get(i + 1).map_or(instances.len() as u32, |&(_, start)| start);
                pass.set_bind_group(1, textures.page_bind_group(gpu, page), &[]);
                pass.draw(0..4, start..end);
                stats.batches += 1;
                stats.quads += (end - start) as usize;
            }
        }
        stats
    }
}
