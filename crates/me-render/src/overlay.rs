//! Unity-grade Editor 3D Viewport Overlay Renderer:
//! - Hardware depth-tested (`LessEqual`) analytical anti-aliased infinite dual-scale world grid (`fwidth`)
//! - Solid 3D shaded Transform Gizmos (Move shafts/cones/planar squares, Rotate 3D torus rings + trackball,
//!   Scale tip cubes + white uniform center cube) with constant screen-space sizing
//! - Selection Orange (`#FF8E26`) real-AABB bounding wireframe, Light spheres/rays, and Camera Frustum.

use crate::pbr_pipeline::frame_debug_3d::{DebugEventKind, DebugPass, DebugPipeline, FrameDebug3d, begin_pass, capture_editor_overlay, close_pass, encode_draw};
use crate::ExtractedSpotLight;
mod spot_cone;
use spot_cone::emit_spot_light_cone;

use crate::gizmo::{GizmoAxis, GizmoMode};
use crate::overlay_physics_3d::{self as physics, ColliderOutline3D};
use crate::gizmo_mesh::{emit_unity_gizmo, LineVertex, SolidVertex};
use crate::nav_gizmo::{NavAgentGizmo, NavGizmoRenderer, NavMeshGizmo};
use bytemuck::{Pod, Zeroable};
use me_base::{Mat4, Quat, Vec3};
use me_gpu::{wgpu, GpuDevice};
use std::f32::consts::TAU;

#[path = "overlay_lod_reference.rs"]
mod lod_reference;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct OverlayUniforms {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4], // xyz = camera world pos, w = output_is_srgb
    resolved_msaa_depth: u32,
    _padding: [u32; 3],
}

#[derive(Clone, Copy, Debug)]
pub struct SelectionBox {
    pub model: Mat4,
    pub min: [f32; 3],
    pub max: [f32; 3],
}

#[derive(Clone, Copy, Debug)]
pub struct OverlayLine {
    pub from: Vec3,
    pub to: Vec3,
    pub color: [f32; 4],
}

/// Complete 3D editor gizmo & helper overlay descriptor for a single frame.
#[derive(Clone, Debug)]
pub struct OverlayDrawDesc {
    pub show_grid: bool,
    /// Enable the subpixel allowance when the depth attachment stores nearest 4x MSAA samples.
    pub resolved_msaa_depth: bool,
    pub show_gizmos: bool,
    pub show_light_guides: bool,
    pub gizmo_mode: GizmoMode,
    pub planar_gizmo: bool,
    pub gizmo_origin: Option<Vec3>,
    pub gizmo_rotation: Quat,
    pub gizmo_scale: f32,
    pub active_axis: Option<GizmoAxis>,
    pub selection_model: Option<Mat4>,
    pub selection_aabb: Option<([f32; 3], [f32; 3])>,
    pub other_selections: std::sync::Arc<[SelectionBox]>,
    pub spot_light_gizmo: Option<ExtractedSpotLight>,
    pub point_light_gizmo: Option<(Vec3, f32)>,
    pub dir_light_gizmo: Option<(Vec3, Vec3)>,
    pub camera_frustum: Option<[[Vec3; 4]; 2]>,
    pub camera_frame: Option<[Vec3; 4]>,
    pub script_lines: std::sync::Arc<[OverlayLine]>,
    pub camera_pos: Vec3,
    pub clip_pixels: Option<[u32; 4]>,
    pub physics_outlines: std::sync::Arc<[ColliderOutline3D]>,
    pub lod_reference: Option<LodReferenceOverlay>,
    pub navmesh_gizmo: Option<NavMeshGizmo>,
    pub nav_agent_gizmo: Option<NavAgentGizmo>,
}

#[derive(Clone, Copy, Debug)]
pub struct LodReferenceOverlay {
    pub sphere: crate::LodWorldSphere,
    pub camera: crate::FrameCamera,
}

impl Default for OverlayDrawDesc {
    fn default() -> Self {
        Self {
            show_grid: true,
            resolved_msaa_depth: false,
            show_gizmos: true,
            show_light_guides: true,
            gizmo_mode: GizmoMode::Translate,
            planar_gizmo: false,
            gizmo_origin: None,
            gizmo_rotation: Quat::IDENTITY,
            gizmo_scale: 1.2,
            active_axis: None,
            selection_model: None,
            selection_aabb: None,
            other_selections: Default::default(),
            spot_light_gizmo: None,
            point_light_gizmo: None,
            dir_light_gizmo: None,
            camera_frustum: None,
            camera_frame: None,
            script_lines: Default::default(),
            camera_pos: Vec3::new(0.0, 2.0, 5.0),
            clip_pixels: None,
            physics_outlines: Default::default(),
            lod_reference: None,
            navmesh_gizmo: None,
            nav_agent_gizmo: None,
        }
    }
}

const OVERLAY_WGSL: &str = include_str!("shaders/editor_overlay.wgsl");

pub struct EditorOverlayRenderer {
    grid_pipeline: DebugPipeline,
    grid_no_depth_pipeline: DebugPipeline,
    solid_pipeline: DebugPipeline,
    top_line_pipeline: DebugPipeline,
    depth_line_pipeline: DebugPipeline,
    occluded_line_pipeline: DebugPipeline,
    nav_gizmo: NavGizmoRenderer,
    uniform_buf: wgpu::Buffer,
    uniform_bg: wgpu::BindGroup,
    line_vb: wgpu::Buffer,
    solid_vb: wgpu::Buffer,
    max_line_verts: usize,
    max_solid_verts: usize,
    output_is_srgb: bool,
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
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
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

        let color_target = Some(wgpu::ColorTargetState {
            format: target_format,
            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        });
        let depth_read_only = Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: Default::default(),
        });

        let make_grid_pipe = |label: &'static str, frag_ep: &str, depth_stencil: Option<wgpu::DepthStencilState>| {
            DebugPipeline::new(gpu, label, wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_grid"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(frag_ep),
                    compilation_options: Default::default(),
                    targets: std::slice::from_ref(&color_target),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let grid_pipeline = make_grid_pipe("me-render-infinite-grid-pipe", "fs_grid", depth_read_only.clone());
        let grid_no_depth_pipeline = make_grid_pipe("me-render-infinite-grid-nodepth-pipe", "fs_grid_nodepth", None);

        let solid_vbuf = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<SolidVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4],
        };
        let solid_pipeline = DebugPipeline::new(gpu, "me-render-solid-gizmo-pipe", wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_solid"),
                compilation_options: Default::default(),
                buffers: &[Some(solid_vbuf)],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_solid"),
                compilation_options: Default::default(),
                targets: std::slice::from_ref(&color_target),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        let top_line_pipeline = physics::line_pipeline(gpu, &shader, &layout, &color_target, "me-render-overlay-top-line-pipe", None);
        let depth_line_pipeline = physics::line_pipeline(gpu, &shader, &layout, &color_target, "me-render-overlay-depth-line-pipe", depth_read_only.clone());
        let nav_gizmo = NavGizmoRenderer::new(gpu, &shader, &layout, &color_target, depth_read_only.clone());
        let occluded = depth_read_only.map(|depth| wgpu::DepthStencilState { depth_compare: Some(wgpu::CompareFunction::Greater), ..depth });
        let occluded_line_pipeline = physics::line_pipeline(gpu, &shader, &layout, &color_target, "me-render-overlay-occluded-line-pipe", occluded);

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
        let max_line_verts = 8_192usize;
        let max_solid_verts = 24_576usize;
        let line_vb = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-overlay-line-vb"),
            size: (max_line_verts * std::mem::size_of::<LineVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let solid_vb = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-overlay-solid-vb"),
            size: (max_solid_verts * std::mem::size_of::<SolidVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            grid_pipeline,
            grid_no_depth_pipeline,
            solid_pipeline,
            top_line_pipeline,
            depth_line_pipeline,
            occluded_line_pipeline,
            nav_gizmo,
            uniform_buf,
            uniform_bg,
            line_vb,
            solid_vb,
            max_line_verts,
            max_solid_verts,
            output_is_srgb: target_format.is_srgb(),
        }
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
        self.render_desc_with_spot_lights(gpu, target_view, depth_view, view_proj, desc, &[]);
    }

    /// Supply selected or globally visible spot lights for the Scene 3D overlay.
    pub fn render_desc_with_spot_lights(
        &self, gpu: &GpuDevice, target_view: &wgpu::TextureView, depth_view: Option<&wgpu::TextureView>,
        view_proj: Mat4, desc: OverlayDrawDesc, spot_lights: &[ExtractedSpotLight],
    ) {
        self.encode_overlay(gpu, target_view, depth_view, view_proj, desc, spot_lights, None);
    }

    /// Capture and replay only the selected viewport's eligible overlay.
    pub fn render_desc_with_debug(
        &self, gpu: &GpuDevice, target_view: &wgpu::TextureView, depth_view: Option<&wgpu::TextureView>,
        view_proj: Mat4, desc: OverlayDrawDesc, target_view_id: u32, view_id: u32, game_show_gizmos: bool,
        debug: &mut dyn FrameDebug3d,
    ) {
        if capture_editor_overlay(target_view_id, view_id, game_show_gizmos) {
            self.encode_overlay(gpu, target_view, depth_view, view_proj, desc, &[], Some(debug));
        } else {
            self.render_desc_with_depth(gpu, target_view, depth_view, view_proj, desc);
        }
    }

    fn encode_overlay(
        &self, gpu: &GpuDevice, target_view: &wgpu::TextureView, depth_view: Option<&wgpu::TextureView>,
        view_proj: Mat4, desc: OverlayDrawDesc, spot_lights: &[ExtractedSpotLight], mut debug: Option<&mut dyn FrameDebug3d>,
    ) {
        if debug.as_ref().is_some_and(|capture| capture.stopped()) {
            return;
        }
        let mut lines: Vec<LineVertex> = Vec::with_capacity(1024);
        let mut solids: Vec<SolidVertex> = Vec::with_capacity(4096);
        let show_nav = depth_view.is_some() && (desc.navmesh_gizmo.is_some() || desc.nav_agent_gizmo.is_some());

        // 1. Depth-tested helper lines: unoccluded Unity Selection Orange real AABB.
        if desc.show_gizmos { emit_selection(&mut lines, &desc, 0.92); }
        let bounds_end = lines.len();
        physics::emit(&desc.physics_outlines, &mut lines, false, self.max_line_verts / 2);
        let visible_end = lines.len();
        if depth_view.is_some() { physics::emit(&desc.physics_outlines, &mut lines, true, self.max_line_verts * 3 / 4); }
        let depth_line_count = lines.len();

        // 2. Always-visible helpers: subtle occluded selection ghost, lights, camera frustum, and
        //    true Unity solid 3D Transform Gizmos.
        if let Some(frame) = desc.camera_frame {
            for i in 0..4 { push_line(&mut lines, frame[i], frame[(i + 1) % 4], [0.92, 0.94, 0.98, 0.85]); }
        } else if let Some(corners) = desc.camera_frustum {
            emit_camera_frustum(&mut lines, corners);
        }
        if desc.show_gizmos {
            emit_selection(&mut lines, &desc, 0.18);
            for line in desc.script_lines.iter() { push_line(&mut lines, line.from, line.to, line.color); }
        }
        if desc.show_gizmos && desc.show_light_guides {
            if let Some((center, range)) = desc.point_light_gizmo {
                let col = [1.0, 0.85, 0.35, 0.72];
                let r = range.clamp(0.2, 60.0);
                emit_circle(&mut lines, center, Vec3::X, Vec3::Y, r, 48, col);
                emit_circle(&mut lines, center, Vec3::X, Vec3::Z, r, 48, col);
                emit_circle(&mut lines, center, Vec3::Y, Vec3::Z, r, 48, col);
            }
            if let Some((origin, dir)) = desc.dir_light_gizmo {
                emit_dir_light_rays(&mut lines, origin, dir);
            }
            if let Some(spot) = &desc.spot_light_gizmo { emit_spot_light_cone(&mut lines, spot); }
            for spot in spot_lights { emit_spot_light_cone(&mut lines, spot); }
        }
        // A supplied transform handle is independent of the auxiliary Scene gizmos.
        if let Some(o) = desc.gizmo_origin {
            let s = if desc.gizmo_scale > 0.05 {
                desc.gizmo_scale
            } else {
                ((o - desc.camera_pos).length() * 0.16).clamp(0.25, 24.0)
            };
            emit_unity_gizmo(
                &mut solids,
                &mut lines,
                desc.gizmo_mode,
                (o, desc.gizmo_rotation),
                s,
                desc.camera_pos,
                desc.active_axis,
                desc.planar_gizmo,
            );
        }
        let gizmo_solid_end = solids.len().min(self.max_solid_verts);
        if let Some(reference) = desc.lod_reference { lod_reference::emit(&mut solids, reference); }
        if !desc.show_grid && lines.is_empty() && solids.is_empty() && !show_nav {
            return;
        }
        let total_lines = lines.len();
        let expanded_lines = (total_lines > self.max_line_verts).then(|| gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-overlay-spot-lines"),
            size: (total_lines * std::mem::size_of::<LineVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
        let line_buffer = expanded_lines.as_ref().unwrap_or(&self.line_vb);
        let total_solids = solids.len().min(self.max_solid_verts);
        let u = OverlayUniforms {
            view_proj: view_proj.to_cols_array_2d(),
            // Preserve precision when recovering the grid plane from a small near clip.
            inv_view_proj: view_proj.as_dmat4().inverse().as_mat4().to_cols_array_2d(),
            camera_pos: [
                desc.camera_pos.x,
                desc.camera_pos.y,
                desc.camera_pos.z,
                if self.output_is_srgb { 1.0 } else { 0.0 },
            ],
            resolved_msaa_depth: u32::from(desc.resolved_msaa_depth),
            _padding: [0; 3],
        };
        gpu.queue.write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&u));
        if total_lines > 0 {
            gpu.queue.write_buffer(line_buffer, 0, bytemuck::cast_slice(&lines));
        }
        if total_solids > 0 {
            gpu.queue.write_buffer(&self.solid_vb, 0, bytemuck::cast_slice(&solids[..total_solids]));
        }

        const ENCODER_LABEL: &str = "me-render-overlay-enc";
        let mut enc = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(ENCODER_LABEL) });
        if let Some(capture) = debug.as_deref_mut() {
            capture.begin_submit(ENCODER_LABEL);
        }
        let mut stopped = false;

        // Pass 1: Depth-tested analytical infinite world grid + selection AABB
        if desc.show_grid || depth_line_count > 0 || show_nav {
            let pass_desc = wgpu::RenderPassDescriptor {
                label: Some("me-render-overlay-depth-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: depth_view.map(|dv| wgpu::RenderPassDepthStencilAttachment {
                    view: dv,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            };
            let info = debug.is_some().then(|| DebugPass::from_descriptor(&pass_desc, None, "viewport_color", "main_depth", None));
            let mut pass = begin_pass(&mut enc, &mut debug, pass_desc, info.as_ref());
            if let Some([x, y, w, h]) = desc.clip_pixels { pass.set_scissor_rect(x, y, w, h); }
            if desc.show_grid {
                let pipeline = if depth_view.is_some() { &self.grid_pipeline } else { &self.grid_no_depth_pipeline };
                pass.set_pipeline(&pipeline.raw);
                pass.set_bind_group(0, &self.uniform_bg, &[]);
                stopped = overlay_draw(&mut debug, &mut pass, pipeline, "grid", (0, 6));
            }
            if !stopped && show_nav { stopped = self.nav_gizmo.draw(gpu, &mut pass, &self.uniform_bg, &mut debug, desc.navmesh_gizmo.as_ref(), desc.nav_agent_gizmo.as_ref()); }
            if !stopped && visible_end > 0 {
                let pipeline = if depth_view.is_some() { &self.depth_line_pipeline } else { &self.top_line_pipeline };
                pass.set_pipeline(&pipeline.raw);
                pass.set_bind_group(0, &self.uniform_bg, &[]);
                pass.set_vertex_buffer(0, line_buffer.slice(..));
                if bounds_end > 0 { stopped = overlay_draw(&mut debug, &mut pass, pipeline, "selection bounds", (0, bounds_end as u32)); }
                if !stopped && visible_end > bounds_end { stopped = overlay_draw(&mut debug, &mut pass, pipeline, "3D collider outlines", (bounds_end as u32, visible_end as u32)); }
            }
            if !stopped && depth_line_count > visible_end {
                pass.set_pipeline(&self.occluded_line_pipeline.raw);
                pass.set_bind_group(0, &self.uniform_bg, &[]);
                pass.set_vertex_buffer(0, line_buffer.slice(..));
                stopped = overlay_draw(&mut debug, &mut pass, &self.occluded_line_pipeline, "occluded 3D collider outlines", (visible_end as u32, depth_line_count as u32));
            }
            close_pass(pass, info.as_ref());
            if let (Some(capture), Some(info)) = (debug.as_deref_mut(), info) {
                capture.end_pass(gpu, &mut enc, &info);
            }
        }

        // Pass 2: Always-on-top helper lines + solid 3D shaded Unity gizmos
        if !stopped && (total_lines > depth_line_count || total_solids > 0) {
            let pass_desc = wgpu::RenderPassDescriptor {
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
            };
            let info = debug.is_some().then(|| DebugPass::from_descriptor(&pass_desc, None, "viewport_color", "main_depth", None));
            let mut pass = begin_pass(&mut enc, &mut debug, pass_desc, info.as_ref());
            if let Some([x, y, w, h]) = desc.clip_pixels { pass.set_scissor_rect(x, y, w, h); }
            if total_lines > depth_line_count {
                pass.set_pipeline(&self.top_line_pipeline.raw);
                pass.set_bind_group(0, &self.uniform_bg, &[]);
                pass.set_vertex_buffer(0, line_buffer.slice(..));
                stopped = overlay_draw(&mut debug, &mut pass, &self.top_line_pipeline, "gizmo lines", (depth_line_count as u32, total_lines as u32));
            }
            if !stopped && total_solids > 0 {
                pass.set_pipeline(&self.solid_pipeline.raw);
                pass.set_bind_group(0, &self.uniform_bg, &[]);
                pass.set_vertex_buffer(0, self.solid_vb.slice(..));
                if gizmo_solid_end > 0 {
                    stopped = overlay_draw(&mut debug, &mut pass, &self.solid_pipeline, "solid gizmos", (0, gizmo_solid_end as u32));
                }
                if !stopped && total_solids > gizmo_solid_end {
                    overlay_draw(&mut debug, &mut pass, &self.solid_pipeline, "LODGroup reference sphere", (gizmo_solid_end as u32, total_solids as u32));
                }
            }
            close_pass(pass, info.as_ref());
            if let (Some(capture), Some(info)) = (debug.as_deref_mut(), info) {
                capture.end_pass(gpu, &mut enc, &info);
            }
        }
        if let Some(capture) = debug {
            capture.end_submit(&mut enc);
        }
        me_gpu::submit_render_commands(&gpu.queue, Some(enc.finish()));
    }
}

pub(super) fn overlay_draw(
    debug: &mut Option<&mut dyn FrameDebug3d>, pass: &mut wgpu::RenderPass<'_>,
    pipeline: &DebugPipeline, label: &'static str, vertices: (u32, u32),
) -> bool {
    encode_draw(debug, pass, DebugEventKind::Draw { vertices, instances: (0, 1) }, "editor_overlay", label,
        Some(pipeline), &["overlay camera uniforms"], None)
}

pub(super) fn push_line(v: &mut Vec<LineVertex>, a: Vec3, b: Vec3, c: [f32; 4]) {
    v.push(LineVertex { pos: a.to_array(), color: c });
    v.push(LineVertex { pos: b.to_array(), color: c });
}

pub(super) fn emit_circle(verts: &mut Vec<LineVertex>, center: Vec3, u: Vec3, v: Vec3, r: f32, segs: usize, col: [f32; 4]) {
    let mut prev = center + u * r;
    for i in 1..=segs {
        let a = (i as f32 / segs as f32) * TAU;
        let cur = center + (u * a.cos() + v * a.sin()) * r;
        push_line(verts, prev, cur, col);
        prev = cur;
    }
}

fn emit_selection(lines: &mut Vec<LineVertex>, desc: &OverlayDrawDesc, alpha: f32) {
    for item in desc.other_selections.iter() {
        emit_aabb_box(lines, item.model, item.min, item.max, [1.0, 0.68, 0.32, alpha * 0.78]);
    }
    if let Some(model) = desc.selection_model {
        let (min, max) = desc.selection_aabb.unwrap_or(([-0.51; 3], [0.51; 3]));
        emit_aabb_box(lines, model, min, max, [1.0, 0.56, 0.15, alpha]);
    }
}

pub(super) fn emit_aabb_box(verts: &mut Vec<LineVertex>, model: Mat4, min: [f32; 3], max: [f32; 3], col: [f32; 4]) {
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

fn emit_dir_light_rays(verts: &mut Vec<LineVertex>, origin: Vec3, dir: Vec3) {
    let d = dir.normalize_or_zero();
    let d = if d.length_squared() < 1e-4 { Vec3::new(-0.4, -0.8, -0.4).normalize() } else { d };
    let up = if d.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
    let right = d.cross(up).normalize();
    let ortho = right.cross(d).normalize();
    let col = [1.0, 0.88, 0.35, 0.9];
    emit_circle(verts, origin, right, ortho, 0.32, 24, col);
    for i in 0..8 {
        let a = (i as f32 / 8.0) * TAU;
        let p = origin + (right * a.cos() + ortho * a.sin()) * 0.28;
        push_line(verts, p, p + d * 1.4, col);
    }
}

fn emit_camera_frustum(verts: &mut Vec<LineVertex>, [near, far]: [[Vec3; 4]; 2]) {
    let color = [0.92, 0.94, 0.98, 0.85];
    for i in 0..4 {
        let next = (i + 1) % 4;
        push_line(verts, near[i], near[next], color);
        push_line(verts, far[i], far[next], color);
        push_line(verts, near[i], far[i], color);
    }
}
