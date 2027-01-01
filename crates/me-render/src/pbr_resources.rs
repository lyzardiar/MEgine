//! Shared GPU pipelines, uniform/storage buffers, samplers, and 8-layer local shadow depth array
//! for `SceneRenderer`.

mod abi;
mod forward;
mod msaa;
#[cfg(test)]
mod tests;

use abi::{POST_BLOOM_SSAO_WGSL, TONEMAP_AGX_WGSL};
pub(crate) use abi::{
    FrameGlobals, GpuDrawObject, GpuLocalLight, LOCAL_SHADOW_FACES, LOCAL_SHADOW_SIZE_HW,
    LOCAL_SHADOW_SIZE_SW, LocalShadowMatrices, MAX_CSM_CASCADES, MAX_DRAWS, MAX_LIGHTS,
    MAX_LOCAL_SHADOWS, SHADOW_SIZE_SW, ShadowPassUniform, pbr_forward_wgsl, shadow_wgsl,
};
#[cfg(feature = "surface-shader")]
pub(crate) use abi::pbr_forward_with_surface;
pub(crate) use forward::ForwardMode;
use forward::ForwardPipelines;
use msaa::DepthResolve;

use crate::pbr_pipeline::frame_debug_3d::DebugPipeline;
use crate::passes::{create_aux_bind_group_layouts, create_bloom_prefilter_bind_group_layout, create_pbr_bind_group_layout};
use me_base::CookedVertex;
use me_gpu::resources::{SKIN_VERTEX_STRIDE, UV2_VERTEX_STRIDE};
use me_gpu::{wgpu, GpuDevice};

const MESH_ATTRIBUTES: [wgpu::VertexAttribute; 4] = [
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 24, shader_location: 2 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 3 },
];

const MESH_VERTEX_LAYOUT: Option<wgpu::VertexBufferLayout<'static>> = Some(wgpu::VertexBufferLayout {
    array_stride: std::mem::size_of::<CookedVertex>() as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &MESH_ATTRIBUTES,
});

fn mesh_vertex_layouts(skinned: bool) -> &'static [Option<wgpu::VertexBufferLayout<'static>>] {
    const SKIN_ATTRIBUTES: [wgpu::VertexAttribute; 2] = [
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Uint16x4, offset: 0, shader_location: 4 },
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 8, shader_location: 5 },
    ];
    static VERTEX_LAYOUTS: [Option<wgpu::VertexBufferLayout<'static>>; 2] = [
        MESH_VERTEX_LAYOUT,
        Some(wgpu::VertexBufferLayout {
            array_stride: SKIN_VERTEX_STRIDE,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &SKIN_ATTRIBUTES,
        }),
    ];
    &VERTEX_LAYOUTS[..1 + usize::from(skinned)]
}

fn mesh_vertex_layouts_uv2() -> &'static [Option<wgpu::VertexBufferLayout<'static>>] {
    const UV2_ATTRS: [wgpu::VertexAttribute; 1] = [
        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 0, shader_location: 6 },
    ];
    static LAYOUTS: [Option<wgpu::VertexBufferLayout<'static>>; 2] = [
        MESH_VERTEX_LAYOUT,
        Some(wgpu::VertexBufferLayout {
            array_stride: UV2_VERTEX_STRIDE,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &UV2_ATTRS,
        }),
    ];
    &LAYOUTS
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

fn make_fullscreen_pipeline(gpu: &GpuDevice, label: &'static str, layout: &wgpu::PipelineLayout, shader: &wgpu::ShaderModule, entry: &str, format: wgpu::TextureFormat, blend: Option<wgpu::BlendState>) -> DebugPipeline {
    DebugPipeline::new(gpu, label, wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_full"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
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
}

const CAPTURE_RESOLVE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

pub(crate) struct SharedPipelines {
    shadow_pipelines: [[std::sync::OnceLock<DebugPipeline>; 2]; 2],
    shadow_clear_pipeline: std::sync::OnceLock<wgpu::RenderPipeline>,
    point_shadow_pipelines: [[std::sync::OnceLock<DebugPipeline>; 2]; 2],
    shadow_pl: wgpu::PipelineLayout,
    shadow_shader: wgpu::ShaderModule,
    directional_shadow_depth_pipeline: std::sync::OnceLock<DebugPipeline>,
    pub(crate) forward: ForwardPipelines,
    overdraw_pipelines: std::sync::OnceLock<[[DebugPipeline; 2]; 2]>,
    depth_resolve: std::sync::OnceLock<DepthResolve>,
    dof_pipelines: std::sync::OnceLock<crate::passes::DofPipelines>,
    motion_blur_pipelines: std::sync::OnceLock<crate::passes::MotionBlurPipelines>,
    taa_pipelines: std::sync::OnceLock<crate::passes::TaaPipelines>,
    ssr_pipelines: std::sync::OnceLock<crate::passes::SsrPipelines>,
    volumetric_fog_pipelines: std::sync::OnceLock<crate::passes::VolumetricFogPipelines>,
    decal_pipelines: [std::sync::OnceLock<crate::passes::DecalPipelines>; 2],
    water_pipelines: std::sync::OnceLock<crate::passes::WaterPipelines>,
    wboit_pipelines: std::sync::OnceLock<crate::passes::WboitPipelines>,
    terrain_pipelines: std::sync::OnceLock<crate::passes::TerrainPipelines>,
    dynamic_mesh_pipelines: std::sync::OnceLock<crate::dynamic_mesh::DynamicMeshPipelines>,
    pub(crate) ssao_pipeline: DebugPipeline,
    pub(crate) ssao_blur_pipeline: DebugPipeline,
    pub(crate) bloom_prefilter_pipeline: DebugPipeline,
    pub(crate) bloom_down_pipeline: DebugPipeline,
    pub(crate) bloom_up_pipeline: DebugPipeline,
    pub(crate) tonemap_pipeline: DebugPipeline,
    resolve_pipeline: DebugPipeline,
    resolve_capture_pipeline: Option<std::sync::OnceLock<DebugPipeline>>,
    post_pl: wgpu::PipelineLayout,
    post_shader: wgpu::ShaderModule,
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
    pub(crate) objects_buf_id: u64,
    pub(crate) lights_buf: wgpu::Buffer,
    pub(crate) clustered_lights: crate::clustered_lights::ClusteredLightBuffers,
    pub(crate) dir_shadow_vp_bufs: [wgpu::Buffer; MAX_CSM_CASCADES],
    pub(crate) local_shadow_vp_bufs: [[wgpu::Buffer; LOCAL_SHADOW_FACES]; MAX_LOCAL_SHADOWS],
    pub(crate) _local_shadow_tex: wgpu::Texture,
    pub(crate) local_shadow_array_view: wgpu::TextureView,
    pub(crate) local_shadow_layer_views: [wgpu::TextureView; MAX_LOCAL_SHADOWS],
}

fn make_buffer(gpu: &GpuDevice, label: &str, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false })
}

fn make_single_bgl_layout(gpu: &GpuDevice, label: &str, bgl: &wgpu::BindGroupLayout) -> wgpu::PipelineLayout {
    gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label), bind_group_layouts: &[Some(bgl)], immediate_size: 0,
    })
}

fn make_shader(gpu: &GpuDevice, label: &str, wgsl: std::borrow::Cow<'_, str>) -> wgpu::ShaderModule {
    gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label), source: wgpu::ShaderSource::Wgsl(wgsl),
    })
}

macro_rules! lazy_gpu_getter {
    ($fn_name:ident, $field:ident, $ty:ty) => {
        pub(crate) fn $fn_name(&self, gpu: &GpuDevice) -> &$ty {
            self.$field.get_or_init(|| <$ty>::new(gpu))
        }
    };
}

impl SharedPipelines {
    fn get_shadow_variant<'a>(&'a self, gpu: &GpuDevice, slots: &'a [[std::sync::OnceLock<DebugPipeline>; 2]; 2], labels: [[&'static str; 2]; 2], two_sided: bool, skinned: bool, slope_scale: f32) -> &'a DebugPipeline {
        let (side, skin) = (usize::from(two_sided), usize::from(skinned));
        slots[side][skin].get_or_init(|| {
            make_shadow_pipeline(gpu, labels[side][skin], &self.shadow_pl, &self.shadow_shader, (!two_sided).then_some(wgpu::Face::Back), skinned, slope_scale)
        })
    }

    pub(crate) fn shadow_clear_pipeline(&self, gpu: &GpuDevice) -> &wgpu::RenderPipeline {
        self.shadow_clear_pipeline.get_or_init(|| gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("me-render-shadow-clear-pipe"),
            layout: None,
            vertex: wgpu::VertexState { module: &self.shadow_shader, entry_point: Some("vs_shadow_clear"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Always), stencil: Default::default(), bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: None,
            multiview_mask: None,
            cache: None,
        }))
    }

    pub(crate) fn shadow_pipeline(&self, gpu: &GpuDevice, two_sided: bool, skinned: bool) -> &DebugPipeline {
        const LABELS: [[&str; 2]; 2] = [
            ["me-render-shadow-pipe", "me-render-shadow-skinned-pipe"],
            ["me-render-shadow-2s-pipe", "me-render-shadow-skinned-2s-pipe"],
        ];
        self.get_shadow_variant(gpu, &self.shadow_pipelines, LABELS, two_sided, skinned, DIRECTIONAL_SHADOW_SLOPE_SCALE)
    }

    pub(crate) fn point_shadow_pipeline(&self, gpu: &GpuDevice, two_sided: bool, skinned: bool) -> &DebugPipeline {
        const LABELS: [[&str; 2]; 2] = [
            ["me-render-point-shadow-pipe", "me-render-point-shadow-skinned-pipe"],
            ["me-render-point-shadow-2s-pipe", "me-render-point-shadow-skinned-2s-pipe"],
        ];
        self.get_shadow_variant(gpu, &self.point_shadow_pipelines, LABELS, two_sided, skinned, 0.0)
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

    lazy_gpu_getter!(depth_resolve, depth_resolve, DepthResolve);
    lazy_gpu_getter!(dof, dof_pipelines, crate::passes::DofPipelines);
    lazy_gpu_getter!(motion_blur, motion_blur_pipelines, crate::passes::MotionBlurPipelines);
    lazy_gpu_getter!(taa, taa_pipelines, crate::passes::TaaPipelines);
    lazy_gpu_getter!(ssr, ssr_pipelines, crate::passes::SsrPipelines);
    lazy_gpu_getter!(volumetric_fog, volumetric_fog_pipelines, crate::passes::VolumetricFogPipelines);
    lazy_gpu_getter!(water, water_pipelines, crate::passes::WaterPipelines);
    lazy_gpu_getter!(wboit, wboit_pipelines, crate::passes::WboitPipelines);
    lazy_gpu_getter!(terrain, terrain_pipelines, crate::passes::TerrainPipelines);

    pub(crate) fn decals(&self, gpu: &GpuDevice, msaa: bool) -> &crate::passes::DecalPipelines {
        self.decal_pipelines[usize::from(msaa)].get_or_init(|| crate::passes::DecalPipelines::new(gpu, msaa))
    }

    pub(crate) fn terrain_if_init(&self) -> Option<&crate::passes::TerrainPipelines> { self.terrain_pipelines.get() }

    pub(crate) fn dynamic_meshes(&self) -> &crate::dynamic_mesh::DynamicMeshPipelines {
        self.dynamic_mesh_pipelines.get_or_init(crate::dynamic_mesh::DynamicMeshPipelines::new)
    }

    pub(crate) fn dynamic_meshes_if_init(&self) -> Option<&crate::dynamic_mesh::DynamicMeshPipelines> { self.dynamic_mesh_pipelines.get() }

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

    pub(crate) fn resolve_pipeline(&self, gpu: &GpuDevice, output_format: wgpu::TextureFormat) -> &DebugPipeline {
        if output_format == CAPTURE_RESOLVE_FORMAT && let Some(pipeline) = &self.resolve_capture_pipeline {
            return pipeline.get_or_init(|| make_fullscreen_pipeline(gpu, "me-render-resolve-cas-fxaa", &self.post_pl, &self.post_shader, "fs_cas_fxaa", CAPTURE_RESOLVE_FORMAT, None));
        }
        &self.resolve_pipeline
    }

    pub(crate) fn new(
        gpu: &GpuDevice,
        output_format: wgpu::TextureFormat,
        env_sampler: wgpu::Sampler,
    ) -> Self {
        let local_sh_size = if gpu.caps.is_software { LOCAL_SHADOW_SIZE_SW } else { LOCAL_SHADOW_SIZE_HW };
        Self::with_local_shadow_size(gpu, output_format, env_sampler, local_sh_size)
    }

    #[cfg(feature = "surface-shader")]
    pub(crate) fn for_surface_preview(gpu: &GpuDevice, output_format: wgpu::TextureFormat, env_sampler: wgpu::Sampler) -> Self {
        // Forward shading still binds a depth array when the preview disables shadows.
        let mut shared = Self::with_local_shadow_size(gpu, output_format, env_sampler, 1);
        shared.forward.preview = true;
        shared
    }

    fn with_local_shadow_size(gpu: &GpuDevice, output_format: wgpu::TextureFormat, env_sampler: wgpu::Sampler, local_sh_size: u32) -> Self {
        let shadow_shader = make_shader(gpu, "me-render-shadow", shadow_wgsl().into());
        let post_shader = make_shader(gpu, "me-render-post-bloom-ssao", POST_BLOOM_SSAO_WGSL.into());
        let tm_shader = make_shader(gpu, "me-render-agx", TONEMAP_AGX_WGSL.into());

        let uniform_usage = wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST;
        let storage_usage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
        let globals_buf = make_buffer(gpu, "me-render-globals", std::mem::size_of::<FrameGlobals>() as u64, uniform_usage);
        let objects_buf = make_buffer(gpu, "me-render-objects", (MAX_DRAWS * std::mem::size_of::<GpuDrawObject>()) as u64, storage_usage);
        static NEXT_OBJECTS_BUF_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let objects_buf_id = NEXT_OBJECTS_BUF_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let lights_buf = make_buffer(gpu, "me-render-lights", (MAX_LIGHTS * std::mem::size_of::<GpuLocalLight>()) as u64, storage_usage);
        let clustered_lights = crate::clustered_lights::ClusteredLightBuffers::new(gpu);
        let vp_size = std::mem::size_of::<ShadowPassUniform>() as u64;
        let dir_shadow_vp_bufs: [wgpu::Buffer; MAX_CSM_CASCADES] =
            std::array::from_fn(|i| make_buffer(gpu, &format!("me-render-dir-shadow-vp{i}"), vp_size, uniform_usage));
        let local_shadow_vp_bufs = std::array::from_fn(|slot| {
            std::array::from_fn(|face| make_buffer(gpu, &format!("me-render-local-shadow-vp{slot}-{face}"), vp_size, uniform_usage))
        });
        let local_shadow_tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-render-local-shadow-array"),
            size: wgpu::Extent3d { width: local_sh_size, height: local_sh_size, depth_or_array_layers: MAX_LOCAL_SHADOWS as u32 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let local_shadow_array_view = local_shadow_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default()
        });
        let local_shadow_layer_views: [wgpu::TextureView; MAX_LOCAL_SHADOWS] = std::array::from_fn(|layer| {
            local_shadow_tex.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: layer as u32, array_layer_count: Some(1), ..Default::default()
            })
        });

        let depth_compare = gpu.caps.backend == wgpu::Backend::Gl;
        let (shadow_bgl, post_tex_bgl, ssao_bgl, tonemap_bgl) = create_aux_bind_group_layouts(gpu, depth_compare);
        let bloom_prefilter_bgl = create_bloom_prefilter_bind_group_layout(gpu);
        let pbr_bgl = create_pbr_bind_group_layout(gpu);

        let shadow_pl = make_single_bgl_layout(gpu, "me-render-shadow-pl", &shadow_bgl);
        let forward = ForwardPipelines::new(gpu, &pbr_bgl);
        let post_pl = make_single_bgl_layout(gpu, "me-render-post-pl", &post_tex_bgl);
        let bloom_prefilter_pl = make_single_bgl_layout(gpu, "me-render-bloom-pre-pl", &bloom_prefilter_bgl);
        let ssao_pl = make_single_bgl_layout(gpu, "me-render-ssao-pl", &ssao_bgl);
        let tm_pl = make_single_bgl_layout(gpu, "me-render-tm-pl", &tonemap_bgl);

        let hdr_fmt = wgpu::TextureFormat::Rgba16Float;
        let make_fullscreen_pipe = |label, layout, entry, format, blend| make_fullscreen_pipeline(gpu, label, layout, &post_shader, entry, format, blend);
        let additive_blend = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent::OVER,
        };
        let ssao_entry = if depth_compare { "fs_depth_coverage" } else { "fs_ssao" };
        let ssao_pipeline = make_fullscreen_pipe("me-render-ssao-pipe", &ssao_pl, ssao_entry, hdr_fmt, None);
        let ssao_blur_pipeline = make_fullscreen_pipe("me-render-ssao-blur-pipe", &post_pl, "fs_ssao_blur", hdr_fmt, None);
        let bloom_prefilter_pipeline = make_fullscreen_pipe("me-render-bloom-pre", &bloom_prefilter_pl, "fs_bloom_prefilter", hdr_fmt, None);
        let bloom_down_pipeline = make_fullscreen_pipe("me-render-bloom-down", &post_pl, "fs_bloom_down", hdr_fmt, None);
        let bloom_up_pipeline = make_fullscreen_pipe("me-render-bloom-up", &post_pl, "fs_bloom_up", hdr_fmt, Some(additive_blend));
        let resolve_pipeline = make_fullscreen_pipe("me-render-resolve-cas-fxaa", &post_pl, "fs_cas_fxaa", output_format, None);
        let resolve_capture_pipeline = (output_format != CAPTURE_RESOLVE_FORMAT).then(std::sync::OnceLock::new);
        let tonemap_pipeline = make_fullscreen_pipeline(gpu, "me-render-tm-pipe", &tm_pl, &tm_shader, "fs_tonemap", hdr_fmt, None);

        let shadow_sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("me-render-shadow-sampler"), compare: Some(wgpu::CompareFunction::LessEqual),
            mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default()
        });
        let linear_sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("me-render-linear-sampler"),
            mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge, address_mode_v: wgpu::AddressMode::ClampToEdge, ..Default::default()
        });
        let ssao_sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("me-render-ssao-sampler"),
            mag_filter: wgpu::FilterMode::Nearest, min_filter: wgpu::FilterMode::Nearest,
            compare: depth_compare.then_some(wgpu::CompareFunction::LessEqual), ..Default::default()
        });

        Self {
            shadow_pipelines: Default::default(),
            shadow_clear_pipeline: std::sync::OnceLock::new(),
            point_shadow_pipelines: Default::default(), shadow_pl, shadow_shader,
            forward, ssao_pipeline, ssao_blur_pipeline,
            directional_shadow_depth_pipeline: std::sync::OnceLock::new(),
            overdraw_pipelines: std::sync::OnceLock::new(),
            depth_resolve: std::sync::OnceLock::new(),
            dof_pipelines: std::sync::OnceLock::new(),
            motion_blur_pipelines: std::sync::OnceLock::new(),
            taa_pipelines: std::sync::OnceLock::new(),
            ssr_pipelines: std::sync::OnceLock::new(),
            volumetric_fog_pipelines: std::sync::OnceLock::new(),
            decal_pipelines: Default::default(),
            water_pipelines: std::sync::OnceLock::new(),
            wboit_pipelines: std::sync::OnceLock::new(),
            terrain_pipelines: std::sync::OnceLock::new(),
            dynamic_mesh_pipelines: std::sync::OnceLock::new(),
            bloom_prefilter_pipeline, bloom_down_pipeline, bloom_up_pipeline,
            tonemap_pipeline, resolve_pipeline, resolve_capture_pipeline, post_pl, post_shader,
            shadow_bgl, pbr_bgl, post_tex_bgl, bloom_prefilter_bgl, ssao_bgl, tonemap_bgl,
            shadow_sampler, linear_sampler, ssao_sampler, env_sampler,
            globals_buf, objects_buf, objects_buf_id, lights_buf, clustered_lights,
            dir_shadow_vp_bufs, local_shadow_vp_bufs,
            _local_shadow_tex: local_shadow_tex,
            local_shadow_array_view, local_shadow_layer_views,
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod variant_tests;
