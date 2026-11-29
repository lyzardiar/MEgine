//! Forward+ PBR (Opaque + Alpha-Cutout + Transparent Glass) + 2048 Soft PCF Shadow +
//! Half-Res Depth SSAO + 5-Mip Dual-Kawase Bloom + AgX ToneMap executed strictly via `me_gpu::RenderGraph`.

use crate::extract::ExtractedScene;
use crate::passes::{
    create_aux_bind_group_layouts, create_pbr_bind_group_layout, BloomPyramidPassNode, DrawPacket,
    ForwardPbrPassNode, SceneTextureViews, ShadowPassNode, SsaoBlurPassNode, SsaoPassNode,
    ToneMapPassNode,
};
use crate::primitives::{
    create_capsule_mesh, create_cube_mesh, create_cylinder_mesh, create_plane_mesh,
    create_quad_mesh, create_sphere_mesh, extract_wireframe_indices, MeshMetadata,
};
use crate::textures::MaterialTextureBank;
use bytemuck::{Pod, Zeroable};
use me_asset::{CookedMesh, CookedVertex};
use me_base::Vec3;
use me_gpu::{
    wgpu, GpuDevice, GpuError, MegaBuffer, MeshAllocation, OffscreenCaptureTarget, PassAccess,
    RenderGraph, ResourceDesc, TransientTexturePool,
};
use std::collections::HashMap;
use std::sync::Arc;

const MAX_LIGHTS: usize = 256;
const MAX_DRAWS: usize = 16_384;
const SHADOW_SIZE_HW: u32 = 2048;
const SHADOW_SIZE_SW: u32 = 1024;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FrameGlobals {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    light_vp: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    dir_light_dir: [f32; 4],
    dir_light_color: [f32; 4],
    fog_color: [f32; 4],
    env_post: [f32; 4],
    amb_ibl: [f32; 4],
    params: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuPointLight {
    pos_range: [f32; 4],
    color_intensity: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuDrawObject {
    model: [[f32; 4]; 4],
    base_color: [f32; 4],
    mr_model: [f32; 4],
    emissive: [f32; 4],
    uv_st: [f32; 4],
    flags: [f32; 4],
    tex_extra: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct CaptureStats {
    pub width: u32,
    pub height: u32,
    pub mean_luma: f32,
    pub clipped_white_ratio: f32,
    pub dark_pixel_ratio: f32,
    pub draw_count: usize,
}

const SHADOW_WGSL: &str = include_str!("shaders/shadow.wgsl");
const PBR_FORWARD_WGSL: &str = include_str!("shaders/pbr_forward.wgsl");
const POST_BLOOM_SSAO_WGSL: &str = include_str!("shaders/post_bloom_ssao.wgsl");
const TONEMAP_AGX_WGSL: &str = include_str!("shaders/tonemap_agx.wgsl");

pub(crate) struct SharedPipelines {
    pub(crate) shadow_pipeline: wgpu::RenderPipeline,
    pub(crate) shadow_double_sided_pipeline: wgpu::RenderPipeline,
    pub(crate) pbr_pipeline: wgpu::RenderPipeline,
    pub(crate) pbr_double_sided_pipeline: wgpu::RenderPipeline,
    pub(crate) pbr_transparent_pipeline: wgpu::RenderPipeline,
    pub(crate) wire_pipeline: wgpu::RenderPipeline,
    pub(crate) ssao_pipeline: wgpu::RenderPipeline,
    pub(crate) ssao_blur_pipeline: wgpu::RenderPipeline,
    pub(crate) bloom_prefilter_pipeline: wgpu::RenderPipeline,
    pub(crate) bloom_down_pipeline: wgpu::RenderPipeline,
    pub(crate) bloom_up_pipeline: wgpu::RenderPipeline,
    pub(crate) tonemap_pipeline: wgpu::RenderPipeline,
    pub(crate) shadow_bgl: wgpu::BindGroupLayout,
    pub(crate) pbr_bgl: wgpu::BindGroupLayout,
    pub(crate) post_tex_bgl: wgpu::BindGroupLayout,
    pub(crate) ssao_bgl: wgpu::BindGroupLayout,
    pub(crate) tonemap_bgl: wgpu::BindGroupLayout,
    pub(crate) shadow_sampler: wgpu::Sampler,
    pub(crate) linear_sampler: wgpu::Sampler,
    pub(crate) point_sampler: wgpu::Sampler,
    pub(crate) mat_sampler: wgpu::Sampler,
    pub(crate) env_sampler: wgpu::Sampler,
    pub(crate) globals_buf: wgpu::Buffer,
    pub(crate) objects_buf: wgpu::Buffer,
    pub(crate) lights_buf: wgpu::Buffer,
}

struct BloomMipPyramid {
    base_size: (u32, u32),
    _textures: Vec<wgpu::Texture>,
    views: Vec<wgpu::TextureView>,
}

/// Complete scene renderer executing Shadow -> HDR Forward+ PBR (Opaque + Glass) -> Depth SSAO
/// -> 5-Mip Dual-Kawase Bloom -> AgX ToneMap via `RenderGraph`.
pub struct SceneRenderer {
    gpu: Arc<GpuDevice>,
    pipelines: Arc<SharedPipelines>,
    textures: MaterialTextureBank,
    mega_buffer: Arc<MegaBuffer>,
    builtin_mesh_count: usize,
    builtin_mega_cursors: (u64, u64),
    meshes: Vec<MeshAllocation>,
    wire_meshes: Vec<MeshAllocation>,
    mesh_meta: Vec<MeshMetadata>,
    pool: TransientTexturePool,
    bloom_pyramid: Option<BloomMipPyramid>,
}

impl SceneRenderer {
    pub fn new(gpu: Arc<GpuDevice>, output_format: wgpu::TextureFormat) -> Self {
        let shadow_shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-shadow"),
            source: wgpu::ShaderSource::Wgsl(SHADOW_WGSL.into()),
        });
        let pbr_shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-pbr"),
            source: wgpu::ShaderSource::Wgsl(PBR_FORWARD_WGSL.into()),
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
            size: (MAX_LIGHTS * std::mem::size_of::<GpuPointLight>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let (shadow_bgl, post_tex_bgl, ssao_bgl, tonemap_bgl) = create_aux_bind_group_layouts(&gpu);
        let pbr_bgl = create_pbr_bind_group_layout(&gpu);

        let vertex_attrs = [
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 24, shader_location: 2 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 3 },
        ];
        let vbuf_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<CookedVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &vertex_attrs,
        };

        let shadow_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-shadow-pl"),
            bind_group_layouts: &[Some(&shadow_bgl)],
            immediate_size: 0,
        });
        let make_shadow_pipe = |label: &str, cull_mode: Option<wgpu::Face>| {
            gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&shadow_pl),
                vertex: wgpu::VertexState {
                    module: &shadow_shader,
                    entry_point: Some("vs_shadow"),
                    compilation_options: Default::default(),
                    buffers: &[Some(vbuf_layout.clone())],
                },
                primitive: wgpu::PrimitiveState { cull_mode, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: wgpu::DepthBiasState { constant: 2, slope_scale: 1.8, clamp: 0.0 },
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shadow_shader,
                    entry_point: Some("fs_shadow"),
                    compilation_options: Default::default(),
                    targets: &[],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let shadow_pipeline = make_shadow_pipe("me-render-shadow-pipe", Some(wgpu::Face::Front));
        let shadow_double_sided_pipeline = make_shadow_pipe("me-render-shadow-2s-pipe", None);

        let pbr_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-pbr-pl"),
            bind_group_layouts: &[Some(&pbr_bgl)],
            immediate_size: 0,
        });
        let make_pbr_pipe = |label: &str, cull_mode: Option<wgpu::Face>, blend: Option<wgpu::BlendState>, depth_write: bool| {
            gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pbr_pl),
                vertex: wgpu::VertexState {
                    module: &pbr_shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[Some(vbuf_layout.clone())],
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
        let pbr_pipeline = make_pbr_pipe("me-render-pbr-pipe", Some(wgpu::Face::Back), None, true);
        let pbr_double_sided_pipeline = make_pbr_pipe("me-render-pbr-2s-pipe", None, None, true);
        let pbr_transparent_pipeline = make_pbr_pipe(
            "me-render-pbr-trans-pipe",
            None,
            Some(wgpu::BlendState::ALPHA_BLENDING),
            false,
        );

        let wire_pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("me-render-wire-pipe"),
            layout: Some(&pbr_pl),
            vertex: wgpu::VertexState {
                module: &pbr_shader,
                entry_point: Some("vs_wire"),
                compilation_options: Default::default(),
                buffers: &[Some(vbuf_layout)],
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

        let post_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-post-pl"),
            bind_group_layouts: &[Some(&post_tex_bgl)],
            immediate_size: 0,
        });
        let ssao_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-ssao-pl"),
            bind_group_layouts: &[Some(&ssao_bgl)],
            immediate_size: 0,
        });
        let make_fullscreen_pipe = |label: &str, layout: &wgpu::PipelineLayout, entry: &str, format: wgpu::TextureFormat, blend: Option<wgpu::BlendState>| {
            gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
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
        let ssao_pipeline = make_fullscreen_pipe("me-render-ssao-pipe", &ssao_pl, "fs_ssao", wgpu::TextureFormat::Rgba8Unorm, None);
        let ssao_blur_pipeline = make_fullscreen_pipe("me-render-ssao-blur-pipe", &post_pl, "fs_ssao_blur", wgpu::TextureFormat::Rgba8Unorm, None);
        let bloom_prefilter_pipeline = make_fullscreen_pipe("me-render-bloom-pre", &post_pl, "fs_bloom_prefilter", wgpu::TextureFormat::Rgba16Float, None);
        let bloom_down_pipeline = make_fullscreen_pipe("me-render-bloom-down", &post_pl, "fs_bloom_down", wgpu::TextureFormat::Rgba16Float, None);
        let bloom_up_pipeline = make_fullscreen_pipe("me-render-bloom-up", &post_pl, "fs_bloom_up", wgpu::TextureFormat::Rgba16Float, Some(additive_blend));

        let tm_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-tm-pl"),
            bind_group_layouts: &[Some(&tonemap_bgl)],
            immediate_size: 0,
        });
        let tonemap_pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("me-render-tm-pipe"),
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
                    format: output_format,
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
        let point_sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("me-render-point-sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let (vb_cap, ib_cap) = if gpu.caps.is_software {
            (32 * 1024 * 1024, 16 * 1024 * 1024)
        } else {
            (256 * 1024 * 1024, 128 * 1024 * 1024)
        };
        let mut mega = MegaBuffer::new(&gpu, vb_cap, ib_cap);
        let mut meshes = Vec::new();
        let mut wire_meshes = Vec::new();
        let mut mesh_meta = Vec::new();
        for (name, builtin) in [
            ("Cube", create_cube_mesh(0.5)),
            ("Sphere", create_sphere_mesh(0.5, 24, 32)),
            ("Plane", create_plane_mesh(10.0)),
            ("Capsule", create_capsule_mesh(0.5, 1.0, 12, 24)),
            ("Cylinder", create_cylinder_mesh(0.5, 2.0, 24)),
            ("Quad", create_quad_mesh(0.5)),
        ] {
            let id = meshes.len() as u32;
            let alloc = mega
                .allocate_mesh(&gpu, bytemuck::cast_slice(&builtin.vertices), std::mem::size_of::<CookedVertex>(), &builtin.indices)
                .expect("builtin mesh fits");
            let wire_idx = extract_wireframe_indices(&builtin.indices);
            let wire_alloc = mega
                .allocate_mesh(&gpu, &[], std::mem::size_of::<CookedVertex>(), &wire_idx)
                .expect("builtin wire fits");
            meshes.push(alloc);
            wire_meshes.push(wire_alloc);
            mesh_meta.push(MeshMetadata::from_cooked(id, name, None, true, &builtin));
        }
        let builtin_mesh_count = meshes.len();
        let builtin_mega_cursors = mega.cursors();

        let textures = MaterialTextureBank::new(&gpu);
        let mat_sampler = textures.sampler.clone();
        let env_sampler = textures.env_sampler.clone();

        Self {
            gpu,
            pipelines: Arc::new(SharedPipelines {
                shadow_pipeline, shadow_double_sided_pipeline,
                pbr_pipeline, pbr_double_sided_pipeline, pbr_transparent_pipeline,
                wire_pipeline, ssao_pipeline, ssao_blur_pipeline,
                bloom_prefilter_pipeline, bloom_down_pipeline, bloom_up_pipeline,
                tonemap_pipeline, shadow_bgl, pbr_bgl, post_tex_bgl, ssao_bgl, tonemap_bgl,
                shadow_sampler, linear_sampler, point_sampler, mat_sampler, env_sampler,
                globals_buf, objects_buf, lights_buf,
            }),
            textures,
            mega_buffer: Arc::new(mega),
            builtin_mesh_count,
            builtin_mega_cursors,
            meshes,
            wire_meshes,
            mesh_meta,
            pool: TransientTexturePool::new(),
            bloom_pyramid: None,
        }
    }

    pub fn clear_custom_assets(&mut self) {
        if let Some(mega) = Arc::get_mut(&mut self.mega_buffer) {
            mega.reset_cursors(self.builtin_mega_cursors.0, self.builtin_mega_cursors.1);
        }
        self.meshes.truncate(self.builtin_mesh_count);
        self.wire_meshes.truncate(self.builtin_mesh_count);
        self.mesh_meta.truncate(self.builtin_mesh_count);
        self.textures.reset_custom_layers();
    }

    pub fn configure_textures_for_scene(
        &mut self,
        need_albedo: u32,
        need_normal: u32,
        need_orm: u32,
        need_emissive: u32,
    ) {
        self.textures.configure_for_scene(&self.gpu, need_albedo, need_normal, need_orm, need_emissive);
    }

    pub fn upload_albedo_rgba(&mut self, w: u32, h: u32, rgba: &[u8]) -> u32 {
        self.textures.upload_albedo_rgba(&self.gpu, w, h, rgba)
    }

    pub fn upload_normal_rgba(&mut self, w: u32, h: u32, rgba: &[u8]) -> u32 {
        self.textures.upload_normal_rgba(&self.gpu, w, h, rgba)
    }

    pub fn upload_orm_rgba(&mut self, w: u32, h: u32, rgba: &[u8]) -> u32 {
        self.textures.upload_orm_rgba(&self.gpu, w, h, rgba)
    }

    pub fn upload_emissive_rgba(&mut self, w: u32, h: u32, rgba: &[u8]) -> u32 {
        self.textures.upload_emissive_rgba(&self.gpu, w, h, rgba)
    }

    pub fn upload_environment_hdr_rgba32f(&mut self, w: u32, h: u32, rgba32f: &[f32]) {
        self.textures.upload_environment_hdr_rgba32f(&self.gpu, w, h, rgba32f);
    }

    pub fn reset_default_environment(&mut self) {
        self.textures.upload_default_studio_environment(&self.gpu);
    }

    pub fn upload_mesh(&mut self, mesh: &CookedMesh) -> Option<u32> {
        let next = self.meshes.len();
        self.upload_named_mesh(format!("Mesh #{next}"), None, mesh)
    }

    pub fn upload_named_mesh(
        &mut self,
        name: impl Into<String>,
        source_path: Option<String>,
        mesh: &CookedMesh,
    ) -> Option<u32> {
        let mega = Arc::get_mut(&mut self.mega_buffer)?;
        let stride = std::mem::size_of::<CookedVertex>();
        let alloc = mega.allocate_mesh(&self.gpu, bytemuck::cast_slice(&mesh.vertices), stride, &mesh.indices)?;
        let wire_alloc = if mesh.indices.len() <= 60_000 {
            let wire_idx = extract_wireframe_indices(&mesh.indices);
            mega.allocate_mesh(&self.gpu, &[], stride, &wire_idx)
                .unwrap_or(MeshAllocation { vertex_offset_bytes: 0, vertex_count: 0, index_offset_bytes: 0, index_count: 0 })
        } else {
            MeshAllocation { vertex_offset_bytes: 0, vertex_count: 0, index_offset_bytes: 0, index_count: 0 }
        };
        let id = self.meshes.len() as u32;
        self.meshes.push(alloc);
        self.wire_meshes.push(wire_alloc);
        self.mesh_meta.push(MeshMetadata::from_cooked(id, name, source_path, false, mesh));
        Some(id)
    }

    pub fn mesh_metadata(&self, mesh_id: u32) -> Option<&MeshMetadata> {
        self.mesh_meta.get(mesh_id as usize)
    }

    pub fn all_meshes(&self) -> &[MeshMetadata] {
        &self.mesh_meta
    }

    fn ensure_bloom_pyramid(&mut self, width: u32, height: u32) -> Vec<wgpu::TextureView> {
        let base = ((width / 2).max(16), (height / 2).max(16));
        if let Some(ref p) = self.bloom_pyramid
            && p.base_size == base
        {
            return p.views.clone();
        }
        let mut textures = Vec::with_capacity(4);
        let mut views = Vec::with_capacity(4);
        let mut cw = base.0;
        let mut ch = base.1;
        for i in 0..4 {
            cw = (cw / 2).max(4);
            ch = (ch / 2).max(4);
            let tex = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(&format!("me-render-bloom-mip{}", i + 1)),
                size: wgpu::Extent3d { width: cw, height: ch, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = tex.create_view(&Default::default());
            textures.push(tex);
            views.push(view);
        }
        let ret = views.clone();
        self.bloom_pyramid = Some(BloomMipPyramid { base_size: base, _textures: textures, views });
        ret
    }

    pub fn render_to_view(
        &mut self,
        scene: &ExtractedScene,
        target_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        output_format: wgpu::TextureFormat,
    ) {
        self.render_to_view_with_depth(scene, target_view, None, width, height, output_format);
    }

    pub fn render_to_view_with_depth(
        &mut self,
        scene: &ExtractedScene,
        target_view: &wgpu::TextureView,
        external_depth: Option<&wgpu::TextureView>,
        width: u32,
        height: u32,
        output_format: wgpu::TextureFormat,
    ) {
        me_base::profile_function!();
        let draw_count = scene.draws.len().min(MAX_DRAWS);
        let shadow_size = if self.gpu.caps.is_software { SHADOW_SIZE_SW } else { SHADOW_SIZE_HW };
        let dir_light = scene.dir_light.unwrap_or(crate::extract::ExtractedDirLight {
            direction: Vec3::new(-0.4, -0.8, -0.4).normalize(),
            color: Vec3::new(1.0, 0.96, 0.88),
            intensity: 3.0,
        });
        let row2 = scene.camera.view.row(2);
        let cam_forward = Vec3::new(-row2.x, -row2.y, -row2.z).normalize_or_zero();
        let (shadow_center, shadow_half) = if draw_count > 12 {
            (scene.camera.position + cam_forward * 14.0, 26.0f32)
        } else {
            (Vec3::ZERO, 16.0f32)
        };
        let up_ref = if dir_light.direction.y.abs() > 0.96 { Vec3::Z } else { Vec3::Y };
        let light_pos = shadow_center - dir_light.direction * 55.0;
        let light_view = glam::camera::rh::view::look_at_mat4(light_pos, shadow_center, up_ref);
        let light_proj = glam::camera::rh::proj::directx::orthographic(
            -shadow_half, shadow_half, -shadow_half, shadow_half, 0.5, 140.0,
        );

        let view_proj_mat = scene.camera.proj * scene.camera.view;
        let inv_view_proj_mat = view_proj_mat.inverse();

        let env = &scene.env;
        let fog_lin = [
            env.fog_color[0].clamp(0.0, 1.0).powf(2.2),
            env.fog_color[1].clamp(0.0, 1.0).powf(2.2),
            env.fog_color[2].clamp(0.0, 1.0).powf(2.2),
            if env.fog_enabled { env.fog_density.clamp(0.0, 0.5) } else { 0.0 },
        ];
        let globals = FrameGlobals {
            view_proj: view_proj_mat.to_cols_array_2d(),
            inv_view_proj: inv_view_proj_mat.to_cols_array_2d(),
            light_vp: (light_proj * light_view).to_cols_array_2d(),
            camera_pos: scene.camera.position.extend(1.0).to_array(),
            dir_light_dir: dir_light.direction.extend(0.0).to_array(),
            dir_light_color: dir_light.color.extend(dir_light.intensity).to_array(),
            fog_color: fog_lin,
            env_post: [
                env.exposure_ev.clamp(-6.0, 6.0),
                if env.bloom_enabled { env.bloom_intensity.clamp(0.0, 4.0) } else { 0.0 },
                env.bloom_threshold.clamp(0.05, 8.0),
                if env.ssao_enabled { env.ssao_radius.clamp(0.0, 3.0) } else { 0.0 },
            ],
            amb_ibl: [
                env.ambient_intensity.clamp(0.0, 6.0),
                env.ibl_intensity.clamp(0.0, 6.0),
                1.0 / shadow_size as f32,
                env.ibl_intensity.clamp(0.04, 4.0),
            ],
            params: [
                scene.point_lights.len().min(MAX_LIGHTS) as u32,
                scene.debug_mode as u32,
                0,
                u32::from(output_format.is_srgb()),
            ],
        };
        self.gpu.queue.write_buffer(&self.pipelines.globals_buf, 0, bytemuck::bytes_of(&globals));

        let mut gpu_objs = Vec::with_capacity(draw_count);
        let mut packets = Vec::with_capacity(draw_count);
        for d in &scene.draws[..draw_count] {
            if let Some(&mesh) = self.meshes.get(d.mesh_id as usize) {
                let wire = self.wire_meshes.get(d.mesh_id as usize).copied().unwrap_or(MeshAllocation {
                    vertex_offset_bytes: 0, vertex_count: 0, index_offset_bytes: 0, index_count: 0,
                });
                let obj_idx = gpu_objs.len() as u32;
                gpu_objs.push(GpuDrawObject {
                    model: d.model.to_cols_array_2d(),
                    base_color: d.base_color,
                    mr_model: d.metallic_roughness_model,
                    emissive: d.emissive,
                    uv_st: d.uv_scale_offset,
                    flags: d.render_flags,
                    tex_extra: d.tex_extra,
                });
                packets.push(DrawPacket {
                    obj_idx,
                    mesh,
                    wire,
                    cast_shadows: d.render_flags[2].round() as u8,
                    double_sided: d.tex_extra[3] > 0.5,
                    transparent: d.render_flags[3] > 0.5,
                });
            }
        }
        if !gpu_objs.is_empty() {
            self.gpu.queue.write_buffer(&self.pipelines.objects_buf, 0, bytemuck::cast_slice(&gpu_objs));
        }

        let pt_count = scene.point_lights.len().min(MAX_LIGHTS);
        if pt_count > 0 {
            let gpu_pts: Vec<GpuPointLight> = scene.point_lights[..pt_count]
                .iter()
                .map(|p| GpuPointLight {
                    pos_range: p.position.extend(p.range).to_array(),
                    color_intensity: p.color.extend(p.intensity).to_array(),
                })
                .collect();
            self.gpu.queue.write_buffer(&self.pipelines.lights_buf, 0, bytemuck::cast_slice(&gpu_pts));
        }

        let views = SceneTextureViews {
            albedo: self.textures.albedo_view.clone(),
            normal: self.textures.normal_view.clone(),
            orm: self.textures.orm_view.clone(),
            emissive: self.textures.emissive_view.clone(),
            env_hdr: self.textures.env_hdr_view.clone(),
        };
        let bloom_mip_views = self.ensure_bloom_pyramid(width, height);

        let packets = Arc::new(packets);
        let mut graph = RenderGraph::new();
        let tex_desc = |w, h, format, usage| ResourceDesc { width: w, height: h, format, usage, sample_count: 1 };
        let half_w = (width / 2).max(16);
        let half_h = (height / 2).max(16);

        let shadow_id = graph.create_transient(tex_desc(
            shadow_size, shadow_size, wgpu::TextureFormat::Depth32Float,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        ));
        let depth_desc = tex_desc(
            width, height, wgpu::TextureFormat::Depth32Float,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let depth_id = if external_depth.is_some() { graph.import_external(depth_desc) } else { graph.create_transient(depth_desc) };
        let hdr_id = graph.create_transient(tex_desc(
            width, height, wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        ));
        let ssao_raw_id = graph.create_transient(tex_desc(
            half_w, half_h, wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        ));
        let ssao_id = graph.create_transient(tex_desc(
            half_w, half_h, wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        ));
        let bloom_id = graph.create_transient(tex_desc(
            half_w, half_h, wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        ));
        let out_id = graph.import_external(tex_desc(width, height, output_format, wgpu::TextureUsages::RENDER_ATTACHMENT));

        graph.add_pass(
            Box::new(ShadowPassNode {
                pipelines: Arc::clone(&self.pipelines),
                views: views.clone(),
                mega: Arc::clone(&self.mega_buffer),
                draws: Arc::clone(&packets),
                shadow_id,
                sun_shadows: scene.dir_light.is_some(),
            }),
            &[PassAccess::Write(shadow_id)],
        );
        graph.add_pass(
            Box::new(ForwardPbrPassNode {
                pipelines: Arc::clone(&self.pipelines),
                views: views.clone(),
                mega: Arc::clone(&self.mega_buffer),
                draws: packets,
                shadow_id,
                depth_id,
                hdr_id,
                clear: scene.camera.clear_color,
                debug_mode: scene.debug_mode as u32,
            }),
            &[PassAccess::Read(shadow_id), PassAccess::Write(depth_id), PassAccess::Write(hdr_id)],
        );
        graph.add_pass(
            Box::new(SsaoPassNode {
                pipelines: Arc::clone(&self.pipelines),
                depth_id,
                ssao_raw_id,
            }),
            &[PassAccess::Read(depth_id), PassAccess::Write(ssao_raw_id)],
        );
        graph.add_pass(
            Box::new(SsaoBlurPassNode {
                pipelines: Arc::clone(&self.pipelines),
                ssao_raw_id,
                ssao_id,
            }),
            &[PassAccess::Read(ssao_raw_id), PassAccess::Write(ssao_id)],
        );
        graph.add_pass(
            Box::new(BloomPyramidPassNode {
                pipelines: Arc::clone(&self.pipelines),
                hdr_id,
                bloom_out_id: bloom_id,
                mip_views: bloom_mip_views,
            }),
            &[PassAccess::Read(hdr_id), PassAccess::Write(bloom_id)],
        );
        graph.add_pass(
            Box::new(ToneMapPassNode {
                pipelines: Arc::clone(&self.pipelines),
                env_hdr_view: views.env_hdr,
                hdr_id,
                bloom_id,
                ssao_id,
                out_id,
            }),
            &[PassAccess::Read(hdr_id), PassAccess::Read(bloom_id), PassAccess::Read(ssao_id), PassAccess::Write(out_id)],
        );
        graph.mark_output(out_id);

        let compiled = graph.compile().expect("valid PBR RenderGraph");
        let mut ext = HashMap::new();
        ext.insert(out_id, target_view);
        if let Some(dv) = external_depth {
            ext.insert(depth_id, dv);
        }

        let mut encoder = self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("me-render-frame-encoder"),
        });
        graph.execute(&compiled, &self.gpu, &mut self.pool, &mut encoder, &ext);
        self.gpu.queue.submit(Some(encoder.finish()));
    }

    pub fn render_headless_capture(
        &mut self,
        scene: &ExtractedScene,
        width: u32,
        height: u32,
    ) -> Result<(Vec<u8>, CaptureStats), GpuError> {
        let target = OffscreenCaptureTarget::new(&self.gpu, width, height);
        self.render_to_view(scene, &target.view, width, height, target.format);
        let rgba = target.readback_rgba8(&self.gpu)?;
        let pixel_count = (width * height).max(1) as f32;
        let mut luma_sum = 0.0f64;
        let mut clipped = 0u32;
        let mut dark = 0u32;
        for px in rgba.as_chunks::<4>().0 {
            let l = (0.2126 * px[0] as f32 + 0.7152 * px[1] as f32 + 0.0722 * px[2] as f32) / 255.0;
            luma_sum += l as f64;
            if px[0] >= 252 && px[1] >= 252 && px[2] >= 252 {
                clipped += 1;
            }
            if l < 0.03 {
                dark += 1;
            }
        }
        Ok((
            rgba,
            CaptureStats {
                width,
                height,
                mean_luma: (luma_sum / pixel_count as f64) as f32,
                clipped_white_ratio: clipped as f32 / pixel_count,
                dark_pixel_ratio: dark as f32 / pixel_count,
                draw_count: scene.draws.len(),
            },
        ))
    }
}
