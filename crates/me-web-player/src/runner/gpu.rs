use std::sync::{Arc, Mutex};

use futures_channel::oneshot;
use me_gpu::{GpuDevice, GpuDeviceConfig, GpuError, wgpu};
use me_render::FrameTarget;
use serde_json::{Value, json};
use web_sys::{HtmlCanvasElement, Window};

use super::{BootFailure, BootOptions};

#[derive(Default)]
pub(super) struct DeviceIssues {
    pub lost: Option<String>,
    pub errors: Vec<String>,
}

pub(super) struct BrowserSurface {
    pub gpu: Arc<GpuDevice>,
    pub issues: Arc<Mutex<DeviceIssues>>,
    pub render_format: wgpu::TextureFormat,
    pub size: [u32; 2],
    pub css: [u32; 2],
    pub dpr: f64,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

impl BrowserSurface {
    pub async fn request(canvas: &HtmlCanvasElement, options: &BootOptions) -> Result<Self, BootFailure> {
        let config = GpuDeviceConfig { disable_timestamp_query: options.no_gpu_timestamps, ..Default::default() };
        let (gpu, surface) = GpuDevice::new_for_surface_async(config, wgpu::SurfaceTarget::Canvas(canvas.clone())).await.map_err(|error| {
            let code = if matches!(error, GpuError::NoAdapter) { "NoWebGpuAdapter" } else { "DeviceRequestFailed" };
            BootFailure::gpu(code, "gpu_init", error.to_string())
        })?;
        let issues = Arc::new(Mutex::new(DeviceIssues::default()));
        let errors = Arc::clone(&issues);
        gpu.device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            errors.lock().unwrap_or_else(std::sync::PoisonError::into_inner).errors.push(error.to_string());
            notify(&errors);
        }));
        let lost = Arc::clone(&issues);
        gpu.device.set_device_lost_callback(move |reason, message| {
            lost.lock().unwrap_or_else(std::sync::PoisonError::into_inner).lost = Some(format!("{reason:?}: {message}"));
            notify(&lost);
        });
        let config = surface.get_default_config(&gpu.adapter, 1, 1)
            .ok_or_else(|| BootFailure::gpu("DeviceRequestFailed", "gpu_init", "No supported canvas surface configuration"))?;
        let format = config.format.remove_srgb_suffix();
        if !matches!(format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm) {
            return Err(BootFailure::gpu("DeviceRequestFailed", "gpu_init", format!("Unsupported base surface format {format:?}")));
        }
        let render_format = format.add_srgb_suffix();
        let config = wgpu::SurfaceConfiguration { format, view_formats: vec![render_format], ..config };
        Ok(Self { gpu, issues, surface, config, render_format, size: [0, 0], css: [0, 0], dpr: 1.0 })
    }

    pub fn configure(&mut self, window: &Window, canvas: &HtmlCanvasElement, options: &BootOptions) {
        let css = options.size().unwrap_or_else(|| [canvas.client_width().max(0) as u32, canvas.client_height().max(0) as u32]);
        let raw_dpr = options.dpr.unwrap_or_else(|| if options.size().is_some() { 1.0 } else { window.device_pixel_ratio() });
        let dpr = if raw_dpr.is_finite() { raw_dpr.clamp(0.5, 4.0) } else { 1.0 };
        self.css = css;
        self.dpr = dpr;
        if css[0] == 0 || css[1] == 0 {
            self.size = [0, 0];
            return;
        }
        let limit = self.gpu.device.limits().max_texture_dimension_2d;
        let size = css.map(|value| (f64::from(value) * dpr).round().clamp(1.0, f64::from(limit)) as u32);
        if self.size != size {
            self.size = size;
            self.config.width = size[0];
            self.config.height = size[1];
            canvas.set_width(size[0]);
            canvas.set_height(size[1]);
            self.surface.configure(&self.gpu.device, &self.config);
        }
    }

    pub fn present(&self, stage: &'static str, draw: impl FnOnce(FrameTarget<'_>)) -> Result<bool, BootFailure> {
        if self.size[0] == 0 || self.size[1] == 0 {
            return Ok(false);
        }
        let (texture, reconfigure) = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) => (texture, false),
            wgpu::CurrentSurfaceTexture::Suboptimal(texture) => (texture, true),
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => return Ok(false),
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.gpu.device, &self.config);
                return Ok(false);
            }
            error => return Err(BootFailure::gpu("DeviceRequestFailed", stage, format!("Acquire canvas texture: {error:?}"))),
        };
        let view = texture.texture.create_view(&wgpu::TextureViewDescriptor { format: Some(self.render_format), ..Default::default() });
        draw(FrameTarget { color: &view, depth: None, size: self.size, format: self.render_format });
        self.gpu.queue.present(texture);
        if reconfigure {
            self.surface.configure(&self.gpu.device, &self.config);
        }
        Ok(true)
    }

    pub fn adapter_info(&self) -> Value {
        let info = self.gpu.adapter.get_info();
        let limits = self.gpu.device.limits();
        json!({
            "name": info.name, "vendor": info.vendor.to_string(), "architecture": "", "device": info.device.to_string(),
            "description": info.driver_info, "backend": "BrowserWebGpu", "is_fallback_adapter": self.gpu.caps.is_software,
            "supports_bindless_textures": self.gpu.caps.supports_bindless_textures,
            "supports_bc_compression": self.gpu.caps.supports_bc_compression,
            "supports_timestamp_query": self.gpu.caps.supports_timestamp_query,
            "slots_per_page": 1, "max_texture_dimension_2d": limits.max_texture_dimension_2d, "max_buffer_size": limits.max_buffer_size,
        })
    }

    pub fn surface_name(&self) -> &'static str {
        if self.config.format == wgpu::TextureFormat::Bgra8Unorm { "bgra8unorm" } else { "rgba8unorm" }
    }
}

fn notify(issues: &Arc<Mutex<DeviceIssues>>) {
    let issues = Arc::clone(issues);
    wasm_bindgen_futures::spawn_local(async move { super::hooks::on_gpu_event(&issues); });
}

pub(super) async fn submitted(gpu: &GpuDevice) -> Result<(), BootFailure> {
    let (send, receive) = oneshot::channel();
    gpu.queue.on_submitted_work_done(move || { let _ = send.send(()); });
    receive.await.map_err(|_| BootFailure::gpu("DeviceRequestFailed", "first_frame", "GPU submission callback cancelled"))
}
