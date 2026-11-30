//! Single process-wide `Arc<GpuDevice>` with Windows DX12 primary selection,
//! WARP software fallback for headless CI, and Bindless / BC7 capability probing.

use crate::GpuError;
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone, Copy, Debug)]
pub struct GpuDeviceConfig {
    pub prefer_dx12: bool,
    pub force_software_warp: bool,
    pub enable_validation: bool,
    pub disable_timestamp_query: bool,
}

impl Default for GpuDeviceConfig {
    fn default() -> Self {
        Self {
            prefer_dx12: cfg!(windows),
            force_software_warp: false,
            enable_validation: cfg!(debug_assertions),
            disable_timestamp_query: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct GpuCapabilities {
    pub adapter_name: String,
    pub backend: wgpu::Backend,
    pub is_software: bool,
    pub supports_bindless_textures: bool,
    pub supports_non_uniform_indexing: bool,
    pub supports_bc_compression: bool,
    pub supports_timestamp_query: bool,
    pub timestamp_query_disabled_by_config: bool,
    pub supports_multi_draw_indirect: bool,
    pub max_binding_array_elements: u32,
}

/// Process-wide shared GPU context (shared by all viewports, floating dock windows, and headless capture).
pub struct GpuDevice {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub caps: GpuCapabilities,
    pub(crate) particle_pipelines: Mutex<Option<Result<Arc<crate::particle_compute::Pipelines>, String>>>,
    pub(crate) particle_limits: OnceLock<(wgpu::DownlevelFlags, wgpu::Limits)>,
    pub(crate) particle_device_loss: Arc<OnceLock<String>>,
}

impl GpuDevice {
    pub(crate) fn particle_device_lost(&self) -> bool {
        if self.particle_device_loss.get().is_none() { return false; }
        if let Ok(mut pipelines) = self.particle_pipelines.try_lock() { pipelines.take(); }
        true
    }

    pub fn new_headless(config: GpuDeviceConfig) -> Result<Arc<Self>, GpuError> {
        pollster::block_on(Self::new_async(config, None))
    }

    pub fn new_for_surface(
        config: GpuDeviceConfig,
        window: Arc<winit::window::Window>,
    ) -> Result<(Arc<Self>, wgpu::Surface<'static>), GpuError> {
        let backends = select_backends(config);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let surface = instance
            .create_surface(window)
            .map_err(|e| GpuError::Surface(e.to_string()))?;
        let gpu = pollster::block_on(Self::init_with_instance(instance, config, Some(&surface)))?;
        Ok((gpu, surface))
    }

    pub fn create_surface(
        &self,
        window: Arc<winit::window::Window>,
    ) -> Result<wgpu::Surface<'static>, GpuError> {
        self.instance
            .create_surface(window)
            .map_err(|e| GpuError::Surface(e.to_string()))
    }

    async fn new_async(
        config: GpuDeviceConfig,
        compatible_surface: Option<&wgpu::Surface<'_>>,
    ) -> Result<Arc<Self>, GpuError> {
        let backends = select_backends(config);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        Self::init_with_instance(instance, config, compatible_surface).await
    }

    async fn init_with_instance(
        instance: wgpu::Instance,
        config: GpuDeviceConfig,
        compatible_surface: Option<&wgpu::Surface<'_>>,
    ) -> Result<Arc<Self>, GpuError> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: config.force_software_warp,
                compatible_surface,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|_| GpuError::NoAdapter)?;

        let info = adapter.get_info();
        let avail = adapter.features();
        let adapter_limits = adapter.limits();

        let want_bindless = avail.contains(wgpu::Features::TEXTURE_BINDING_ARRAY);
        let want_non_uniform = avail.contains(
            wgpu::Features::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING,
        );
        let want_bc = avail.contains(wgpu::Features::TEXTURE_COMPRESSION_BC);
        let want_ts = !config.disable_timestamp_query && avail.contains(wgpu::Features::TIMESTAMP_QUERY);
        let want_mdi = avail.contains(wgpu::Features::MULTI_DRAW_INDIRECT_COUNT);

        let mut required_features = avail & wgpu::Features::INDIRECT_FIRST_INSTANCE;
        if want_bindless {
            required_features |= wgpu::Features::TEXTURE_BINDING_ARRAY;
        }
        if want_non_uniform {
            required_features |=
                wgpu::Features::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING;
        }
        if want_bc {
            required_features |= wgpu::Features::TEXTURE_COMPRESSION_BC;
        }
        if want_ts {
            required_features |= wgpu::Features::TIMESTAMP_QUERY;
        }
        if want_mdi {
            required_features |= wgpu::Features::MULTI_DRAW_INDIRECT_COUNT;
        }

        let max_binding_array = if want_bindless {
            adapter_limits
                .max_sampled_textures_per_shader_stage
                .min(4096)
        } else {
            16
        };

        let default_limits = wgpu::Limits::default();
        let mut required_limits = wgpu::Limits {
            max_texture_dimension_2d: adapter_limits.max_texture_dimension_2d.min(8192),
            max_texture_array_layers: adapter_limits.max_texture_array_layers.min(512),
            max_storage_buffer_binding_size: adapter_limits
                .max_storage_buffer_binding_size
                .min(256 * 1024 * 1024),
            max_buffer_size: adapter_limits.max_buffer_size.min(512 * 1024 * 1024),
            max_storage_buffers_per_shader_stage: default_limits.max_storage_buffers_per_shader_stage.min(adapter_limits.max_storage_buffers_per_shader_stage),
            max_storage_textures_per_shader_stage: default_limits.max_storage_textures_per_shader_stage.min(adapter_limits.max_storage_textures_per_shader_stage),
            max_compute_workgroup_storage_size: default_limits.max_compute_workgroup_storage_size.min(adapter_limits.max_compute_workgroup_storage_size),
            max_compute_invocations_per_workgroup: default_limits.max_compute_invocations_per_workgroup.min(adapter_limits.max_compute_invocations_per_workgroup),
            max_compute_workgroup_size_x: default_limits.max_compute_workgroup_size_x.min(adapter_limits.max_compute_workgroup_size_x),
            max_compute_workgroup_size_y: default_limits.max_compute_workgroup_size_y.min(adapter_limits.max_compute_workgroup_size_y),
            max_compute_workgroup_size_z: default_limits.max_compute_workgroup_size_z.min(adapter_limits.max_compute_workgroup_size_z),
            max_compute_workgroups_per_dimension: default_limits.max_compute_workgroups_per_dimension.min(adapter_limits.max_compute_workgroups_per_dimension),
            ..default_limits
        };
        if want_bindless {
            required_limits.max_sampled_textures_per_shader_stage = max_binding_array;
            required_limits.max_binding_array_elements_per_shader_stage = max_binding_array;
        }

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("me-gpu-device"),
                required_features,
                required_limits,
                memory_hints: wgpu::MemoryHints::Performance,
                trace: wgpu::Trace::Off,
                experimental_features: wgpu::ExperimentalFeatures::disabled(),
            })
            .await
            .map_err(|e| GpuError::RequestDevice(e.to_string()))?;

        let caps = GpuCapabilities {
            adapter_name: info.name,
            backend: info.backend,
            is_software: info.device_type == wgpu::DeviceType::Cpu,
            supports_bindless_textures: want_bindless,
            supports_non_uniform_indexing: want_non_uniform,
            supports_bc_compression: want_bc,
            supports_timestamp_query: want_ts,
            timestamp_query_disabled_by_config: config.disable_timestamp_query,
            supports_multi_draw_indirect: want_mdi,
            max_binding_array_elements: max_binding_array,
        };

        tracing::info!(
            adapter = %caps.adapter_name,
            backend = ?caps.backend,
            bindless = caps.supports_bindless_textures,
            non_uniform = caps.supports_non_uniform_indexing,
            bc = caps.supports_bc_compression,
            "initialized single GpuDevice"
        );

        let particle_device_loss = Arc::new(OnceLock::new());
        let loss = Arc::clone(&particle_device_loss);
        device.set_device_lost_callback(move |reason, message| { let _ = loss.set(format!("{reason:?}: {message}")); });

        Ok(Arc::new(Self {
            instance,
            adapter,
            device,
            queue,
            caps,
            particle_pipelines: Mutex::new(None),
            particle_limits: OnceLock::new(),
            particle_device_loss,
        }))
    }
}

fn select_backends(config: GpuDeviceConfig) -> wgpu::Backends {
    if config.prefer_dx12 {
        wgpu::Backends::DX12 | wgpu::Backends::VULKAN
    } else {
        wgpu::Backends::PRIMARY
    }
}
