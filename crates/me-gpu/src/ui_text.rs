//! Instanced GPU text quad renderer sampling `me_gpu::GlyphAtlas` directly on top of `SdfUiRenderer`.

use crate::{GlyphAtlas, GpuDevice};
use bytemuck::{Pod, Zeroable};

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
    out.color = inst.color;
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
    let rgb_lin = pow(max(in.color.rgb * sample.rgb, vec3<f32>(0.0)), vec3<f32>(2.2));
    return vec4<f32>(rgb_lin, alpha);
}
"#;

pub struct UiTextRenderer {
    pipeline: wgpu::RenderPipeline,
    bgl: wgpu::BindGroupLayout,
    uniform_buf: wgpu::Buffer,
    sampler: wgpu::Sampler,
    instance_buf: wgpu::Buffer,
    max_instances: usize,
}

impl UiTextRenderer {
    pub fn new(gpu: &GpuDevice, target_format: wgpu::TextureFormat, max_instances: usize) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-gpu-ui-text-wgsl"),
            source: wgpu::ShaderSource::Wgsl(UI_TEXT_WGSL.into()),
        });
        let bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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
        });
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-gpu-ui-text-layout"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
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
        });

        let uniform_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-gpu-ui-text-uniforms"),
            size: std::mem::size_of::<TextUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("me-gpu-ui-text-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let cap = max_instances.max(1024);
        let instance_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-gpu-ui-text-instances"),
            size: (cap * std::mem::size_of::<TextQuadInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            pipeline,
            bgl,
            uniform_buf,
            sampler,
            instance_buf,
            max_instances: cap,
        }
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
        if quads.is_empty() {
            return;
        }
        let count = quads.len().min(self.max_instances);
        let uniforms = TextUniforms {
            viewport_inv: [
                1.0 / (viewport_px[0].max(1) as f32),
                1.0 / (viewport_px[1].max(1) as f32),
            ],
            _pad: [0.0; 2],
        };
        gpu.queue.write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&uniforms));
        gpu.queue.write_buffer(&self.instance_buf, 0, bytemuck::cast_slice(&quads[..count]));

        let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-gpu-ui-text-bg"),
            layout: &self.bgl,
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
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.set_vertex_buffer(0, self.instance_buf.slice(..));
        pass.draw(0..4, 0..count as u32);
    }
}
