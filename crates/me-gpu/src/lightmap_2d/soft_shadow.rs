//! Lazy R8Unorm geometric soft-shadow mask target and min-blend penumbra pipeline.

use super::LIGHTMAP_2D_FORMAT;
use crate::GpuDevice;
use bytemuck::{Pod, Zeroable};
use std::ops::Range;

pub(super) const SOFT_MASK_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;

/// Geometric umbra/penumbra vertex for disk-light soft shadows.
///
/// `uv` encodes angular penumbra coordinates: `(0, 0)` at origin, `(1, 0)` outer lit edge,
/// `(1, 1)` inner umbra edge, so the fragment shader evaluates
/// `transmission = 1.0 - smoothstep(0.0, 1.0, clamp(uv.y / max(uv.x, 1e-5), 0.0, 1.0))`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct LightMap2DSoftVertex {
    pub position: [f32; 2],
    pub uv: [f32; 2],
}

pub(super) struct SoftShadowResources {
    pub(super) mask_layout: wgpu::BindGroupLayout,
    pub(super) mask_pipeline: wgpu::RenderPipeline,
    pub(super) soft_pipeline_layout: wgpu::PipelineLayout,
    target: Option<(wgpu::Extent3d, wgpu::TextureView, wgpu::BindGroup)>,
}

impl SoftShadowResources {
    pub(super) fn new(gpu: &GpuDevice, shader: &wgpu::ShaderModule, uniform_layout: &wgpu::BindGroupLayout) -> Self {
        let mask_layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lightmap_2d_soft_mask_layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let mask_pipeline_layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("lightmap_2d_soft_mask_pipeline_layout"),
            bind_group_layouts: &[Some(uniform_layout)],
            immediate_size: 0,
        });
        let soft_pipeline_layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("lightmap_2d_soft_light_pipeline_layout"),
            bind_group_layouts: &[Some(uniform_layout), Some(&mask_layout)],
            immediate_size: 0,
        });
        const ATTRS: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2];
        let min_blend = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Min,
        };
        let mask_pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("light_2d_soft_shadow_mask"),
            layout: Some(&mask_pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_soft_mask"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<LightMap2DSoftVertex>() as u64,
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
                entry_point: Some("fs_soft_mask"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: SOFT_MASK_FORMAT,
                    blend: Some(wgpu::BlendState { color: min_blend, alpha: min_blend }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self { mask_layout, mask_pipeline, soft_pipeline_layout, target: None }
    }

    pub(super) fn ensure_target(&mut self, gpu: &GpuDevice, width: u32, height: u32) {
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        if self.target.as_ref().is_none_or(|(prev, ..)| *prev != size) {
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("lightmap_2d_soft_mask"),
                size, mip_level_count: 1, sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: SOFT_MASK_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("lightmap_2d_soft_mask_bg"),
                layout: &self.mask_layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) }],
            });
            self.target = Some((size, view, bg));
        }
    }

    pub(super) fn target_views(&self) -> (&wgpu::TextureView, &wgpu::BindGroup) {
        let (_, view, bg) = self.target.as_ref().unwrap();
        (view, bg)
    }

    pub(super) fn encode_mask_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        mask_view: &wgpu::TextureView,
        uniform_bg: &wgpu::BindGroup,
        soft_buf: &wgpu::Buffer,
        vertex_range: Range<u32>,
        scissor: [u32; 4],
        debug_marker: Option<&str>,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("light_2d_soft_shadow_mask"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: mask_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::WHITE), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.mask_pipeline);
        pass.set_bind_group(0, uniform_bg, &[]);
        let [x, y, w, h] = scissor;
        pass.set_scissor_rect(x, y, w, h);
        pass.set_vertex_buffer(0, soft_buf.slice(..));
        if let Some(marker) = debug_marker { pass.insert_debug_marker(marker); }
        pass.draw(vertex_range, 0..1);
    }
}

pub(super) fn create_soft_point_pipeline(
    gpu: &GpuDevice,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    directional: bool,
) -> wgpu::RenderPipeline {
    const POINT_ATTRS: [wgpu::VertexAttribute; 4] =
        wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x2, 3 => Float32x4];
    let add = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
    let targets = [(); 4].map(|()| Some(wgpu::ColorTargetState {
        format: LIGHTMAP_2D_FORMAT,
        blend: Some(wgpu::BlendState { color: add, alpha: add }),
        write_mask: wgpu::ColorWrites::COLOR,
    }));
    let target_count = if directional { 4 } else { 1 };
    gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(if directional { "light_2d_point_directional_soft" } else { "light_2d_point_soft" }),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_point"),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<super::pipelines::PointInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &POINT_ATTRS,
            })],
            compilation_options: Default::default(),
        },
        primitive: crate::quad_batch::quad_primitive(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(if directional { "fs_point_directional_soft" } else { "fs_point_soft" }),
            compilation_options: Default::default(),
            targets: &targets[..target_count],
        }),
        multiview_mask: None,
        cache: None,
    })
}
