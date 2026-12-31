use super::*;
use crate::particle_compute::resolve_scopes;

pub(crate) struct Pipelines3D {
    pub layout: wgpu::BindGroupLayout,
    pub age: wgpu::ComputePipeline,
    pub scan: wgpu::ComputePipeline,
    pub compact: wgpu::ComputePipeline,
    pub budget: wgpu::ComputePipeline,
    pub spawn: wgpu::ComputePipeline,
    pub visible: wgpu::ComputePipeline,
    pub emit: wgpu::ComputePipeline,
    pub indirect: wgpu::ComputePipeline,
}

impl Pipelines3D {
    pub(crate) fn new(gpu: &GpuDevice) -> Result<Self, String> {
        let device = &gpu.device;
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-gpu 3D particle compute"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../particle_compute_3d.wgsl").into()),
        });
        let entries = std::array::from_fn::<_, 5, _>(|binding| wgpu::BindGroupLayoutEntry {
            binding: binding as u32,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: binding == 0 },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("particle 3D storage bindings"),
            entries: &entries,
        });
        let compute_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("particle 3D compute layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let make = |name| device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(name),
            layout: Some(&compute_layout),
            module: &shader,
            entry_point: Some(name),
            compilation_options: Default::default(),
            cache: None,
        });
        let result = Self {
            age: make("cs_age_and_integrate"),
            scan: make("cs_scan_blocks"),
            compact: make("cs_compact_survivors"),
            budget: make("cs_budget_and_spawn"),
            spawn: make("cs_spawn"),
            visible: make("cs_mark_visible"),
            emit: make("cs_build_quads_and_indirect"),
            indirect: make("cs_write_indirect"),
            layout,
        };
        resolve_scopes([internal.pop(), oom.pop(), validation.pop()])?;
        Ok(result)
    }
}
