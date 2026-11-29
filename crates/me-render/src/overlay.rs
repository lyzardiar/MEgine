//! Editor 3D Viewport Overlay Renderer:
//! - Hardware depth-tested (`LessEqual`) procedural ground grid (occluded behind foreground 3D meshes!)
//! - Unity Selection Orange (`#FF8E26`) real-AABB bounding wireframe (visible + subtle occluded ghost)
//! - Distinct 3D Gizmos for Translate (arrows + plane squares), Rotate (3D rings), Scale (cube tips)
//! - Camera Frustum + PointLight Range Sphere + DirectionalLight rays.

use crate::gizmo::{GizmoAxis, GizmoMode};
use bytemuck::{Pod, Zeroable};
use me_base::{Mat4, Quat, Vec3};
use me_gpu::{wgpu, GpuDevice};
use std::f32::consts::TAU;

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

/// Complete 3D editor gizmo & helper overlay descriptor for a single frame.
#[derive(Clone, Copy, Debug)]
pub struct OverlayDrawDesc {
    pub show_grid: bool,
    pub show_gizmos: bool,
    pub gizmo_mode: GizmoMode,
    pub gizmo_origin: Option<Vec3>,
    pub gizmo_rotation: Quat,
    pub gizmo_scale: f32,
    pub active_axis: Option<GizmoAxis>,
    pub selection_model: Option<Mat4>,
    pub selection_aabb: Option<([f32; 3], [f32; 3])>,
    pub point_light_gizmo: Option<(Vec3, f32)>,
    pub dir_light_gizmo: Option<(Vec3, Vec3)>,
    pub camera_frustum: Option<(Mat4, f32, f32)>,
}

impl Default for OverlayDrawDesc {
    fn default() -> Self {
        Self {
            show_grid: true,
            show_gizmos: true,
            gizmo_mode: GizmoMode::Translate,
            gizmo_origin: None,
            gizmo_rotation: Quat::IDENTITY,
            gizmo_scale: 1.2,
            active_axis: None,
            selection_model: None,
            selection_aabb: None,
            point_light_gizmo: None,
            dir_light_gizmo: None,
            camera_frustum: None,
        }
    }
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

@vertex
fn vs_depth_biased(@location(0) pos: vec3<f32>, @location(1) color: vec4<f32>) -> VsOut {
    var out: VsOut;
    let cp = u.view_proj * vec4<f32>(pos, 1.0);
    out.clip_pos = vec4<f32>(cp.x, cp.y, max(cp.z - 0.0002 * cp.w, 0.0), cp.w);
    out.color = color;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    return in.color;
}
"#;

pub struct EditorOverlayRenderer {
    top_pipeline: wgpu::RenderPipeline,
    depth_pipeline: wgpu::RenderPipeline,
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
        let bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-overlay-pl"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let vbuf = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<LineVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4],
        };
        let top_pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("me-render-overlay-top-pipe"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(vbuf.clone())],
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
        let depth_pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("me-render-overlay-depth-pipe"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_depth_biased"),
                compilation_options: Default::default(),
                buffers: &[Some(vbuf)],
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
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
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
        let max_vertices = 16_384usize;
        let vertex_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-overlay-vb"),
            size: (max_vertices * std::mem::size_of::<LineVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self { top_pipeline, depth_pipeline, uniform_buf, uniform_bg, vertex_buf, max_vertices }
    }

    pub fn render_desc(
        &self,
        gpu: &GpuDevice,
        target_view: &wgpu::TextureView,
        view_proj: Mat4,
        desc: OverlayDrawDesc,
    ) {
        self.render_desc_with_depth(gpu, target_view, None, view_proj, desc);
    }

    pub fn render_desc_with_depth(
        &self,
        gpu: &GpuDevice,
        target_view: &wgpu::TextureView,
        depth_view: Option<&wgpu::TextureView>,
        view_proj: Mat4,
        desc: OverlayDrawDesc,
    ) {
        let mut verts: Vec<LineVertex> = Vec::with_capacity(1536);

        // 1. Depth-tested lines: World Ground Grid + unoccluded Unity Selection Orange real AABB.
        if desc.show_grid {
            emit_grid(&mut verts);
        }
        let sel_bounds = desc.selection_aabb.unwrap_or(([-0.51; 3], [0.51; 3]));
        if desc.show_gizmos
            && let Some(model) = desc.selection_model
        {
            emit_aabb_box(&mut verts, model, sel_bounds.0, sel_bounds.1, [1.0, 0.56, 0.15, 0.92]);
        }
        let depth_count = verts.len().min(self.max_vertices);

        // 2. Always-visible helper lines: subtle occluded selection ghost, lights, camera frustum, and 3D Gizmo handles.
        if desc.show_gizmos {
            if let Some(model) = desc.selection_model {
                emit_aabb_box(&mut verts, model, sel_bounds.0, sel_bounds.1, [1.0, 0.56, 0.15, 0.20]);
            }
            if let Some((center, range)) = desc.point_light_gizmo {
                let col = [1.0, 0.85, 0.35, 0.75];
                emit_circle(&mut verts, center, Vec3::X, Vec3::Y, range.clamp(0.2, 60.0), 32, col);
                emit_circle(&mut verts, center, Vec3::X, Vec3::Z, range.clamp(0.2, 60.0), 32, col);
                emit_circle(&mut verts, center, Vec3::Y, Vec3::Z, range.clamp(0.2, 60.0), 32, col);
            }
            if let Some((origin, dir)) = desc.dir_light_gizmo {
                emit_dir_light_rays(&mut verts, origin, dir);
            }
            if let Some((cam_model, fov_deg, aspect)) = desc.camera_frustum {
                emit_camera_frustum(&mut verts, cam_model, fov_deg, aspect);
            }
            if let Some(o) = desc.gizmo_origin {
                emit_transform_gizmo(
                    &mut verts,
                    desc.gizmo_mode,
                    o,
                    desc.gizmo_rotation,
                    desc.gizmo_scale.max(0.6),
                    desc.active_axis,
                );
            }
        }

        if verts.is_empty() {
            return;
        }
        let total = verts.len().min(self.max_vertices);
        let u = OverlayUniforms { view_proj: view_proj.to_cols_array_2d() };
        gpu.queue.write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&u));
        gpu.queue.write_buffer(&self.vertex_buf, 0, bytemuck::cast_slice(&verts[..total]));

        let mut enc = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("me-render-overlay-enc"),
        });
        if depth_count > 0 {
            if let Some(dv) = depth_view {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("me-render-overlay-depth-pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: dv,
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&self.depth_pipeline);
                pass.set_bind_group(0, &self.uniform_bg, &[]);
                pass.set_vertex_buffer(0, self.vertex_buf.slice(..));
                pass.draw(0..depth_count as u32, 0..1);
            } else {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("me-render-overlay-fallback-pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&self.top_pipeline);
                pass.set_bind_group(0, &self.uniform_bg, &[]);
                pass.set_vertex_buffer(0, self.vertex_buf.slice(..));
                pass.draw(0..depth_count as u32, 0..1);
            }
        }
        if total > depth_count {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("me-render-overlay-top-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.top_pipeline);
            pass.set_bind_group(0, &self.uniform_bg, &[]);
            pass.set_vertex_buffer(0, self.vertex_buf.slice(..));
            pass.draw(depth_count as u32..total as u32, 0..1);
        }
        gpu.queue.submit(Some(enc.finish()));
    }
}

fn push_line(v: &mut Vec<LineVertex>, a: Vec3, b: Vec3, c: [f32; 4]) {
    v.push(LineVertex { pos: a.to_array(), color: c });
    v.push(LineVertex { pos: b.to_array(), color: c });
}

fn emit_grid(verts: &mut Vec<LineVertex>) {
    let half = 20i32;
    let hf = half as f32;
    let y = 0.004;
    for i in -half..=half {
        let f = i as f32;
        let (col_x, col_z) = if i == 0 {
            ([0.85, 0.20, 0.22, 0.85], [0.20, 0.45, 0.92, 0.85])
        } else if i % 5 == 0 {
            ([0.32, 0.36, 0.44, 0.55], [0.32, 0.36, 0.44, 0.55])
        } else {
            ([0.16, 0.19, 0.24, 0.35], [0.16, 0.19, 0.24, 0.35])
        };
        push_line(verts, Vec3::new(-hf, y, f), Vec3::new(hf, y, f), col_x);
        push_line(verts, Vec3::new(f, y, -hf), Vec3::new(f, y, hf), col_z);
    }
}

fn emit_circle(verts: &mut Vec<LineVertex>, center: Vec3, u: Vec3, v: Vec3, r: f32, segs: usize, col: [f32; 4]) {
    let mut prev = center + u * r;
    for i in 1..=segs {
        let a = (i as f32 / segs as f32) * TAU;
        let cur = center + (u * a.cos() + v * a.sin()) * r;
        push_line(verts, prev, cur, col);
        prev = cur;
    }
}

fn emit_aabb_box(verts: &mut Vec<LineVertex>, model: Mat4, min: [f32; 3], max: [f32; 3], col: [f32; 4]) {
    let pad = 0.012f32;
    let mn = Vec3::from_array(min) - Vec3::splat(pad);
    let mx = Vec3::from_array(max) + Vec3::splat(pad);
    let local = [
        Vec3::new(mn.x, mn.y, mn.z), Vec3::new(mx.x, mn.y, mn.z), Vec3::new(mx.x, mn.y, mx.z), Vec3::new(mn.x, mn.y, mx.z),
        Vec3::new(mn.x, mx.y, mn.z), Vec3::new(mx.x, mx.y, mn.z), Vec3::new(mx.x, mx.y, mx.z), Vec3::new(mn.x, mx.y, mx.z),
    ];
    let c: Vec<Vec3> = local.iter().map(|&p| model.transform_point3(p)).collect();
    for (a, b) in [
        (0, 1), (1, 2), (2, 3), (3, 0),
        (4, 5), (5, 6), (6, 7), (7, 4),
        (0, 4), (1, 5), (2, 6), (3, 7),
    ] {
        push_line(verts, c[a], c[b], col);
    }
}

fn emit_oriented_box(verts: &mut Vec<LineVertex>, model: Mat4, h: f32, col: [f32; 4]) {
    emit_aabb_box(verts, model, [-h; 3], [h; 3], col);
}

fn emit_dir_light_rays(verts: &mut Vec<LineVertex>, origin: Vec3, dir: Vec3) {
    let d = dir.normalize_or_zero();
    let d = if d.length_squared() < 1e-4 { Vec3::new(-0.4, -0.8, -0.4).normalize() } else { d };
    let up = if d.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
    let right = d.cross(up).normalize();
    let ortho = right.cross(d).normalize();
    let col = [1.0, 0.88, 0.35, 0.9];
    emit_circle(verts, origin, right, ortho, 0.32, 20, col);
    for i in 0..8 {
        let a = (i as f32 / 8.0) * TAU;
        let p = origin + (right * a.cos() + ortho * a.sin()) * 0.28;
        push_line(verts, p, p + d * 1.4, col);
    }
}

fn emit_camera_frustum(verts: &mut Vec<LineVertex>, model: Mat4, fov_deg: f32, aspect: f32) {
    let col = [0.92, 0.94, 0.98, 0.85];
    let near_z = -0.35f32;
    let far_z = -2.4f32;
    let half_tan = (fov_deg.clamp(15.0, 130.0).to_radians() * 0.5).tan();
    let nh = half_tan * near_z.abs();
    let nw = nh * aspect.clamp(0.4, 3.0);
    let fh = half_tan * far_z.abs();
    let fw = fh * aspect.clamp(0.4, 3.0);
    let pts = [
        Vec3::new(-nw, -nh, near_z), Vec3::new(nw, -nh, near_z), Vec3::new(nw, nh, near_z), Vec3::new(-nw, nh, near_z),
        Vec3::new(-fw, -fh, far_z), Vec3::new(fw, -fh, far_z), Vec3::new(fw, fh, far_z), Vec3::new(-fw, fh, far_z),
    ];
    let w: Vec<Vec3> = pts.iter().map(|&p| model.transform_point3(p)).collect();
    for (a, b) in [
        (0, 1), (1, 2), (2, 3), (3, 0),
        (4, 5), (5, 6), (6, 7), (7, 4),
        (0, 4), (1, 5), (2, 6), (3, 7),
    ] {
        push_line(verts, w[a], w[b], col);
    }
}

fn emit_transform_gizmo(
    verts: &mut Vec<LineVertex>,
    mode: GizmoMode,
    o: Vec3,
    rot: Quat,
    s: f32,
    active: Option<GizmoAxis>,
) {
    let hi = [1.0, 0.93, 0.25, 1.0];
    let col_x = if active == Some(GizmoAxis::X) { hi } else { [0.98, 0.26, 0.28, 1.0] };
    let col_y = if active == Some(GizmoAxis::Y) { hi } else { [0.24, 0.90, 0.40, 1.0] };
    let col_z = if active == Some(GizmoAxis::Z) { hi } else { [0.25, 0.56, 1.00, 1.0] };
    let ax = rot * Vec3::X;
    let ay = rot * Vec3::Y;
    let az = rot * Vec3::Z;

    match mode {
        GizmoMode::View => {}
        GizmoMode::Translate => {
            for (dir, perp1, perp2, col) in [(ax, ay, az, col_x), (ay, ax, az, col_y), (az, ax, ay, col_z)] {
                let tip = o + dir * s;
                let base = o + dir * (s * 0.80);
                let r = s * 0.08;
                push_line(verts, o, tip, col);
                for p in [perp1, -perp1, perp2, -perp2] {
                    push_line(verts, tip, base + p * r, col);
                }
            }
            let p = s * 0.28;
            push_line(verts, o + ax * p, o + ax * p + ay * p, [0.35, 0.58, 1.0, 0.7]);
            push_line(verts, o + ay * p, o + ax * p + ay * p, [0.35, 0.58, 1.0, 0.7]);
            push_line(verts, o + ax * p, o + ax * p + az * p, [0.25, 0.90, 0.42, 0.7]);
            push_line(verts, o + az * p, o + ax * p + az * p, [0.25, 0.90, 0.42, 0.7]);
            push_line(verts, o + ay * p, o + ay * p + az * p, [0.98, 0.26, 0.28, 0.7]);
            push_line(verts, o + az * p, o + ay * p + az * p, [0.98, 0.26, 0.28, 0.7]);
        }
        GizmoMode::Rotate => {
            let r = s * 0.85;
            emit_circle(verts, o, ay, az, r, 36, col_x);
            emit_circle(verts, o, ax, az, r, 36, col_y);
            emit_circle(verts, o, ax, ay, r, 36, col_z);
        }
        GizmoMode::Scale => {
            let b = s * 0.075;
            for (dir, col) in [(ax, col_x), (ay, col_y), (az, col_z)] {
                let tip = o + dir * s;
                push_line(verts, o, tip, col);
                let box_m = Mat4::from_translation(tip) * Mat4::from_quat(rot);
                emit_oriented_box(verts, box_m, b, col);
            }
        }
    }
}
