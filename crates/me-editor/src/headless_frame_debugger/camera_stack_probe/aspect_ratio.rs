//! Replay the shared AspectRatioProbe in one offscreen Editor Game session.

use super::{Editor, Result, replay_inputs, require, start_game};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_ui_bridge::{CanvasRuntime, canvas_aspect_ratio_probe::AspectRatioProbe};
use serde_json::json;
use std::{fs, path::{Path, PathBuf}, time::Instant};

const FLAG: &str = "--verify-canvas-aspect-ratio-fitter";
const SIZE: [u32; 2] = [800, 600];

pub(super) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == FLAG)?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), format!("{FLAG} requires --nographics"))?;
        let value = |index: usize, label: &str| args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--"))
            .ok_or_else(|| format!("expected {label} after {}", args[index]));
        let flag = |name: &str, label: &str| value(args.iter().position(|arg| arg == name).ok_or_else(|| format!("{FLAG} requires {name} {label}"))?, label);
        let output = PathBuf::from(value(index, "<output directory>")?);
        let project = std::path::absolute(flag("--project", "<directory>")?)?;
        let scene = flag("--scene", "<scene>")?.clone();
        let script = PathBuf::from(flag("--canvas-event-script", "<RON>")?);
        require(project.is_dir(), format!("project directory does not exist: {}", project.display()))?;
        let no_timestamps = args.iter().any(|arg| arg == "--no-gpu-timestamps");
        std::thread::Builder::new().name("canvas-aspect-game".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(&project, &scene, &script, &output, no_timestamps).map_err(|err| err.to_string()))?
            .join().map_err(|_| "AspectRatioFitter Editor Game replay worker panicked")??;
        Ok(())
    })())
}

fn verify(project: &Path, scene: &str, script: &Path, output: &Path, no_timestamps: bool) -> Result {
    let probe = AspectRatioProbe::load(script)?;
    require(!probe.frames.is_empty(), "AspectRatioProbe requires at least one frame")?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: no_timestamps, ..Default::default() })?;
    let mut editor = Editor::new(gpu, project.to_owned());
    editor.load(scene)?;
    let (mut slot, mut tree) = start_game(&mut editor, SIZE)?;
    crate::font_watcher::frame_start(&mut editor.state, &mut editor.app, &mut editor.compositor, Instant::now());
    editor.state.sync_game_slot(&mut editor.app, slot);
    fs::create_dir_all(output)?;
    let mut frames = Vec::with_capacity(probe.frames.len());
    for (index, mut frame) in probe.frames.into_iter().enumerate() {
        let row = (|| -> Result<_> {
            frame.apply_before(&mut editor.app.world)?;
            if !frame.before.is_empty() { editor.state.sync_game_slot(&mut editor.app, slot); }
            let inputs = replay_inputs(&mut editor, &mut slot, &mut tree, std::mem::take(&mut frame.input))?;
            require(editor.state.is_playing, "Game replay lost its Play session")?;
            editor.app.tick_fixed_once();
            // Both paths publish the CanvasFrame used for the Game draw primitives.
            let image = if frame.capture || !frame.points.is_empty() {
                Some(editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot)?)
            } else {
                editor.compositor.prepare_game_capture(&mut editor.app, &mut editor.state, slot).ok_or("Game viewport unavailable")?;
                None
            };
            let world = &editor.app.world;
            let observed = frame.sample(world, world.resource::<CanvasRuntime>())?;
            if let Some(image) = &image { require(observed.target_size == [image.width(), image.height()], "Game readback and CanvasFrame target sizes differ")?; }
            let pixels: Vec<_> = observed.points.iter().map(|point| {
                let [x, y] = point.target;
                let rgba = image.as_ref().and_then(|image| {
                    if x < 0.0 || y < 0.0 { return None; }
                    image.get_pixel_checked(x as u32, y as u32).map(|pixel| pixel.0)
                });
                json!({"id": point.id, "target": point.target, "rgba": rgba})
            }).collect();
            let mut row = serde_json::to_value(observed)?;
            row["pixels"] = json!(pixels);
            if let Some(image) = image.filter(|_| frame.capture) {
                let file = format!("frame-{:03}.png", index + 1);
                image.save(output.join(&file))?;
                row["png"] = json!(file);
            }
            row["wheel"] = json!(inputs.wheels);
            row["pointer"] = json!(inputs.pointers);
            row["clicks"] = json!(inputs.clicks);
            Ok(row)
        })().map_err(|err| format!("AspectRatioProbe Editor frame {:?}: {err}", frame.id))?;
        frames.push(row);
    }
    let report = output.join("frames.json");
    let adapter = editor.gpu.adapter.get_info();
    let document = json!({"schema_version": 1, "host": "editor", "adapter": format!("{:?} \u{b7} {}", adapter.backend, adapter.name), "frames": frames});
    crate::scene_document::atomic_write(&report, &serde_json::to_vec_pretty(&document)?)?;
    println!("AspectRatioFitter Editor Game: {} frames; {}", frames.len(), report.display());
    Ok(())
}
