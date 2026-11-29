//! Zero-copy multi-viewport GPU compositor (Scene View + Game View + `me-ui` SDF UI +
//! zero-copy `ViewportBlitRenderer` + `cosmic-text` `GlyphAtlas` `UiTextRenderer`)
//! sharing ONE `Arc<GpuDevice>` with ZERO CPU pixel readback for display.

use me_gpu::{
    wgpu, BlitParams, GlyphAtlas, GpuDevice, SdfUiRenderer, UiTextRenderer, ViewportBlitRenderer,
};
use me_render::{ExtractedScene, SceneRenderer};
use me_ui::{PaintOutput, TextEngine, UiPainter, UiTree};
use std::sync::Arc;

pub struct ViewportRenderTarget {
    pub view_id: u32,
    pub width: u32,
    pub height: u32,
    pub _texture: wgpu::Texture,
    pub view: wgpu::TextureView,
}

/// Owns GPU-resident multi-viewport textures composited directly on the GPU — 0 bytes CPU readback.
pub struct EditorCompositor {
    gpu: Arc<GpuDevice>,
    pub output_format: wgpu::TextureFormat,
    pub scene_renderer: SceneRenderer,
    pub ui_renderer: SdfUiRenderer,
    pub text_renderer: UiTextRenderer,
    pub viewport_blitter: ViewportBlitRenderer,
    pub glyph_atlas: GlyphAtlas,
    pub text_engine: TextEngine,
    viewports: Vec<ViewportRenderTarget>,
}

impl EditorCompositor {
    pub fn new(gpu: Arc<GpuDevice>, output_format: wgpu::TextureFormat) -> Self {
        let scene_renderer = SceneRenderer::new(Arc::clone(&gpu), output_format);
        let ui_renderer = SdfUiRenderer::new(&gpu, output_format, 4096);
        let text_renderer = UiTextRenderer::new(&gpu, output_format, 16_384);
        let viewport_blitter = ViewportBlitRenderer::new(&gpu, output_format);
        let glyph_atlas = GlyphAtlas::new(&gpu, 2048);
        let text_engine = TextEngine::new();
        Self {
            gpu,
            output_format,
            scene_renderer,
            ui_renderer,
            text_renderer,
            viewport_blitter,
            glyph_atlas,
            text_engine,
            viewports: Vec::new(),
        }
    }

    pub fn collect_ui_paint(&mut self, tree: &UiTree) -> PaintOutput {
        UiPainter::collect_with_text(tree, &self.gpu, &mut self.glyph_atlas, &mut self.text_engine)
    }

    pub fn ensure_viewport(&mut self, view_id: u32, width: u32, height: u32) -> &ViewportRenderTarget {
        let w = width.max(64);
        let h = height.max(64);
        let existing_idx = self.viewports.iter().position(|v| v.view_id == view_id);
        if let Some(idx) = existing_idx {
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
        let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-editor-viewport-rt"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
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
        ViewportRenderTarget {
            view_id,
            width,
            height,
            _texture: texture,
            view,
        }
    }

    /// Render all 3D viewports into GPU textures, composite SDF panels, zero-copy blit 3D
    /// viewports into their `UiTree` slots, and draw crisp rasterized glyphs on top!
    pub fn render_frame(
        &mut self,
        scenes: &[(u32, &ExtractedScene, u32, u32)],
        paint: &PaintOutput,
        swapchain_view: &wgpu::TextureView,
        swapchain_size: [u32; 2],
    ) {
        me_base::profile_function!();
        for &(view_id, scene, w, h) in scenes {
            let _ = self.ensure_viewport(view_id, w, h);
            if let Some(rt) = self.viewports.iter().find(|v| v.view_id == view_id) {
                self.scene_renderer
                    .render_to_view(scene, &rt.view, rt.width, rt.height, self.output_format);
            }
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
            Some(wgpu::Color {
                r: 0.004,
                g: 0.005,
                b: 0.007,
                a: 1.0,
            }),
        );
        for slot in &paint.viewports {
            if let Some(rt) = self.viewports.iter().find(|v| v.view_id == slot.view_id) {
                self.viewport_blitter.blit(
                    &self.gpu,
                    &mut enc,
                    &rt.view,
                    swapchain_view,
                    BlitParams {
                        dst_size: swapchain_size,
                        rect_px: [
                            slot.rect.x + 1.0,
                            slot.rect.y + 1.0,
                            (slot.rect.width - 2.0).max(2.0),
                            (slot.rect.height - 2.0).max(2.0),
                        ],
                        corner_radius: 7.0,
                    },
                );
            }
        }
        self.text_renderer.render(
            &self.gpu,
            &mut enc,
            swapchain_view,
            swapchain_size,
            &self.glyph_atlas,
            &paint.text_quads,
        );
        self.gpu.queue.submit(Some(enc.finish()));
    }
}
