use crate::{PlayerStartup, args::Options};
use me_project::{Project, Role, RuntimeSceneCatalog, StartupReporter};
use me_scene::capsule_cast_2d_probe::{self as probe, Report};
use std::path::Path;

pub(crate) fn run(project: &Path, output: &Path) -> Result<Report, String> {
    run_fixture(project, output, probe::SCENE, probe::LAST_STEP, Report::collect)
}

pub(crate) fn run_fixture<R: Default>(project: &Path, output: &Path, scene: &str, last_step: u64,
    collect: fn(&mut R, &mut me_ecs::World, u64)) -> Result<R, String> {
    let package = Project::open(project).map_err(|error| error.to_string())?;
    let catalog = RuntimeSceneCatalog::from_build(&package).map_err(|error| error.to_string())?
        .ok_or("2D capsule verification requires a Cook package with a build scene catalog")?;
    let startup = catalog.startup().map_err(|error| error.to_string())?;
    if startup.path != scene || !startup.load_path().ends_with(".mscene.bin") {
        return Err(format!("expected cooked startup for {scene}, got {} ({})", startup.path, startup.load_path()));
    }
    me_base::init_telemetry(false);
    let options = Options::parse(["--project".into(), project.as_os_str().into(), "--scene".into(), startup.load_path().into(),
        "--nographics".into(), "--out".into(), output.as_os_str().into()])?
        .ok_or("missing Player verification options")?;
    let mut reporter = StartupReporter::new(None, Role::Player, project, None).map_err(|error| error.to_string())?;
    let PlayerStartup { mut app, project, script_entry, .. } =
        crate::prepare_player_startup(&options, &mut reporter, None, true).map_err(|error| error.to_string())?;
    if let Err(error) = crate::begin_player_session(&mut app, &project, script_entry) {
        crate::end_player_session(&mut app);
        return Err(error);
    }
    let mut report = R::default();
    collect(&mut report, &mut app.world, 0);
    for step in 1..=last_step {
        app.tick_fixed_once();
        collect(&mut report, &mut app.world, step);
    }
    crate::end_player_session(&mut app);
    Ok(report)
}
