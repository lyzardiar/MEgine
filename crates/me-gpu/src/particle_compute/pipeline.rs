use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParticleGpuFallback {
    CapabilityUnsupported, PipelineUnavailable, EmitterSlotLimitExceeded, BufferBudgetExceeded, AutoSmallThreshold, DeviceLost,
}

#[derive(Clone, Debug, Default)]
pub struct SimulatedGpuLimits {
    pub downlevel_flags: Option<wgpu::DownlevelFlags>,
    pub limits: Option<wgpu::Limits>,
    pub fail_pipeline_validation: bool,
}

#[derive(Clone, Debug)]
pub struct ParticleGpuOptions {
    pub disabled: bool,
    pub buffer_budget_bytes: u64,
    pub simulated: SimulatedGpuLimits,
    /// Exercises the portable vertex-buffer slicing path on devices that also support base-instance.
    pub force_zero_first_instance: bool,
}

impl Default for ParticleGpuOptions {
    fn default() -> Self {
        Self { disabled: false, buffer_budget_bytes: MAX_PARTICLE_POOL_BYTES, simulated: SimulatedGpuLimits::default(), force_zero_first_instance: false }
    }
}

#[derive(Clone, Debug)]
pub struct ParticleGpuSupport {
    pub adapter_name: String,
    pub backend: wgpu::Backend,
    pub is_software: bool,
    pub flags: wgpu::DownlevelFlags,
    pub limits: wgpu::Limits,
    pub indirect_first_instance: bool,
    pub fallback: Option<ParticleGpuFallback>,
    pub detail: Option<String>,
    pub last_allocation_error: Option<String>,
}

impl ParticleGpuSupport {
    pub fn probe(gpu: &GpuDevice, options: &ParticleGpuOptions) -> Self {
        let (actual_flags, actual) = gpu.particle_limits.get_or_init(|| (gpu.adapter.get_downlevel_capabilities().flags, gpu.device.limits()));
        let flags = *actual_flags & options.simulated.downlevel_flags.unwrap_or(*actual_flags);
        let mut limits = actual.clone();
        if let Some(injected) = &options.simulated.limits {
            limits.max_compute_workgroup_size_x = limits.max_compute_workgroup_size_x.min(injected.max_compute_workgroup_size_x);
            limits.max_compute_invocations_per_workgroup = limits.max_compute_invocations_per_workgroup.min(injected.max_compute_invocations_per_workgroup);
            limits.max_compute_workgroup_storage_size = limits.max_compute_workgroup_storage_size.min(injected.max_compute_workgroup_storage_size);
            limits.max_compute_workgroups_per_dimension = limits.max_compute_workgroups_per_dimension.min(injected.max_compute_workgroups_per_dimension);
            limits.max_storage_buffers_per_shader_stage = limits.max_storage_buffers_per_shader_stage.min(injected.max_storage_buffers_per_shader_stage);
            limits.max_storage_buffer_binding_size = limits.max_storage_buffer_binding_size.min(injected.max_storage_buffer_binding_size);
            limits.max_buffer_size = limits.max_buffer_size.min(injected.max_buffer_size);
        }
        let missing = if options.disabled { Some("GPU particle compute disabled by runtime configuration") }
            else if cfg!(target_arch = "wasm32") { Some("particle pipeline validation requires native blocking error scopes") }
            else if !flags.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS) { Some("COMPUTE_SHADERS") }
            else if !flags.contains(wgpu::DownlevelFlags::INDIRECT_EXECUTION) { Some("INDIRECT_EXECUTION") }
            else if limits.max_compute_workgroup_size_x < 64 { Some("max_compute_workgroup_size_x < 64") }
            else if limits.max_compute_invocations_per_workgroup < 64 { Some("max_compute_invocations_per_workgroup < 64") }
            else if limits.max_compute_workgroup_storage_size < 256 { Some("max_compute_workgroup_storage_size < 256 B") }
            else if limits.max_compute_workgroups_per_dimension < 4096 { Some("max_compute_workgroups_per_dimension < 4096") }
            else if limits.max_storage_buffers_per_shader_stage < 6 { Some("max_storage_buffers_per_shader_stage < 6") }
            else if limits.max_storage_buffer_binding_size < 32 * 1024 * 1024 { Some("max_storage_buffer_binding_size < 32 MiB") }
            else if limits.max_buffer_size < 64 * 1024 * 1024 { Some("max_buffer_size < 64 MiB") }
            else { None };
        let (fallback, detail) = if let Some(reason) = gpu.particle_device_loss.get() {
            (Some(ParticleGpuFallback::DeviceLost), Some(reason.clone()))
        } else if let Some(missing) = missing {
            (Some(ParticleGpuFallback::CapabilityUnsupported), Some(missing.to_owned()))
        } else if options.simulated.fail_pipeline_validation {
            (Some(ParticleGpuFallback::PipelineUnavailable), Some("injected particle compute validation failure".to_owned()))
        } else if let Some(Err(detail)) = &*gpu.particle_pipelines.lock().expect("particle pipeline cache lock") {
            (Some(ParticleGpuFallback::PipelineUnavailable), Some(detail.clone()))
        } else { (None, None) };
        Self { adapter_name: gpu.caps.adapter_name.clone(), backend: gpu.caps.backend, is_software: gpu.caps.is_software, flags, limits,
            indirect_first_instance: !options.force_zero_first_instance && gpu.device.features().contains(wgpu::Features::INDIRECT_FIRST_INSTANCE),
            fallback, detail, last_allocation_error: None }
    }
}

pub(crate) struct Pipelines {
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

impl Pipelines {
    pub(crate) fn new(gpu: &GpuDevice) -> Result<Self, String> {
        let device = &gpu.device;
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-gpu 2D particle compute"), source: wgpu::ShaderSource::Wgsl(include_str!("../particle_compute.wgsl").into()),
        });
        let entries = std::array::from_fn::<_, 5, _>(|binding| wgpu::BindGroupLayoutEntry {
            binding: binding as u32, visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: binding == 0 }, has_dynamic_offset: false, min_binding_size: None,
            },
            count: None,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("particle storage bindings"), entries: &entries });
        let compute_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("particle compute layout"), bind_group_layouts: &[Some(&layout)], immediate_size: 0,
        });
        let make = |name| device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(name), layout: Some(&compute_layout), module: &shader, entry_point: Some(name), compilation_options: Default::default(), cache: None,
        });
        let result = Self { age: make("cs_age_and_integrate"), scan: make("cs_scan_blocks"), compact: make("cs_compact_survivors"),
            budget: make("cs_budget_and_spawn"), spawn: make("cs_spawn"), visible: make("cs_mark_visible"), emit: make("cs_build_quads_and_indirect"),
            indirect: make("cs_write_indirect"), layout };
        resolve_scopes([internal.pop(), oom.pop(), validation.pop()])?;
        Ok(result)
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) fn resolve_scopes<const N: usize>(_: [impl std::future::Future<Output = Option<wgpu::Error>>; N]) -> Result<(), String> {
    Err("blocking particle error scopes unavailable on WebGPU".into())
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn resolve_scopes<const N: usize>(scopes: [impl std::future::Future<Output = Option<wgpu::Error>>; N]) -> Result<(), String> {
    let mut first = None;
    for scope in scopes {
        if let Some(error) = pollster::block_on(scope) { first.get_or_insert_with(|| error.to_string()); }
    }
    first.map_or(Ok(()), Err)
}
