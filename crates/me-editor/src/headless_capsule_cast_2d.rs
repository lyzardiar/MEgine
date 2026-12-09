use me_scene::capsule_cast_2d_probe::{self as probe, Report};
use me_scene::capsule_overlap_2d_probe as overlap;
use std::{ffi::OsString, path::Path};

pub(crate) fn run_if_requested(args: &[OsString]) -> bool {
    let result = overlap::run_if_requested(args, |project, _| run_fixture(project, overlap::SCENE, overlap::LAST_STEP, overlap::Report::collect))
        .map(|result| ("Capsule Overlap 2D", result))
        .or_else(|| probe::run_if_requested(args, run).map(|result| ("Capsule Cast 2D", result)));
    let Some((name, result)) = result else { return false; };
    if let Err(error) = result { eprintln!("{name} verification failed: {error}"); std::process::exit(1); }
    true
}

fn run(project: &Path, _: &Path) -> Result<Report, String> {
    run_fixture(project, probe::SCENE, probe::LAST_STEP, Report::collect)
}

fn run_fixture<R: Default>(project: &Path, scene: &str, last_step: u64, collect: fn(&mut R, &mut me_ecs::World, u64)) -> Result<R, String> {
    me_base::init_telemetry(true);
    let mut app = crate::build_editor_app(true);
    let mut editor = crate::state::EditorState::for_project(project.to_owned(), me_project::asset_mount(project));
    editor.open_scene_document(&project.join(scene), &mut app)?;
    let mut report = R::default();
    editor.enter_play_mode_with(&mut app, |_, app, scripts| {
        let result = me_script::begin_play_session(&mut app.world, scripts);
        // Read F0 before the Editor console drains startup diagnostics.
        collect(&mut report, &mut app.world, 0);
        result
    });
    if !editor.is_playing || editor.play_step_count != 0 { return Err("Editor did not enter Play at frame zero".into()); }
    for step in 1..=last_step {
        editor.step_play_frame_with(&mut app, |_, app| {
            app.tick_fixed_once();
            collect(&mut report, &mut app.world, step);
        });
    }
    editor.exit_play_mode(&mut app);
    Ok(report)
}
