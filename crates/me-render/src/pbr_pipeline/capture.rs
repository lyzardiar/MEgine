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

impl crate::CameraStackMember2D {
    pub fn extracted_camera(&self) -> crate::ExtractedCamera { self.camera }
}

impl crate::CameraStackFrameStats2D {
    /// Aggregate submission counters for callers that expose a single Game frame total.
    pub fn frame_2d(&self) -> Frame2dStats {
        let mut total = Frame2dStats::default();
        let add_quads = |total: &mut me_gpu::OrderedQuadStats, stats: me_gpu::OrderedQuadStats| {
            total.quads += stats.quads;
            total.batches += stats.batches;
        };
        let add_effects = |total: &mut me_gpu::CanvasEffectStats, stats: me_gpu::CanvasEffectStats| {
            total.coverage_samples += stats.coverage_samples;
            total.temporary_bytes = total.temporary_bytes.max(stats.temporary_bytes);
            total.coverage_hosts += stats.coverage_hosts;
            total.empty_hosts += stats.empty_hosts;
            total.budget_bypassed_hosts += stats.budget_bypassed_hosts;
            total.color_layers += stats.color_layers;
            total.passes += stats.passes;
        };
        for member in &self.members {
            let frame = member.world;
            total.gpu_particle_indirect |= frame.gpu_particle_indirect;
            if let Some(geometry) = frame.geometry {
                total.geometry.get_or_insert_with(Default::default).accumulate(geometry);
            }
            add_quads(&mut total.world, frame.world);
            total.tilemap.visible_chunks += frame.tilemap.visible_chunks;
            total.tilemap.culled_chunks += frame.tilemap.culled_chunks;
            total.tilemap.uploaded_chunks += frame.tilemap.uploaded_chunks;
            total.tilemap.quads += frame.tilemap.quads;
            total.tilemap.batches += frame.tilemap.batches;
            total.tilemap.sampling.source += frame.tilemap.sampling.source;
            total.tilemap.sampling.atlas += frame.tilemap.sampling.atlas;
            total.tilemap.sampling.source_fallback += frame.tilemap.sampling.source_fallback;
            total.tilemap.sampling.missing += frame.tilemap.sampling.missing;
            total.lighting.active_lights += frame.lighting.active_lights;
            total.lighting.lightmap_slices += frame.lighting.lightmap_slices;
            total.lighting.lightmap_stride = total.lighting.lightmap_stride.max(frame.lighting.lightmap_stride);
            total.lighting.matched_layers |= frame.lighting.matched_layers;
            total.lighting.preview = frame.lighting.preview;
            add_quads(&mut total.overlay, frame.overlay);
            add_effects(&mut total.canvas_effects, frame.canvas_effects);
            for canvas in [member.world_canvas, member.camera_canvas] {
                add_quads(&mut total.overlay, canvas.draws);
                add_effects(&mut total.canvas_effects, canvas.effects);
            }
        }
        add_quads(&mut total.overlay, self.overlay.draws);
        add_effects(&mut total.canvas_effects, self.overlay.effects);
        total
    }
}

impl SceneRenderer {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn render_headless_camera_stack_2d(&mut self, input: crate::CameraStackDrawInput2D<'_>) -> Result<(Vec<u8>, CaptureStats), String> {
        let plan_target = input.plan.target();
        let [width, height] = plan_target.size;
        let target = OffscreenCaptureTarget::try_new(&self.gpu, width, height).map_err(|error| error.to_string())?;
        let depth = plan_target.has_depth.then(|| self.gpu.device.create_texture(&me_gpu::wgpu::TextureDescriptor {
            label: Some("camera stack capture depth"), size: me_gpu::wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: me_gpu::wgpu::TextureDimension::D2,
            format: me_gpu::wgpu::TextureFormat::Depth32Float,
            usage: me_gpu::wgpu::TextureUsages::RENDER_ATTACHMENT | me_gpu::wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[],
        }).create_view(&Default::default()));
        let stats = self.render_camera_stack_2d(input, FrameTarget { color: &target.view, depth: depth.as_ref(), size: plan_target.size, format: target.format })
            .map_err(|error| error.to_string())?;
        let rgba = target.readback_rgba8(&self.gpu).map_err(|error| error.to_string())?;
        let stats = summarize(&rgba, plan_target.size, input.scene.draws.len(), stats.frame_2d());
        Ok((rgba, stats))
    }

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
    use crate::{AntiAliasingMode, CameraClearFlags, CameraProjection};
    use me_gpu::{GpuDevice, OrderedPrimitive, OrderedQuad, wgpu};

    #[test]
    fn webgpu_bgra_renderer_can_capture_rgba_with_its_canvas() {
        const SIZE: [u32; 2] = [67, 6];
        const PROBE_X: [u32; 2] = [4, 62];
        const BGRA: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8UnormSrgb;
        let [width, height] = SIZE;
        let gpu = GpuDevice::new_headless(Default::default()).unwrap();
        let bgra_usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
        if !gpu.adapter.get_texture_format_features(BGRA).allowed_usages.contains(bgra_usage) {
            eprintln!("BGRA capture regression skipped: the adapter cannot render and copy BGRA sRGB");
            return;
        }
        let make_target = |label, format, usage| gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label), size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage, view_formats: &[],
        });
        let color = make_target("BGRA viewport", BGRA, bgra_usage);
        let view = color.create_view(&Default::default());
        let depth = make_target("BGRA viewport depth", wgpu::TextureFormat::Depth32Float,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING).create_view(&Default::default());
        let pixels = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("BGRA viewport pixels"), size: 8, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
        });
        let mut renderer = SceneRenderer::new(gpu.clone(), BGRA);
        let mut scene = ExtractedScene::default();
        scene.camera.projection = CameraProjection::Perspective;
        scene.camera.clear_flags = CameraClearFlags::SolidColor;
        scene.camera.clear_color = [0.0, 1.0, 0.0, 1.0];
        scene.env.bloom_enabled = false;
        scene.pipeline.cas_sharpness = 0.0;
        let quad = OrderedPrimitive::Quad(OrderedQuad::solid([0.0, 0.0, 32.0, height as f32], [1.0, 0.0, 0.0, 1.0], 0.0, None));
        let draws = || CanvasDraw { primitives: std::slice::from_ref(&quad), glyph_atlas: None };

        for (aa, msaa) in [(AntiAliasingMode::Disabled, false), (AntiAliasingMode::Msaa4x, true)] {
            if msaa && (!gpu.caps.supports_msaa_4x || gpu.caps.is_software) { continue; }
            scene.pipeline.anti_aliasing = aa;
            let (rgba, stats) = renderer.render_headless_capture_with_draws(&scene, width, height, draws()).unwrap();
            assert_eq!((stats.width, stats.height, rgba.len()), (width, height, (width * height * 4) as usize));
            for (x, expected) in PROBE_X.into_iter().zip([[255, 0, 0, 255], [0, 255, 0, 255]]) {
                let offset = ((width + x) * 4) as usize;
                assert_eq!(&rgba[offset..offset + 4], &expected, "RGBA capture at x={x} with {aa:?}");
            }

            let viewport = FrameTarget { color: &view, depth: Some(&depth), size: SIZE, format: BGRA };
            let frame = renderer.render_frame_with_draws(&scene, viewport, draws());
            assert_eq!(frame.geometry.expect("BGRA viewport must render URP").resolved_msaa_depth, msaa);
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            for (index, x) in PROBE_X.into_iter().enumerate() {
                encoder.copy_texture_to_buffer(wgpu::TexelCopyTextureInfo {
                    origin: wgpu::Origin3d { x, y: 1, z: 0 }, ..color.as_image_copy()
                }, wgpu::TexelCopyBufferInfo {
                    buffer: &pixels, layout: wgpu::TexelCopyBufferLayout { offset: index as u64 * 4, bytes_per_row: None, rows_per_image: None },
                }, wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 });
            }
            gpu.queue.submit([encoder.finish()]);
            let (send, receive) = std::sync::mpsc::channel();
            pixels.slice(..).map_async(wgpu::MapMode::Read, move |result| { let _ = send.send(result); });
            gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            receive.recv().unwrap().unwrap();
            let bgra = pixels.slice(..).get_mapped_range().unwrap();
            assert_eq!(&*bgra, &[0, 0, 255, 255, 0, 255, 0, 255], "BGRA viewport with {aa:?}");
            drop(bgra);
            pixels.unmap();

            let (again, _) = renderer.render_headless_capture_with_draws(&scene, width, height, draws()).unwrap();
            assert!(rgba == again, "repeated RGBA capture after the BGRA viewport differs with {aa:?}");
        }
    }
}
