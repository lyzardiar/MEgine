//! Native Player fixed-step Sprite part replay using the normal presentation pipeline.

use crate::{args::Options, headless_capture::begin_offscreen_session, load_app, write_png};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_scene::sprite_swap_replay as replay;
use serde_json::json;
use std::{ffi::OsString, path::Path};

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    if !args.iter().any(|arg| arg == replay::FLAG) { return None; }
    Some((|| {
        let [headless, flag, mode, project, scene, output] = args else { return Err(usage()); };
        if headless != "--nographics" || flag != replay::FLAG || (mode != "replay" && mode != "fault") { return Err(usage()); }
        run(Path::new(project), Path::new(scene), Path::new(output), mode == "fault")
    })())
}

fn usage() -> String {
    format!("usage: me-player --nographics {} replay|fault PROJECT SCENE OUTPUT", replay::FLAG)
}

fn run(project: &Path, scene: &Path, output: &Path, fault: bool) -> Result<(), String> {
    if !fault && !scene.file_name().is_some_and(|name| name.to_string_lossy().ends_with(".mscene.bin")) {
        return Err("Sprite part replay requires the cooked .mscene.bin scene".into());
    }
    let project = project.canonicalize().map_err(|error| error.to_string())?;
    let mut app = load_app(&project, Some(scene), true)?;
    let [width, height] = replay::SIZE;
    let options = Options::parse(["--width".into(), width.to_string().into(), "--height".into(), height.to_string().into()])?
        .ok_or("missing Player replay options")?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|error| error.to_string())?;
    let (canvas, mut presentation) = begin_offscreen_session(&mut app, &project, None, None, &options, &gpu)?;
    canvas.refresh(&mut app);
    let root = replay::root(&mut app.world)?;
    let mut log = replay::output(output).map_err(|error| error.to_string())?;
    let info = gpu.adapter.get_info();
    let record = |log: &mut std::fs::File, kind, data| replay::record(log, kind, data).map_err(|error| error.to_string());
    record(&mut log, "adapter", json!({"name": info.name, "backend": format!("{:?}", info.backend), "vendor": info.vendor, "device": info.device}))?;

    let result = (|| {
        for frame in 0..=if fault { 0 } else { 33 } {
            if frame == 15 {
                replay::request(&mut app.world, replay::SLEEVE, 202)?;
                let (rgba, _) = presentation.capture(&mut app, &gpu, width, height)?;
                write_png(&output.join("pause-f14.png"), &rgba, width, height)?;
                let scene = presentation.prepared_extracted_scene(&app);
                record(&mut log, "paused", replay::step(&app.world, root, &scene, presentation.scene_renderer())?)?;
            }
            if frame == 16 { replay::request(&mut app.world, replay::SLEEVE, 101)?; }
            if frame == 17 { replay::interleave(&mut app.world)?; }
            if frame >= 31 { replay::queue_case(&mut app.world, frame)?; }
            if frame > 0 && !canvas.tick_fixed_preparing_canvas(&mut app, |app| { presentation.sync_canvas_mask_assets(app); }) {
                return Err(format!("Player did not advance F{frame}"));
            }
            if replay::FRAMES.contains(&frame) {
                let (rgba, _) = presentation.capture(&mut app, &gpu, width, height)?;
                write_png(&output.join(format!("f{frame}.png")), &rgba, width, height)?;
            } else {
                presentation.prepare_frame(&mut app, &gpu)?;
            }
            let scene = presentation.prepared_extracted_scene(&app);
            record(&mut log, if frame <= 30 { "frame" } else { "queue-check" }, replay::step(&app.world, root, &scene, presentation.scene_renderer())?)?;
        }
        Ok(())
    })();
    crate::end_player_session(&mut app);
    result
}
