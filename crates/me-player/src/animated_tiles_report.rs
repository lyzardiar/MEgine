//! A single warm-cache trajectory through the production Player Game view.

use crate::{canvas::PlayerCanvas, presentation::Presentation};
use me_app::{App, Time};
use me_gpu::{GpuDevice, OffscreenCaptureTarget};
use me_render::{ExtractedScene, FrameTarget, tilemap::tile_animation_clock};
use me_scene::SceneName;
use serde::Serialize;
use std::path::Path;

pub(crate) const LAST_STEP: u32 = 60;

#[derive(Serialize)]
struct Frame {
    step: u32,
    png: String,
    visible_chunks: usize,
    culled_chunks: usize,
    uploads: Vec<Upload>,
}

#[derive(Serialize)]
struct Upload {
    layer: String,
    coord: [i32; 2],
    bytes: usize,
}

pub(crate) fn capture(app: &mut App, canvas: &PlayerCanvas, presentation: &mut Presentation, gpu: &GpuDevice, output: &Path) -> Result<(), String> {
    let size @ [width, height] = canvas.target_size();
    let target = OffscreenCaptureTarget::new(gpu, width, height);
    let mut frames = Vec::with_capacity(LAST_STEP as usize + 1);
    crate::tilemap_capture::report_adapter(app.world.resource::<ExtractedScene>(), gpu);
    for step in 0..=LAST_STEP {
        if step > 0 && !canvas.tick_fixed(app) { return Err(format!("animated tile replay viewport suspended at F{step:02}")); }
        let time = app.world.resource::<Time>();
        if (time.frame_count, time.fixed_steps_this_frame) != (u64::from(step), u32::from(step > 0)) {
            return Err(format!("animated tile replay expected F{step:02}, got F{} with {} fixed steps", time.frame_count, time.fixed_steps_this_frame));
        }
        let clock = tile_animation_clock(&app.world);
        if clock.completed_steps != u64::from(step) {
            return Err(format!("animated tile clock at F{step:02} has {} completed steps", clock.completed_steps));
        }
        let stats = presentation.render_with_stats(app, gpu, FrameTarget { color: &target.view, depth: None, size, format: target.format })?.tilemap;
        let mut uploads: Vec<_> = presentation.tilemap_chunk_stats().iter().filter(|chunk| chunk.uploaded_bytes > 0).map(|chunk| {
            let layer = app.world.get::<SceneName>(chunk.layer).map_or("<unnamed>", |name| name.0.as_str()).to_owned();
            Upload { layer, coord: chunk.coord, bytes: chunk.uploaded_bytes }
        }).collect();
        if uploads.len() != stats.uploaded_chunks {
            return Err(format!("animated tile replay F{step:02} observed {} upload records for {} uploaded chunks", uploads.len(), stats.uploaded_chunks));
        }
        uploads.sort_unstable_by(|a, b| (&a.layer, a.coord, a.bytes).cmp(&(&b.layer, b.coord, b.bytes)));
        let rgba = target.readback_rgba8(gpu).map_err(|err| format!("read animated tile F{step:02}: {err}"))?;
        let png = format!("frames/F{step:02}.png");
        crate::write_png(&output.join(&png), &rgba, width, height)?;
        frames.push(Frame { step, png, visible_chunks: stats.visible_chunks, culled_chunks: stats.culled_chunks, uploads });
    }
    let report = output.join("frames.json");
    crate::platformer_capture::write_json(&report, &serde_json::json!({ "frames": frames }))?;
    println!("Tilemap Player continuous replay: {} frames -> {}", LAST_STEP + 1, report.display());
    Ok(())
}
