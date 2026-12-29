//! Opt-in screenshots of the actual native swapchain image, before presentation.
use super::{copy_texture_and_map, readback_error, unpack_texture};
use crate::{GpuDevice, GpuError, wgpu};
use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use std::{fs::{self, OpenOptions}, io::{BufWriter, ErrorKind, Write}, path::PathBuf};
use winit::{event::{ElementState, WindowEvent}, keyboard::{KeyCode, PhysicalKey}};

pub struct NativeWindowCapture {
    directory: PathBuf,
    next_index: u64,
    pending: u32,
    frames_until_capture: u64,
}

impl NativeWindowCapture {
    /// Add COPY_SRC only when explicitly enabled and supported by this surface.
    pub fn configure(caps: &wgpu::SurfaceCapabilities, config: &mut wgpu::SurfaceConfiguration) -> Option<Self> {
        let directory = PathBuf::from(std::env::var_os("MENGINE_CAPTURE_DIR")?);
        if !directory.is_absolute() || !directory.is_dir() {
            tracing::warn!(path = %directory.display(), "MENGINE_CAPTURE_DIR must be an existing absolute directory");
            return None;
        }
        if !supports_capture(caps.usages, config.format) {
            tracing::warn!(format = ?config.format, "Native window surface does not support screenshot readback");
            return None;
        }
        config.usage |= wgpu::TextureUsages::COPY_SRC;
        let frames_until_capture = std::env::var_os("MENGINE_CAPTURE_FRAME").map_or(0, |value| {
            value.to_str().and_then(|s| s.parse::<u64>().ok()).filter(|n| *n > 0).unwrap_or_else(|| {
                tracing::warn!("MENGINE_CAPTURE_FRAME must be a positive integer; F12 remains available");
                0
            })
        });
        Some(Self { directory, next_index: 1, pending: 0, frames_until_capture })
    }

    /// Request one capture for each initial physical F12 press delivered to the host window.
    pub fn request_from_event(&mut self, event: &WindowEvent) -> bool {
        let WindowEvent::KeyboardInput { event, is_synthetic, .. } = event else { return false; };
        if !is_capture_press(event.physical_key, event.state, event.repeat, *is_synthetic) { return false; }
        self.pending = self.pending.saturating_add(1);
        true
    }

    // Count only rendered swapchain frames. A simultaneous F12 press shares this readback.
    fn take_request(&mut self) -> bool {
        let scheduled = self.frames_until_capture == 1;
        self.frames_until_capture = self.frames_until_capture.saturating_sub(1);
        if self.pending == 0 { return scheduled; }
        self.pending -= 1;
        true
    }

    /// Call after rendering to the surface texture, before handing it to present.
    /// No GPU work, pixel allocation or filesystem access occurs without a pending request.
    pub fn capture_if_requested(&mut self, gpu: &GpuDevice, texture: &wgpu::Texture) {
        if !self.take_request() { return; }
        let result = readback(gpu, texture).map_err(|error| error.to_string())
            .and_then(|pixels| self.save_png(&pixels, texture.width(), texture.height()));
        match result {
            Ok(path) => tracing::info!(path = %path.display(), "Captured native window frame"),
            Err(error) => tracing::warn!(%error, "Native window frame capture failed"),
        }
    }

    fn save_png(&mut self, rgba: &[u8], width: u32, height: u32) -> Result<PathBuf, String> {
        loop {
            let path = self.directory.join(format!("frame-{:04}.png", self.next_index));
            self.next_index = self.next_index.checked_add(1).ok_or("Screenshot sequence exhausted")?;
            let file = match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => file,
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(format!("{}: {error}", path.display())),
            };
            let write = || -> Result<(), String> {
                let mut writer = BufWriter::new(file);
                PngEncoder::new(&mut writer).write_image(rgba, width, height, ExtendedColorType::Rgba8)
                    .map_err(|error| error.to_string())?;
                writer.flush().map_err(|error| error.to_string())
            };
            if let Err(error) = write() {
                let _ = fs::remove_file(&path);
                return Err(format!("{}: {error}", path.display()));
            }
            return Ok(path);
        }
    }
}

fn is_capture_press(key: PhysicalKey, state: ElementState, repeat: bool, synthetic: bool) -> bool {
    key == PhysicalKey::Code(KeyCode::F12) && state == ElementState::Pressed && !repeat && !synthetic
}

fn supports_capture(usages: wgpu::TextureUsages, format: wgpu::TextureFormat) -> bool {
    usages.contains(wgpu::TextureUsages::COPY_SRC) && matches!(format,
        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb |
        wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb)
}

fn readback(gpu: &GpuDevice, texture: &wgpu::Texture) -> Result<Vec<u8>, GpuError> {
    let (width, height) = (texture.width(), texture.height());
    if !supports_capture(texture.usage(), texture.format()) {
        return Err(GpuError::Readback(format!("Surface texture {:?} cannot be captured", texture.format())));
    }
    let stride = width.checked_mul(4).and_then(|row| row.checked_next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT));
    let stride = stride.filter(|&row| width != 0 && height != 0 && u64::from(row) * u64::from(height) <= gpu.device.limits().max_buffer_size)
        .ok_or_else(|| GpuError::Readback(format!("Surface capture {width}×{height} exceeds device buffer limits")))?;
    let (buffer, completion) = copy_texture_and_map(gpu, texture, width, height, stride);
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).map_err(readback_error)?;
    pollster::block_on(completion).map_err(readback_error)?.map_err(readback_error)?;
    let mut rgba = unpack_texture(&buffer, width * 4, stride)?;
    if matches!(texture.format(), wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb) {
        for pixel in rgba.chunks_exact_mut(4) { pixel.swap(0, 2); }
    }
    Ok(rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_capture_requires_supported_surface_and_initial_f12_press() {
        let f12 = PhysicalKey::Code(KeyCode::F12);
        assert!(is_capture_press(f12, ElementState::Pressed, false, false));
        assert!(!is_capture_press(f12, ElementState::Pressed, true, false));
        assert!(!is_capture_press(f12, ElementState::Pressed, false, true));
        assert!(!is_capture_press(f12, ElementState::Released, false, false));
        assert!(!is_capture_press(PhysicalKey::Code(KeyCode::F11), ElementState::Pressed, false, false));

        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        assert!(!supports_capture(usage, wgpu::TextureFormat::Bgra8UnormSrgb));
        let usage = usage | wgpu::TextureUsages::COPY_SRC;
        assert!(supports_capture(usage, wgpu::TextureFormat::Bgra8UnormSrgb));
        assert!(supports_capture(usage, wgpu::TextureFormat::Rgba8Unorm));
        assert!(!supports_capture(usage, wgpu::TextureFormat::Rgba16Float));
    }

    #[test]
    fn native_capture_schedules_one_frame_and_preserves_queued_presses() {
        let mut capture = NativeWindowCapture { directory: PathBuf::new(), next_index: 1, pending: 0, frames_until_capture: 180 };
        assert!((1..180).all(|_| !capture.take_request()));
        assert!(capture.take_request());
        assert!(!capture.take_request());
        capture.frames_until_capture = 2;
        capture.pending = 3;
        assert!(capture.take_request());
        assert!(capture.take_request());
        assert_eq!(capture.pending, 1);
        assert!(capture.take_request());
        assert!(!capture.take_request());
    }

    #[test]
    fn native_capture_reads_padded_bgra_rows_as_rgba() {
        let gpu = GpuDevice::new_headless(Default::default()).unwrap();
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("native screenshot BGRA test"), size: super::super::extent(67, 3),
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        crate::OrderedQuadRenderer::clear_target(&mut encoder, &view, wgpu::Color::RED, None);
        gpu.queue.submit([encoder.finish()]);
        let pixels = readback(&gpu, &texture).unwrap();
        assert_eq!(pixels.len(), 67 * 3 * 4);
        assert!(pixels.chunks_exact(4).all(|pixel| pixel == [255, 0, 0, 255]));
    }

    #[test]
    fn native_capture_png_sequence_preserves_existing_files() {
        let directory = std::env::temp_dir().join(format!("mengine-capture-test-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&directory).unwrap();
        let first = directory.join("frame-0001.png");
        fs::write(&first, b"existing").unwrap();
        let mut capture = NativeWindowCapture { directory: directory.clone(), next_index: 1, pending: 0, frames_until_capture: 0 };
        let pixel = [17, 34, 51, 255];
        let second = capture.save_png(&pixel, 1, 1).unwrap();
        let third = capture.save_png(&pixel, 1, 1).unwrap();
        assert_eq!(second, directory.join("frame-0002.png"));
        assert_eq!(third, directory.join("frame-0003.png"));
        assert_eq!(fs::read(&first).unwrap(), b"existing");
        assert_eq!(image::open(second).unwrap().to_rgba8().as_raw(), &pixel);
        fs::remove_dir_all(directory).unwrap();
    }
}
