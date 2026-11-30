use me_gpu::{GlyphAtlas, GpuDevice, SdfUiRenderer, UiTextRenderer, wgpu};
use me_ui::{TextEngine, UiPainter, UiTree};

pub struct Renderer {
    rects: [SdfUiRenderer; 2],
    texts: [UiTextRenderer; 2],
    atlas: GlyphAtlas,
    text: TextEngine,
}

impl Renderer {
    pub fn new(gpu: &GpuDevice, format: wgpu::TextureFormat) -> Self {
        Self {
            rects: std::array::from_fn(|_| SdfUiRenderer::new(gpu, format, 2048)),
            texts: std::array::from_fn(|_| UiTextRenderer::new(gpu, format, 8192)),
            atlas: GlyphAtlas::new(gpu, 2048),
            text: TextEngine::new(),
        }
    }

    pub fn draw(&mut self, gpu: &GpuDevice, tree: &UiTree, target: &wgpu::TextureView, size: [u32; 2]) {
        let paint = UiPainter::collect_with_text(tree, gpu, &mut self.atlas, &mut self.text);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        self.rects[0].render(gpu, &mut encoder, target, size, &paint.sdf_rects, Some(wgpu::Color::BLACK));
        self.texts[0].render(gpu, &mut encoder, target, size, &self.atlas, &paint.text_quads);
        if !paint.popup_sdf_rects.is_empty() {
            self.rects[1].render(gpu, &mut encoder, target, size, &paint.popup_sdf_rects, None);
            self.texts[1].render(gpu, &mut encoder, target, size, &self.atlas, &paint.popup_text_quads);
        }
        gpu.queue.submit(Some(encoder.finish()));
    }
}
