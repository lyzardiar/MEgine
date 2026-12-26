use super::{ParticleDrawFrame3D, VisibleQuad};
use crate::{extract::ExtractedCamera, pbr_pipeline::frame_debug_3d::{DebugEventKind, DebugPipeline, FrameDebug3d, encode_draw}};
use me_base::Mat4;
use me_gpu::{BindlessTextureTable, GpuDevice, QuadFilter, wgpu::{self, util::DeviceExt}};
use me_vfx::ParticleBlendMode;
use std::{collections::HashMap, ops::Range, sync::Arc};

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
}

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
            color: visible.quad.color, uv_rect, uv_clamp, nearest }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DrawState {
    texture: u16,
    filter: QuadFilter,
    blend: ParticleBlendMode,
}

struct Batch {
    state: DrawState,
    instances: Range<u32>,
}

fn batches(quads: &[VisibleQuad<'_>]) -> Vec<Batch> {
    let mut batches: Vec<Batch> = Vec::new();
    for (index, visible) in quads.iter().enumerate() {
        let quad = visible.quad;
        let state = DrawState { texture: quad.sprite.texture, filter: quad.sprite.filter, blend: quad.blend };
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
        let make = |label, blend| DebugPipeline::new(gpu, label, wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader, entry_point: Some("vs_main"), compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: size_of::<Instance>() as u64, step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Uint32x3] })],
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
        let alpha = make("particle_3d_alpha", wgpu::BlendState::ALPHA_BLENDING);
        let additive = make("particle_3d_additive", wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::SrcAlpha, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
        });
        Self { texture_layout, alpha, additive }
    }
}

pub(crate) struct ParticleSubmission3D {
    pipelines: Arc<ParticlePipelines3D>,
    instances: wgpu::Buffer,
    batches: Vec<Batch>,
    textures: HashMap<u16, wgpu::BindGroup>,
}

impl ParticleSubmission3D {
    pub(crate) fn has_additive(&self) -> bool { self.batches.iter().any(|batch| batch.state.blend == ParticleBlendMode::Additive) }

    pub(crate) fn prepare(
        frame: &ParticleDrawFrame3D, camera: &ExtractedCamera, view_proj: Mat4, gpu: &GpuDevice,
        sample_count: u32,
        pipelines: &mut [Option<Arc<ParticlePipelines3D>>; 2], textures: &mut Option<BindlessTextureTable>,
    ) -> Option<Self> {
        let quads = frame.sorted(camera.view, view_proj);
        if quads.is_empty() { return None; }
        let slot = usize::from(sample_count > 1);
        let count = if sample_count > 1 { 4 } else { 1 };
        let pipelines = Arc::clone(pipelines[slot].get_or_insert_with(|| Arc::new(ParticlePipelines3D::new(gpu, count))));
        let textures = textures.get_or_insert_with(|| BindlessTextureTable::new(gpu, 128));
        let instances: Vec<_> = quads.iter().map(Instance::from).collect();
        let instances = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("particle_3d_instances"), contents: bytemuck::cast_slice(&instances), usage: wgpu::BufferUsages::VERTEX,
        });
        let batches = batches(&quads);
        let mut groups = HashMap::new();
        for batch in &batches {
            groups.entry(batch.state.texture).or_insert_with(|| gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("particle_3d_sprite"), layout: &pipelines.texture_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(textures.texture_view(batch.state.texture)) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&textures.linear_clamp) },
                ],
            }));
        }
        Some(Self { pipelines, instances, batches, textures: groups })
    }

    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, debug: &mut Option<&mut dyn FrameDebug3d>) -> bool {
        pass.set_vertex_buffer(0, self.instances.slice(..));
        for batch in &self.batches {
            let pipeline = match batch.state.blend {
                ParticleBlendMode::Alpha => &self.pipelines.alpha,
                ParticleBlendMode::Additive => &self.pipelines.additive,
            };
            pass.set_pipeline(&pipeline.raw);
            pass.set_bind_group(0, &self.textures[&batch.state.texture], &[]);
            let kind = DebugEventKind::Draw { vertices: (0, 6), instances: (batch.instances.start, batch.instances.end) };
            if encode_draw(debug, pass, kind, "particle_3d", "world billboard batch", Some(pipeline), &["sprite texture", "sprite sampler"], None) {
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests;
