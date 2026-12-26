//! Shared GPU pipelines, uniform/storage buffers, samplers, and 8-layer local shadow depth array
//! for `SceneRenderer`.

mod msaa;
pub(crate) use msaa::Msaa4xPipelines;

use crate::pbr_pipeline::frame_debug_3d::DebugPipeline;
use crate::passes::{create_aux_bind_group_layouts, create_bloom_prefilter_bind_group_layout, create_pbr_bind_group_layout};
use bytemuck::{Pod, Zeroable};
use me_asset::CookedVertex;
use me_gpu::resources::SKIN_VERTEX_STRIDE;
use me_gpu::{wgpu, GpuDevice};

pub(crate) const MAX_LIGHTS: usize = 256;
pub(crate) const MAX_DRAWS: usize = 16_384;
pub(crate) const MAX_LOCAL_SHADOWS: usize = 8;
pub(crate) const LOCAL_SHADOW_FACES: usize = 6;
pub(crate) type LocalShadowMatrices = [[Option<me_base::Mat4>; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS];
pub(crate) const MAX_CSM_CASCADES: usize = 4;
pub(crate) const SHADOW_SIZE_SW: u32 = 1024;
pub(crate) const LOCAL_SHADOW_SIZE_HW: u32 = 1024;
pub(crate) const LOCAL_SHADOW_SIZE_SW: u32 = 512;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct ShadowPassUniform {
    pub(crate) light_vp: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct FrameGlobals {
    pub(crate) view_proj: [[f32; 4]; 4],
    pub(crate) inv_view_proj: [[f32; 4]; 4],
    pub(crate) light_vp: [[f32; 4]; 4],
    pub(crate) camera_pos: [f32; 4],
    pub(crate) dir_light_dir: [f32; 4],
    pub(crate) dir_light_color: [f32; 4],
    pub(crate) fog_color: [f32; 4],
    pub(crate) env_post: [f32; 4],
    pub(crate) amb_ibl: [f32; 4],
    pub(crate) params: [u32; 4],
    pub(crate) urp_params: [f32; 4],
    pub(crate) urp_extra: [f32; 4],
    pub(crate) local_shadow_vp: [[[[f32; 4]; 4]; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS],
    pub(crate) clear_srgb: [f32; 4],
    pub(crate) csm_vp: [[[f32; 4]; 4]; 3],
    pub(crate) csm_splits: [f32; 4],
    pub(crate) cam_forward: [f32; 4],
    pub(crate) directional_shadow: [f32; 4], // strength, depth bias, normal bias (m), authored range (m)
}

#[repr(C, align(16))]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct GpuLocalLight {
    pub(crate) pos_range: [f32; 4],
    pub(crate) color_intensity: [f32; 4],
    pub(crate) dir_scale: [f32; 4], // spot direction and cone scale, or point shadow weight in x with zero scale
    pub(crate) offset_shadow: [f32; 4], // angle offset, shadow slot, spot depth bias or point bias scale, point-light projection B coefficient or spot outer cosine
}

const _: () = assert!(std::mem::size_of::<GpuLocalLight>() == 64);

#[repr(C, align(16))]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct GpuDrawObject {
    pub(crate) model: [[f32; 4]; 4],
    pub(crate) base_color: [f32; 4],
    pub(crate) mr_model: [f32; 4],
    pub(crate) emissive: [f32; 4],
    pub(crate) uv_st: [f32; 4],
    pub(crate) flags: [f32; 4],
    pub(crate) tex_extra: [f32; 4],
    pub(crate) skin_info: [u32; 4],
}
const _: () = {
    assert!(std::mem::size_of::<CookedVertex>() == 48);
    assert!(std::mem::size_of::<GpuDrawObject>() == 176);
    assert!(std::mem::offset_of!(GpuDrawObject, skin_info) == 160);
};

const SHADOW_WGSL: &str = concat!(include_str!("shaders/shadow.wgsl"), "\n", include_str!("shaders/skin_palette.wgsl"));
const PBR_FORWARD_COMPARE_WGSL: &str = concat!(
    include_str!("shaders/pbr_forward.wgsl"), "\n", include_str!("shaders/skin_palette.wgsl"), "\n",
    include_str!("shaders/pbr_point_shadow_compare.wgsl"),
);
const PBR_FORWARD_GATHER_WGSL: &str = concat!(
    include_str!("shaders/pbr_forward.wgsl"), "\n", include_str!("shaders/skin_palette.wgsl"), "\n",
    include_str!("shaders/pbr_point_shadow_gather.wgsl"),
);
const POST_BLOOM_SSAO_WGSL: &str = include_str!("shaders/post_bloom_ssao.wgsl");
const TONEMAP_AGX_WGSL: &str = include_str!("shaders/tonemap_agx.wgsl");

fn pbr_forward_wgsl(backend: wgpu::Backend) -> &'static str {
    match backend {
        wgpu::Backend::Vulkan | wgpu::Backend::Metal | wgpu::Backend::Dx12 => PBR_FORWARD_GATHER_WGSL,
        _ => PBR_FORWARD_COMPARE_WGSL,
    }
}

#[cfg(test)]
mod tests {
    use super::{pbr_forward_wgsl, wgpu};
    use wgpu::naga::{Block, Module, ShaderStage, Statement, front::wgsl, valid::{Capabilities, ValidationFlags, Validator}};

    fn can_discard(module: &Module, block: &Block) -> bool {
        block.iter().any(|stmt| match stmt {
            Statement::Kill => true,
            Statement::Block(block) => can_discard(module, block),
            Statement::If { accept, reject, .. } => can_discard(module, accept) || can_discard(module, reject),
            Statement::Switch { cases, .. } => cases.iter().any(|case| can_discard(module, &case.body)),
            Statement::Loop { body, continuing, .. } => can_discard(module, body) || can_discard(module, continuing),
            Statement::Call { function, .. } => can_discard(module, &module.functions[*function].body),
            _ => false,
        })
    }

    #[test]
    fn pbr_fragment_discard_is_unreachable_from_opaque_msaa() {
        for backend in [wgpu::Backend::Vulkan, wgpu::Backend::Gl] {
            let source = pbr_forward_wgsl(backend);
            let module = wgsl::parse_str(source).unwrap_or_else(|err| panic!("{backend:?}: {}", err.emit_to_string(source)));
            Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module)
                .unwrap_or_else(|err| panic!("{backend:?}: {}", err.emit_to_string(source)));
            for (name, expected) in [("fs_opaque_msaa", false), ("fs_main", true), ("fs_main_a2c", true)] {
                let fragment = module.entry_points.iter().find(|entry| entry.stage == ShaderStage::Fragment && entry.name == name)
                    .unwrap_or_else(|| panic!("{backend:?}: missing fragment entry {name}"));
                assert_eq!(can_discard(&module, &fragment.function.body), expected, "{backend:?}: discard reachability from {name}");
            }
        }
    }
}

fn mesh_vertex_layouts(skinned: bool) -> &'static [Option<wgpu::VertexBufferLayout<'static>>] {
    const MESH_ATTRIBUTES: [wgpu::VertexAttribute; 4] = [
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 24, shader_location: 2 },
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 3 },
    ];
    const SKIN_ATTRIBUTES: [wgpu::VertexAttribute; 2] = [
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Uint16x4, offset: 0, shader_location: 4 },
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 8, shader_location: 5 },
    ];
    static VERTEX_LAYOUTS: [Option<wgpu::VertexBufferLayout<'static>>; 2] = [
        Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<CookedVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &MESH_ATTRIBUTES,
        }),
        Some(wgpu::VertexBufferLayout {
            array_stride: SKIN_VERTEX_STRIDE,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &SKIN_ATTRIBUTES,
        }),
    ];
    &VERTEX_LAYOUTS[..1 + usize::from(skinned)]
}

const DIRECTIONAL_SHADOW_SLOPE_SCALE: f32 = 1.25;

fn make_shadow_pipeline(gpu: &GpuDevice, label: &'static str, shadow_pl: &wgpu::PipelineLayout, shadow_shader: &wgpu::ShaderModule, cull_mode: Option<wgpu::Face>, skinned: bool, slope_scale: f32) -> DebugPipeline {
    DebugPipeline::new(gpu, label, shadow_pipeline_descriptor(shadow_pl, shadow_shader, cull_mode, skinned, slope_scale))
}

fn shadow_pipeline_descriptor<'a>(shadow_pl: &'a wgpu::PipelineLayout, shadow_shader: &'a wgpu::ShaderModule, cull_mode: Option<wgpu::Face>, skinned: bool, slope_scale: f32) -> wgpu::RenderPipelineDescriptor<'a> {
    wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(shadow_pl),
        vertex: wgpu::VertexState {
            module: shadow_shader,
            entry_point: Some(if skinned { "vs_shadow_skinned" } else { "vs_shadow" }),
            compilation_options: Default::default(),
            buffers: mesh_vertex_layouts(skinned),
        },
        primitive: wgpu::PrimitiveState { cull_mode, ..Default::default() },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: Default::default(),
            bias: wgpu::DepthBiasState { constant: 1, slope_scale, clamp: 0.0 },
        }),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: shadow_shader,
            entry_point: Some("fs_shadow"),
            compilation_options: Default::default(),
            targets: &[],
        }),
        multiview_mask: None,
        cache: None,
    }
}

pub(crate) struct SharedPipelines {
    pub(crate) shadow_pipeline: [DebugPipeline; 2],
    pub(crate) shadow_double_sided_pipeline: [DebugPipeline; 2],
    shadow_clear_pipeline: std::sync::OnceLock<wgpu::RenderPipeline>,
    point_shadow_pipelines: [[std::sync::OnceLock<DebugPipeline>; 2]; 2],
    shadow_pl: wgpu::PipelineLayout,
    shadow_shader: wgpu::ShaderModule,
    directional_shadow_depth_pipeline: std::sync::OnceLock<DebugPipeline>,
    pub(crate) pbr_pipeline: [DebugPipeline; 2],
    pub(crate) pbr_double_sided_pipeline: [DebugPipeline; 2],
    pub(crate) pbr_transparent_pipeline: [DebugPipeline; 2],
    pub(crate) wire_pipeline: [DebugPipeline; 2],
    overdraw_pipelines: std::sync::OnceLock<[[DebugPipeline; 2]; 2]>,
    msaa4x: std::sync::OnceLock<Msaa4xPipelines>,
    pub(crate) ssao_pipeline: DebugPipeline,
    pub(crate) ssao_blur_pipeline: DebugPipeline,
    pub(crate) bloom_prefilter_pipeline: DebugPipeline,
    pub(crate) bloom_down_pipeline: DebugPipeline,
    pub(crate) bloom_up_pipeline: DebugPipeline,
    pub(crate) tonemap_pipeline: DebugPipeline,
    pub(crate) resolve_pipeline: DebugPipeline,
    pub(crate) resolve_capture_pipeline: Option<DebugPipeline>,
    pub(crate) shadow_bgl: wgpu::BindGroupLayout,
    pub(crate) pbr_bgl: wgpu::BindGroupLayout,
    pub(crate) post_tex_bgl: wgpu::BindGroupLayout,
    pub(crate) bloom_prefilter_bgl: wgpu::BindGroupLayout,
    pub(crate) ssao_bgl: wgpu::BindGroupLayout,
    pub(crate) tonemap_bgl: wgpu::BindGroupLayout,
    pub(crate) shadow_sampler: wgpu::Sampler,
    pub(crate) linear_sampler: wgpu::Sampler,
    pub(crate) ssao_sampler: wgpu::Sampler,
    pub(crate) env_sampler: wgpu::Sampler,
    pub(crate) globals_buf: wgpu::Buffer,
    pub(crate) objects_buf: wgpu::Buffer,
    pub(crate) lights_buf: wgpu::Buffer,
    pub(crate) dir_shadow_vp_bufs: [wgpu::Buffer; MAX_CSM_CASCADES],
    pub(crate) local_shadow_vp_bufs: [[wgpu::Buffer; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS],
    pub(crate) _local_shadow_tex: wgpu::Texture,
    pub(crate) local_shadow_array_view: wgpu::TextureView,
    pub(crate) local_shadow_layer_views: [wgpu::TextureView; MAX_LOCAL_SHADOWS],
}

impl SharedPipelines {
    pub(crate) fn shadow_clear_pipeline(&self, gpu: &GpuDevice) -> &wgpu::RenderPipeline {
        self.shadow_clear_pipeline.get_or_init(|| gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("me-render-shadow-clear-pipe"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &self.shadow_shader,
                entry_point: Some("vs_shadow_clear"),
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
            fragment: None,
            multiview_mask: None,
            cache: None,
        }))
    }

    pub(crate) fn point_shadow_pipeline(&self, gpu: &GpuDevice, two_sided: bool, skinned: bool) -> &DebugPipeline {
        const LABELS: [[&str; 2]; 2] = [
            ["me-render-point-shadow-pipe", "me-render-point-shadow-skinned-pipe"],
            ["me-render-point-shadow-2s-pipe", "me-render-point-shadow-skinned-2s-pipe"],
        ];
        let (side, skin) = (usize::from(two_sided), usize::from(skinned));
        self.point_shadow_pipelines[side][skin].get_or_init(|| {
            make_shadow_pipeline(gpu, LABELS[side][skin], &self.shadow_pl, &self.shadow_shader, (!two_sided).then_some(wgpu::Face::Back), skinned, 0.0)
        })
    }

    pub(crate) fn directional_shadow_depth_pipeline(&self, gpu: &GpuDevice) -> &DebugPipeline {
        self.directional_shadow_depth_pipeline.get_or_init(|| {
            let mut descriptor = shadow_pipeline_descriptor(&self.shadow_pl, &self.shadow_shader, Some(wgpu::Face::Back), false, DIRECTIONAL_SHADOW_SLOPE_SCALE);
            descriptor.fragment = None;
            DebugPipeline::new(gpu, "me-render-shadow-depth-only-pipe", descriptor)
        })
    }

    #[cfg(test)]
    pub(crate) fn directional_shadow_depth_pipeline_initialized(&self) -> bool {
        self.directional_shadow_depth_pipeline.get().is_some()
    }

    pub(crate) fn msaa4x_pipelines(&self, gpu: &GpuDevice) -> &Msaa4xPipelines {
        self.msaa4x.get_or_init(|| Msaa4xPipelines::new(gpu, &self.pbr_bgl, pbr_forward_wgsl(gpu.caps.backend)))
    }

    pub(crate) fn overdraw_pipelines(&self, gpu: &GpuDevice) -> &[[DebugPipeline; 2]; 2] {
        self.overdraw_pipelines.get_or_init(|| {
            let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("me-render-overdraw"),
                source: wgpu::ShaderSource::Wgsl(pbr_forward_wgsl(gpu.caps.backend).into()),
            });
            let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("me-render-overdraw-pl"),
                bind_group_layouts: &[Some(&self.pbr_bgl)],
                immediate_size: 0,
            });
            std::array::from_fn(|double_sided| std::array::from_fn(|skinned| {
                DebugPipeline::new(gpu, "me-render-overdraw-pipe", wgpu::RenderPipelineDescriptor {
                    label: None,
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some(if skinned == 1 { "vs_main_skinned" } else { "vs_main" }),
                        compilation_options: Default::default(),
                        buffers: mesh_vertex_layouts(skinned == 1),
                    },
                    primitive: wgpu::PrimitiveState {
                        cull_mode: (double_sided == 0).then_some(wgpu::Face::Back),
                        ..Default::default()
                    },
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: wgpu::TextureFormat::Depth32Float,
                        depth_write_enabled: Some(false),
                        depth_compare: Some(wgpu::CompareFunction::Always),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some("fs_overdraw"),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: wgpu::TextureFormat::Rgba16Float,
                            blend: Some(wgpu::BlendState {
                                color: wgpu::BlendComponent {
                                    src_factor: wgpu::BlendFactor::One,
                                    dst_factor: wgpu::BlendFactor::One,
                                    operation: wgpu::BlendOperation::Add,
                                },
                                alpha: wgpu::BlendComponent::REPLACE,
                            }),
                            write_mask: wgpu::ColorWrites::RED,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            }))
        })
    }

    pub(crate) fn new(
        gpu: &GpuDevice,
        output_format: wgpu::TextureFormat,
        env_sampler: wgpu::Sampler,
    ) -> Self {
        let shadow_shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-shadow"),
            source: wgpu::ShaderSource::Wgsl(SHADOW_WGSL.into()),
        });
        let pbr_shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-pbr"),
            source: wgpu::ShaderSource::Wgsl(pbr_forward_wgsl(gpu.caps.backend).into()),
        });
        let post_shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-post-bloom-ssao"),
            source: wgpu::ShaderSource::Wgsl(POST_BLOOM_SSAO_WGSL.into()),
        });
        let tm_shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-agx"),
            source: wgpu::ShaderSource::Wgsl(TONEMAP_AGX_WGSL.into()),
        });

        let globals_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-globals"),
            size: std::mem::size_of::<FrameGlobals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let objects_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-objects"),
            size: (MAX_DRAWS * std::mem::size_of::<GpuDrawObject>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let lights_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-lights"),
            size: (MAX_LIGHTS * std::mem::size_of::<GpuLocalLight>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let make_vp_buf = |label: &str| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: std::mem::size_of::<ShadowPassUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let dir_shadow_vp_bufs: [wgpu::Buffer; MAX_CSM_CASCADES] =
            std::array::from_fn(|i| make_vp_buf(&format!("me-render-dir-shadow-vp{i}")));
        let local_shadow_vp_bufs = std::array::from_fn(|slot| {
            std::array::from_fn(|face| make_vp_buf(&format!("me-render-local-shadow-vp{slot}-{face}")))
        });
        let local_sh_size = if gpu.caps.is_software { LOCAL_SHADOW_SIZE_SW } else { LOCAL_SHADOW_SIZE_HW };
        let local_shadow_tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-render-local-shadow-array"),
            size: wgpu::Extent3d {
                width: local_sh_size,
                height: local_sh_size,
                depth_or_array_layers: MAX_LOCAL_SHADOWS as u32,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let local_shadow_array_view = local_shadow_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let make_layer_view = |layer: u32| {
            local_shadow_tex.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: layer,
                array_layer_count: Some(1),
                ..Default::default()
            })
        };
        let local_shadow_layer_views: [wgpu::TextureView; MAX_LOCAL_SHADOWS] =
            std::array::from_fn(|i| make_layer_view(i as u32));

        let depth_compare = gpu.caps.backend == wgpu::Backend::Gl;
        let (shadow_bgl, post_tex_bgl, ssao_bgl, tonemap_bgl) = create_aux_bind_group_layouts(gpu, depth_compare);
        let bloom_prefilter_bgl = create_bloom_prefilter_bind_group_layout(gpu);
        let pbr_bgl = create_pbr_bind_group_layout(gpu);

        let shadow_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-shadow-pl"),
            bind_group_layouts: &[Some(&shadow_bgl)],
            immediate_size: 0,
        });
        let make_shadow_pipe = |label, cull_mode, skinned| make_shadow_pipeline(gpu, label, &shadow_pl, &shadow_shader, cull_mode, skinned, DIRECTIONAL_SHADOW_SLOPE_SCALE);
        let shadow_pipeline = [
            make_shadow_pipe("me-render-shadow-pipe", Some(wgpu::Face::Back), false),
            make_shadow_pipe("me-render-shadow-skinned-pipe", Some(wgpu::Face::Back), true),
        ];
        let shadow_double_sided_pipeline = [
            make_shadow_pipe("me-render-shadow-2s-pipe", None, false),
            make_shadow_pipe("me-render-shadow-skinned-2s-pipe", None, true),
        ];

        let pbr_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-pbr-pl"),
            bind_group_layouts: &[Some(&pbr_bgl)],
            immediate_size: 0,
        });
        let make_pbr_pipe = |label: &'static str, cull_mode: Option<wgpu::Face>, blend: Option<wgpu::BlendState>, depth_write: bool, skinned: bool| {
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
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &pbr_shader,
                    entry_point: Some("fs_main"),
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
            make_pbr_pipe("me-render-pbr-pipe", Some(wgpu::Face::Back), None, true, false),
            make_pbr_pipe("me-render-pbr-skinned-pipe", Some(wgpu::Face::Back), None, true, true),
        ];
        let pbr_double_sided_pipeline = [
            make_pbr_pipe("me-render-pbr-2s-pipe", None, None, true, false),
            make_pbr_pipe("me-render-pbr-skinned-2s-pipe", None, None, true, true),
        ];
        let blend = Some(wgpu::BlendState::ALPHA_BLENDING);
        let pbr_transparent_pipeline = [
            make_pbr_pipe("me-render-pbr-trans-pipe", None, blend, false, false),
            make_pbr_pipe("me-render-pbr-skinned-trans-pipe", None, blend, false, true),
        ];

        let make_wire_pipe = |label, skinned| DebugPipeline::new(gpu, label, wgpu::RenderPipelineDescriptor {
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
            multisample: Default::default(),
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
        });
        let wire_pipeline = [make_wire_pipe("me-render-wire-pipe", false), make_wire_pipe("me-render-wire-skinned-pipe", true)];

        let post_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-post-pl"),
            bind_group_layouts: &[Some(&post_tex_bgl)],
            immediate_size: 0,
        });
        let bloom_prefilter_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-bloom-pre-pl"),
            bind_group_layouts: &[Some(&bloom_prefilter_bgl)],
            immediate_size: 0,
        });
        let ssao_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-ssao-pl"),
            bind_group_layouts: &[Some(&ssao_bgl)],
            immediate_size: 0,
        });
        let make_fullscreen_pipe = |label: &'static str, layout: &wgpu::PipelineLayout, entry: &str, format: wgpu::TextureFormat, blend: Option<wgpu::BlendState>| {
            DebugPipeline::new(gpu, label, wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &post_shader,
                    entry_point: Some("vs_full"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &post_shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let additive_blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::OVER,
        };
        let ssao_entry = if depth_compare { "fs_depth_coverage" } else { "fs_ssao" };
        let ssao_pipeline = make_fullscreen_pipe("me-render-ssao-pipe", &ssao_pl, ssao_entry, wgpu::TextureFormat::Rgba16Float, None);
        let ssao_blur_pipeline = make_fullscreen_pipe("me-render-ssao-blur-pipe", &post_pl, "fs_ssao_blur", wgpu::TextureFormat::Rgba16Float, None);
        let bloom_prefilter_pipeline = make_fullscreen_pipe("me-render-bloom-pre", &bloom_prefilter_pl, "fs_bloom_prefilter", wgpu::TextureFormat::Rgba16Float, None);
        let bloom_down_pipeline = make_fullscreen_pipe("me-render-bloom-down", &post_pl, "fs_bloom_down", wgpu::TextureFormat::Rgba16Float, None);
        let bloom_up_pipeline = make_fullscreen_pipe("me-render-bloom-up", &post_pl, "fs_bloom_up", wgpu::TextureFormat::Rgba16Float, Some(additive_blend));
        let resolve_pipeline = make_fullscreen_pipe("me-render-resolve-cas-fxaa", &post_pl, "fs_cas_fxaa", output_format, None);
        let capture_format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let resolve_capture_pipeline = (output_format != capture_format)
            .then(|| make_fullscreen_pipe("me-render-resolve-cas-fxaa", &post_pl, "fs_cas_fxaa", capture_format, None));

        let tm_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-tm-pl"),
            bind_group_layouts: &[Some(&tonemap_bgl)],
            immediate_size: 0,
        });
        let tonemap_pipeline = DebugPipeline::new(gpu, "me-render-tm-pipe", wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&tm_pl),
            vertex: wgpu::VertexState {
                module: &tm_shader,
                entry_point: Some("vs_full"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &tm_shader,
                entry_point: Some("fs_tonemap"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let shadow_sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("me-render-shadow-sampler"),
            compare: Some(wgpu::CompareFunction::LessEqual),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let linear_sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("me-render-linear-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let ssao_sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("me-render-ssao-sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            compare: depth_compare.then_some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });

        Self {
            shadow_pipeline, shadow_double_sided_pipeline,
            shadow_clear_pipeline: std::sync::OnceLock::new(),
            point_shadow_pipelines: Default::default(), shadow_pl, shadow_shader,
            pbr_pipeline, pbr_double_sided_pipeline, pbr_transparent_pipeline,
            wire_pipeline, ssao_pipeline, ssao_blur_pipeline,
            directional_shadow_depth_pipeline: std::sync::OnceLock::new(),
            overdraw_pipelines: std::sync::OnceLock::new(),
            msaa4x: std::sync::OnceLock::new(),
            bloom_prefilter_pipeline, bloom_down_pipeline, bloom_up_pipeline,
            tonemap_pipeline, resolve_pipeline, resolve_capture_pipeline, shadow_bgl, pbr_bgl, post_tex_bgl, bloom_prefilter_bgl, ssao_bgl, tonemap_bgl,
            shadow_sampler, linear_sampler, ssao_sampler, env_sampler,
            globals_buf, objects_buf, lights_buf,
            dir_shadow_vp_bufs, local_shadow_vp_bufs,
            _local_shadow_tex: local_shadow_tex,
            local_shadow_array_view, local_shadow_layer_views,
        }
    }
}
