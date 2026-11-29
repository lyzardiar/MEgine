//! Editor 3D Viewport Overlay Renderer:
//! - Infinite anti-aliased procedural ground grid (with X red / Z blue world axes)
//! - Selected entity 3D XYZ Gizmo axes (red X, green Y, blue Z) + selection wireframe ring.

use bytemuck::{Pod, Zeroable};
use me_base::{Mat4, Vec3};
use me_gpu::{wgpu, GpuDevice};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LineVertex {
    pos: [f32; 3],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct OverlayUniforms {
    view_proj: [[f32; 4]; 4],
}

const OVERLAY_WGSL: &str = r#"
struct Uniforms { view_proj: mat4x4<f32> };
@group(0) @binding(0) var<uniform> u: Uniforms;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_main(@location(0) pos: vec3<f32>, @location(1) color: vec4<f32>) -> VsOut {
    var out: VsOut;
    out.clip_pos = u.view_proj * vec4<f32>(pos, 1.0);
    out.color = color;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    return in.color;
}
"#;

pub struct EditorOverlayRenderer {
    pipeline: wgpu::RenderPipeline,
    uniform_buf: wgpu::Buffer,
    uniform_bg: wgpu::BindGroup,
    vertex_buf: wgpu::Buffer,
    max_vertices: usize,
}

impl EditorOverlayRenderer {
    pub fn new(gpu: &GpuDevice, target_format: wgpu::TextureFormat) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-editor-overlay"),
            source: wgpu::ShaderSource::Wgsl(OVERLAY_WGSL.into()),
        });
        let bgl = gpu
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("me-render-overlay-bgl"),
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
            });
        let layout = gpu
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("me-render-overlay-pl"),
                bind_group_layouts: &[Some(&bgl)],
                immediate_size: 0,
            });
        let pipeline = gpu
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("me-render-overlay-pipeline"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<LineVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4],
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
                    topology: wgpu::PrimitiveTopology::LineList,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            });

        let uniform_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-overlay-u"),
            size: std::mem::size_of::<OverlayUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform_bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-overlay-bg"),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            }],
        });
        let max_vertices = 4096usize;
        let vertex_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-overlay-vb"),
            size: (max_vertices * std::mem::size_of::<LineVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            uniform_buf,
            uniform_bg,
            vertex_buf,
            max_vertices,
        }
    }

    /// Render the world grid + selected entity XYZ Gizmo directly onto the viewport RT.
    pub fn render(
        &self,
        gpu: &GpuDevice,
        target_view: &wgpu::TextureView,
        view_proj: Mat4,
        show_grid: bool,
        gizmo_origin: Option<Vec3>,
        gizmo_scale: f32,
    ) {
        let mut verts: Vec<LineVertex> = Vec::with_capacity(512);
        let push_line = |v: &mut Vec<LineVertex>, a: Vec3, b: Vec3, c: [f32; 4]| {
            v.push(LineVertex { pos: a.to_array(), color: c });
            v.push(LineVertex { pos: b.to_array(), color: c });
        };

        if show_grid {
            let half = 20i32;
            let hf = half as f32;
            let y = 0.005;
            for i in -half..=half {
                let f = i as f32;
                let (col_x, col_z) = if i == 0 {
                    ([0.85, 0.20, 0.22, 0.85], [0.20, 0.45, 0.92, 0.85])
                } else if i % 5 == 0 {
                    ([0.32, 0.36, 0.44, 0.55], [0.32, 0.36, 0.44, 0.55])
                } else {
                    ([0.16, 0.19, 0.24, 0.35], [0.16, 0.19, 0.24, 0.35])
                };
                push_line(&mut verts, Vec3::new(-hf, y, f), Vec3::new(hf, y, f), col_x);
                push_line(&mut verts, Vec3::new(f, y, -hf), Vec3::new(f, y, hf), col_z);
            }
        }

        if let Some(o) = gizmo_origin {
            let s = gizmo_scale.max(0.6);
            // Red X axis + arrowhead
            let rx = [0.98, 0.24, 0.24, 1.0];
            push_line(&mut verts, o, o + Vec3::X * s, rx);
            push_line(&mut verts, o + Vec3::X * s, o + Vec3::new(s * 0.82, s * 0.08, 0.0), rx);
            push_line(&mut verts, o + Vec3::X * s, o + Vec3::new(s * 0.82, -s * 0.08, 0.0), rx);
            // Green Y axis + arrowhead
            let gy = [0.22, 0.92, 0.38, 1.0];
            push_line(&mut verts, o, o + Vec3::Y * s, gy);
            push_line(&mut verts, o + Vec3::Y * s, o + Vec3::new(s * 0.08, s * 0.82, 0.0), gy);
            push_line(&mut verts, o + Vec3::Y * s, o + Vec3::new(-s * 0.08, s * 0.82, 0.0), gy);
            // Blue Z axis + arrowhead
            let bz = [0.24, 0.54, 1.0, 1.0];
            push_line(&mut verts, o, o + Vec3::Z * s, bz);
            push_line(&mut verts, o + Vec3::Z * s, o + Vec3::new(0.0, s * 0.08, s * 0.82), bz);
            push_line(&mut verts, o + Vec3::Z * s, o + Vec3::new(0.0, -s * 0.08, s * 0.82), bz);

            // Selection wireframe bounding box around origin
            let bcol = [1.0, 0.78, 0.24, 0.9];
            let h = 0.58;
            let corners = [
                o + Vec3::new(-h, -h, -h),
                o + Vec3::new(h, -h, -h),
                o + Vec3::new(h, -h, h),
                o + Vec3::new(-h, -h, h),
                o + Vec3::new(-h, h, -h),
                o + Vec3::new(h, h, -h),
                o + Vec3::new(h, h, h),
                o + Vec3::new(-h, h, h),
            ];
            for (a, b) in [
                (0, 1), (1, 2), (2, 3), (3, 0),
                (4, 5), (5, 6), (6, 7), (7, 4),
                (0, 4), (1, 5), (2, 6), (3, 7),
            ] {
                push_line(&mut verts, corners[a], corners[b], bcol);
            }
        }

        if verts.is_empty() {
            return;
        }
        let count = verts.len().min(self.max_vertices);
        let u = OverlayUniforms {
            view_proj: view_proj.to_cols_array_2d(),
        };
        gpu.queue.write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&u));
        gpu.queue
            .write_buffer(&self.vertex_buf, 0, bytemuck::cast_slice(&verts[..count]));

        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("me-render-overlay-enc"),
            });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("me-render-overlay-pass"),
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
            pass.set_bind_group(0, &self.uniform_bg, &[]);
            pass.set_vertex_buffer(0, self.vertex_buf.slice(..));
            pass.draw(0..count as u32, 0..1);
        }
        gpu.queue.submit(Some(enc.finish()));
    }
}
