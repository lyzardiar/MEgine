//! Explicit offscreen capture. Browser mapping completes via the WebGPU callback.

use crate::{GpuDevice, GpuError, wgpu};
use futures_channel::oneshot;

#[cfg(not(target_arch = "wasm32"))]
mod native_window;
#[cfg(not(target_arch = "wasm32"))]
pub use native_window::NativeWindowCapture;

/// A separate RGBA8 sRGB render target for capture and regression checks.
pub struct OffscreenCaptureTarget {
    pub width: u32,
    pub height: u32,
    pub format: wgpu::TextureFormat,
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    padded_bytes_per_row: u32,
}

impl OffscreenCaptureTarget {
    pub fn new(gpu: &GpuDevice, width: u32, height: u32) -> Self {
        Self::try_new(gpu, width, height).expect("valid offscreen capture dimensions")
    }

    pub fn try_new(gpu: &GpuDevice, width: u32, height: u32) -> Result<Self, GpuError> {
        Self::with_format(gpu, width, height, wgpu::TextureFormat::Rgba8UnormSrgb)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn try_new_hdr(gpu: &GpuDevice, width: u32, height: u32) -> Result<Self, GpuError> {
        Self::with_format(gpu, width, height, wgpu::TextureFormat::Rgba16Float)
    }

    fn with_format(gpu: &GpuDevice, width: u32, height: u32, format: wgpu::TextureFormat) -> Result<Self, GpuError> {
        let limits = gpu.device.limits();
        let padded_bytes_per_row = width.checked_mul(texel_bytes(format)).and_then(|row| row.checked_next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT));
        let Some(padded_bytes_per_row) = padded_bytes_per_row.filter(|&row| width != 0 && height != 0
            && width.max(height) <= limits.max_texture_dimension_2d && u64::from(row) * u64::from(height) <= limits.max_buffer_size) else {
            return Err(GpuError::Readback(format!("offscreen target {width}×{height} exceeds device limits")));
        };
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-gpu-capture-target"), size: extent(width, height), mip_level_count: 1, sample_count: 1,
            dimension: wgpu::TextureDimension::D2, format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Ok(Self { width, height, format, texture, view, padded_bytes_per_row })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn readback_rgba8(&self, gpu: &GpuDevice) -> Result<Vec<u8>, GpuError> {
        if !matches!(self.format, wgpu::TextureFormat::Rgba8UnormSrgb | wgpu::TextureFormat::Rgba8Unorm) {
            return Err(readback_error("expected RGBA8 capture"));
        }
        self.readback(gpu)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn readback_rgba16f(&self, gpu: &GpuDevice) -> Result<Vec<u8>, GpuError> {
        if self.format != wgpu::TextureFormat::Rgba16Float { return Err(readback_error("expected RGBA16F capture")); }
        self.readback(gpu)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn readback(&self, gpu: &GpuDevice) -> Result<Vec<u8>, GpuError> {
        let (buffer, completion) = self.copy_and_map(gpu);
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).map_err(readback_error)?;
        pollster::block_on(completion).map_err(readback_error)?.map_err(readback_error)?;
        self.unpack(&buffer)
    }

    /// Returns row-major RGBA8. Every request owns its staging buffer, including when canceled.
    pub async fn readback_rgba8_async(&self, gpu: &GpuDevice) -> Result<Vec<u8>, GpuError> {
        if !matches!(self.format, wgpu::TextureFormat::Rgba8UnormSrgb | wgpu::TextureFormat::Rgba8Unorm) {
            return Err(readback_error("expected RGBA8 capture"));
        }
        let (buffer, completion) = self.copy_and_map(gpu);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let device = gpu.device.clone();
            let (send, poll) = oneshot::channel();
            std::thread::Builder::new().name("me-gpu-readback".into()).spawn(move || {
                let _ = send.send(device.poll(wgpu::PollType::wait_indefinitely()));
            }).map_err(readback_error)?;
            poll.await.map_err(readback_error)?.map_err(readback_error)?;
        }
        completion.await.map_err(readback_error)?.map_err(readback_error)?;
        self.unpack(&buffer)
    }

    fn copy_and_map(&self, gpu: &GpuDevice) -> (wgpu::Buffer, oneshot::Receiver<Result<(), wgpu::BufferAsyncError>>) {
        copy_texture_and_map(gpu, &self.texture, self.width, self.height, self.padded_bytes_per_row)
    }

    fn unpack(&self, buffer: &wgpu::Buffer) -> Result<Vec<u8>, GpuError> {
        unpack_texture(buffer, self.width * texel_bytes(self.format), self.padded_bytes_per_row)
    }
}

fn copy_texture_and_map(gpu: &GpuDevice, texture: &wgpu::Texture, width: u32, height: u32, padded_bytes_per_row: u32) -> (wgpu::Buffer, oneshot::Receiver<Result<(), wgpu::BufferAsyncError>>) {
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("me-gpu-capture-readback"), size: u64::from(padded_bytes_per_row) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("me-gpu-capture-copy") });
    encoder.copy_texture_to_buffer(texture.as_image_copy(), wgpu::TexelCopyBufferInfo {
        buffer: &buffer,
        layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded_bytes_per_row), rows_per_image: Some(height) },
    }, extent(width, height));
    gpu.queue.submit([encoder.finish()]);
    let (send, complete) = oneshot::channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| { let _ = send.send(result); });
    (buffer, complete)
}

fn unpack_texture(buffer: &wgpu::Buffer, row_bytes: u32, padded_bytes_per_row: u32) -> Result<Vec<u8>, GpuError> {
    let mapped = buffer.slice(..).get_mapped_range().map_err(readback_error)?;
    let rgba = tight_rgba8(&mapped, row_bytes as usize, padded_bytes_per_row as usize);
    drop(mapped);
    buffer.unmap();
    Ok(rgba)
}

fn extent(width: u32, height: u32) -> wgpu::Extent3d { wgpu::Extent3d { width, height, depth_or_array_layers: 1 } }
fn texel_bytes(format: wgpu::TextureFormat) -> u32 { if format == wgpu::TextureFormat::Rgba16Float { 8 } else { 4 } }
fn readback_error(error: impl std::fmt::Debug) -> GpuError { GpuError::Readback(format!("{error:?}")) }

fn tight_rgba8(mapped: &[u8], row_bytes: usize, stride: usize) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(mapped.len() / stride * row_bytes);
    for row in mapped.chunks_exact(stride) { rgba.extend_from_slice(&row[..row_bytes]); }
    rgba
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn webgpu_readback_removes_each_rows_padding() {
        let mut padded = vec![240; 3 * 256];
        let mut expected = Vec::new();
        for (y, row) in padded.chunks_exact_mut(256).enumerate() {
            for (x, byte) in row[..12].iter_mut().enumerate() { *byte = (y * 12 + x) as u8; }
            expected.extend_from_slice(&row[..12]);
        }
        assert_eq!(tight_rgba8(&padded, 12, 256), expected);
    }

    #[test]
    fn webgpu_async_readback_returns_tight_rgba8_from_a_real_offscreen_target() {
        let gpu = GpuDevice::new_headless(Default::default()).unwrap();
        assert!(OffscreenCaptureTarget::try_new(&gpu, 0, 3).is_err());
        let target = OffscreenCaptureTarget::try_new(&gpu, 67, 3).unwrap();
        assert_eq!(target.padded_bytes_per_row, 512);
        assert_eq!(target.format, wgpu::TextureFormat::Rgba8UnormSrgb);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        crate::OrderedQuadRenderer::clear_target(&mut encoder, &target.view, wgpu::Color { r: 1.0, g: 0.0, b: 0.0, a: 1.0 }, None);
        gpu.queue.submit([encoder.finish()]);
        let pixels = pollster::block_on(target.readback_rgba8_async(&gpu)).unwrap();
        assert_eq!(pixels.len(), 67 * 3 * 4);
        assert!(pixels.chunks_exact(4).all(|pixel| pixel == [255, 0, 0, 255]));
        assert_eq!(target.readback_rgba8(&gpu).unwrap(), pixels);

        let mut textures = crate::BindlessTextureTable::new(&gpu, 16);
        let renderer = crate::OrderedQuadRenderer::new(&gpu, target.format, &textures);
        let mut atlas = crate::GlyphAtlas::new(&gpu, 32);
        let glyph = atlas.allocate_and_upload(&gpu, 2, 2, &[255, 255, 255, 128].repeat(4)).unwrap();
        let [u0, v0] = glyph.uv_min;
        let [u1, v1] = glyph.uv_max;
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        renderer.render(&gpu, &mut encoder, &mut textures, crate::OrderedQuadPass {
            target: &target.view, space: crate::OrderedQuadSpace::Screen([67, 3]),
            quads: &[crate::OrderedQuad::glyph([0.0, 0.0, 8.0, 3.0], [u0, v0, u1, v1], [1.0; 4], None)],
            glyph_atlas: Some(&atlas), clear: Some(wgpu::Color::BLACK),
        });
        gpu.queue.submit([encoder.finish()]);
        let pixels = pollster::block_on(target.readback_rgba8_async(&gpu)).unwrap();
        let center = &pixels[(67 + 4) * 4..(67 + 4) * 4 + 4];
        assert!(center[..3].iter().all(|value| (187..=189).contains(value)), "glyph alpha should blend in linear light: {center:?}");
        assert_eq!(&pixels[(67 + 15) * 4..(67 + 15) * 4 + 4], &[0, 0, 0, 255]);
    }

    #[test]
    fn rgba8_readback_accepts_unorm_and_rejects_hdr() {
        let gpu = GpuDevice::new_headless(Default::default()).unwrap();
        let unorm = OffscreenCaptureTarget::with_format(&gpu, 2, 1, wgpu::TextureFormat::Rgba8Unorm).unwrap();
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        crate::OrderedQuadRenderer::clear_target(&mut encoder, &unorm.view, wgpu::Color { r: 0.0, g: 1.0, b: 0.0, a: 1.0 }, None);
        gpu.queue.submit([encoder.finish()]);
        let sync_bytes = unorm.readback_rgba8(&gpu).unwrap();
        assert_eq!(sync_bytes, [0, 255, 0, 255, 0, 255, 0, 255]);
        assert_eq!(pollster::block_on(unorm.readback_rgba8_async(&gpu)).unwrap(), sync_bytes);
        assert!(unorm.readback_rgba16f(&gpu).is_err());

        let hdr = OffscreenCaptureTarget::try_new_hdr(&gpu, 2, 1).unwrap();
        assert!(hdr.readback_rgba8(&gpu).is_err());
        assert!(pollster::block_on(hdr.readback_rgba8_async(&gpu)).is_err());
    }
}
