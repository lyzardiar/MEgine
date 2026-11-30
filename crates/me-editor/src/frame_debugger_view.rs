use super::{EditorCompositor, ViewportOverlayConfig};
use crate::state::EditorState;
use crate::tool_state::frame_debugger_actions::{Attachment, Capture, CaptureInput, Channel, PREVIEW_VIEW_ID, Status, Target};
use me_base::Mat4;
use me_gpu::{BlitParams, GpuDevice, ViewportBlitRenderer, viewport_blit::BlitPreviewOptions, wgpu};
use me_render::{CanvasDraw, ExtractedScene, Frame2dStats, GizmoMode};
use me_ui::{PaintOutput, UiRect, ViewportSlotRect};

pub(super) struct DebugBlit<'a> {
    pub(super) target: u32,
    pub(super) view: &'a wgpu::TextureView,
    size: [u32; 2],
    native_pixels: bool,
    pan: [f32; 2],
    checker: Option<bool>,
}

pub(super) struct DebugBlitters {
    target: ViewportBlitRenderer,
    panel: ViewportBlitRenderer,
}

impl DebugBlitters {
    fn new(gpu: &GpuDevice, format: wgpu::TextureFormat) -> Self {
        Self { target: ViewportBlitRenderer::new_nearest(gpu, format), panel: ViewportBlitRenderer::new_nearest(gpu, format) }
    }
}

impl DebugBlit<'_> {
    pub(super) fn blit(&self, blitters: &DebugBlitters, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, slot: &ViewportSlotRect,
        output: &wgpu::TextureView, output_size: [u32; 2]) {
        let panel = slot.view_id == PREVIEW_VIEW_ID;
        let Some(scissor) = scissor(slot.rect, output_size) else { return };
        let rect_px = image_rect(slot.rect, self.size, panel && self.native_pixels, if panel { self.pan } else { [0.0; 2] });
        let blitter = if panel { &blitters.panel } else { &blitters.target };
        blitter.blit_preview(gpu, encoder, self.view, output, BlitParams { dst_size: output_size, rect_px, corner_radius: 0.0 }, BlitPreviewOptions { scissor, checker: self.checker });
    }
}

fn scissor(rect: UiRect, size: [u32; 2]) -> Option<[u32; 4]> {
    let left = (rect.x.ceil() as u32).min(size[0]);
    let top = (rect.y.ceil() as u32).min(size[1]);
    let right = ((rect.x + rect.width).floor() as u32).min(size[0]);
    let bottom = ((rect.y + rect.height).floor() as u32).min(size[1]);
    (right > left && bottom > top).then(|| [left, top, right - left, bottom - top])
}

fn image_rect(rect: UiRect, [w, h]: [u32; 2], native: bool, pan: [f32; 2]) -> [f32; 4] {
    let [w, h] = [w.max(1) as f32, h.max(1) as f32];
    let scale = if native { 1.0 } else { (rect.width / w).min(rect.height / h) };
    let dims = [(w * scale).round().min(rect.width.max(w)), (h * scale).round().min(rect.height.max(h))];
    let max_pan = [((dims[0] - rect.width) * 0.5).max(0.0), ((dims[1] - rect.height) * 0.5).max(0.0)];
    [(rect.x + (rect.width - dims[0]) * 0.5 + pan[0].clamp(-max_pan[0], max_pan[0])).round(),
     (rect.y + (rect.height - dims[1]) * 0.5 + pan[1].clamp(-max_pan[1], max_pan[1])).round(), dims[0], dims[1]]
}

pub(super) fn viewport_overlay(id: u32, scene: &ExtractedScene, size: [u32; 2], texture_limit: u32,
    mut overlay: ViewportOverlayConfig, game_gizmos: bool) -> Option<(ViewportOverlayConfig, Mat4, bool)> {
    if id == 0 && !(overlay.show_grid || overlay.show_gizmos) || id == 2 && !(game_gizmos && scene.active_camera.is_some()) || !matches!(id, 0 | 2) {
        return None;
    }
    overlay.camera_pos = scene.camera.position;
    if id == 2 {
        overlay.show_grid = false;
        overlay.show_gizmos = true;
        overlay.gizmo_mode = GizmoMode::View;
        if let Ok(Some(layout)) = scene.pixel_perfect_layout(size, texture_limit) {
            let (projection, clip) = layout.editor_overlay(&scene.camera);
            overlay.clip_pixels = Some(clip);
            return Some((overlay, projection, false));
        }
    }
    Some((overlay, scene.camera.proj * scene.camera.view, true))
}

impl EditorCompositor {
    pub(crate) fn set_frame_debug_capture(&mut self, capture: Capture) { self.frame_debug_capture = Some(capture); }

    pub(crate) fn render_frame_with_debugger(&mut self, scenes: &[(u32, &ExtractedScene, u32, u32)], overlay: ViewportOverlayConfig,
        state: &mut EditorState, paint: &PaintOutput, swapchain_view: &wgpu::TextureView, swapchain_size: [u32; 2]) -> Option<Frame2dStats> {
        let game_gizmos = state.game_show_gizmos;
        self.update_debugger(scenes, overlay, state, paint, swapchain_size);
        let fd = &state.tools.frame_dbg;
        let debug = fd.preview.as_ref().map(|view| DebugBlit {
            target: fd.target.id(), view, size: fd.attachment(fd.options.attachment).map_or_else(
                || [view.texture().width(), view.texture().height()], |a| a.size),
            native_pixels: fd.zoom_pixel, pan: fd.pan,
            checker: (fd.options.attachment == Attachment::Color && fd.options.channel == Channel::Rgba).then_some(fd.options.checker),
        });
        if debug.is_some() { self.frame_debug_blitters.get_or_insert_with(|| DebugBlitters::new(&self.gpu, self.output_format)); }
        else { self.frame_debug_blitters = None; }
        self.render_composite(scenes, overlay, game_gizmos, paint, swapchain_view, swapchain_size, debug)
    }

    fn update_debugger(&mut self, scenes: &[(u32, &ExtractedScene, u32, u32)], overlay: ViewportOverlayConfig,
        state: &mut EditorState, paint: &PaintOutput, output_size: [u32; 2]) {
        let texture_limit = self.gpu.device.limits().max_texture_dimension_2d;
        let game_gizmos = state.game_show_gizmos;
        let visible = |id: u32| {
            if output_size.contains(&0) || !paint.viewports.iter().any(|slot| slot.view_id == id && scissor(slot.rect, output_size).is_some()) { return None; }
            let &(_, scene, w, h) = scenes.iter().find(|(view, _, w, h)| *view == id && *w > 0 && *h > 0)?;
            let pixel = id == 2 && scene.pixel_perfect_layout([w, h], texture_limit).ok().flatten().is_some();
            Some((scene, if pixel { [w, h] } else { [w.max(64), h.max(64)] }))
        };
        let game = visible(2);
        let scene = visible(0);
        let fd = &mut state.tools.frame_dbg;
        fd.target_size = [game.map_or([0; 2], |(_, size)| size), scene.map_or([0; 2], |(_, size)| size)];
        if fd.status == Status::Armed {
            let target = fd.target;
            let active = if target == Target::Game { game } else { scene };
            let Some((scene, size)) = active else { state.frame_debug_missed(); return };
            let Some(capture) = self.frame_debug_capture else {
                state.frame_debug_unavailable(Some("Frame capture backend is unavailable".into()));
                return;
            };
            let overlay = viewport_overlay(target.id(), scene, size, texture_limit, overlay, game_gizmos);
            let primitives = self.canvas.primitives(target.id());
            match capture(CaptureInput {
                gpu: &self.gpu, renderer: &mut self.scene_renderer, overlay_renderer: &mut self.overlay_renderer,
                target, size, format: self.output_format, scene, canvas: CanvasDraw { primitives, glyph_atlas: (!primitives.is_empty()).then_some(&self.glyph_atlas) },
                glyphs: &self.glyph_atlas, overlay: overlay.map(|(desc, _, _)| desc), overlay_projection: overlay.map_or(Mat4::IDENTITY, |(_, proj, _)| proj),
                overlay_depth: overlay.is_some_and(|(_, _, uses_depth)| uses_depth),
            }).and_then(|session| fd.accept(session)) {
                Ok(()) => {}
                Err(err) => { state.frame_debug_unavailable(Some(err)); return; }
            }
        }
        if fd.status == Status::Frozen && fd.preview_dirty && let Some(session) = &mut fd.session {
            match session.replay(&self.gpu, &mut self.scene_renderer, &mut self.overlay_renderer, fd.selected, fd.options) {
                Ok(view) => { fd.preview = Some(view); fd.preview_dirty = false; }
                Err(err) => state.frame_debug_unavailable(Some(err)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debugger_blit_fits_and_clips_physical_pixel_preview() {
        let area = UiRect { x: 10.0, y: 30.0, width: 100.0, height: 100.0 };
        assert_eq!(image_rect(area, [200, 100], false, [42.0, 0.0]), [10.0, 55.0, 100.0, 50.0]);
        assert_eq!(image_rect(area, [200, 100], true, [100.0, 100.0]), [10.0, 30.0, 200.0, 100.0]);
        assert_eq!(scissor(area, [90, 80]), Some([10, 30, 80, 50]));
        assert_eq!(scissor(area, [0, 0]), None);
    }

    #[test]
    fn frame_debugger_dual_blit_uses_one_preview_view_on_gpu() {
        let Ok(gpu) = GpuDevice::new_headless(me_gpu::GpuDeviceConfig { enable_validation: true, ..Default::default() }) else {
            eprintln!("Frame Debugger GPU transport skipped: headless adapter unavailable");
            return;
        };
        let output = me_gpu::OffscreenCaptureTarget::new(&gpu, 320, 120);
        let src = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("frame-debugger-blit-test"), size: wgpu::Extent3d { width: 128, height: 64, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: output.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[],
        });
        let view = src.create_view(&Default::default());
        let rect = UiRect { x: 0.0, y: 0.0, width: 160.0, height: 120.0 };
        let debug = DebugBlit { target: 2, view: &view, size: [128, 64], native_pixels: false, pan: [0.0; 2], checker: Some(true) };
        let blitters = DebugBlitters::new(&gpu, output.format);
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        let clear = |enc: &mut wgpu::CommandEncoder, view: &wgpu::TextureView, color: wgpu::Color| {
            let _pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(color), store: wgpu::StoreOp::Store } })],
                ..Default::default()
            });
        };
        clear(&mut enc, &view, wgpu::Color { r: 0.5, g: 0.0, b: 0.0, a: 0.5 });
        clear(&mut enc, &output.view, wgpu::Color::BLACK);
        debug.blit(&blitters, &gpu, &mut enc, &ViewportSlotRect { view_id: 2, rect }, &output.view, [320, 120]);
        debug.blit(&blitters, &gpu, &mut enc, &ViewportSlotRect { view_id: PREVIEW_VIEW_ID, rect: UiRect { x: 160.0, ..rect } }, &output.view, [320, 120]);
        gpu.queue.submit(Some(enc.finish()));
        let pixels = output.readback_rgba8(&gpu).unwrap();
        let pixel = |x: usize, y: usize| &pixels[(320 * y + x)*4..(320 * y + x)*4 + 4];
        assert_eq!(pixel(8, 40), pixel(168, 40));
        assert_eq!(pixel(16, 40), pixel(176, 40));
        assert!(pixel(8, 40)[0] > 0 && pixel(8, 40) != pixel(16, 40));
        assert_eq!(pixel(8, 5), [0, 0, 0, 255]);

        let render = |preview| {
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            clear(&mut enc, &output.view, wgpu::Color::BLACK);
            let params = BlitParams { dst_size: [320, 120], rect_px: [0.0, 0.0, 160.0, 120.0], corner_radius: 0.0 };
            if let Some(options) = preview {
                blitters.target.blit_preview(&gpu, &mut enc, &view, &output.view, params, options);
            } else {
                blitters.target.blit(&gpu, &mut enc, &view, &output.view, params);
            }
            gpu.queue.submit(Some(enc.finish()));
            let pixels = output.readback_rgba8(&gpu).unwrap();
            [8, 24, 32].map(|x| -> [u8; 4] { pixels[(320 * 40 + x)*4..][..4].try_into().unwrap() })
        };
        let preview = |checker| Some(BlitPreviewOptions { scissor: [16, 0, 144, 120], checker });
        let normal = render(None);
        let direct = render(preview(None));
        let black = render(preview(Some(false)));
        let checkerboard = render(preview(Some(true)));
        assert_eq!(normal, [normal[0]; 3]);
        assert!(normal[0][0] > 0);
        assert_eq!(direct, [[0, 0, 0, 255], normal[1], normal[2]]);
        assert_eq!(black[0], direct[0]);
        assert!(black[1][0] < direct[1][0] && black[1] == black[2]);
        assert_eq!(checkerboard[0], direct[0]);
        assert!(checkerboard[1][1] > black[1][1] && checkerboard[1] != checkerboard[2]);
    }
}
