use super::{ParticleDrawFrame3D, VisibleQuad, gpu_compute::GpuParticleSubmission3D};
use crate::{extract::ExtractedCamera, pbr_pipeline::frame_debug_3d::{DebugEventKind, DebugPipeline, FrameDebug3d, encode_draw}};
use me_base::{CookedVertex, Mat4};
use me_gpu::{BindlessTextureTable, GpuDevice, QuadFilter, wgpu::{self, util::DeviceExt}};
use me_vfx::{ParticleBlendMode, ParticleRenderMesh3D};
use std::{collections::HashMap, ops::Range, sync::{Arc, Mutex, Weak}};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Instance {
    origin: [f32; 4],
    right: [f32; 4],
    down: [f32; 4],
    color: [f32; 4],
    uv_rect: [f32; 4],
    uv_clamp: [f32; 4],
    nearest: [u32; 3],
    forward: [f32; 4],
}
const _: () = assert!(size_of::<Instance>() == me_gpu::particle_compute_3d::INSTANCE_BYTES_3D as usize);
const _: () = assert!(std::mem::offset_of!(Instance, origin) == 0);
const _: () = assert!(std::mem::offset_of!(Instance, right) == 16);
const _: () = assert!(std::mem::offset_of!(Instance, down) == 32);
const _: () = assert!(std::mem::offset_of!(Instance, color) == 48);
const _: () = assert!(std::mem::offset_of!(Instance, uv_rect) == 64);
const _: () = assert!(std::mem::offset_of!(Instance, uv_clamp) == 80);
const _: () = assert!(std::mem::offset_of!(Instance, nearest) == 96);
const _: () = assert!(std::mem::offset_of!(Instance, forward) == 108);

impl From<&VisibleQuad<'_>> for Instance {
    fn from(visible: &VisibleQuad<'_>) -> Self {
        let sprite = visible.quad.sprite;
        let source = sprite.source_rect();
        // Match Sprite isolation: nearest loads mip zero in region-local texels.
        let (uv_rect, uv_clamp, nearest) = if sprite.filter == QuadFilter::Nearest {
            (source, crate::sprite_pass::texel_center_bounds(source), [sprite.rect_px[0], sprite.rect_px[1], 1])
        } else {
            (sprite.uv_rect(), sprite.uv_clamp(source), [0; 3])
        };
        Self { origin: visible.origin.to_array(), right: visible.right.to_array(), down: visible.down.to_array(),
            color: visible.quad.color, uv_rect, uv_clamp, nearest, forward: visible.forward.to_array() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DrawState {
    texture: u16,
    filter: QuadFilter,
    blend: ParticleBlendMode,
    mesh: Option<usize>,
}

struct Batch {
    state: DrawState,
    instances: Range<u32>,
}

fn batches(quads: &[VisibleQuad<'_>]) -> Vec<Batch> {
    let mut batches: Vec<Batch> = Vec::new();
    for (index, visible) in quads.iter().enumerate() {
        let quad = visible.quad;
        let state = DrawState { texture: quad.sprite.texture, filter: quad.sprite.filter, blend: quad.blend, mesh: quad.mesh };
        let index = index as u32;
        if let Some(batch) = batches.last_mut().filter(|batch| batch.state == state) {
            batch.instances.end = index + 1;
        } else {
            batches.push(Batch { state, instances: index..index + 1 });
        }
    }
    batches
}

pub(crate) struct ParticlePipelines3D {
    texture_layout: wgpu::BindGroupLayout,
    alpha: DebugPipeline,
    additive: DebugPipeline,
    mesh_alpha: DebugPipeline,
    mesh_additive: DebugPipeline,
    meshes: Mutex<HashMap<usize, (Weak<ParticleRenderMesh3D>, Arc<MeshBuffers>)>>,
}

struct MeshBuffers {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
}

impl MeshBuffers {
    fn new(gpu: &GpuDevice, mesh: &ParticleRenderMesh3D) -> Self {
        let vertices = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("particle_3d_mesh_vertices"), contents: bytemuck::cast_slice(mesh.vertices()), usage: wgpu::BufferUsages::VERTEX,
        });
        let indices = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("particle_3d_mesh_indices"), contents: bytemuck::cast_slice(mesh.indices()), usage: wgpu::BufferUsages::INDEX,
        });
        Self { vertices, indices, index_count: mesh.indices().len() as u32 }
    }
}

impl ParticlePipelines3D {
    fn new(gpu: &GpuDevice, sample_count: u32) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::include_wgsl!("../shaders/particle_3d.wgsl"));
        let texture_layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("particle_3d_sprite_layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("particle_3d_layout"), bind_group_layouts: &[Some(&texture_layout)], immediate_size: 0,
        });
        let instance_layout = Some(wgpu::VertexBufferLayout { array_stride: size_of::<Instance>() as u64, step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Uint32x3, 7 => Float32x4] });
        let mesh_layout = Some(wgpu::VertexBufferLayout { array_stride: size_of::<CookedVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &[
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 8 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 24, shader_location: 9 },
        ] });
        let billboard_buffers = [instance_layout.clone()];
        let mesh_buffers = [instance_layout, mesh_layout];
        let make = |label, blend, mesh| DebugPipeline::new(gpu, label, wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader, entry_point: Some(if mesh { "vs_mesh" } else { "vs_main" }), compilation_options: Default::default(),
                buffers: if mesh { &mesh_buffers } else { &billboard_buffers },
            },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual), stencil: Default::default(), bias: Default::default() }),
            multisample: wgpu::MultisampleState { count: sample_count.max(1), mask: !0, alpha_to_coverage_enabled: false },
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs_main"), compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba16Float, blend: Some(blend), write_mask: wgpu::ColorWrites::ALL })] }),
            multiview_mask: None,
            cache: None,
        });
        let additive_blend = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::SrcAlpha, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
        };
        let alpha = make("particle_3d_alpha", wgpu::BlendState::ALPHA_BLENDING, false);
        let additive = make("particle_3d_additive", additive_blend, false);
        let mesh_alpha = make("particle_3d_mesh_alpha", wgpu::BlendState::ALPHA_BLENDING, true);
        let mesh_additive = make("particle_3d_mesh_additive", additive_blend, true);
        Self { texture_layout, alpha, additive, mesh_alpha, mesh_additive, meshes: Mutex::default() }
    }
}

pub(crate) struct ParticleSubmission3D {
    pipelines: Arc<ParticlePipelines3D>,
    instances: Option<wgpu::Buffer>,
    batches: Vec<Batch>,
    textures: HashMap<u16, wgpu::BindGroup>,
    meshes: HashMap<usize, Arc<MeshBuffers>>,
    gpu_draws: Vec<GpuParticleSubmission3D>,
}

impl ParticleSubmission3D {
    pub(crate) fn has_additive(&self) -> bool {
        self.batches.iter().any(|batch| batch.state.blend == ParticleBlendMode::Additive)
            || self.gpu_draws.iter().any(|draw| draw.draw.blend == ParticleBlendMode::Additive)
    }

    pub(crate) fn prepare(
        frame: &ParticleDrawFrame3D, camera: &ExtractedCamera, view_proj: Mat4, gpu: &GpuDevice,
        sample_count: u32,
        pipelines: &mut [Option<Arc<ParticlePipelines3D>>; 2], textures: &mut Option<BindlessTextureTable>,
    ) -> Option<Self> {
        let quads = frame.sorted(camera.view, view_proj);
        if quads.is_empty() && frame.gpu_draws.is_empty() { return None; }
        let slot = usize::from(sample_count > 1);
        let count = if sample_count > 1 { 4 } else { 1 };
        let pipelines = Arc::clone(pipelines[slot].get_or_insert_with(|| Arc::new(ParticlePipelines3D::new(gpu, count))));
        let textures = textures.get_or_insert_with(|| BindlessTextureTable::new(gpu, 128));
        let instances = (!quads.is_empty()).then(|| {
            let instances: Vec<_> = quads.iter().map(Instance::from).collect();
            gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("particle_3d_instances"), contents: bytemuck::cast_slice(&instances), usage: wgpu::BufferUsages::VERTEX,
            })
        });
        let batches = batches(&quads);
        let mut groups = HashMap::new();
        let mut meshes = HashMap::new();
        let mut cached_meshes = pipelines.meshes.lock().expect("particle mesh cache poisoned");
        cached_meshes.retain(|_, (mesh, _)| mesh.strong_count() != 0);
        let make_group = |texture| gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("particle_3d_sprite"), layout: &pipelines.texture_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(textures.texture_view(texture)) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&textures.linear_clamp) },
            ],
        });
        for batch in &batches {
            if let Some(id) = batch.state.mesh {
                meshes.entry(id).or_insert_with(|| {
                    let mesh = &frame.meshes[id];
                    let (_, buffers) = cached_meshes.entry(Arc::as_ptr(mesh) as usize)
                        .or_insert_with(|| (Arc::downgrade(mesh), Arc::new(MeshBuffers::new(gpu, mesh))));
                    Arc::clone(buffers)
                });
            }
            groups.entry(batch.state.texture).or_insert_with(|| make_group(batch.state.texture));
        }
        drop(cached_meshes);
        let gpu_draws = frame.gpu_draws.iter().map(|draw| GpuParticleSubmission3D {
            bind_group: make_group(draw.sprite.texture),
            draw: draw.clone(),
        }).collect();
        Some(Self { pipelines, instances, batches, textures: groups, meshes, gpu_draws })
    }

    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, debug: &mut Option<&mut dyn FrameDebug3d>) -> bool {
        if let Some(instances_buf) = &self.instances {
            pass.set_vertex_buffer(0, instances_buf.slice(..));
            for batch in &self.batches {
                let mesh = batch.state.mesh.map(|id| &self.meshes[&id]);
                let pipeline = match (mesh.is_some(), batch.state.blend) {
                    (false, ParticleBlendMode::Alpha) => &self.pipelines.alpha,
                    (false, ParticleBlendMode::Additive) => &self.pipelines.additive,
                    (true, ParticleBlendMode::Alpha) => &self.pipelines.mesh_alpha,
                    (true, ParticleBlendMode::Additive) => &self.pipelines.mesh_additive,
                };
                pass.set_pipeline(&pipeline.raw);
                pass.set_bind_group(0, &self.textures[&batch.state.texture], &[]);
                let instances = (batch.instances.start, batch.instances.end);
                let (kind, label) = if let Some(mesh) = mesh {
                    pass.set_vertex_buffer(1, mesh.vertices.slice(..));
                    pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
                    (DebugEventKind::DrawIndexed { indices: (0, mesh.index_count), base_vertex: 0, instances }, "world mesh particle batch")
                } else {
                    (DebugEventKind::Draw { vertices: (0, 6), instances }, "world billboard batch")
                };
                if encode_draw(debug, pass, kind, "particle_3d", label, Some(pipeline), &["sprite texture", "sprite sampler"], None) {
                    return true;
                }
            }
        }
        for gpu_draw in &self.gpu_draws {
            let pipeline = match gpu_draw.draw.blend {
                ParticleBlendMode::Alpha => &self.pipelines.alpha,
                ParticleBlendMode::Additive => &self.pipelines.additive,
            };
            if gpu_draw.encode(pass, pipeline, debug) {
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests;
