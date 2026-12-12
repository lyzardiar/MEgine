//! Render selected replay boundaries through the native Canvas pass.

use super::{CanvasMultiTouchReplayReport, Replay};
use image::ImageEncoder;
use me_gpu::{BindlessTextureTable, GlyphAtlas, GpuDevice, OffscreenCaptureTarget, OrderedPrimitivePass, OrderedQuadRenderer, OrderedQuadSpace, wgpu};
use me_ui::TextEngine;
use serde_json::{Value, json};
use std::{path::Path, sync::Arc};

pub(super) fn run(input: &str, output: &Path) -> Result<CanvasMultiTouchReplayReport, String> {
    let mut offscreen = None;
    let mut report = super::run(input, |replay, id, step| {
        let renderer = offscreen.get_or_insert_with(Offscreen::new).as_mut().map_err(|error| error.clone())?;
        renderer.capture(replay, output, id, step).map(Some)
    })?;
    report.offscreen = offscreen.and_then(Result::ok).map(|renderer| {
        let caps = &renderer.gpu.caps;
        json!({"os": std::env::consts::OS, "arch": std::env::consts::ARCH, "backend": format!("{:?}", caps.backend),
            "adapter": caps.adapter_name, "software": caps.is_software, "format": "Rgba8UnormSrgb"})
    });
    Ok(report)
}

struct Offscreen {
    gpu: Arc<GpuDevice>,
    textures: BindlessTextureTable,
    atlas: GlyphAtlas,
    renderer: OrderedQuadRenderer,
    text: TextEngine,
    target: Option<OffscreenCaptureTarget>,
}

impl Offscreen {
    fn new() -> Result<Self, String> {
        let gpu = GpuDevice::new_headless(Default::default()).map_err(|error| error.to_string())?;
        let textures = BindlessTextureTable::new(&gpu, 8);
        let atlas = GlyphAtlas::new(&gpu, 512);
        let renderer = OrderedQuadRenderer::new(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb, &textures);
        Ok(Self { gpu, textures, atlas, renderer, text: TextEngine::new(), target: None })
    }

    fn capture(&mut self, replay: &Replay, output: &Path, id: &str, step: usize) -> Result<Value, String> {
        let [width, height] = replay.viewport.target_size;
        if self.target.as_ref().is_none_or(|target| (target.width, target.height) != (width, height)) {
            self.target = Some(OffscreenCaptureTarget::try_new(&self.gpu, width, height).map_err(|error| error.to_string())?);
        }
        let target = self.target.as_ref().unwrap();
        let mut stream = Vec::new();
        replay.runtime.append_primitives(&replay.world, &self.gpu, &mut self.atlas, &mut self.text, |_, _, _| None, &mut stream);
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        let (stats, _) = self.renderer.render_canvas_primitives(&self.gpu, &mut encoder, &mut self.textures, OrderedPrimitivePass {
            target: &target.view, space: OrderedQuadSpace::Screen([width, height]), primitives: &stream,
            glyph_atlas: Some(&self.atlas), clear: Some(wgpu::Color::TRANSPARENT),
        }, None, None);
        me_gpu::submit_render_commands(&self.gpu.queue, [encoder.finish()]);
        let rgba = target.readback_rgba8(&self.gpu).map_err(|error| error.to_string())?;
        if stats.quads == 0 || !rgba.chunks_exact(4).any(|pixel| pixel[3] != 0) { return Err("Canvas capture is empty".into()); }

        let folder = format!("frames/case-{id}");
        let path = format!("{folder}/frame-{step:03}.png");
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png).write_image(&rgba, width, height, image::ExtendedColorType::Rgba8).map_err(|error| error.to_string())?;
        std::fs::create_dir_all(output.join(folder)).and_then(|_| std::fs::write(output.join(&path), &png)).map_err(|error| format!("{path}: {error}"))?;
        Ok(json!({"frame": step, "path": path, "size": [width, height], "pngBlake3": blake3::hash(&png).to_hex().to_string(), "drawQuads": stats.quads}))
    }
}
