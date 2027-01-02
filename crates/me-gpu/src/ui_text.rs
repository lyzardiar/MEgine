//! Instanced GPU text quad renderer sampling `me_gpu::GlyphAtlas` directly on top of `SdfUiRenderer`.

use crate::{GlyphAtlas, GpuDevice, LruCache};
use bytemuck::{Pod, Zeroable};
use std::sync::Arc;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct TextQuadInstance {
    pub bounds: [f32; 4],    // x, y, w, h in physical pixels
    pub uv_rect: [f32; 4],   // u0, v0, u1, v1
    pub color: [f32; 4],     // rgba
    pub clip_rect: [f32; 4], // x, y, w, h (0 = unclipped)
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct TextUniforms {
    viewport_inv: [f32; 2],
    _pad: [f32; 2],
}

const UI_TEXT_WGSL: &str = r#"
struct Uniforms { viewport_inv: vec2<f32>, _pad: vec2<f32> };
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var atlas_tex: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;

struct GlyphInst {
    @location(0) bounds: vec4<f32>,
    @location(1) uv_rect: vec4<f32>,
    @location(2) color: vec4<f32>,
    @location(3) clip_rect: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) px_pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
    @location(3) @interpolate(flat) clip_rect: vec4<f32>,
};

fn srgb_to_lin(rgb: vec3<f32>) -> vec3<f32> {
    let c = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

@vertex
fn vs_main(@builtin(vertex_index) vid: u32, inst: GlyphInst) -> VsOut {
    var corners = array<vec2<f32>, 4>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 1.0),
    );
    let c = corners[vid];
    let px = inst.bounds.xy + c * inst.bounds.zw;
    let ndc = vec2<f32>(px.x * u.viewport_inv.x * 2.0 - 1.0, 1.0 - px.y * u.viewport_inv.y * 2.0);

    var out: VsOut;
    out.clip_pos = vec4<f32>(ndc, 0.0, 1.0);
    out.px_pos = px;
    out.uv = mix(inst.uv_rect.xy, inst.uv_rect.zw, c);
    out.color = vec4<f32>(srgb_to_lin(inst.color.rgb), inst.color.a);
    out.clip_rect = inst.clip_rect;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    if (in.clip_rect.z > 0.0 && in.clip_rect.w > 0.0) {
        if (in.px_pos.x < in.clip_rect.x || in.px_pos.y < in.clip_rect.y ||
            in.px_pos.x > in.clip_rect.x + in.clip_rect.z ||
            in.px_pos.y > in.clip_rect.y + in.clip_rect.w) {
            discard;
        }
    }
    let sample = textureSample(atlas_tex, atlas_sampler, in.uv);
    let alpha = sample.a * in.color.a;
    if (alpha <= 0.01) { discard; }
    var rgb_lin = in.color.rgb;
    if (any(sample.rgb != vec3<f32>(1.0))) {
        rgb_lin *= srgb_to_lin(sample.rgb);
    }
    return vec4<f32>(rgb_lin, alpha);
}
"#;

const ATLAS_BG_CACHE_CAP: usize = 4;

pub struct UiTextRenderer {
    pipeline: Arc<wgpu::RenderPipeline>,
    bind_group_layout: Arc<wgpu::BindGroupLayout>,
    uniform_buf: wgpu::Buffer,
    sampler: Arc<wgpu::Sampler>,
    instance_buf: wgpu::Buffer,
    max_instances: usize,
    bg_cache: std::sync::Mutex<LruCache<((u64, u64), wgpu::TextureView), wgpu::BindGroup>>,
}

impl UiTextRenderer {
    pub fn new(gpu: &GpuDevice, target_format: wgpu::TextureFormat, max_instances: usize) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-gpu-ui-text-wgsl"),
            source: wgpu::ShaderSource::Wgsl(UI_TEXT_WGSL.into()),
        });
        let bind_group_layout = Arc::new(gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-gpu-ui-text-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        }));
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-gpu-ui-text-layout"),
            bind_group_layouts: &[Some(&*bind_group_layout)],
            immediate_size: 0,
        });
        let pipeline = Arc::new(gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("me-gpu-ui-text-pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<TextQuadInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x4,
                        1 => Float32x4,
                        2 => Float32x4,
                        3 => Float32x4
                    ],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        }));

        let sampler = Arc::new(gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("me-gpu-ui-text-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        }));
        let cap = max_instances.max(1024);
        let (uniform_buf, instance_buf) = Self::create_buffers(gpu, cap);

        Self {
            pipeline,
            bind_group_layout,
            uniform_buf,
            sampler,
            instance_buf,
            max_instances: cap,
            bg_cache: std::sync::Mutex::new(LruCache::new(ATLAS_BG_CACHE_CAP)),
        }
    }

    /// Creates a separate layer renderer sharing the compiled pipeline, layout, and sampler
    /// with independent uniform, instance, and bind-group cache state.
    pub fn clone_shared(&self, gpu: &GpuDevice) -> Self {
        let (uniform_buf, instance_buf) = Self::create_buffers(gpu, self.max_instances);
        Self {
            pipeline: Arc::clone(&self.pipeline),
            bind_group_layout: Arc::clone(&self.bind_group_layout),
            uniform_buf,
            sampler: Arc::clone(&self.sampler),
            instance_buf,
            max_instances: self.max_instances,
            bg_cache: std::sync::Mutex::new(LruCache::new(ATLAS_BG_CACHE_CAP)),
        }
    }

    fn create_buffers(gpu: &GpuDevice, max_instances: usize) -> (wgpu::Buffer, wgpu::Buffer) {
        let uniform_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-gpu-ui-text-uniforms"),
            size: std::mem::size_of::<TextUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let instance_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-gpu-ui-text-instances"),
            size: (max_instances * std::mem::size_of::<TextQuadInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        (uniform_buf, instance_buf)
    }

    fn atlas_bind_group(&self, gpu: &GpuDevice, atlas: &GlyphAtlas) -> wgpu::BindGroup {
        let stamp = atlas.cache_stamp();
        let mut cache = self.bg_cache.lock().unwrap_or_else(|e| e.into_inner());
        cache
            .get_or_insert_by(
                |(s, v)| *s == stamp && *v == atlas.view,
                || {
                    let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("me-gpu-ui-text-bg"),
                        layout: &self.bind_group_layout,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: self.uniform_buf.as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: wgpu::BindingResource::TextureView(&atlas.view),
                            },
                            wgpu::BindGroupEntry {
                                binding: 2,
                                resource: wgpu::BindingResource::Sampler(&self.sampler),
                            },
                        ],
                    });
                    ((stamp, atlas.view.clone()), bg)
                },
            )
            .clone()
    }

    fn prepare_shared(
        &self,
        gpu: &GpuDevice,
        quads: &[TextQuadInstance],
        atlas: &GlyphAtlas,
        viewport_size: [u32; 2],
    ) -> Option<(wgpu::BindGroup, u32)> {
        if quads.is_empty() {
            return None;
        }
        let count = if quads.len() > self.max_instances {
            tracing::warn!(
                requested = quads.len(),
                max = self.max_instances,
                "UiTextRenderer instance buffer full; truncating batch"
            );
            self.max_instances
        } else {
            quads.len()
        };
        let uniforms = TextUniforms {
            viewport_inv: [
                1.0 / (viewport_size[0].max(1) as f32),
                1.0 / (viewport_size[1].max(1) as f32),
            ],
            _pad: [0.0; 2],
        };
        gpu.queue
            .write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&uniforms));
        gpu.queue
            .write_buffer(&self.instance_buf, 0, bytemuck::cast_slice(&quads[..count]));
        Some((self.atlas_bind_group(gpu, atlas), count as u32))
    }

    pub fn prepare(
        &mut self,
        gpu: &GpuDevice,
        quads: &[TextQuadInstance],
        atlas: &GlyphAtlas,
        viewport_size: [u32; 2],
    ) -> Option<(wgpu::BindGroup, u32)> {
        self.prepare_shared(gpu, quads, atlas, viewport_size)
    }

    pub fn draw_into_pass<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        bind_group: &'a wgpu::BindGroup,
        count: u32,
    ) {
        if count == 0 {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        pass.set_vertex_buffer(0, self.instance_buf.slice(..));
        pass.draw(0..4, 0..count);
    }

    pub fn render(
        &self,
        gpu: &GpuDevice,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        viewport_px: [u32; 2],
        atlas: &GlyphAtlas,
        quads: &[TextQuadInstance],
    ) {
        let Some((bg, count)) = self.prepare_shared(gpu, quads, atlas, viewport_px) else {
            return;
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("me-gpu-ui-text-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        self.draw_into_pass(&mut pass, &bg, count);
    }
}
