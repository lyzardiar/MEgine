//! Runtime `Terrain3D` GPU cache, shared patch mesh, and forward/shadow render pipelines.

use super::SceneTextureViews;
use crate::pbr_resources::SharedPipelines;
use crate::terrain::{ExtractedTerrain3D, TerrainChunkInstance, build_terrain_patch_mesh, select_terrain_chunks};
use bytemuck::{Pod, Zeroable};
use me_base::{Mat4, Vec3};
use me_ecs::Entity;
use me_gpu::{GpuDevice, wgpu};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use wgpu::util::DeviceExt;

const TERRAIN_FORWARD_WGSL: &str = concat!(
    include_str!("../shaders/common_globals.wgsl"),
    "\n",
    include_str!("../shaders/terrain_forward.wgsl"),
);
const TERRAIN_RECEIVER_WGSL: &str = include_str!("../shaders/terrain_decal_receiver.wgsl");
const PATCH_GRID_CELLS: u32 = 16;

pub(crate) fn terrain_forward_wgsl(backend: wgpu::Backend) -> String {
    if backend == wgpu::Backend::Gl {
        TERRAIN_FORWARD_WGSL.to_string()
    } else {
        format!("{TERRAIN_FORWARD_WGSL}\n{TERRAIN_RECEIVER_WGSL}")
    }
}

#[repr(C, align(16))]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct TerrainUniform {
    model: [[f32; 4]; 4],
    inv_model_normal: [[f32; 4]; 4],
    size_height_res: [f32; 4],
    skirt_flags: [f32; 4],
    layer_albedo_rough: [[f32; 4]; 4],
    layer_tiling_tex: [[f32; 4]; 4],
    layer_metallic: [f32; 4],
    layer_blend: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<TerrainUniform>() == 320);

struct TerrainGpuCache {
    revision: u64,
    resolution: u32,
    last_model: [[f32; 4]; 4],
    height_tex: wgpu::Texture,
    splat_tex: wgpu::Texture,
    uniform_buf: wgpu::Buffer,
    instance_buf: wgpu::Buffer,
    instance_cap: usize,
    shadow_instance_buf: wgpu::Buffer,
    shadow_instance_cap: usize,
    bind_group: wgpu::BindGroup,
    chunk_count: u32,
    shadow_chunk_count: u32,
    cast_shadows: bool,
    shadow_dirty: bool,
}

pub(crate) struct TerrainPipelines {
    forward_bgl: wgpu::BindGroupLayout,
    terrain_bgl: wgpu::BindGroupLayout,
    shadow_u_bgl: wgpu::BindGroupLayout,
    empty_bg: wgpu::BindGroup,
    forward_pl: wgpu::PipelineLayout,
    shadow_pl: wgpu::PipelineLayout,
    shader: wgpu::ShaderModule,
    splat_sampler: wgpu::Sampler,
    patch_vb: wgpu::Buffer,
    patch_ib: wgpu::Buffer,
    patch_index_count: u32,
    forward_pipes: [OnceLock<wgpu::RenderPipeline>; 4], // idx = msaa*2 + receiver
    shadow_pipe: OnceLock<wgpu::RenderPipeline>,
    pipeline_cache: Option<wgpu::PipelineCache>,
    shadow_bgs: Mutex<Vec<(wgpu::Buffer, wgpu::BindGroup)>>,
    caches: Mutex<HashMap<u64, TerrainGpuCache>>,
}

impl TerrainPipelines {
    pub(crate) fn new(gpu: &GpuDevice, cache: Option<&wgpu::PipelineCache>) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-terrain-forward"),
            source: wgpu::ShaderSource::Wgsl(terrain_forward_wgsl(gpu.caps.backend).into()),
        });
        let tex_2d = |binding, vis, sample_type| wgpu::BindGroupLayoutEntry {
            binding, visibility: vis,
            ty: wgpu::BindingType::Texture { sample_type, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let tex_arr = |binding| wgpu::BindGroupLayoutEntry {
            binding, visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false },
            count: None,
        };
        let samp = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(ty), count: None,
        };
        let forward_bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-terrain-fwd-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
                tex_2d(1, wgpu::ShaderStages::FRAGMENT, wgpu::TextureSampleType::Depth),
                samp(2, wgpu::SamplerBindingType::Comparison),
                tex_arr(3), tex_arr(4),
                samp(5, wgpu::SamplerBindingType::Filtering),
                tex_2d(6, wgpu::ShaderStages::FRAGMENT, wgpu::TextureSampleType::Float { filterable: true }),
                samp(7, wgpu::SamplerBindingType::Filtering),
            ],
        });
        let terrain_bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-terrain-data-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
                tex_2d(1, wgpu::ShaderStages::VERTEX_FRAGMENT, wgpu::TextureSampleType::Float { filterable: false }),
                tex_2d(2, wgpu::ShaderStages::FRAGMENT, wgpu::TextureSampleType::Float { filterable: true }),
                samp(3, wgpu::SamplerBindingType::Filtering),
            ],
        });
        let shadow_u_bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-terrain-shadow-u-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0, visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let empty_bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-terrain-empty-bgl"), entries: &[],
        });
        let empty_bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-terrain-empty-bg"), layout: &empty_bgl, entries: &[],
        });
        let forward_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-terrain-fwd-pl"),
            bind_group_layouts: &[Some(&forward_bgl), Some(&terrain_bgl)],
            immediate_size: 0,
        });
        let shadow_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-terrain-shadow-pl"),
            bind_group_layouts: &[Some(&empty_bgl), Some(&terrain_bgl), Some(&shadow_u_bgl)],
            immediate_size: 0,
        });
        let splat_sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("me-render-terrain-splat-sampler"),
            mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge, address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let (verts, indices) = build_terrain_patch_mesh(PATCH_GRID_CELLS);
        let patch_vb = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("me-render-terrain-patch-vb"), contents: bytemuck::cast_slice(&verts), usage: wgpu::BufferUsages::VERTEX,
        });
        let patch_ib = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("me-render-terrain-patch-ib"), contents: bytemuck::cast_slice(&indices), usage: wgpu::BufferUsages::INDEX,
        });
        Self {
            forward_bgl, terrain_bgl, shadow_u_bgl, empty_bg, forward_pl, shadow_pl, shader, splat_sampler,
            patch_vb, patch_ib, patch_index_count: indices.len() as u32,
            forward_pipes: Default::default(), shadow_pipe: OnceLock::new(),
            pipeline_cache: cache.cloned(),
            shadow_bgs: Mutex::new(Vec::new()), caches: Mutex::new(HashMap::new()),
        }
    }

    pub(crate) fn clear_frame_caches(&self) {
        self.shadow_bgs.lock().unwrap().clear();
    }

    fn vertex_buffers() -> [Option<wgpu::VertexBufferLayout<'static>>; 2] {
        const PATCH_ATTRS: [wgpu::VertexAttribute; 1] = [wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 0, shader_location: 0 }];
        const INST_ATTRS: [wgpu::VertexAttribute; 3] = [
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 0, shader_location: 1 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 16, shader_location: 2 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 3 },
        ];
        [
            Some(wgpu::VertexBufferLayout { array_stride: 16, step_mode: wgpu::VertexStepMode::Vertex, attributes: &PATCH_ATTRS }),
            Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<TerrainChunkInstance>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &INST_ATTRS }),
        ]
    }

    fn forward_pipeline(&self, gpu: &GpuDevice, msaa: bool, receiver: bool) -> &wgpu::RenderPipeline {
        let idx = usize::from(msaa) * 2 + usize::from(receiver);
        self.forward_pipes[idx].get_or_init(|| {
            let targets: [Option<wgpu::ColorTargetState>; 2] = [
                Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float, blend: None, write_mask: wgpu::ColorWrites::ALL,
                }),
                receiver.then_some(wgpu::ColorTargetState {
                    format: super::DECAL_RECEIVER_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL,
                }),
            ];
            let fs_entry = if receiver { "fs_terrain_receiver" } else { "fs_terrain" };
            gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("me-render-terrain-fwd-pipe"),
                layout: Some(&self.forward_pl),
                vertex: wgpu::VertexState { module: &self.shader, entry_point: Some("vs_terrain"), compilation_options: Default::default(), buffers: &Self::vertex_buffers() },
                primitive: wgpu::PrimitiveState { cull_mode: Some(wgpu::Face::Back), ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(), bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: if msaa { 4 } else { 1 }, ..Default::default() },
                fragment: Some(wgpu::FragmentState { module: &self.shader, entry_point: Some(fs_entry), compilation_options: Default::default(), targets: &targets[..1 + usize::from(receiver)] }),
                multiview_mask: None, cache: self.pipeline_cache.as_ref(),
            })
        })
    }

    fn shadow_pipeline(&self, gpu: &GpuDevice) -> &wgpu::RenderPipeline {
        self.shadow_pipe.get_or_init(|| {
            gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("me-render-terrain-shadow-pipe"),
                layout: Some(&self.shadow_pl),
                vertex: wgpu::VertexState { module: &self.shader, entry_point: Some("vs_terrain_shadow"), compilation_options: Default::default(), buffers: &Self::vertex_buffers() },
                primitive: wgpu::PrimitiveState { cull_mode: Some(wgpu::Face::Back), ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(), bias: wgpu::DepthBiasState { constant: 2, slope_scale: 1.5, clamp: 0.0 },
                }),
                multisample: Default::default(),
                fragment: None, multiview_mask: None, cache: self.pipeline_cache.as_ref(),
            })
        })
    }

    /// Updates GPU textures & chunk instances for all active terrains. Returns `true` if any
    /// terrain geometry/height changed since the last frame (so shadow cache must invalidate).
    pub(crate) fn prepare_terrains(
        &self,
        gpu: &GpuDevice,
        terrains: &[ExtractedTerrain3D],
        receiver_layers: &HashMap<Entity, me_ecs::SceneLayer>,
        camera_pos: Vec3,
        view_proj: Mat4,
    ) -> bool {
        let mut caches = self.caches.lock().unwrap();
        let mut any_dirty = false;
        let mut alive = HashSet::with_capacity(terrains.len());
        for ext in terrains {
            let key = ext.entity.to_bits();
            alive.insert(key);
            let t = &ext.terrain;
            let res = t.resolution.clamp(9, 257);
            let chunks = select_terrain_chunks(t, ext.model, camera_pos, view_proj, true);
            let shadow_chunks = if t.cast_shadows {
                select_terrain_chunks(t, ext.model, camera_pos, view_proj, false)
            } else {
                Vec::new()
            };
            let need_recreate = caches.get(&key).is_none_or(|c| c.resolution != res);
            if need_recreate {
                let (h_tex, s_tex, u_buf, i_buf, si_buf, i_cap, bg) =
                    create_terrain_cache(gpu, &self.terrain_bgl, &self.splat_sampler, res, chunks.len().max(shadow_chunks.len()).max(16));
                caches.insert(key, TerrainGpuCache {
                    revision: u64::MAX, resolution: res, last_model: [[0.0; 4]; 4],
                    height_tex: h_tex, splat_tex: s_tex,
                    uniform_buf: u_buf, instance_buf: i_buf, instance_cap: i_cap,
                    shadow_instance_buf: si_buf, shadow_instance_cap: i_cap, bind_group: bg,
                    chunk_count: 0, shadow_chunk_count: 0, cast_shadows: t.cast_shadows, shadow_dirty: true,
                });
            }
            let cache = caches.get_mut(&key).unwrap();
            let model_cols = ext.model.to_cols_array_2d();
            let model_changed = cache.last_model != model_cols;
            if model_changed {
                cache.last_model = model_cols;
                cache.shadow_dirty = true;
                any_dirty = true;
            }
            let rev_changed = cache.revision != t.revision || cache.cast_shadows != t.cast_shadows;
            if rev_changed {
                upload_height_splat(gpu, &cache.height_tex, &cache.splat_tex, res, t);
                cache.revision = t.revision;
                cache.cast_shadows = t.cast_shadows;
                cache.shadow_dirty = true;
                any_dirty = true;
            }
            let layer_bit = receiver_layers.get(&ext.entity).copied().unwrap_or_default().mask();
            let uniform = build_uniform(ext, layer_bit);
            gpu.queue.write_buffer(&cache.uniform_buf, 0, bytemuck::bytes_of(&uniform));
            if chunks.len() > cache.instance_cap {
                let cap = chunks.len().next_power_of_two().max(64);
                cache.instance_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("me-render-terrain-chunks"),
                    size: (cap * std::mem::size_of::<TerrainChunkInstance>()) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                cache.instance_cap = cap;
            }
            if !chunks.is_empty() {
                gpu.queue.write_buffer(&cache.instance_buf, 0, bytemuck::cast_slice(&chunks));
            }
            cache.chunk_count = chunks.len() as u32;
            if shadow_chunks.len() > cache.shadow_instance_cap {
                let cap = shadow_chunks.len().next_power_of_two().max(64);
                cache.shadow_instance_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("me-render-terrain-shadow-chunks"),
                    size: (cap * std::mem::size_of::<TerrainChunkInstance>()) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                cache.shadow_instance_cap = cap;
            }
            if !shadow_chunks.is_empty() {
                gpu.queue.write_buffer(&cache.shadow_instance_buf, 0, bytemuck::cast_slice(&shadow_chunks));
            }
            cache.shadow_chunk_count = shadow_chunks.len() as u32;
        }
        let before = caches.len();
        caches.retain(|k, _| alive.contains(k));
        if caches.len() != before { any_dirty = true; }
        if caches.is_empty() {
            self.shadow_bgs.lock().unwrap().clear();
        }
        any_dirty
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_forward(
        &self,
        gpu: &GpuDevice,
        pipelines: &SharedPipelines,
        bind_group_cache: &Mutex<crate::pbr_pipeline::PbrBindGroupCache>,
        views: &SceneTextureViews,
        shadow_view: &wgpu::TextureView,
        pass: &mut wgpu::RenderPass<'_>,
        msaa: bool,
        receiver: bool,
    ) -> u32 {
        let caches = self.caches.lock().unwrap();
        if !caches.values().any(|c| c.chunk_count > 0) { return 0; }
        let fwd_bg = crate::pbr_pipeline::PbrBindGroupCache::terrain_fwd(
            bind_group_cache,
            gpu,
            &self.forward_bgl,
            &pipelines.globals_buf,
            shadow_view,
            &pipelines.shadow_sampler,
            &views.albedo,
            &views.normal,
            &views.material_sampler,
            &views.env_hdr,
            &pipelines.env_sampler,
        );
        pass.set_pipeline(self.forward_pipeline(gpu, msaa, receiver));
        pass.set_bind_group(0, &fwd_bg, &[]);
        pass.set_vertex_buffer(0, self.patch_vb.slice(..));
        pass.set_index_buffer(self.patch_ib.slice(..), wgpu::IndexFormat::Uint32);
        let mut drawn = 0u32;
        for cache in caches.values() {
            if cache.chunk_count == 0 { continue; }
            pass.set_bind_group(1, &cache.bind_group, &[]);
            pass.set_vertex_buffer(1, cache.instance_buf.slice(..));
            pass.draw_indexed(0..self.patch_index_count, 0, 0..cache.chunk_count);
            drawn += cache.chunk_count;
        }
        drawn
    }

    pub(crate) fn draw_shadow(&self, gpu: &GpuDevice, vp_buf: &wgpu::Buffer, pass: &mut wgpu::RenderPass<'_>) {
        let mut caches = self.caches.lock().unwrap();
        if !caches.values().any(|c| c.cast_shadows && c.shadow_chunk_count > 0) { return; }
        let bg = {
            let mut shadow_bgs = self.shadow_bgs.lock().unwrap();
            if let Some(pos) = shadow_bgs.iter().position(|(buf, _)| buf == vp_buf) {
                if pos + 1 != shadow_bgs.len() {
                    let entry = shadow_bgs.remove(pos);
                    shadow_bgs.push(entry);
                }
                shadow_bgs.last().unwrap().1.clone()
            } else {
                let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("me-render-terrain-shadow-u-bg"),
                    layout: &self.shadow_u_bgl,
                    entries: &[wgpu::BindGroupEntry { binding: 0, resource: vp_buf.as_entire_binding() }],
                });
                if shadow_bgs.len() >= 16 {
                    shadow_bgs.remove(0);
                }
                shadow_bgs.push((vp_buf.clone(), bg.clone()));
                bg
            }
        };
        pass.set_pipeline(self.shadow_pipeline(gpu));
        pass.set_bind_group(0, &self.empty_bg, &[]);
        pass.set_bind_group(2, &bg, &[]);
        pass.set_vertex_buffer(0, self.patch_vb.slice(..));
        pass.set_index_buffer(self.patch_ib.slice(..), wgpu::IndexFormat::Uint32);
        for cache in caches.values_mut() {
            if !cache.cast_shadows || cache.shadow_chunk_count == 0 { continue; }
            pass.set_bind_group(1, &cache.bind_group, &[]);
            pass.set_vertex_buffer(1, cache.shadow_instance_buf.slice(..));
            pass.draw_indexed(0..self.patch_index_count, 0, 0..cache.shadow_chunk_count);
            cache.shadow_dirty = false;
        }
    }
}

fn create_terrain_cache(
    gpu: &GpuDevice, layout: &wgpu::BindGroupLayout, splat_sampler: &wgpu::Sampler, res: u32, init_chunks: usize,
) -> (wgpu::Texture, wgpu::Texture, wgpu::Buffer, wgpu::Buffer, wgpu::Buffer, usize, wgpu::BindGroup) {
    let h_tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("me-render-terrain-height"),
        size: wgpu::Extent3d { width: res, height: res, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[],
    });
    let s_tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("me-render-terrain-splat"),
        size: wgpu::Extent3d { width: res, height: res, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[],
    });
    let u_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("me-render-terrain-uniform"),
        size: std::mem::size_of::<TerrainUniform>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
    });
    let cap = init_chunks.max(64);
    let i_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("me-render-terrain-chunks"),
        size: (cap * std::mem::size_of::<TerrainChunkInstance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
    });
    let si_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("me-render-terrain-shadow-chunks"),
        size: (cap * std::mem::size_of::<TerrainChunkInstance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
    });
    let h_view = h_tex.create_view(&Default::default());
    let s_view = s_tex.create_view(&Default::default());
    let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("me-render-terrain-data-bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: u_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&h_view) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&s_view) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(splat_sampler) },
        ],
    });
    (h_tex, s_tex, u_buf, i_buf, si_buf, cap, bg)
}

fn upload_height_splat(gpu: &GpuDevice, h_tex: &wgpu::Texture, s_tex: &wgpu::Texture, res: u32, t: &crate::terrain::Terrain3D) {
    let len = (res * res) as usize;
    let max_h = if t.max_height.is_finite() { t.max_height.clamp(0.1, 512.0) } else { 24.0 };
    let h_owned: Vec<f32> = if t.heights.len() == len {
        t.heights.iter().map(|&h| if h.is_finite() { h.clamp(0.0, max_h) } else { 0.0 }).collect()
    } else {
        vec![0.0f32; len]
    };
    gpu.queue.write_texture(
        h_tex.as_image_copy(),
        bytemuck::cast_slice(&h_owned),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(res * 4), rows_per_image: Some(res) },
        wgpu::Extent3d { width: res, height: res, depth_or_array_layers: 1 },
    );
    let s_owned;
    let s_slice: &[[u8; 4]] = if t.splat_weights.len() == len {
        &t.splat_weights
    } else {
        s_owned = vec![[255u8, 0, 0, 0]; len];
        &s_owned
    };
    gpu.queue.write_texture(
        s_tex.as_image_copy(),
        bytemuck::cast_slice(s_slice),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(res * 4), rows_per_image: Some(res) },
        wgpu::Extent3d { width: res, height: res, depth_or_array_layers: 1 },
    );
}

fn build_uniform(ext: &ExtractedTerrain3D, layer_bit: u32) -> TerrainUniform {
    let t = &ext.terrain;
    let inv = ext.model.inverse();
    let inv_normal = if inv.is_finite() { inv.transpose() } else { Mat4::IDENTITY };
    let layer_albedo_rough = std::array::from_fn(|i| {
        let l = &t.layers[i];
        [l.albedo_color[0], l.albedo_color[1], l.albedo_color[2], l.roughness]
    });
    let layer_tiling_tex = std::array::from_fn(|i| {
        let l = &t.layers[i];
        [l.tiling[0], l.tiling[1], ext.runtime_textures.albedo_layers[i] as f32, ext.runtime_textures.normal_layers[i] as f32]
    });
    let layer_metallic = std::array::from_fn(|i| t.layers[i].metallic);
    let layer_blend = std::array::from_fn(|i| t.layers[i].height_blend_sharpness);
    TerrainUniform {
        model: ext.model.to_cols_array_2d(),
        inv_model_normal: inv_normal.to_cols_array_2d(),
        size_height_res: [t.size_x, t.size_z, t.max_height, t.resolution as f32],
        skirt_flags: [t.skirt_depth, if t.receive_shadows { 1.0 } else { 0.0 }, layer_bit as f32, 0.0],
        layer_albedo_rough,
        layer_tiling_tex,
        layer_metallic,
        layer_blend,
    }
}
