use super::{Editor, Result, require};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_ui::UiRect;
use me_ui_bridge::{PointerAction, canvas_text_overflow_report::TextOverflowEventTrace, virtual_camera_2d_replay::{self as replay, Action, Edits, Evidence, Phase, Session}};
use me_platform::MouseButton;
use std::{fs, path::Path};

pub(super) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == replay::FLAG)?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), "--verify-virtual-camera-2d requires --nographics")?;
        let Some([scenario, output]) = args.get(index + 1..index + 3) else { return Err("expected <scenario.json> <output-dir>".into()); };
        run(Path::new(scenario), Path::new(output))
    })())
}

fn game_rect([width, height]: [u32; 2]) -> UiRect { UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 } }

fn run(scenario_path: &Path, output: &Path) -> Result {
    let (scenario, scene) = replay::load(scenario_path)?;
    let scene = std::path::absolute(scene)?;
    let project = scene.parent().ok_or("scene has no project directory")?;
    let scene_sha = replay::digest(&scene)?;
    let mut extent = scenario.extent;
    let mut last_extent = extent;
    me_base::init_telemetry(false);
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
    let limit = gpu.device.limits().max_texture_dimension_2d;
    let mut editor = Editor::new(gpu, project.to_owned());
    editor.load(scene.to_str().ok_or("scene path must be UTF-8")?)?;
    editor.app.insert_resource(TextOverflowEventTrace::default());
    fs::create_dir_all(output)?;

    let author = scenario.frames.iter().any(|frame| frame.actions.iter().any(|action| matches!(action, Action::Inspector { .. })));
    if !author {
        super::camera_stack_probe::start_game(&mut editor, extent)?;
    }
    let mut author = AuthorReplay::default();
    let mut edits = Edits::default();
    let mut evidence = Evidence::default();
    let mut samples = Vec::new();
    for (index, frame) in scenario.frames.into_iter().enumerate() {
        let mut events = Vec::new();
        let mut author_sample = None;
        let mut step = false;
        let manual_steps = editor.state.play_step_count;
        for action in frame.actions {
            match action {
                Action::Resize { extent: size } => {
                    extent = size;
                    editor.state.sync_game_slot(&mut editor.app, game_rect(size));
                }
                Action::Session { value: Session::Pause } => {
                    if !editor.state.is_paused { editor.state.toggle_audio_pause(&mut editor.app); }
                }
                Action::Session { value: Session::Step } => { step = true; }
                Action::Session { value: Session::Stop } => { editor.state.exit_play_mode(&mut editor.app); }
                Action::Pointer { phase, xy } => events.push((phase, xy)),
                Action::Inspector { operation } => {
                    let extra = author.apply(&mut editor, output, &operation)?;
                    author_sample = Some((operation, extra));
                    editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
                }
                edit => edits.apply(&mut editor.app.world, &edit)?,
            }
        }
        let steps = if editor.state.play_step_count > manual_steps {
            u32::try_from(editor.state.play_step_count - manual_steps)?
        } else if !editor.state.is_playing {
            editor.app.tick_edit_only();
            0
        } else if step {
            editor.app.tick_fixed_once();
            1
        } else if editor.state.is_paused { 0 } else {
            replay::tick(&mut editor.app, frame.fixed_steps)?;
            frame.fixed_steps
        };
        require(steps == frame.fixed_steps, format!("frame {index}: executed {steps} fixed steps, expected {}", frame.fixed_steps))?;
        let slot = game_rect(extent);
        editor.state.sync_game_slot(&mut editor.app, slot);
        for (phase, xy) in events {
            let action = match phase { Phase::Down => PointerAction::Press(MouseButton::Left), Phase::Up => PointerAction::Release(MouseButton::Left) };
            editor.state.route_game_pointer(&mut editor.app, slot, Some(xy), action);
        }
        let capture = if extent.contains(&0) { None } else {
            last_extent = extent;
            let name = format!("frame-{index:03}.png");
            editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot)?.save(output.join(&name))?;
            Some(name)
        };
        let presented = editor.app.world.get_resource::<crate::game_input::GameScreenPlan>().and_then(|plan| plan.0.clone());
        let mut sample = evidence.sample(&mut editor.app.world, index, steps, extent, last_extent, limit, presented.as_deref());
        sample["capture"] = serde_json::json!(capture);
        if let Some(slot) = edits.take_slot_reuse() { sample["slot_reuse"] = slot; }
        if let Some((operation, extra)) = author_sample {
            sample["author"] = author.sample(&mut editor, output, &operation, extra, index, scenario.case_id == "VC-05-inspector")?;
        }
        samples.push(sample);
    }
    replay::write(output, "editor", &scenario.case_id, scenario_path, scene_sha, samples)?;
    Ok(())
}

mod author;
use author::AuthorReplay;
