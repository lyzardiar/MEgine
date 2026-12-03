//! Per-frame receipts for RectMaskSoftnessProbe in the normal Player capture session.

use super::{App, GpuDevice, Options, Path, PlayerCanvas, Presentation, ScriptFrame, write_png};
use me_ui_bridge::{canvas_rect_mask_softness_probe::{FixturePack, Probe, read_stencil, write_json}, canvas_text_overflow_report::TextOverflowEventTrace};
use serde_json::{Value, json};
use std::{fs, path::PathBuf};

pub(super) fn fixture_probe(project: &Path, scene: &Path, size: [u32; 2], frames: Vec<ScriptFrame>) -> Result<Probe, String> {
    let pack = FixturePack::load(&project.join("manifest.json"))?;
    let scene = fs::canonicalize(project.join(scene)).map_err(|err| err.to_string())?;
    let mut matches = pack.cases.iter().filter(|case| case.viewport == size && fs::canonicalize(project.join(&case.scene)).ok().as_ref() == Some(&scene));
    let case = matches.next().ok_or("no matching scene/viewport in softness-fixtures manifest")?;
    if matches.next().is_some() { return Err("ambiguous scene/viewport in softness-fixtures manifest".into()); }
    if frames.iter().any(|frame| frame.aspect.is_some() || frame.text_overflow.is_some() || frame.observe_stack || !frame.before.is_empty() || !frame.checks.is_empty()) {
        return Err("softness-fixtures require the standard Canvas event list".into());
    }
    case.probe(frames.into_iter().map(|frame| frame.events).collect())
}

pub(super) fn validate(options: &Options) -> Result<(), String> {
    if options.capture.is_none() { return Err("RectMaskSoftnessProbe requires --headless-capture".into()); }
    if options.frame_debug_capture.is_some() || options.screen_reader_replay.is_some() || options.animated_tiles_report.is_some()
        || options.platformer_state_report.is_some() || options.camera_follow_report.is_some() || options.sprite_skin_report.is_some()
        || options.physics_2d_joints_state.is_some() || options.particle_2d_collision_report.is_some() || options.particle_2d_subemitters_report.is_some()
    {
        return Err("RectMaskSoftnessProbe owns the Canvas capture timeline and report".into());
    }
    Ok(())
}

pub(super) fn replay(app: &mut App, canvas: &mut PlayerCanvas, presentation: &mut Presentation, gpu: &GpuDevice,
    mut probe: Probe, script: &Path, scene: &Path, options: &Options) -> Result<(), String> {
    let absolute = |path: &Path| std::path::absolute(path).map_err(|err| err.to_string());
    let final_png = absolute(options.capture.as_deref().ok_or("missing --headless-capture")?)?;
    let script_path = absolute(script)?;
    let dir = final_png.parent().ok_or("capture needs a parent directory")?;
    let stem = final_png.file_stem().and_then(|name| name.to_str()).ok_or("capture needs a UTF-8 filename")?;
    let frame_report = options.canvas_rect_mask_softness_report.as_deref().map(absolute).transpose()?;
    let report = frame_report.as_deref().and_then(Path::parent).unwrap_or(dir).join("frames.json");
    let path_for_report = |png: &Path| -> Result<PathBuf, String> {
        if report.parent() == png.parent() {
            Ok(png.file_name().ok_or("capture needs a filename")?.into())
        } else { Ok(png.to_owned()) }
    };
    if report == final_png || report == script_path || frame_report.as_ref().is_some_and(|path| *path == final_png || *path == script_path) {
        return Err("RectMaskSoftnessProbe requires distinct script, image and report paths".into());
    }
    let mut replay = probe.resolve(&app.world, scene)?;
    presentation.sync_canvas_mask_assets(app);
    canvas.refresh(app);
    app.world.init_resource::<TextOverflowEventTrace>();
    let count = probe.frames.len();
    let case_id = probe.frames.last().ok_or("no Player replay steps")?.id.clone();
    let mut frames = Vec::with_capacity(count);
    for (index, step) in probe.frames.iter_mut().enumerate() {
        let mut row = (|| -> Result<Value, String> {
            let events = step.input(script)?;
            let expected = events.len();
            replay.apply(&mut app.world, step)?;
            if step.softness.is_some() { canvas.refresh(app); }
            canvas.apply_frame(app, events, 0.0, &[], None)?;
            if !step.initial && !canvas.tick_fixed_preparing_canvas(app, |app| { presentation.sync_canvas_mask_assets(app); }) {
                return Err("Player Canvas target unavailable".into());
            }
            let size @ [width, height] = canvas.target_size();
            let (rgba, _) = presentation.capture(app, gpu, width, height)?;
            let stencil = if step.needs_stencil() {
                let mask = replay.template.ok_or("missing template entity")?;
                let mut frozen = presentation.freeze_frame(app, gpu, size)?;
                Some(read_stencil(&mut frozen, presentation.scene_renderer(), gpu, mask.to_bits(), size)?)
            } else { None };
            canvas.report_cancels(app);
            let input = replay.observe_input(&mut app.world, expected)?;
            let png = if index + 1 == count { final_png.clone() } else { dir.join(format!("{stem}-{:03}.png", index + 1)) };
            let mut evidence = replay.sample(&app.world, step, "player", size, &rgba, stencil.as_deref(), input, &path_for_report(&png)?)?;
            write_png(&png, &rgba, width, height)?;
            if let (Some(stencil), Some(cpu)) = (stencil, evidence.cpu_plane) {
                let frame_stem = png.file_stem().ok_or("capture needs a filename")?.to_string_lossy();
                for (kind, pixels) in [("stencil", stencil), ("cpu", cpu)] {
                    let plane = dir.join(format!("{frame_stem}-{kind}.png"));
                    write_png(&plane, &pixels, width, height)?;
                    evidence.row["template_planes"][kind] = json!(path_for_report(&plane)?);
                }
            }
            Ok(evidence.row)
        })().map_err(|err| format!("RectMaskSoftnessProbe Player frame {:?}: {err}", step.id))?;
        row["case_id"] = json!(case_id);
        row["frame"] = json!(index);
        frames.push(row);
    }
    if let Some(parent) = report.parent() { fs::create_dir_all(parent).map_err(|err| err.to_string())?; }
    if let Some(path) = frame_report.filter(|path| *path != report) {
        write_json(&path, frames.last().ok_or("no Player replay evidence")?)?;
    }
    write_json(&report, &json!({"schema_version": 1, "host": "player", "frames": frames}))?;
    println!("RectMask2D Softness Player: {} frames -> {}", frames.len(), report.display());
    Ok(())
}
