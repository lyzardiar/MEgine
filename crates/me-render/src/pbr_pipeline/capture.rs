//! Render the production scene and Canvas into the same offscreen sRGB target on both hosts.

use super::SceneRenderer;
#[cfg(not(target_arch = "wasm32"))]
use crate::CanvasOverlay;
use crate::{CanvasDraw, Frame2dStats, FrameTarget, frame_2d::CanvasPaint, extract::ExtractedScene};
use me_gpu::{GpuError, OffscreenCaptureTarget};

#[derive(Clone, Debug)]
pub struct CaptureStats {
    pub width: u32,
    pub height: u32,
    pub mean_luma: f32,
    pub clipped_white_ratio: f32,
    pub dark_pixel_ratio: f32,
    pub draw_count: usize,
    pub frame_2d: Frame2dStats,
}

impl SceneRenderer {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn render_headless_capture(&mut self, scene: &ExtractedScene, width: u32, height: u32) -> Result<(Vec<u8>, CaptureStats), GpuError> {
        self.render_headless_capture_with_canvas(scene, width, height, CanvasOverlay::default())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn render_headless_capture_with_canvas(&mut self, scene: &ExtractedScene, width: u32, height: u32, canvas: CanvasOverlay<'_>) -> Result<(Vec<u8>, CaptureStats), GpuError> {
        self.capture_composed_frame(scene, [width, height], CanvasPaint::Overlay(canvas))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn render_headless_capture_with_draws(&mut self, scene: &ExtractedScene, width: u32, height: u32, canvas: CanvasDraw<'_>) -> Result<(Vec<u8>, CaptureStats), GpuError> {
        self.capture_composed_frame(scene, [width, height], CanvasPaint::Ordered(canvas))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn capture_composed_frame(&mut self, scene: &ExtractedScene, size: [u32; 2], canvas: CanvasPaint<'_>) -> Result<(Vec<u8>, CaptureStats), GpuError> {
        let (target, frame_2d) = self.render_capture_target(scene, size, canvas)?;
        let rgba = target.readback_rgba8(&self.gpu)?;
        let stats = summarize(&rgba, size, scene.draws.len(), frame_2d);
        Ok((rgba, stats))
    }

    /// Capture the current scene without advancing simulation or drawing through the browser compositor.
    pub async fn render_headless_capture_with_draws_async(&mut self, scene: &ExtractedScene, width: u32, height: u32, canvas: CanvasDraw<'_>) -> Result<(Vec<u8>, CaptureStats), GpuError> {
        let size = [width, height];
        let (target, frame_2d) = self.render_capture_target(scene, size, CanvasPaint::Ordered(canvas))?;
        let rgba = target.readback_rgba8_async(&self.gpu).await?;
        let stats = summarize(&rgba, size, scene.draws.len(), frame_2d);
        Ok((rgba, stats))
    }

    fn render_capture_target(&mut self, scene: &ExtractedScene, size: [u32; 2], canvas: CanvasPaint<'_>) -> Result<(OffscreenCaptureTarget, Frame2dStats), GpuError> {
        let target = OffscreenCaptureTarget::try_new(&self.gpu, size[0], size[1])?;
        let stats = self.render_composed_frame(scene, FrameTarget { color: &target.view, depth: None, size, format: target.format }, canvas);
        Ok((target, stats))
    }
}

fn summarize(rgba: &[u8], [width, height]: [u32; 2], draw_count: usize, frame_2d: Frame2dStats) -> CaptureStats {
    let pixel_count = rgba.len() / 4;
    let mut luma_sum = 0.0f64;
    let mut clipped = 0usize;
    let mut dark = 0usize;
    for [r, g, b, _] in rgba.as_chunks::<4>().0.iter().copied() {
        let luma = (0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32) / 255.0;
        luma_sum += luma as f64;
        clipped += usize::from(r >= 252 && g >= 252 && b >= 252);
        dark += usize::from(luma < 0.03);
    }
    CaptureStats { width, height, mean_luma: (luma_sum / pixel_count as f64) as f32, clipped_white_ratio: clipped as f32 / pixel_count as f32,
        dark_pixel_ratio: dark as f32 / pixel_count as f32, draw_count, frame_2d }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use me_gpu::{GpuDevice, OrderedPrimitive, OrderedQuad, wgpu};

    #[test]
    fn webgpu_bgra_renderer_can_capture_rgba_with_its_canvas() {
        let gpu = GpuDevice::new_headless(Default::default()).unwrap();
        let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Bgra8UnormSrgb);
        let mut scene = ExtractedScene::default();
        scene.camera.projection = crate::CameraProjection::Perspective;
        let quad = OrderedPrimitive::Quad(OrderedQuad::solid([0.0, 0.0, 67.0, 6.0], [1.0, 0.0, 0.0, 1.0], 0.0, None));
        let draws = CanvasDraw { primitives: &[quad], glyph_atlas: None };
        let (rgba, stats) = renderer.render_headless_capture_with_draws(&scene, 67, 6, draws).unwrap();
        assert_eq!((stats.width, stats.height, rgba.len()), (67, 6, 67 * 6 * 4));
        assert_eq!(&rgba[(67 + 4) * 4..(67 + 4) * 4 + 4], &[255, 0, 0, 255]);
    }
}
