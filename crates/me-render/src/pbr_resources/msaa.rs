//! Lazily created 4x MSAA forward PBR pipelines (with exact `@builtin(sample_mask)` coverage for
//! alpha-cutout foliage) and single-sample depth-resolve pipeline.

use crate::pbr_pipeline::frame_debug_3d::DebugPipeline;
use super::mesh_vertex_layouts;
use me_gpu::{wgpu, GpuDevice};

const DEPTH_RESOLVE_WGSL: &str = include_str!("../shaders/depth_resolve.wgsl");

pub(crate) struct Msaa4xPipelines {
    pub(crate) pbr_pipeline: [DebugPipeline; 2],
    pub(crate) pbr_double_sided_pipeline: [DebugPipeline; 2],
    pub(crate) pbr_cutout_a2c_pipeline: [[DebugPipeline; 2]; 2],
    pub(crate) pbr_transparent_pipeline: [DebugPipeline; 2],
    pub(crate) wire_pipeline: [DebugPipeline; 2],
    pub(crate) depth_resolve_bgl: wgpu::BindGroupLayout,
    pub(crate) depth_resolve_pipeline: DebugPipeline,
}

impl Msaa4xPipelines {
    pub(crate) fn new(
        gpu: &GpuDevice,
        pbr_bgl: &wgpu::BindGroupLayout,
        pbr_shader_src: &str,
    ) -> Self {
        let pbr_shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-pbr-msaa4x"),
            source: wgpu::ShaderSource::Wgsl(pbr_shader_src.into()),
        });
        let pbr_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-pbr-msaa4x-pl"),
            bind_group_layouts: &[Some(pbr_bgl)],
            immediate_size: 0,
        });
        let make_pbr = |label: &'static str,
                        cull_mode: Option<wgpu::Face>,
                        blend: Option<wgpu::BlendState>,
                        depth_write: bool,
                        a2c: bool,
                        skinned: bool| {
            DebugPipeline::new(gpu, label, wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(&pbr_pl),
                vertex: wgpu::VertexState {
                    module: &pbr_shader,
                    entry_point: Some(if skinned { "vs_main_skinned" } else { "vs_main" }),
                    compilation_options: Default::default(),
                    buffers: mesh_vertex_layouts(skinned),
                },
                primitive: wgpu::PrimitiveState { cull_mode, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(depth_write),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: 4,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                fragment: Some(wgpu::FragmentState {
                    module: &pbr_shader,
                    entry_point: Some(if a2c { "fs_main_a2c" } else if depth_write { "fs_opaque_msaa" } else { "fs_main" }),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba16Float,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };

        let pbr_pipeline = [
            make_pbr("me-render-pbr-pipe", Some(wgpu::Face::Back), None, true, false, false),
            make_pbr("me-render-pbr-skinned-pipe", Some(wgpu::Face::Back), None, true, false, true),
        ];
        let pbr_double_sided_pipeline = [
            make_pbr("me-render-pbr-2s-pipe", None, None, true, false, false),
            make_pbr("me-render-pbr-skinned-2s-pipe", None, None, true, false, true),
        ];
        // Cutout 4x MSAA uses `fs_main_a2c` (`@builtin(sample_mask)`) so covered subsamples always
        // write exact 1.0 alpha (zero sky-bleed halos on overlapping leaf cards).
        // Outer index: 0 = single-sided (`Some(Back)`), 1 = double-sided (`None`).
        // Inner index: 0 = static, 1 = skinned.
        let pbr_cutout_a2c_pipeline = [
            [
                make_pbr("me-render-pbr-a2c-pipe", Some(wgpu::Face::Back), None, true, true, false),
                make_pbr("me-render-pbr-skinned-a2c-pipe", Some(wgpu::Face::Back), None, true, true, true),
            ],
            [
                make_pbr("me-render-pbr-2s-a2c-pipe", None, None, true, true, false),
                make_pbr("me-render-pbr-skinned-2s-a2c-pipe", None, None, true, true, true),
            ],
        ];
        let pbr_transparent_pipeline = [
            make_pbr("me-render-pbr-trans-pipe", None, Some(wgpu::BlendState::ALPHA_BLENDING), false, false, false),
            make_pbr("me-render-pbr-skinned-trans-pipe", None, Some(wgpu::BlendState::ALPHA_BLENDING), false, false, true),
        ];

        let make_wire = |label, skinned| {
            DebugPipeline::new(gpu, label, wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(&pbr_pl),
                vertex: wgpu::VertexState {
                    module: &pbr_shader,
                    entry_point: Some(if skinned { "vs_wire_skinned" } else { "vs_wire" }),
                    compilation_options: Default::default(),
                    buffers: mesh_vertex_layouts(skinned),
                },
                primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::LineList, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: 4, mask: !0, alpha_to_coverage_enabled: false },
                fragment: Some(wgpu::FragmentState {
                    module: &pbr_shader,
                    entry_point: Some("fs_wire"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba16Float,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let wire_pipeline = [
            make_wire("me-render-wire-pipe", false),
            make_wire("me-render-wire-skinned-pipe", true),
        ];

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
            cache: None,
        });

        Self {
            pbr_pipeline,
            pbr_double_sided_pipeline,
            pbr_cutout_a2c_pipeline,
            pbr_transparent_pipeline,
            wire_pipeline,
            depth_resolve_bgl,
            depth_resolve_pipeline,
        }
    }
}
