use me_ecs::{Resource, bevy_ecs};
use me_project::{Project, Role, RuntimeSceneCatalog, StartupReporter};
use me_scene::physics_read_2d_replay as replay;
use std::{ffi::OsString, path::Path};

#[derive(Resource)]
pub(crate) struct StartupProbe;

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    let flag = "--verify-physics-read-2d";
    if !args.iter().any(|arg| arg == flag) { return None; }
    Some((|| {
        if !args.iter().any(|arg| arg == "--nographics") { return Err("physics read replay requires --nographics".into()); }
        run(replay::cli_arg(args, "--project")?, replay::cli_arg(args, flag)?)
    })())
}

fn run(project: &Path, output: &Path) -> Result<(), String> {
    let package = Project::open(project).map_err(|e| e.to_string())?;
    let catalog = RuntimeSceneCatalog::from_build(&package).map_err(|e| e.to_string())?
        .ok_or("physics read replay requires a Cook package with a build scene catalog")?;
    let scene = catalog.startup().map_err(|e| e.to_string())?;
    if scene.path != replay::SCENE || scene.load_path() != replay::COOKED_SCENE {
        return Err(format!("expected cooked physics read fixture, got {}", scene.load_path()));
    }
    let options = crate::args::Options::parse(["--project".into(), project.as_os_str().into(), "--scene".into(), scene.load_path().into(),
        "--nographics".into(), "--out".into(), output.as_os_str().into()])?.ok_or("missing verification options")?;
    let mut reporter = StartupReporter::new(None, Role::Player, project, None).map_err(|e| e.to_string())?;
    let crate::PlayerStartup { mut app, project, script_entry, .. } =
        crate::prepare_player_startup(&options, &mut reporter, None, true).map_err(|e| e.to_string())?;
    replay::prepare_startup(&mut app)?;
    app.insert_resource(StartupProbe);
    let startup = crate::begin_player_session(&mut app, &project, script_entry);
    let report = replay::run(&mut app, "cooked-player", |app, fixed| {
        if fixed { app.tick_fixed_once(); } else { app.tick(0.0); }
    });
    crate::end_player_session(&mut app);
    replay::write_report(output, report)?;
    startup
}
