use crate::{args::Options, headless_capture::begin_offscreen_session, load_app, read_player_scene, restore_player_scene, write_png};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_ui_bridge::{canvas_replay::CanvasEvent, canvas_text_overflow_report::TextOverflowEventTrace, virtual_camera_2d_replay::{self as replay, Action, Edits, Evidence, Phase, Session}};
use std::{ffi::{OsStr, OsString}, fs, path::Path};

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    let index = args.iter().position(|arg| arg == replay::FLAG)?;
    Some((|| {
        let [scenario, output] = args.get(index + 1..index + 3).ok_or("expected <scenario.json> <output-dir>")? else { unreachable!() };
        run(Path::new(scenario), Path::new(output))
    })())
}

fn run(scenario_path: &Path, output: &Path) -> Result<(), String> {
    let (scenario, scene) = replay::load(scenario_path)?;
    let scene = std::path::absolute(scene).map_err(|error| error.to_string())?;
    let project = scene.parent().ok_or("scene has no project directory")?;
    let scene_sha = replay::digest(&scene)?;
    let mut extent = scenario.extent;
    let mut last_extent = extent;
    let mut options = Options::parse([OsStr::new("--headless-capture").to_owned()])?.ok_or("missing Player options")?;
    [options.width, options.height] = extent;
    me_base::init_telemetry(false);
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|error| error.to_string())?;
    let limit = gpu.device.limits().max_texture_dimension_2d;
    let mut app = load_app(project, Some(&scene), true)?;
    let (mut canvas, mut presentation) = begin_offscreen_session(&mut app, project, None, None, &options, &gpu)?;
    app.insert_resource(TextOverflowEventTrace::default());
    fs::create_dir_all(output).map_err(|error| error.to_string())?;

    let mut edits = Edits::default();
    let mut evidence = Evidence::default();
    let mut samples = Vec::new();
    let mut paused = false;
    let mut playing = true;
    for (index, frame) in scenario.frames.into_iter().enumerate() {
        let mut events = Vec::new();
        let mut step = false;
        for action in frame.actions {
            match action {
                Action::Resize { extent: size } => {
                    extent = size;
                    canvas.set_replay_viewport(&mut app, size, 1.0, [0.0; 2])?;
                }
                Action::Session { value: Session::Pause } => paused = true,
                Action::Session { value: Session::Step } => { paused = true; step = true; }
                Action::Session { value: Session::Stop } => {
                    let snapshot = read_player_scene(&scene)?;
                    restore_player_scene(&mut app, project, &scene, &snapshot)?;
                    playing = false;
                }
                Action::Pointer { phase, xy } => events.push(CanvasEvent::left(Some(xy), matches!(phase, Phase::Down))),
                Action::Inspector { .. } => return Err("Inspector actions require Editor".into()),
                edit => edits.apply(&mut app.world, &edit)?,
            }
        }
        let steps = if !playing {
            app.tick_edit_only();
            0
        } else if step {
            app.tick_fixed_once();
            1
        } else if paused { 0 } else {
            replay::tick(&mut app, frame.fixed_steps)?;
            frame.fixed_steps
        };
        if steps != frame.fixed_steps { return Err(format!("frame {index}: executed {steps} fixed steps, expected {}", frame.fixed_steps)); }
        canvas.refresh(&mut app);
        canvas.apply_observed_frame(&mut app, events, |_, _| {})?;
        let capture = if extent.contains(&0) { None } else {
            last_extent = extent;
            let name = format!("frame-{index:03}.png");
            let (rgba, _) = presentation.capture(&mut app, &gpu, extent[0], extent[1])?;
            write_png(&output.join(&name), &rgba, extent[0], extent[1])?;
            Some(name)
        };
        let presented = app.world.get_resource::<crate::canvas::PlayerScreenPlan>().and_then(|plan| plan.0.clone());
        let mut sample = evidence.sample(&mut app.world, index, steps, extent, last_extent, limit, presented.as_deref());
        sample["capture"] = serde_json::json!(capture);
        if let Some(slot) = edits.take_slot_reuse() { sample["slot_reuse"] = slot; }
        samples.push(sample);
    }
    replay::write(output, "player", &scenario.case_id, scenario_path, scene_sha, samples)
}
