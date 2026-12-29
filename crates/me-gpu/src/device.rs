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
    pub supports_msaa_4x: bool,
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

thread_local! {
    static SUBMIT_EPOCH: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

pub(crate) fn current_submit_epoch() -> u64 {
    SUBMIT_EPOCH.with(std::cell::Cell::get)
}

/// Submit encoded rendering work through the shared render queue boundary.
pub fn submit_render_commands(queue: &wgpu::Queue, commands: impl IntoIterator<Item = wgpu::CommandBuffer>) -> wgpu::SubmissionIndex {
    me_base::canvas_layout_probe::render_submit();
    let index = queue.submit(commands);
    SUBMIT_EPOCH.with(|epoch| epoch.set(epoch.get().wrapping_add(1)));
    index
}

impl GpuDevice {
    pub(crate) fn particle_device_lost(&self) -> bool {
        if self.particle_device_loss.get().is_none() { return false; }
        if let Ok(mut pipelines) = self.particle_pipelines.try_lock() { pipelines.take(); }
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_headless(config: GpuDeviceConfig) -> Result<Arc<Self>, GpuError> {
        pollster::block_on(Self::new_headless_async(config))
    }

    /// Reports completed headless startup stages in order: instance, adapter, device, capabilities.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_headless_profiled(config: GpuDeviceConfig, mut mark: impl FnMut(&'static str)) -> Result<Arc<Self>, GpuError> {
        let instance = create_instance(config);
        mark("instance");
        pollster::block_on(Self::init_with_instance(instance, config, None, false, mark))
    }

    pub async fn new_headless_async(config: GpuDeviceConfig) -> Result<Arc<Self>, GpuError> {
        Self::init_with_instance(create_instance(config), config, None, false, |_| {}).await
    }

    #[cfg(target_os = "android")]
    pub fn new_for_android_surface(config: GpuDeviceConfig, window: Arc<winit::window::Window>) -> Result<(Arc<Self>, wgpu::Surface<'static>), GpuError> {
        let open = |backend, window| pollster::block_on(async {
            let mut descriptor = wgpu::InstanceDescriptor { backends: backend, ..wgpu::InstanceDescriptor::new_without_display_handle() };
            // Android emulator Vulkan drivers can crash while applying debug names during device creation.
            descriptor.flags.remove(wgpu::InstanceFlags::DEBUG);
            let instance = wgpu::Instance::new(descriptor);
            let surface = instance.create_surface(window).map_err(|error| GpuError::Surface(error.to_string()))?;
            let gpu = Self::init_with_instance(instance, config, Some(&surface), backend == wgpu::Backends::VULKAN, |_| {}).await?;
            Ok((gpu, surface))
        });
        match open(wgpu::Backends::VULKAN, Arc::clone(&window)) {
            Ok(result) => Ok(result),
            Err(error) => {
                tracing::warn!(%error, "Android Vulkan unavailable; trying GLES");
                open(wgpu::Backends::GL, window).map_err(|gl| {
                    tracing::warn!(error = %gl, "Android GLES fallback unavailable");
                    match (&error, &gl) {
                        (GpuError::RequestDevice(_), GpuError::NoAdapter | GpuError::Surface(_)) => error,
                        _ => gl,
                    }
                })
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_for_surface(
        config: GpuDeviceConfig,
        window: Arc<winit::window::Window>,
    ) -> Result<(Arc<Self>, wgpu::Surface<'static>), GpuError> {
        pollster::block_on(Self::new_for_surface_async(config, window))
    }

    /// On the browser main thread, pass `wgpu::SurfaceTarget::Canvas(canvas)` and await the result.
    pub async fn new_for_surface_async<'window>(
        config: GpuDeviceConfig,
        target: impl Into<wgpu::SurfaceTarget<'window>>,
    ) -> Result<(Arc<Self>, wgpu::Surface<'window>), GpuError> {
        tracing::debug!("Creating graphics instance");
        let instance = create_instance(config);
        tracing::debug!("Creating presentation surface");
        let surface = instance.create_surface(target).map_err(|error| GpuError::Surface(error.to_string()))?;
        let gpu = Self::init_with_instance(instance, config, Some(&surface), false, |_| {}).await?;
        Ok((gpu, surface))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn create_surface(
        &self,
        window: Arc<winit::window::Window>,
    ) -> Result<wgpu::Surface<'static>, GpuError> {
        self.instance
            .create_surface(window)
            .map_err(|e| GpuError::Surface(e.to_string()))
    }

    async fn init_with_instance(
        instance: wgpu::Instance,
        config: GpuDeviceConfig,
        compatible_surface: Option<&wgpu::Surface<'_>>,
        try_default_power_preference: bool,
        mut mark: impl FnMut(&'static str),
    ) -> Result<Arc<Self>, GpuError> {
        let browser = cfg!(target_arch = "wasm32");
        let mobile = cfg!(target_os = "android");
        let options = wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: !browser && config.force_software_warp,
            compatible_surface,
            apply_limit_buckets: false,
        };
        tracing::debug!("Requesting graphics adapter");
        let adapter = match instance.request_adapter(&options).await {
            Ok(adapter) => Ok(adapter),
            Err(_) if browser || try_default_power_preference => instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::None, ..options }).await,
            Err(error) => Err(error),
        }.map_err(|error| {
            if mobile { tracing::warn!(%error, "Android GPU adapter request failed"); }
            GpuError::NoAdapter
        })?;
        mark("adapter");

        let info = adapter.get_info();
        let mobile_gl = mobile && info.backend == wgpu::Backend::Gl;
        if mobile && compatible_surface.is_some_and(|surface| surface.get_capabilities(&adapter).formats.is_empty()) {
            return Err(GpuError::NoAdapter);
        }
        let avail = adapter.features();
        let adapter_limits = adapter.limits();

        let want_non_uniform = !browser && !mobile_gl && avail.contains(
            wgpu::Features::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING,
        );
        let want_bindless = !browser && !mobile_gl && (!mobile || want_non_uniform)
            && avail.contains(wgpu::Features::TEXTURE_BINDING_ARRAY);
        let want_bc = avail.contains(wgpu::Features::TEXTURE_COMPRESSION_BC);
        let want_ts = !mobile_gl && !config.disable_timestamp_query && avail.contains(wgpu::Features::TIMESTAMP_QUERY);
        let want_mdi = !browser && !mobile_gl && avail.contains(wgpu::Features::MULTI_DRAW_INDIRECT_COUNT);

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
        if browser || mobile {
            required_features |= avail & (wgpu::Features::TEXTURE_COMPRESSION_ETC2 | wgpu::Features::TEXTURE_COMPRESSION_ASTC);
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
                .min(if mobile { adapter_limits.max_binding_array_elements_per_shader_stage } else { 4096 })
                .min(4096)
        } else if browser || mobile {
            1
        } else {
            16
        };

        let default_limits = wgpu::Limits::default();
        let mut required_limits = if mobile { android_limits(&adapter_limits) }
        else if browser { webgpu_limits(&adapter_limits) } else { wgpu::Limits {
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
        }};
        if want_bindless {
            required_limits.max_sampled_textures_per_shader_stage = max_binding_array;
            required_limits.max_binding_array_elements_per_shader_stage = max_binding_array;
        }

        tracing::debug!(backend = ?info.backend, "Requesting graphics device");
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
        mark("device");

        let color_msaa = adapter.get_texture_format_features(wgpu::TextureFormat::Rgba16Float).flags;
        let depth_msaa = adapter.get_texture_format_features(wgpu::TextureFormat::Depth32Float).flags;
        let supports_msaa_4x = info.device_type != wgpu::DeviceType::Cpu
            && info.backend != wgpu::Backend::Gl
            && color_msaa.contains(
                wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4
                    | wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE,
            )
            && depth_msaa.contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4);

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
            supports_msaa_4x,
            max_binding_array_elements: max_binding_array,
        };

        tracing::info!(
            adapter = %caps.adapter_name,
            backend = ?caps.backend,
            driver = %info.driver,
            driver_info = %info.driver_info,
            vendor = info.vendor,
            device_id = info.device,
            bindless = caps.supports_bindless_textures,
            non_uniform = caps.supports_non_uniform_indexing,
            bc = caps.supports_bc_compression,
            msaa_4x = caps.supports_msaa_4x,
            "initialized single GpuDevice"
        );

        let particle_device_loss = Arc::new(OnceLock::new());
        let loss = Arc::clone(&particle_device_loss);
        device.set_device_lost_callback(move |reason, message| { let _ = loss.set(format!("{reason:?}: {message}")); });
        mark("capabilities");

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

fn create_instance(config: GpuDeviceConfig) -> wgpu::Instance {
    instance_for_backends(select_backends(config))
}

fn instance_for_backends(backends: wgpu::Backends) -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor { backends, ..wgpu::InstanceDescriptor::new_without_display_handle() })
}

fn android_limits(adapter: &wgpu::Limits) -> wgpu::Limits {
    wgpu::Limits {
        max_texture_dimension_2d: 8192,
        max_storage_buffer_binding_size: 128 << 20,
        max_buffer_size: 256 << 20,
        ..wgpu::Limits::downlevel_defaults().using_resolution(adapter.clone()).using_alignment(adapter.clone())
    }.or_worse_values_from(adapter)
}

fn webgpu_limits(adapter: &wgpu::Limits) -> wgpu::Limits {
    let mut limits = wgpu::Limits {
        max_texture_dimension_2d: 8192,
        max_texture_array_layers: 256,
        max_storage_buffer_binding_size: 128 * 1024 * 1024,
        max_buffer_size: 256 * 1024 * 1024,
        ..wgpu::Limits::default().using_alignment(adapter.clone())
    }.or_worse_values_from(adapter);
    limits.zero_native_only();
    limits
}

#[cfg(target_arch = "wasm32")]
fn select_backends(_: GpuDeviceConfig) -> wgpu::Backends { wgpu::Backends::BROWSER_WEBGPU }

#[cfg(not(target_arch = "wasm32"))]
fn select_backends(config: GpuDeviceConfig) -> wgpu::Backends {
    if config.prefer_dx12 {
        wgpu::Backends::DX12 | wgpu::Backends::VULKAN
    } else {
        wgpu::Backends::PRIMARY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webgpu_limits_clamp_to_adapter_and_disable_native_limits() {
        let adapter = wgpu::Limits { max_texture_dimension_2d: 4096, max_texture_array_layers: 128,
            max_storage_buffer_binding_size: 64 << 20, max_buffer_size: 96 << 20, max_bind_groups: 3,
            min_uniform_buffer_offset_alignment: 512, min_storage_buffer_offset_alignment: 128,
            max_binding_array_elements_per_shader_stage: 32, ..Default::default() };
        let limits = webgpu_limits(&adapter);
        assert!(limits.check_limits(&adapter));
        assert_eq!((limits.max_texture_dimension_2d, limits.max_texture_array_layers, limits.max_bind_groups), (4096, 128, 3));
        assert_eq!((limits.max_buffer_size, limits.max_storage_buffer_binding_size), (96 << 20, 64 << 20));
        assert_eq!((limits.min_uniform_buffer_offset_alignment, limits.min_storage_buffer_offset_alignment), (512, 128));
        assert_eq!(limits.max_binding_array_elements_per_shader_stage, 0);
    }
}
