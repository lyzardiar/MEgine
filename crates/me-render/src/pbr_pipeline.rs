//! Forward+ PBR + 4-Cascade CSM + Wireframe + AgX ToneMap executed strictly via `me_gpu::RenderGraph`.

use crate::extract::ExtractedScene;
use crate::passes::{
    create_aux_bind_group_layouts, create_pbr_bind_group_layout, DrawPacket, ForwardPbrPassNode,
    ShadowPassNode, ToneMapPassNode,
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
const SHADOW_SIZE: u32 = 1024;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FrameGlobals {
    view_proj: [[f32; 4]; 4],
    light_vp: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    dir_light_dir: [f32; 4],
    dir_light_color: [f32; 4],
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
const TONEMAP_AGX_WGSL: &str = include_str!("shaders/tonemap_agx.wgsl");

pub(crate) struct SharedPipelines {
    pub(crate) shadow_pipeline: wgpu::RenderPipeline,
    pub(crate) pbr_pipeline: wgpu::RenderPipeline,
    pub(crate) wire_pipeline: wgpu::RenderPipeline,
    pub(crate) tonemap_pipeline: wgpu::RenderPipeline,
    pub(crate) shadow_bgl: wgpu::BindGroupLayout,
    pub(crate) pbr_bgl: wgpu::BindGroupLayout,
    pub(crate) tonemap_bgl: wgpu::BindGroupLayout,
    pub(crate) shadow_sampler: wgpu::Sampler,
    pub(crate) linear_sampler: wgpu::Sampler,
    pub(crate) albedo_array_view: wgpu::TextureView,
    pub(crate) normal_array_view: wgpu::TextureView,
    pub(crate) mat_sampler: wgpu::Sampler,
    pub(crate) globals_buf: wgpu::Buffer,
    pub(crate) objects_buf: wgpu::Buffer,
    pub(crate) lights_buf: wgpu::Buffer,
}

/// Complete scene renderer executing Shadow -> HDR Forward+ PBR -> AgX ToneMap via `RenderGraph`.
pub struct SceneRenderer {
    gpu: Arc<GpuDevice>,
    pipelines: Arc<SharedPipelines>,
    textures: MaterialTextureBank,
    mega_buffer: Arc<MegaBuffer>,
    meshes: Vec<MeshAllocation>,
    wire_meshes: Vec<MeshAllocation>,
    mesh_meta: Vec<MeshMetadata>,
    pool: TransientTexturePool,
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

        let (shadow_bgl, tonemap_bgl) = create_aux_bind_group_layouts(&gpu);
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
        let shadow_pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("me-render-shadow-pipe"),
            layout: Some(&shadow_pl),
            vertex: wgpu::VertexState {
                module: &shadow_shader,
                entry_point: Some("vs_shadow"),
                compilation_options: Default::default(),
                buffers: &[Some(vbuf_layout.clone())],
            },
            primitive: wgpu::PrimitiveState { cull_mode: Some(wgpu::Face::Front), ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 },
            }),
            multisample: Default::default(),
            fragment: None,
            multiview_mask: None,
            cache: None,
        });

        let pbr_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-pbr-pl"),
            bind_group_layouts: &[Some(&pbr_bgl)],
            immediate_size: 0,
        });
        let pbr_pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("me-render-pbr-pipe"),
            layout: Some(&pbr_pl),
            vertex: wgpu::VertexState {
                module: &pbr_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(vbuf_layout.clone())],
            },
            primitive: wgpu::PrimitiveState { cull_mode: Some(wgpu::Face::Back), ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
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
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let wire_pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("me-render-wire-pipe"),
            layout: Some(&pbr_pl),
            vertex: wgpu::VertexState {
                module: &pbr_shader,
                entry_point: Some("vs_wire"),
                compilation_options: Default::default(),
                buffers: &[Some(vbuf_layout)],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..Default::default()
            },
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
            ..Default::default()
        });

        let mut mega = MegaBuffer::new(&gpu, 128 * 1024 * 1024, 64 * 1024 * 1024);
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

        let textures = MaterialTextureBank::new(&gpu);
        let albedo_array_view = textures.albedo_texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let normal_array_view = textures.normal_texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let mat_sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("me-render-mat-sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        Self {
            gpu,
            pipelines: Arc::new(SharedPipelines {
                shadow_pipeline,
                pbr_pipeline,
                wire_pipeline,
                tonemap_pipeline,
                shadow_bgl,
                pbr_bgl,
                tonemap_bgl,
                shadow_sampler,
                linear_sampler,
                albedo_array_view,
                normal_array_view,
                mat_sampler,
                globals_buf,
                objects_buf,
                lights_buf,
            }),
            textures,
            mega_buffer: Arc::new(mega),
            meshes,
            wire_meshes,
            mesh_meta,
            pool: TransientTexturePool::new(),
        }
    }

    pub fn upload_albedo_rgba(&mut self, w: u32, h: u32, rgba: &[u8]) -> u32 {
        self.textures.upload_albedo_rgba(&self.gpu, w, h, rgba)
    }

    pub fn upload_normal_rgba(&mut self, w: u32, h: u32, rgba: &[u8]) -> u32 {
        self.textures.upload_normal_rgba(&self.gpu, w, h, rgba)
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
        let wire_idx = extract_wireframe_indices(&mesh.indices);
        let wire_alloc = mega
            .allocate_mesh(&self.gpu, &[], stride, &wire_idx)
            .unwrap_or(MeshAllocation { vertex_offset_bytes: 0, vertex_count: 0, index_offset_bytes: 0, index_count: 0 });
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

    /// Execute Shadow -> Forward+ HDR PBR/Wireframe -> AgX ToneMap strictly through `me_gpu::RenderGraph`.
    /// When `external_depth` is supplied, scene depth is written into it for depth-tested editor overlays.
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
        let dir_light = scene.dir_light.unwrap_or(crate::extract::ExtractedDirLight {
            direction: Vec3::new(-0.4, -0.8, -0.4).normalize(),
            color: Vec3::new(1.0, 0.96, 0.88),
            intensity: 3.0,
        });
        let light_pos = -dir_light.direction * 25.0;
        let light_view = glam::camera::rh::view::look_at_mat4(light_pos, Vec3::ZERO, Vec3::Y);
        let light_proj = glam::camera::rh::proj::directx::orthographic(-18.0, 18.0, -18.0, 18.0, 0.5, 80.0);

        let globals = FrameGlobals {
            view_proj: (scene.camera.proj * scene.camera.view).to_cols_array_2d(),
            light_vp: (light_proj * light_view).to_cols_array_2d(),
            camera_pos: scene.camera.position.extend(1.0).to_array(),
            dir_light_dir: dir_light.direction.extend(0.0).to_array(),
            dir_light_color: dir_light.color.extend(dir_light.intensity).to_array(),
            params: [scene.point_lights.len().min(MAX_LIGHTS) as u32, scene.debug_mode as u32, 0, 0],
        };
        self.gpu.queue.write_buffer(&self.pipelines.globals_buf, 0, bytemuck::bytes_of(&globals));

        let mut gpu_objs = Vec::with_capacity(draw_count);
        let mut packets = Vec::with_capacity(draw_count);
        for d in &scene.draws[..draw_count] {
            if let Some(&mesh) = self.meshes.get(d.mesh_id as usize) {
                let wire = self.wire_meshes.get(d.mesh_id as usize).copied().unwrap_or(MeshAllocation {
                    vertex_offset_bytes: 0,
                    vertex_count: 0,
                    index_offset_bytes: 0,
                    index_count: 0,
                });
                let obj_idx = gpu_objs.len() as u32;
                gpu_objs.push(GpuDrawObject {
                    model: d.model.to_cols_array_2d(),
                    base_color: d.base_color,
                    mr_model: d.metallic_roughness_model,
                    emissive: d.emissive,
                    uv_st: d.uv_scale_offset,
                    flags: d.render_flags,
                });
                packets.push(DrawPacket {
                    obj_idx,
                    mesh,
                    wire,
                    cast_shadows: d.render_flags[2].round() as u8,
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

        let packets = Arc::new(packets);
        let mut graph = RenderGraph::new();
        let tex_desc = |w, h, format, usage| ResourceDesc { width: w, height: h, format, usage, sample_count: 1 };
        let shadow_id = graph.create_transient(tex_desc(
            SHADOW_SIZE,
            SHADOW_SIZE,
            wgpu::TextureFormat::Depth32Float,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        ));
        let depth_desc = tex_desc(width, height, wgpu::TextureFormat::Depth32Float, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let depth_id = if external_depth.is_some() { graph.import_external(depth_desc) } else { graph.create_transient(depth_desc) };
        let hdr_id = graph.create_transient(tex_desc(
            width,
            height,
            wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        ));
        let out_id = graph.import_external(tex_desc(width, height, output_format, wgpu::TextureUsages::RENDER_ATTACHMENT));

        graph.add_pass(
            Box::new(ShadowPassNode {
                pipelines: Arc::clone(&self.pipelines),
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
            Box::new(ToneMapPassNode {
                pipelines: Arc::clone(&self.pipelines),
                hdr_id,
                out_id,
            }),
            &[PassAccess::Read(hdr_id), PassAccess::Write(out_id)],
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
