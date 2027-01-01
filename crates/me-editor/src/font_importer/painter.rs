//! Isolated draft font catalog, glyph atlas and clipped specimen paint.

use crate::font_watcher::Specimen;
use me_base::AssetGuid;
use me_gpu::{GlyphAtlas, GpuDevice, TextQuadInstance, UiTextRenderer, wgpu};
use me_ui::{CanvasFontCatalog, CanvasFontFace, CanvasFontFaceKey, CanvasFontQuery, CanvasTextLayout, CanvasTextStyle, FontKind, TextAlign, TextAlignV, TextEngine, TextRun, UiRect};
use std::{io::Read, path::{Path, PathBuf}};

pub(crate) struct Request<'a> {
    pub path: &'a Path,
    pub face: u32,
    pub epoch: u64,
    pub text: &'a str,
    pub size: f32,
    pub wrap: bool,
    pub rect: UiRect,
    pub clip: [f32; 4],
}

pub(crate) struct SpecimenPainter {
    engine: TextEngine,
    atlas: GlyphAtlas,
    renderer: UiTextRenderer,
    loaded: Option<(PathBuf, u32, u64)>,
    pub quads: Vec<TextQuadInstance>,
}

impl SpecimenPainter {
    pub fn new(gpu: &GpuDevice, format: wgpu::TextureFormat) -> Self {
        Self { engine: TextEngine::new(), atlas: GlyphAtlas::new(gpu, 512), renderer: UiTextRenderer::new(gpu, format, 1024), loaded: None, quads: Vec::new() }
    }

    pub fn prepare(&mut self, gpu: &GpuDevice, request: Request<'_>) -> Option<Specimen> {
        self.quads.clear();
        if self.loaded.as_ref().is_none_or(|(path, face, epoch)| path != request.path || *face != request.face || *epoch != request.epoch) {
            let mut bytes = Vec::new();
            std::fs::File::open(request.path).ok()?.take(me_asset::MAX_FONT_ASSET_BYTES as u64 + 1).read_to_end(&mut bytes).ok()?;
            me_asset::FontSummary::from_bytes(request.path, &bytes, me_asset::FontImportSettings { face_index: request.face, ..Default::default() }).ok()?;
            let key = CanvasFontFaceKey { guid: AssetGuid::from_hash(request.path.to_string_lossy().as_bytes()), face_index: request.face };
            let catalog = CanvasFontCatalog { faces: vec![CanvasFontFace { key, bytes: bytes.into() }], project_stack: vec![key], allow_system_fallback: false };
            self.engine.set_canvas_font_catalog(catalog, gpu, &mut self.atlas);
            self.loaded = Some((request.path.to_owned(), request.face, request.epoch));
        }
        let layout = CanvasTextLayout { line_height_scale: 1.25, vertical: TextAlignV::Top, wrap: request.wrap, pixel_perfect: false };
        let style = CanvasTextStyle { layout, fonts: CanvasFontQuery { entity_or_context: "Font Specimen", ..Default::default() } };
        tracing::dispatcher::with_default(&tracing::Dispatch::none(), || {
            let shaped = self.engine.shape_canvas_text(request.text, request.size, FontKind::Sans, style, request.wrap.then_some(request.rect.width), false);
            let baseline = shaped.lines().next().map_or(0.0, |(_, _, baseline)| baseline);
            let missing = shaped.missing_codepoints().to_vec();
            let covered = request.text.chars().filter(|ch| !ch.is_control() && !missing.contains(ch)).count();
            let run = TextRun { text: request.text, font_size: request.size, font: FontKind::Sans, color: [1.0; 4], rect: request.rect,
                clip: request.clip, align: TextAlign::Left, ellipsis: false };
            self.engine.emit_canvas_text_with_fonts(gpu, &mut self.atlas, run, style, false, &mut self.quads);
            self.engine.take_canvas_missing_glyph_diagnostics();
            Some(Specimen { baseline, covered, missing, segments: Vec::new() })
        })
    }

    pub fn draw(&self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, size: [u32; 2]) {
        self.renderer.render(gpu, encoder, target, size, &self.atlas, &self.quads);
    }
}
