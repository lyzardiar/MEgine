use crate::state::EditorState;
use me_scene::physics_read_2d_replay as replay;
use std::{ffi::OsString, path::Path};

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    let verify = "--verify-physics-read-2d";
    let stage = "--stage-physics-read-2d";
    if !args.iter().any(|arg| arg == verify || arg == stage) { return None; }
    Some((|| {
        if !args.iter().any(|arg| arg == "--nographics") { return Err("physics read replay requires --nographics".into()); }
        if args.iter().any(|arg| arg == stage) { return replay::stage(replay::cli_arg(args, stage)?); }
        run(replay::cli_arg(args, "--project")?, replay::cli_arg(args, verify)?)
    })())
}

fn run(project: &Path, output: &Path) -> Result<(), String> {
    let project = project.canonicalize().map_err(|error| error.to_string())?;
    let mut app = crate::build_editor_app(true);
    app.insert_resource(crate::script_ui::AdditiveProbeReadsScriptLogs);
    let mut state = EditorState::for_project(project.clone(), project.join("assets"));
    state.game_maximize_on_play = false;
    state.open_scene_document(&project.join(replay::SCENE), &mut app).map_err(|error| error.to_string())?;
    replay::prepare_startup(&mut app)?;
    state.enter_play_mode_with(&mut app, |_, app, scripts| {
        me_script::begin_play_session(&mut app.world, scripts)?;
        replay::apply_awake_request(app);
        Ok(())
    });
    let report = replay::run(&mut app, "editor-play", |app, fixed| {
        if fixed { state.step_play_frame(app); } else { app.tick(0.0); }
    });
    state.exit_play_mode(&mut app);
    replay::write_report(output, report)
}
