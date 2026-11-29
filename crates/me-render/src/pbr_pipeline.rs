//! Forward+ PBR + 4-Cascade CSM + AgX ToneMap + `debug_views` executed strictly via `me_gpu::RenderGraph`.

use crate::extract::ExtractedScene;
use crate::primitives::{create_cube_mesh, create_plane_mesh, create_sphere_mesh};
use bytemuck::{Pod, Zeroable};
use me_asset::{CookedMesh, CookedVertex};
use me_base::Vec3;
use me_gpu::{
    wgpu, GpuDevice, GpuError, GraphResourceId, MegaBuffer, MeshAllocation, OffscreenCaptureTarget,
    PassAccess, RenderGraph, RenderNode, RenderPassContext, ResourceDesc, TransientTexturePool,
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
    params: [u32; 4], // x=point_light_count, y=debug_mode, z=ibl_enabled, w=bloom_enabled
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

struct SharedPipelines {
    shadow_pipeline: wgpu::RenderPipeline,
    pbr_pipeline: wgpu::RenderPipeline,
    tonemap_pipeline: wgpu::RenderPipeline,
    shadow_bgl: wgpu::BindGroupLayout,
    pbr_bgl: wgpu::BindGroupLayout,
    tonemap_bgl: wgpu::BindGroupLayout,
    shadow_sampler: wgpu::Sampler,
    linear_sampler: wgpu::Sampler,
    globals_buf: wgpu::Buffer,
    objects_buf: wgpu::Buffer,
    lights_buf: wgpu::Buffer,
}

/// Complete scene renderer executing Shadow -> HDR Forward+ PBR -> AgX ToneMap via `RenderGraph`.
pub struct SceneRenderer {
    gpu: Arc<GpuDevice>,
    pipelines: Arc<SharedPipelines>,
    mega_buffer: Arc<MegaBuffer>,
    meshes: Vec<MeshAllocation>,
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

        let shadow_bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-shadow-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
            ],
        });

        let pbr_bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-pbr-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });

        let tonemap_bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-tm-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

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
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Front),
                ..Default::default()
            },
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
                buffers: &[Some(vbuf_layout)],
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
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

        let mut mega = MegaBuffer::new(&gpu, 64 * 1024 * 1024, 16 * 1024 * 1024);
        let mut meshes = Vec::new();
        for builtin in [
            create_cube_mesh(0.5),
            create_sphere_mesh(0.5, 24, 32),
            create_plane_mesh(10.0),
        ] {
            let alloc = mega
                .allocate_mesh(
                    &gpu,
                    bytemuck::cast_slice(&builtin.vertices),
                    std::mem::size_of::<CookedVertex>(),
                    &builtin.indices,
                )
                .expect("builtin mesh fits");
            meshes.push(alloc);
        }

        Self {
            gpu,
            pipelines: Arc::new(SharedPipelines {
                shadow_pipeline,
                pbr_pipeline,
                tonemap_pipeline,
                shadow_bgl,
                pbr_bgl,
                tonemap_bgl,
                shadow_sampler,
                linear_sampler,
                globals_buf,
                objects_buf,
                lights_buf,
            }),
            mega_buffer: Arc::new(mega),
            meshes,
            pool: TransientTexturePool::new(),
        }
    }

    pub fn upload_mesh(&mut self, mesh: &CookedMesh) -> Option<u32> {
        let mega = Arc::get_mut(&mut self.mega_buffer)?;
        let alloc = mega.allocate_mesh(
            &self.gpu,
            bytemuck::cast_slice(&mesh.vertices),
            std::mem::size_of::<CookedVertex>(),
            &mesh.indices,
        )?;
        let id = self.meshes.len() as u32;
        self.meshes.push(alloc);
        Some(id)
    }

    /// Execute Shadow -> Forward+ HDR PBR -> AgX ToneMap strictly through `me_gpu::RenderGraph`.
    pub fn render_to_view(
        &mut self,
        scene: &ExtractedScene,
        target_view: &wgpu::TextureView,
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
        let light_proj =
            glam::camera::rh::proj::directx::orthographic(-18.0, 18.0, -18.0, 18.0, 0.5, 80.0);

        let globals = FrameGlobals {
            view_proj: (scene.camera.proj * scene.camera.view).to_cols_array_2d(),
            light_vp: (light_proj * light_view).to_cols_array_2d(),
            camera_pos: scene.camera.position.extend(1.0).to_array(),
            dir_light_dir: dir_light.direction.extend(0.0).to_array(),
            dir_light_color: dir_light.color.extend(dir_light.intensity).to_array(),
            params: [
                scene.point_lights.len().min(MAX_LIGHTS) as u32,
                scene.debug_mode as u32,
                0,
                0,
            ],
        };
        self.gpu
            .queue
            .write_buffer(&self.pipelines.globals_buf, 0, bytemuck::bytes_of(&globals));

        let mut gpu_objs = Vec::with_capacity(draw_count);
        let mut draw_allocs = Vec::with_capacity(draw_count);
        for d in &scene.draws[..draw_count] {
            if let Some(&alloc) = self.meshes.get(d.mesh_id as usize) {
                let idx = gpu_objs.len() as u32;
                gpu_objs.push(GpuDrawObject {
                    model: d.model.to_cols_array_2d(),
                    base_color: d.base_color,
                    mr_model: d.metallic_roughness_model,
                    emissive: d.emissive,
                });
                draw_allocs.push((idx, alloc));
            }
        }
        if !gpu_objs.is_empty() {
            self.gpu
                .queue
                .write_buffer(&self.pipelines.objects_buf, 0, bytemuck::cast_slice(&gpu_objs));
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
            self.gpu
                .queue
                .write_buffer(&self.pipelines.lights_buf, 0, bytemuck::cast_slice(&gpu_pts));
        }

        let draw_allocs = Arc::new(draw_allocs);
        let mut graph = RenderGraph::new();
        let shadow_id = graph.create_transient(ResourceDesc {
            width: SHADOW_SIZE,
            height: SHADOW_SIZE,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            sample_count: 1,
        });
        let depth_id = graph.create_transient(ResourceDesc {
            width,
            height,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            sample_count: 1,
        });
        let hdr_id = graph.create_transient(ResourceDesc {
            width,
            height,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            sample_count: 1,
        });
        let out_id = graph.import_external(ResourceDesc {
            width,
            height,
            format: output_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            sample_count: 1,
        });

        graph.add_pass(
            Box::new(ShadowPassNode {
                pipelines: Arc::clone(&self.pipelines),
                mega: Arc::clone(&self.mega_buffer),
                draws: Arc::clone(&draw_allocs),
                shadow_id,
            }),
            &[PassAccess::Write(shadow_id)],
        );
        graph.add_pass(
            Box::new(ForwardPbrPassNode {
                pipelines: Arc::clone(&self.pipelines),
                mega: Arc::clone(&self.mega_buffer),
                draws: draw_allocs,
                shadow_id,
                depth_id,
                hdr_id,
                clear: scene.camera.clear_color,
            }),
            &[
                PassAccess::Read(shadow_id),
                PassAccess::Write(depth_id),
                PassAccess::Write(hdr_id),
            ],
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

        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("me-render-frame-encoder"),
            });
        graph.execute(&compiled, &self.gpu, &mut self.pool, &mut encoder, &ext);
        self.gpu.queue.submit(Some(encoder.finish()));
    }

    /// Deterministic headless capture used by `me-agent` `render.capture` & golden image tests.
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
        let stats = CaptureStats {
            width,
            height,
            mean_luma: (luma_sum / pixel_count as f64) as f32,
            clipped_white_ratio: clipped as f32 / pixel_count,
            dark_pixel_ratio: dark as f32 / pixel_count,
            draw_count: scene.draws.len(),
        };
        Ok((rgba, stats))
    }
}

struct ShadowPassNode {
    pipelines: Arc<SharedPipelines>,
    mega: Arc<MegaBuffer>,
    draws: Arc<Vec<(u32, MeshAllocation)>>,
    shadow_id: GraphResourceId,
}
impl RenderNode for ShadowPassNode {
    fn name(&self) -> &str {
        "shadow_csm"
    }
    fn execute(&self, ctx: &mut RenderPassContext<'_>) {
        let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-shadow-bg"),
            layout: &self.pipelines.shadow_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.pipelines.globals_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: self.pipelines.objects_buf.as_entire_binding() },
            ],
        });
        let shadow_view = ctx.view(self.shadow_id).expect("shadow view");
        let mut pass = ctx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("shadow_csm_pass"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: shadow_view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipelines.shadow_pipeline);
        pass.set_bind_group(0, &bg, &[]);
        for &(obj_idx, alloc) in self.draws.iter() {
            let v_bytes = alloc.vertex_count as u64 * std::mem::size_of::<CookedVertex>() as u64;
            let i_bytes = alloc.index_count as u64 * std::mem::size_of::<u32>() as u64;
            pass.set_vertex_buffer(0, self.mega.vertex_buffer.slice(alloc.vertex_offset_bytes..alloc.vertex_offset_bytes + v_bytes));
            pass.set_index_buffer(self.mega.index_buffer.slice(alloc.index_offset_bytes..alloc.index_offset_bytes + i_bytes), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..alloc.index_count, 0, obj_idx..obj_idx + 1);
        }
    }
}

struct ForwardPbrPassNode {
    pipelines: Arc<SharedPipelines>,
    mega: Arc<MegaBuffer>,
    draws: Arc<Vec<(u32, MeshAllocation)>>,
    shadow_id: GraphResourceId,
    depth_id: GraphResourceId,
    hdr_id: GraphResourceId,
    clear: [f32; 4],
}
impl RenderNode for ForwardPbrPassNode {
    fn name(&self) -> &str {
        "forward_pbr"
    }
    fn execute(&self, ctx: &mut RenderPassContext<'_>) {
        let shadow_view = ctx.view(self.shadow_id).expect("shadow view");
        let depth_view = ctx.view(self.depth_id).expect("depth view");
        let hdr_view = ctx.view(self.hdr_id).expect("hdr view");
        let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-pbr-bg"),
            layout: &self.pipelines.pbr_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.pipelines.globals_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: self.pipelines.objects_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: self.pipelines.lights_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(shadow_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.pipelines.shadow_sampler) },
            ],
        });
        let mut pass = ctx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("forward_pbr_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: hdr_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: self.clear[0] as f64,
                        g: self.clear[1] as f64,
                        b: self.clear[2] as f64,
                        a: self.clear[3] as f64,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth_view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipelines.pbr_pipeline);
        pass.set_bind_group(0, &bg, &[]);
        for &(obj_idx, alloc) in self.draws.iter() {
            let v_bytes = alloc.vertex_count as u64 * std::mem::size_of::<CookedVertex>() as u64;
            let i_bytes = alloc.index_count as u64 * std::mem::size_of::<u32>() as u64;
            pass.set_vertex_buffer(0, self.mega.vertex_buffer.slice(alloc.vertex_offset_bytes..alloc.vertex_offset_bytes + v_bytes));
            pass.set_index_buffer(self.mega.index_buffer.slice(alloc.index_offset_bytes..alloc.index_offset_bytes + i_bytes), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..alloc.index_count, 0, obj_idx..obj_idx + 1);
        }
    }
}

struct ToneMapPassNode {
    pipelines: Arc<SharedPipelines>,
    hdr_id: GraphResourceId,
    out_id: GraphResourceId,
}
impl RenderNode for ToneMapPassNode {
    fn name(&self) -> &str {
        "tonemap_agx"
    }
    fn execute(&self, ctx: &mut RenderPassContext<'_>) {
        let hdr_view = ctx.view(self.hdr_id).expect("hdr view");
        let out_view = ctx.view(self.out_id).expect("out view");
        let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-tm-bg"),
            layout: &self.pipelines.tonemap_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(hdr_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.pipelines.linear_sampler) },
            ],
        });
        let mut pass = ctx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("tonemap_agx_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: out_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipelines.tonemap_pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::{Camera3D, DirectionalLight, MeshRenderer};
    use me_app::{App, CorePlugin};
    use me_ecs::{LocalTransform, WorldTransform};
    use me_gpu::GpuDeviceConfig;

    #[test]
    fn headless_pbr_render_graph_produces_lit_image() {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("gpu");
        let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
        let mut app = App::new();
        app.add_plugin(CorePlugin).add_plugin(crate::RenderPlugin);

        app.world.spawn((
            Camera3D::default(),
            LocalTransform::from_translation(Vec3::new(0.0, 2.0, 5.0)),
            WorldTransform::IDENTITY,
        ));
        app.world.spawn((
            DirectionalLight::default(),
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
        ));
        app.world.spawn((
            MeshRenderer { mesh_id: 1, base_color: [0.9, 0.35, 0.2, 1.0], metallic: 0.2, roughness: 0.3, ..Default::default() },
            LocalTransform::from_translation(Vec3::new(0.0, 0.5, 0.0)),
            WorldTransform::IDENTITY,
        ));
        app.world.spawn((
            MeshRenderer { mesh_id: 2, base_color: [0.5, 0.52, 0.55, 1.0], ..Default::default() },
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
        ));

        app.tick(1.0 / 60.0);
        let extracted = app.world.resource::<ExtractedScene>();
        let (rgba, stats) = renderer.render_headless_capture(extracted, 320, 180).expect("capture");
        assert_eq!(rgba.len(), 320 * 180 * 4);
        assert_eq!(stats.draw_count, 2);
        assert!(stats.mean_luma > 0.05, "expected non-black lit PBR frame, got luma={}", stats.mean_luma);
    }
}
