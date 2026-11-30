//! Zero-copy multi-viewport GPU compositor:
//! - Simultaneous `Scene` (`view_id: 0`), `Preview` (`view_id: 1`), `Game` (`view_id: 2`), and extra views
//! - Per-viewport `Depth32Float` attachment so `Scene` world grid & real-AABB selection lines are hardware depth-tested
//! - Dynamic per-slot `ViewportBlitRenderer` pool (zero uniform aliasing across N viewports in one encoder)
//! - Three-tier UI compositing: Base UI -> 3D Viewports -> Floating HUD/Dock Overlays -> Topmost Cascading Popups/Modals.

use me_gpu::{
    wgpu, BlitParams, GlyphAtlas, GpuDevice, SdfUiRenderer, UiTextRenderer, ViewportBlitRenderer,
};
use me_render::{EditorOverlayRenderer, ExtractedScene, OverlayDrawDesc, SceneRenderer};
use me_ui::{PaintOutput, TextEngine, UiPainter, UiTree};
use std::sync::Arc;
use crate::canvas_preview::{CanvasPreview, CanvasResources};

pub struct ViewportRenderTarget {
    pub view_id: u32,
    pub width: u32,
    pub height: u32,
    pub _texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub _depth_texture: wgpu::Texture,
    pub depth_view: wgpu::TextureView,
}

pub type ViewportOverlayConfig = OverlayDrawDesc;

pub struct EditorCompositor {
    gpu: Arc<GpuDevice>,
    pub output_format: wgpu::TextureFormat,
    pub scene_renderer: SceneRenderer,
    pub overlay_renderer: EditorOverlayRenderer,
    pub ui_renderer: SdfUiRenderer,
    pub overlay_ui_renderer: SdfUiRenderer,
    pub popup_ui_renderer: SdfUiRenderer,
    pub text_renderer: UiTextRenderer,
    pub overlay_text_renderer: UiTextRenderer,
    pub popup_text_renderer: UiTextRenderer,
    blitters: Vec<(u32, ViewportBlitRenderer)>,
    pub glyph_atlas: GlyphAtlas,
    pub text_engine: TextEngine,
    viewports: Vec<ViewportRenderTarget>,
    canvas: CanvasPreview,
}

impl EditorCompositor {
    pub fn new(gpu: Arc<GpuDevice>, output_format: wgpu::TextureFormat) -> Self {
        let scene_renderer = SceneRenderer::new(Arc::clone(&gpu), output_format);
        let overlay_renderer = EditorOverlayRenderer::new(&gpu, output_format);
        let ui_renderer = SdfUiRenderer::new(&gpu, output_format, 8192);
        let overlay_ui_renderer = SdfUiRenderer::new(&gpu, output_format, 2048);
        let popup_ui_renderer = SdfUiRenderer::new(&gpu, output_format, 2048);
        let text_renderer = UiTextRenderer::new(&gpu, output_format, 16_384);
        let overlay_text_renderer = UiTextRenderer::new(&gpu, output_format, 4096);
        let popup_text_renderer = UiTextRenderer::new(&gpu, output_format, 8192);
        let blitters = vec![
            (0, ViewportBlitRenderer::new(&gpu, output_format)),
            (1, ViewportBlitRenderer::new(&gpu, output_format)),
            (2, ViewportBlitRenderer::new(&gpu, output_format)),
        ];
        let glyph_atlas = GlyphAtlas::new(&gpu, 2048);
        let text_engine = TextEngine::new();
        Self {
            gpu,
            output_format,
            scene_renderer,
            overlay_renderer,
            ui_renderer,
            overlay_ui_renderer,
            popup_ui_renderer,
            text_renderer,
            overlay_text_renderer,
            popup_text_renderer,
            blitters,
            glyph_atlas,
            text_engine,
            viewports: Vec::new(),
            canvas: CanvasPreview::default(),
        }
    }

    pub fn collect_ui_paint(&mut self, tree: &UiTree) -> PaintOutput {
        UiPainter::collect_with_text(tree, &self.gpu, &mut self.glyph_atlas, &mut self.text_engine)
    }

    pub(crate) fn prepare_canvas(&mut self, app: &mut me_app::App, state: &mut crate::state::EditorState, paint: &PaintOutput, scene: &mut crate::ViewportSceneSlot, game: &mut crate::ViewportSceneSlot) {
        let resources = CanvasResources { gpu: &self.gpu, renderer: &mut self.scene_renderer, atlas: &mut self.glyph_atlas, text: &mut self.text_engine };
        self.canvas.prepare(app, state, paint, [Some(scene), Some(game)], resources);
    }

    fn ensure_blitter(&mut self, view_id: u32) {
        if !self.blitters.iter().any(|(id, _)| *id == view_id) {
            self.blitters.push((view_id, ViewportBlitRenderer::new(&self.gpu, self.output_format)));
        }
    }

    pub fn ensure_viewport(&mut self, view_id: u32, width: u32, height: u32) -> &ViewportRenderTarget {
        let w = width.max(64);
        let h = height.max(64);
        if let Some(idx) = self.viewports.iter().position(|v| v.view_id == view_id) {
            if self.viewports[idx].width == w && self.viewports[idx].height == h {
                return &self.viewports[idx];
            }
            self.viewports[idx] = self.create_target(view_id, w, h);
            return &self.viewports[idx];
        }
        let target = self.create_target(view_id, w, h);
        self.viewports.push(target);
        self.viewports.last().unwrap()
    }

    fn create_target(&self, view_id: u32, width: u32, height: u32) -> ViewportRenderTarget {
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-editor-viewport-rt"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.output_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let depth_texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-editor-viewport-depth"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let depth_view = depth_texture.create_view(&Default::default());
        ViewportRenderTarget {
            view_id,
            width,
            height,
            _texture: texture,
            view,
            _depth_texture: depth_texture,
            depth_view,
        }
    }

    pub fn render_frame(
        &mut self,
        scenes: &[(u32, &ExtractedScene, u32, u32)],
        overlay: ViewportOverlayConfig,
        game_gizmos: bool,
        paint: &PaintOutput,
        swapchain_view: &wgpu::TextureView,
        swapchain_size: [u32; 2],
    ) {
        me_base::profile_function!();
        for &(view_id, scene, w, h) in scenes {
            self.ensure_blitter(view_id);
            let _ = self.ensure_viewport(view_id, w, h);
            if let Some(rt) = self.viewports.iter().find(|v| v.view_id == view_id) {
                let target = me_render::FrameTarget { color: &rt.view, depth: Some(&rt.depth_view), size: [rt.width, rt.height], format: self.output_format };
                let quads = self.canvas.quads(view_id);
                self.scene_renderer.render_frame(scene, target, me_render::CanvasOverlay { quads, glyph_atlas: (!quads.is_empty()).then_some(&self.glyph_atlas) });
                if view_id == 0 && (overlay.show_grid || overlay.show_gizmos) {
                    let vp = scene.camera.proj * scene.camera.view;
                    let mut ov = overlay;
                    ov.camera_pos = scene.camera.position;
                    self.overlay_renderer.render_desc_with_depth(
                        &self.gpu,
                        &rt.view,
                        Some(&rt.depth_view),
                        vp,
                        ov,
                    );
                } else if view_id == 2 && game_gizmos && scene.active_camera.is_some() {
                    let vp = scene.camera.proj * scene.camera.view;
                    let mut g_ov = overlay;
                    g_ov.show_grid = false;
                    g_ov.show_gizmos = true;
                    g_ov.gizmo_mode = me_render::GizmoMode::View;
                    g_ov.camera_pos = scene.camera.position;
                    self.overlay_renderer.render_desc_with_depth(
                        &self.gpu,
                        &rt.view,
                        Some(&rt.depth_view),
                        vp,
                        g_ov,
                    );
                }
            }
        }
        if let Some(slot) = paint.viewports.iter().find(|slot| slot.view_id == crate::sprite_importer::VIEW_ID) {
            let id = slot.view_id;
            let size = [slot.rect.width.round().max(1.0) as u32, slot.rect.height.round().max(1.0) as u32];
            self.ensure_viewport(id, size[0], size[1]);
            let rt = self.viewports.iter().find(|target| target.view_id == id).unwrap();
            let mut scene = ExtractedScene::default();
            scene.camera.projection = me_render::CameraProjection::Orthographic;
            scene.camera.clear_flags = me_render::CameraClearFlags::SolidColor;
            scene.camera.clear_color = [0.16, 0.17, 0.19, 1.0];
            let target = me_render::FrameTarget { color: &rt.view, depth: None, size, format: self.output_format };
            self.scene_renderer.render_frame(&scene, target, me_render::CanvasOverlay { quads: self.canvas.quads(id), glyph_atlas: None });
        }
        for slot in &paint.viewports {
            self.ensure_blitter(slot.view_id);
        }

        let mut enc = self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("me-editor-ui-composite"),
        });
        self.ui_renderer.render(
            &self.gpu,
            &mut enc,
            swapchain_view,
            swapchain_size,
            &paint.sdf_rects,
            Some(wgpu::Color { r: 0.0025, g: 0.003, b: 0.0045, a: 1.0 }),
        );
        self.text_renderer.render(
            &self.gpu,
            &mut enc,
            swapchain_view,
            swapchain_size,
            &self.glyph_atlas,
            &paint.text_quads,
        );
        for slot in &paint.viewports {
            if let Some(rt) = self.viewports.iter().find(|v| v.view_id == slot.view_id)
                && let Some((_, blitter)) = self.blitters.iter().find(|(id, _)| *id == slot.view_id)
            {
                blitter.blit(
                    &self.gpu,
                    &mut enc,
                    &rt.view,
                    swapchain_view,
                    BlitParams {
                        dst_size: swapchain_size,
                        rect_px: [
                            slot.rect.x.round(),
                            slot.rect.y.round(),
                            slot.rect.width.round().max(2.0),
                            slot.rect.height.round().max(2.0),
                        ],
                        corner_radius: 0.0,
                    },
                );
            }
        }
        if !paint.overlay_sdf_rects.is_empty() {
            self.overlay_ui_renderer.render(&self.gpu, &mut enc, swapchain_view, swapchain_size, &paint.overlay_sdf_rects, None);
        }
        if !paint.overlay_text_quads.is_empty() {
            self.overlay_text_renderer.render(&self.gpu, &mut enc, swapchain_view, swapchain_size, &self.glyph_atlas, &paint.overlay_text_quads);
        }
        if !paint.popup_sdf_rects.is_empty() {
            self.popup_ui_renderer.render(&self.gpu, &mut enc, swapchain_view, swapchain_size, &paint.popup_sdf_rects, None);
        }
        if !paint.popup_text_quads.is_empty() {
            self.popup_text_renderer.render(&self.gpu, &mut enc, swapchain_view, swapchain_size, &self.glyph_atlas, &paint.popup_text_quads);
        }
        self.gpu.queue.submit(Some(enc.finish()));
    }
}
