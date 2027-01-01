//! Analytical SDF UI renderer powering `me-ui` (rounded corners, crisp borders, soft shadows,
//! and clip rects rendered directly on GPU without CPU tessellation).

use crate::GpuDevice;
use bytemuck::{Pod, Zeroable};
use std::sync::Arc;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct SdfRectInstance {
    pub bounds: [f32; 4],          // x, y, w, h in physical pixels
    pub corner_radii: [f32; 4],    // tl, tr, br, bl
    pub fill_color: [f32; 4],
    pub border_color: [f32; 4],
    pub clip_rect: [f32; 4],       // x, y, w, h
    pub border_width: f32,
    pub shadow_blur: f32,
    pub shadow_offset_x: f32,
    pub shadow_offset_y: f32,
    pub gradient_end: [f32; 4],    // sRGB end color when gradient_params[3] > 0.5
    pub gradient_params: [f32; 4], // [dir_x, dir_y, checker_px, mode]: 0.0=solid, 1.0=linear gradient, 2.0=linear gradient over alpha checkerboard
}

const _: () = assert!(std::mem::size_of::<SdfRectInstance>() == 128);

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SdfUniforms {
    viewport_inv: [f32; 2],
    _pad: [f32; 2],
}

const SDF_UI_WGSL: &str = r#"
struct Uniforms { viewport_inv: vec2<f32>, _pad: vec2<f32> };
@group(0) @binding(0) var<uniform> u: Uniforms;

struct SdfInstance {
    @location(0) bounds: vec4<f32>,
    @location(1) radii: vec4<f32>,
    @location(2) fill: vec4<f32>,
    @location(3) border: vec4<f32>,
    @location(4) clip_rect: vec4<f32>,
    @location(5) params: vec4<f32>, // border_width, shadow_blur, shadow_ox, shadow_oy
    @location(6) gradient_end: vec4<f32>,
    @location(7) gradient_params: vec4<f32>, // dir_x, dir_y, checker_px, mode
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) px_pos: vec2<f32>,
    @location(1) @interpolate(flat) bounds: vec4<f32>,
    @location(2) @interpolate(flat) radii: vec4<f32>,
    @location(3) @interpolate(flat) fill: vec4<f32>,
    @location(4) @interpolate(flat) border: vec4<f32>,
    @location(5) @interpolate(flat) clip_rect: vec4<f32>,
    @location(6) @interpolate(flat) params: vec4<f32>,
    @location(7) @interpolate(flat) gradient_end: vec4<f32>,
    @location(8) @interpolate(flat) gradient_params: vec4<f32>,
};

fn srgb_to_lin(rgb: vec3<f32>) -> vec3<f32> {
    let c = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

@vertex
fn vs_main(@builtin(vertex_index) vid: u32, inst: SdfInstance) -> VsOut {
    var corners = array<vec2<f32>, 4>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 1.0),
    );
    let blur = max(inst.params.y, 0.0);
    let pad_x = blur * 2.0 + abs(inst.params.z) + 2.0;
    let pad_y = blur * 2.0 + abs(inst.params.w) + 2.0;
    let origin = inst.bounds.xy - vec2<f32>(pad_x, pad_y);
    let size = inst.bounds.zw + vec2<f32>(pad_x * 2.0, pad_y * 2.0);
    let px = origin + corners[vid] * size;
    let ndc = vec2<f32>(px.x * u.viewport_inv.x * 2.0 - 1.0, 1.0 - px.y * u.viewport_inv.y * 2.0);

    var out: VsOut;
    out.clip_pos = vec4<f32>(ndc, 0.0, 1.0);
    out.px_pos = px;
    out.bounds = inst.bounds;
    out.radii = inst.radii;
    out.fill = vec4<f32>(srgb_to_lin(inst.fill.rgb), inst.fill.a);
    out.border = vec4<f32>(srgb_to_lin(inst.border.rgb), inst.border.a);
    out.clip_rect = inst.clip_rect;
    out.params = inst.params;
    out.gradient_end = vec4<f32>(srgb_to_lin(inst.gradient_end.rgb), inst.gradient_end.a);
    out.gradient_params = inst.gradient_params;
    return out;
}

fn sd_rounded_box(p: vec2<f32>, b: vec2<f32>, r: vec4<f32>) -> f32 {
    let rx = select(r.xw, r.yz, p.x > 0.0);
    let rad = select(rx.x, rx.y, p.y > 0.0);
    let q = abs(p) - b + vec2<f32>(rad, rad);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - rad;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let half_sz = in.bounds.zw * 0.5;
    let center = in.bounds.xy + half_sz;
    let d = sd_rounded_box(in.px_pos - center, half_sz, in.radii);
    let aa = clamp(fwidth(d) * 0.75, 0.5, 1.25);

    if (in.clip_rect.z > 0.0 && in.clip_rect.w > 0.0) {
        if (in.px_pos.x < in.clip_rect.x || in.px_pos.y < in.clip_rect.y ||
            in.px_pos.x > in.clip_rect.x + in.clip_rect.z ||
            in.px_pos.y > in.clip_rect.y + in.clip_rect.w) {
            discard;
        }
    }

    var fill_col = in.fill;
    if (in.gradient_params.w > 0.5) {
        let dir = in.gradient_params.xy;
        let dir_len_sq = dot(dir, dir);
        var t = 0.0;
        if (dir_len_sq > 1e-6) {
            let n = dir * inverseSqrt(dir_len_sq);
            let proj_half = max(dot(abs(n), half_sz), 1e-5);
            t = clamp(dot(in.px_pos - center, n) / (2.0 * proj_half) + 0.5, 0.0, 1.0);
        }
        let grad = mix(in.fill, in.gradient_end, t);
        if (in.gradient_params.w > 1.5) {
            let cell = max(select(8.0, in.gradient_params.z, in.gradient_params.z > 0.0), 1.0);
            let rel = floor((in.px_pos - in.bounds.xy) / cell);
            let odd = fract((rel.x + rel.y) * 0.5) > 0.25;
            let checker_lin = srgb_to_lin(select(vec3<f32>(0.78), vec3<f32>(0.55), odd));
            fill_col = vec4<f32>(mix(checker_lin, grad.rgb, grad.a), 1.0);
        } else {
            fill_col = grad;
        }
    }

    let outer_alpha = 1.0 - smoothstep(-aa, aa, d);
    let bw = in.params.x;
    let inner_alpha = 1.0 - smoothstep(-aa, aa, d + bw);
    var col = mix(in.border, fill_col, inner_alpha);
    col.a *= outer_alpha;

    if (in.params.y > 0.5 && outer_alpha < 1.0) {
        let shadow_d = sd_rounded_box(in.px_pos - (center + in.params.zw), half_sz, in.radii);
        let shadow_a = (1.0 - smoothstep(-in.params.y, in.params.y, shadow_d)) * 0.35;
        let shadow_col = vec4<f32>(0.0, 0.0, 0.0, shadow_a);
        col = vec4<f32>(
            col.rgb * col.a + shadow_col.rgb * shadow_col.a * (1.0 - col.a),
            col.a + shadow_col.a * (1.0 - col.a),
        );
    }
    if (col.a <= 0.001) { discard; }
    return col;
}
"#;

pub struct SdfUiRenderer {
    pipeline: Arc<wgpu::RenderPipeline>,
    bind_group_layout: Arc<wgpu::BindGroupLayout>,
    uniform_buf: wgpu::Buffer,
    uniform_bg: wgpu::BindGroup,
    instance_buf: wgpu::Buffer,
    max_instances: usize,
}

impl SdfUiRenderer {
    pub fn new(gpu: &GpuDevice, target_format: wgpu::TextureFormat, max_instances: usize) -> Self {
        let shader = gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("me-gpu-sdf-ui-wgsl"),
                source: wgpu::ShaderSource::Wgsl(SDF_UI_WGSL.into()),
            });
        let bind_group_layout = Arc::new(gpu
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("me-gpu-sdf-ui-bgl"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            }));
        let pipeline_layout = gpu
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("me-gpu-sdf-ui-pl"),
                bind_group_layouts: &[Some(&*bind_group_layout)],
                immediate_size: 0,
            });
        let attrs = [
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 0, shader_location: 0 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 16, shader_location: 1 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 2 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 48, shader_location: 3 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 64, shader_location: 4 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 80, shader_location: 5 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 96, shader_location: 6 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 112, shader_location: 7 },
        ];
        let pipeline = Arc::new(gpu
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("me-gpu-sdf-ui-pipeline"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<SdfRectInstance>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &attrs,
                    })],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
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
                multiview_mask: None,
                cache: None,
            }));
        let (uniform_buf, uniform_bg, instance_buf) =
            Self::create_buffers(gpu, &bind_group_layout, max_instances);
        Self {
            pipeline,
            bind_group_layout,
            uniform_buf,
            uniform_bg,
            instance_buf,
            max_instances,
        }
    }

    /// Creates a separate layer renderer sharing the compiled pipeline and layout
    /// with independent uniform and instance buffers.
    pub fn clone_shared(&self, gpu: &GpuDevice) -> Self {
        let (uniform_buf, uniform_bg, instance_buf) =
            Self::create_buffers(gpu, &self.bind_group_layout, self.max_instances);
        Self {
            pipeline: Arc::clone(&self.pipeline),
            bind_group_layout: Arc::clone(&self.bind_group_layout),
            uniform_buf,
            uniform_bg,
            instance_buf,
            max_instances: self.max_instances,
        }
    }

    fn create_buffers(
        gpu: &GpuDevice,
        bind_group_layout: &wgpu::BindGroupLayout,
        max_instances: usize,
    ) -> (wgpu::Buffer, wgpu::BindGroup, wgpu::Buffer) {
        let uniform_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-gpu-sdf-ui-uniform"),
            size: std::mem::size_of::<SdfUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform_bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-gpu-sdf-ui-bg"),
            layout: bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            }],
        });
        let instance_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-gpu-sdf-ui-instances"),
            size: (max_instances * std::mem::size_of::<SdfRectInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        (uniform_buf, uniform_bg, instance_buf)
    }

    fn prepare_shared(
        &self,
        gpu: &GpuDevice,
        instances: &[SdfRectInstance],
        viewport_size: [u32; 2],
    ) -> u32 {
        let count = if instances.len() > self.max_instances {
            tracing::warn!(
                requested = instances.len(),
                max = self.max_instances,
                "SdfUiRenderer instance buffer full; truncating batch"
            );
            self.max_instances
        } else {
            instances.len()
        };
        if count == 0 {
            return 0;
        }
        let u = SdfUniforms {
            viewport_inv: [
                1.0 / viewport_size[0].max(1) as f32,
                1.0 / viewport_size[1].max(1) as f32,
            ],
            _pad: [0.0; 2],
        };
        gpu.queue
            .write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&u));
        gpu.queue.write_buffer(
            &self.instance_buf,
            0,
            bytemuck::cast_slice(&instances[..count]),
        );
        count as u32
    }

    pub fn prepare(
        &mut self,
        gpu: &GpuDevice,
        instances: &[SdfRectInstance],
        viewport_size: [u32; 2],
    ) -> u32 {
        self.prepare_shared(gpu, instances, viewport_size)
    }

    pub fn draw_into_pass<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, count: u32) {
        if count == 0 {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.uniform_bg, &[]);
        pass.set_vertex_buffer(0, self.instance_buf.slice(..));
        pass.draw(0..4, 0..count);
    }

    pub fn render(
        &self,
        gpu: &GpuDevice,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        viewport: [u32; 2],
        rects: &[SdfRectInstance],
        clear: Option<wgpu::Color>,
    ) {
        let count = self.prepare_shared(gpu, rects, viewport);
        let load = match clear {
            Some(c) => wgpu::LoadOp::Clear(c),
            None => wgpu::LoadOp::Load,
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("me-gpu-sdf-ui-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        self.draw_into_pass(&mut pass, count);
    }
}
