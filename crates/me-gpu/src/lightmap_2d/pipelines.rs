//! Point/spot instance packing, hard-stencil pipelines, and scissor projection.

use super::mrt::DIRECTIONAL_STRIDE;
use super::{LIGHTMAP_2D_FORMAT, LightMap2DPoint, LightMap2DShadow, STENCIL_FORMAT};
use crate::quad_batch::quad_primitive;
use crate::GpuDevice;
use bytemuck::{Pod, Zeroable};
use me_base::Mat4;
use std::ops::Range;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct PointInstance {
    pub(super) center_radii: [f32; 4],
    pub(super) rgb_exponent: [f32; 4],
    pub(super) transmission_height: [f32; 2],
    pub(super) spot_dir_cos: [f32; 4],
}

pub(super) struct PointDraw {
    pub(super) point_index: usize,
    pub(super) instance: u32,
    pub(super) scissor: [u32; 4],
    pub(super) stencil_vertices: Range<u32>,
    pub(super) partial_shadow: bool,
    pub(super) soft_vertices: Range<u32>,
}

pub(super) struct FreeformDraw {
    pub(super) light_index: usize,
    pub(super) vertices: Range<u32>,
    pub(super) scissor: [u32; 4],
    pub(super) stencil_vertices: Range<u32>,
    pub(super) partial_shadow: bool,
    pub(super) soft_vertices: Range<u32>,
}

pub(super) struct Pipelines {
    pub(super) stencil: wgpu::RenderPipeline,
    pub(super) unshadowed: wgpu::RenderPipeline,
    pub(super) lit: wgpu::RenderPipeline,
    pub(super) shadowed: wgpu::RenderPipeline,
}

impl Pipelines {
    pub(super) fn new(gpu: &GpuDevice, shader: &wgpu::ShaderModule, layout: &wgpu::PipelineLayout, directional: bool) -> Self {
        let pipeline = |label, compare, write_stencil| create_pipeline(gpu, shader, layout, label, compare, write_stencil, directional);
        Self {
            stencil: pipeline("light_2d_shadow_stencil", wgpu::CompareFunction::Always, true),
            unshadowed: pipeline("light_2d_accumulate", wgpu::CompareFunction::Always, false),
            lit: pipeline("light_2d_accumulate_lit", wgpu::CompareFunction::NotEqual, false),
            shadowed: pipeline("light_2d_accumulate_shadowed", wgpu::CompareFunction::Equal, false),
        }
    }
}

pub(super) fn point_scissor(size: [u32; 2], view_proj: Mat4, [x, y]: [f32; 2], radius: f32) -> Option<[u32; 4]> {
    super::freeform::bounds_scissor(size, view_proj, [[x - radius, y - radius], [x + radius, y + radius]])
}

pub(super) fn prepare_point_draws<'a>(
    size: [u32; 2],
    view_proj: Mat4,
    inputs: impl Iterator<Item = (LightMap2DPoint<'a>, f32)>,
    draws: &mut Vec<PointDraw>,
    points: &mut Vec<PointInstance>,
    triangles: &mut Vec<[f32; 2]>,
    soft_verts: &mut Vec<super::soft_shadow::LightMap2DSoftVertex>,
    points_start: usize,
    triangles_start: usize,
    soft_start: usize,
) -> (Range<usize>, Range<usize>) {
    let hard_start = draws.len();
    for (point_index, (point, height)) in inputs.enumerate() {
        if point.outer_radius <= 1e-5 || point.linear_rgb == [0.0; 3] { continue; }
        let Some(scissor) = point_scissor(size, view_proj, point.center, point.outer_radius) else { continue; };
        let strength = point.shadow_strength.clamp(0.0, 1.0);
        let mut rgb = point.linear_rgb;
        let tri_start = (triangles.len() - triangles_start) as u32;
        let sv_start = (soft_verts.len() - soft_start) as u32;
        if strength > 0.0 {
            match point.shadow {
                LightMap2DShadow::FullyOccluded => {
                    if strength == 1.0 { continue; }
                    rgb = rgb.map(|c| c * (1.0 - strength));
                }
                LightMap2DShadow::Triangles(geometry) => triangles.extend_from_slice(geometry.as_flattened()),
                LightMap2DShadow::Soft(geometry) => {
                    if point.shadow_softness > 1e-4 {
                        soft_verts.extend_from_slice(geometry.as_flattened());
                    } else {
                        for tri in geometry {
                            triangles.extend(tri.map(|v| v.position));
                        }
                    }
                }
                LightMap2DShadow::None => {}
            }
        }
        let tri_end = (triangles.len() - triangles_start) as u32;
        let sv_end = (soft_verts.len() - soft_start) as u32;
        draws.push(PointDraw {
            point_index,
            instance: (points.len() - points_start) as u32,
            scissor,
            stencil_vertices: tri_start..tri_end,
            partial_shadow: tri_start != tri_end && strength < 1.0,
            soft_vertices: sv_start..sv_end,
        });
        let [x, y] = point.center;
        points.push(PointInstance {
            center_radii: [x, y, point.inner_radius, point.outer_radius],
            rgb_exponent: [rgb[0], rgb[1], rgb[2], point.falloff_exponent],
            transmission_height: [1.0 - strength, if height.is_finite() { height.clamp(0.05, 256.0) } else { 1.0 }],
            spot_dir_cos: point.spot_dir_cos,
        });
    }
    (hard_start..draws.len(), points_start..points.len())
}

fn create_pipeline(
    gpu: &GpuDevice,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    label: &str,
    compare: wgpu::CompareFunction,
    write_stencil: bool,
    directional: bool,
) -> wgpu::RenderPipeline {
    const STENCIL_ATTRS: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![0 => Float32x2];
    const POINT_ATTRS: [wgpu::VertexAttribute; 4] =
        wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x2, 3 => Float32x4];
    let buffer = if write_stencil {
        wgpu::VertexBufferLayout { array_stride: 8, step_mode: wgpu::VertexStepMode::Vertex, attributes: &STENCIL_ATTRS }
    } else {
        wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<PointInstance>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &POINT_ATTRS }
    };
    let face = wgpu::StencilFaceState {
        compare,
        fail_op: wgpu::StencilOperation::Keep,
        depth_fail_op: wgpu::StencilOperation::Keep,
        pass_op: if write_stencil { wgpu::StencilOperation::Replace } else { wgpu::StencilOperation::Keep },
    };
    let add = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
    let constants = [("shadowed", f64::from(compare == wgpu::CompareFunction::Equal))];
    let targets = [(); 4].map(|()| Some(wgpu::ColorTargetState {
        format: LIGHTMAP_2D_FORMAT,
        blend: (!write_stencil).then_some(wgpu::BlendState { color: add, alpha: add }),
        write_mask: if write_stencil { wgpu::ColorWrites::empty() } else { wgpu::ColorWrites::COLOR },
    }));
    let fragment = match (write_stencil, directional) {
        (true, true) => "fs_stencil_directional",
        (true, false) => "fs_stencil",
        (false, true) => "fs_point_directional",
        (false, false) => "fs_point",
    };
    gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(if write_stencil { "vs_stencil" } else { "vs_point" }),
            buffers: &[Some(buffer)],
            compilation_options: Default::default(),
        },
        primitive: if write_stencil { Default::default() } else { quad_primitive() },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: STENCIL_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState { front: face, back: face, read_mask: 0xff, write_mask: if write_stencil { 0xff } else { 0 } },
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment),
            compilation_options: wgpu::PipelineCompilationOptions { constants: if write_stencil { &[] } else { &constants }, ..Default::default() },
            targets: &targets[..if directional { DIRECTIONAL_STRIDE as usize } else { 1 }],
        }),
        multiview_mask: None,
        cache: None,
    })
}
