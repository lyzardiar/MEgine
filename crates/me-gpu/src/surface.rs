//! WebGPU canvas configuration with an sRGB attachment view for linear blending.

use crate::{GpuDevice, GpuError, wgpu};

pub struct SrgbSurfaceConfig {
    pub config: wgpu::SurfaceConfiguration,
    pub render_format: wgpu::TextureFormat,
}

impl SrgbSurfaceConfig {
    pub fn new(gpu: &GpuDevice, surface: &wgpu::Surface<'_>, size: [u32; 2]) -> Result<Self, GpuError> {
        Self::from_capabilities(&surface.get_capabilities(&gpu.adapter), size, gpu.device.limits().max_texture_dimension_2d)
    }

    pub fn from_capabilities(caps: &wgpu::SurfaceCapabilities, [width, height]: [u32; 2], limit: u32) -> Result<Self, GpuError> {
        if width == 0 || height == 0 || width.max(height) > limit {
            return Err(GpuError::Surface(format!("canvas size {width}×{height} is outside 1..={limit}")));
        }
        let format = caps.formats.iter().map(wgpu::TextureFormat::remove_srgb_suffix)
            .find(|format| matches!(format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm))
            .ok_or_else(|| GpuError::Surface("no RGBA8/BGRA8 canvas format".into()))?;
        let render_format = format.add_srgb_suffix();
        Ok(Self { config: wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT, format, width, height,
            present_mode: wgpu::PresentMode::Fifo, desired_maximum_frame_latency: 2,
            alpha_mode: wgpu::CompositeAlphaMode::Opaque, color_space: wgpu::SurfaceColorSpace::Srgb,
            view_formats: vec![render_format],
        }, render_format })
    }

    pub fn create_view(&self, frame: &wgpu::SurfaceTexture) -> wgpu::TextureView {
        frame.texture.create_view(&wgpu::TextureViewDescriptor { format: Some(self.render_format), ..Default::default() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webgpu_surface_uses_unorm_storage_and_an_srgb_view() {
        for (native, srgb) in [(wgpu::TextureFormat::Bgra8Unorm, wgpu::TextureFormat::Bgra8UnormSrgb),
            (wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureFormat::Rgba8UnormSrgb)] {
            for advertised in [native, srgb] {
                let caps = wgpu::SurfaceCapabilities { formats: vec![advertised], ..Default::default() };
                let surface = SrgbSurfaceConfig::from_capabilities(&caps, [800, 540], 8192).unwrap();
                assert_eq!(surface.config.format, native);
                assert_eq!(surface.config.view_formats, [srgb]);
                assert_eq!(surface.render_format, srgb);
                assert_eq!(surface.config.alpha_mode, wgpu::CompositeAlphaMode::Opaque);
                assert_eq!(surface.config.color_space, wgpu::SurfaceColorSpace::Srgb);
                assert_eq!(surface.config.present_mode, wgpu::PresentMode::Fifo);
                assert!(SrgbSurfaceConfig::from_capabilities(&caps, [0, 54], 8192).is_err());
            }
        }
    }
}
