//! Freeform polygon 2D light vertex data, pipelines, and world AABB scissor.

use super::{LIGHTMAP_2D_FORMAT, LightMap2DShadow, STENCIL_FORMAT};
use crate::GpuDevice;
use bytemuck::{Pod, Zeroable};
use me_base::{Mat4, Vec4};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct LightMap2DFreeformVertex {
    pub position: [f32; 2],
    pub falloff: f32,
    pub dir_hint: [f32; 2],
}

#[derive(Clone, Copy, Debug)]
pub struct LightMap2DFreeform<'a> {
    pub vertices: &'a [LightMap2DFreeformVertex],
    pub bounds: [[f32; 2]; 2],
    pub linear_rgb: [f32; 3],
    pub falloff_exponent: f32,
    pub height: f32,
    pub shadow_strength: f32,
    pub shadow_softness: f32,
    pub shadow: LightMap2DShadow<'a>,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct FreeformGpuVertex {
    pub(super) position: [f32; 2],
    pub(super) dir_hint: [f32; 2],
    pub(super) rgb_exponent: [f32; 4],
    pub(super) falloff_trans_height: [f32; 3],
}

pub(super) struct FreeformPipelines {
    pub(super) unshadowed: wgpu::RenderPipeline,
    pub(super) lit: wgpu::RenderPipeline,
    pub(super) shadowed: wgpu::RenderPipeline,
}

impl FreeformPipelines {
    pub(super) fn new(gpu: &GpuDevice, shader: &wgpu::ShaderModule, layout: &wgpu::PipelineLayout, directional: bool) -> Self {
        Self {
            unshadowed: create_freeform_pipeline(gpu, shader, layout, wgpu::CompareFunction::Always, false, directional),
            lit: create_freeform_pipeline(gpu, shader, layout, wgpu::CompareFunction::NotEqual, false, directional),
            shadowed: create_freeform_pipeline(gpu, shader, layout, wgpu::CompareFunction::Equal, true, directional),
        }
    }
}

fn create_freeform_pipeline(
    gpu: &GpuDevice,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    compare: wgpu::CompareFunction,
    shadowed: bool,
    directional: bool,
) -> wgpu::RenderPipeline {
    const ATTRS: [wgpu::VertexAttribute; 4] =
        wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Float32x3];
    let face = wgpu::StencilFaceState {
        compare,
        fail_op: wgpu::StencilOperation::Keep,
        depth_fail_op: wgpu::StencilOperation::Keep,
        pass_op: wgpu::StencilOperation::Keep,
    };
    let add = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
    let constants = [("shadowed", f64::from(shadowed))];
    let targets = [(); 4].map(|()| Some(wgpu::ColorTargetState {
        format: LIGHTMAP_2D_FORMAT,
        blend: Some(wgpu::BlendState { color: add, alpha: add }),
        write_mask: wgpu::ColorWrites::COLOR,
    }));
    let target_count = if directional { 4 } else { 1 };
    gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(if directional { "light_2d_freeform_directional" } else { "light_2d_freeform" }),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_freeform"),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<FreeformGpuVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &ATTRS,
            })],
            compilation_options: Default::default(),
        },
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: STENCIL_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState { front: face, back: face, read_mask: 0xff, write_mask: 0 },
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(if directional { "fs_freeform_directional" } else { "fs_freeform" }),
            compilation_options: wgpu::PipelineCompilationOptions { constants: &constants, ..Default::default() },
            targets: &targets[..target_count],
        }),
        multiview_mask: None,
        cache: None,
    })
}

pub(super) fn create_soft_freeform_pipeline(
    gpu: &GpuDevice,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    directional: bool,
) -> wgpu::RenderPipeline {
    const ATTRS: [wgpu::VertexAttribute; 4] =
        wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Float32x3];
    let add = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
    let targets = [(); 4].map(|()| Some(wgpu::ColorTargetState {
        format: LIGHTMAP_2D_FORMAT,
        blend: Some(wgpu::BlendState { color: add, alpha: add }),
        write_mask: wgpu::ColorWrites::COLOR,
    }));
    let target_count = if directional { 4 } else { 1 };
    gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(if directional { "light_2d_freeform_directional_soft" } else { "light_2d_freeform_soft" }),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_freeform"),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<FreeformGpuVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &ATTRS,
            })],
            compilation_options: Default::default(),
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(if directional { "fs_freeform_directional_soft" } else { "fs_freeform_soft" }),
            compilation_options: Default::default(),
            targets: &targets[..target_count],
        }),
        multiview_mask: None,
        cache: None,
    })
}

pub(super) fn bounds_scissor([width, height]: [u32; 2], view_proj: Mat4, [min, max]: [[f32; 2]; 2]) -> Option<[u32; 4]> {
    let corners = [[min[0], min[1]], [min[0], max[1]], [max[0], min[1]], [max[0], max[1]]]
        .map(|[x, y]| view_proj * Vec4::new(x, y, 0.0, 1.0));
    if corners.iter().any(|p| !p.is_finite()) || corners.iter().all(|p| p.w <= 0.0) { return None; }
    if corners.iter().any(|p| p.w <= 0.0) { return Some([0, 0, width, height]); }
    let pixels = corners.map(|p| [(p.x / p.w * 0.5 + 0.5) * width as f32, (0.5 - p.y / p.w * 0.5) * height as f32]);
    let bounds = |axis: usize, extent: u32| {
        let lo = pixels.iter().map(|p| p[axis]).fold(f32::INFINITY, f32::min);
        let hi = pixels.iter().map(|p| p[axis]).fold(f32::NEG_INFINITY, f32::max);
        (lo.floor().clamp(0.0, extent as f32) as u32, hi.ceil().clamp(0.0, extent as f32) as u32)
    };
    let (x0, x1) = bounds(0, width);
    let (y0, y1) = bounds(1, height);
    (x0 < x1 && y0 < y1).then(|| [x0, y0, x1 - x0, y1 - y0])
}
