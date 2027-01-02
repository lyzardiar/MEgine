//! Resolve multisample depth for SSAO, overlays and frame capture.

use crate::pbr_pipeline::frame_debug_3d::DebugPipeline;
use me_gpu::{wgpu, GpuDevice};

const DEPTH_RESOLVE_WGSL: &str = include_str!("../shaders/depth_resolve.wgsl");

pub(crate) struct DepthResolve {
    pub(crate) depth_resolve_bgl: wgpu::BindGroupLayout,
    pub(crate) depth_resolve_pipeline: DebugPipeline,
}

impl DepthResolve {
    pub(super) fn new(gpu: &GpuDevice, cache: Option<&wgpu::PipelineCache>) -> Self {
        let depth_resolve_bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-depth-resolve-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: true,
                },
                count: None,
            }],
        });
        let depth_resolve_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-depth-resolve-pl"),
            bind_group_layouts: &[Some(&depth_resolve_bgl)],
            immediate_size: 0,
        });
        let depth_resolve_shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-depth-resolve"),
            source: wgpu::ShaderSource::Wgsl(DEPTH_RESOLVE_WGSL.into()),
        });
        let depth_resolve_pipeline = DebugPipeline::new(gpu, "me-render-depth-resolve-pipe", wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&depth_resolve_pl),
            vertex: wgpu::VertexState {
                module: &depth_resolve_shader,
                entry_point: Some("vs_full"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &depth_resolve_shader,
                entry_point: Some("fs_resolve"),
                compilation_options: Default::default(),
                targets: &[],
            }),
            multiview_mask: None,
            cache,
        });

        Self { depth_resolve_bgl, depth_resolve_pipeline }
    }
}
