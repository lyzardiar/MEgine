//! Replay text overflow in the real Editor Game offscreen compositor.

use super::{Editor, Result, replay_inputs, require, start_game};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_ui_bridge::canvas_text_overflow_report::{CanvasTextOverflowReplay, OUTPUT_ROOT, REFERENCE_SIZE, TextOverflowEventTrace, TextOverflowReport};
use std::{fs, path::{Path, PathBuf}, time::Instant};

const FLAG: &str = "--verify-canvas-text-overflow";

pub(super) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == FLAG)?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), format!("{FLAG} requires --nographics"))?;
        let read_flag = |name: &str| -> Result<Option<&str>> {
            let Some(index) = args.iter().position(|arg| arg == name) else { return Ok(None); };
            Ok(Some(args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--"))
                .ok_or_else(|| format!("expected a value after {name}"))?.as_str()))
        };
        let [width, height] = REFERENCE_SIZE;
        let size = [read_flag("--width")?.map(str::parse).transpose()?.unwrap_or(width), read_flag("--height")?.map(str::parse).transpose()?.unwrap_or(height)];
        require(!size.contains(&0), "Canvas text overflow needs a nonzero Game target")?;
        let project = std::path::absolute(read_flag("--project")?.unwrap_or("."))?;
        let scene = read_flag("--scene")?.ok_or("Canvas text overflow requires --scene")?.to_owned();
        let script = read_flag("--canvas-event-script")?.map(PathBuf::from).unwrap_or_else(|| Path::new(OUTPUT_ROOT).join("input.ron"));
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).map(PathBuf::from)
            .unwrap_or_else(|| Path::new(OUTPUT_ROOT).join(format!("editor-{}x{}", size[0], size[1])));
        let no_timestamps = args.iter().any(|arg| arg == "--no-gpu-timestamps");
        std::thread::Builder::new().name("canvas-text-overflow-game".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(project, &scene, &script, &output, size, no_timestamps).map_err(|err| err.to_string()))?
            .join().map_err(|_| "Canvas text overflow Editor Game replay worker panicked")??;
        Ok(())
    })())
}

fn verify(project: PathBuf, scene: &str, script: &Path, output: &Path, size: [u32; 2], no_timestamps: bool) -> Result {
    let replay = CanvasTextOverflowReplay::load(script)?;
    me_base::init_telemetry(false);
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: no_timestamps, ..Default::default() })?;
    let mut editor = Editor::new(gpu, project);
    editor.load(scene)?;
    let (mut slot, mut tree) = start_game(&mut editor, size)?;
    crate::font_watcher::frame_start(&mut editor.state, &mut editor.app, &mut editor.compositor, Instant::now());
    editor.state.sync_game_slot(&mut editor.app, slot);
    editor.app.world.init_resource::<TextOverflowEventTrace>();
    fs::create_dir_all(output)?;
    let path = output.join("frames.json");
    let mut report = TextOverflowReport::default();
    for (index, mut step) in replay.frames.into_iter().enumerate() {
        (|| -> Result {
            step.apply_before(&mut editor.app.world)?;
            if !step.before.is_empty() {
                editor.compositor.canvas.sync_mask_assets(&mut editor.app, &mut editor.state, &mut editor.compositor.scene_renderer);
                editor.state.sync_game_slot(&mut editor.app, slot);
            }
            let input = step.inputs(&editor.app.world)?;
            replay_inputs(&mut editor, &mut slot, &mut tree, input)?;
            require(editor.state.is_playing, "Game replay lost its Play session")?;
            editor.app.tick_fixed_once();
            let image = editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot)?;
            editor.state.log_canvas_diagnostics(&mut editor.app);
            require([image.width(), image.height()] == size, "Editor Game readback differs from requested target size")?;
            let png = step.saves_png().then(|| TextOverflowReport::frame_png(&path, index)).transpose()?;
            if let Some(png) = &png { image.save(png)?; }
            report.sample(&mut editor.app.world, &step, size, image.as_raw(), png.as_deref())?;
            Ok(())
        })().map_err(|err| format!("Canvas text overflow Editor frame {:?}: {err}", step.id))?;
    }
    let adapter = editor.gpu.adapter.get_info();
    report.write(&path, "editor", &format!("{:?} · {}", adapter.backend, adapter.name))?;
    Ok(())
}
