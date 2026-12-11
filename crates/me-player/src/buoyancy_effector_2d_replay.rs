use crate::{Options, PlayerStartup, begin_player_session, end_player_session, prepare_player_startup};
use me_project::{Role, StartupReporter};
use me_scene::buoyancy_effector_2d_probe as probe;
use std::{ffi::OsString, path::Path};

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    probe::arguments(args).map(|options| options.and_then(|(output, project)| run(&output, &project)))
}

fn run(output: &Path, root: &Path) -> Result<(), String> {
    me_base::init_telemetry(true);
    let mut options = Options::parse(["--nographics".into(), "--project".into(), root.as_os_str().to_owned()])?
        .ok_or("missing Player options")?;
    options.audio_report = None;
    let mut reporter = StartupReporter::new(None, Role::Player, root, None).map_err(|error| error.to_string())?;
    let PlayerStartup { mut app, project, scene, script_entry, .. } =
        prepare_player_startup(&options, &mut reporter, None, true).map_err(|error| error.to_string())?;
    let scene = scene.filter(|path| path.file_name().is_some_and(|name| name.to_string_lossy().ends_with(".mscene.bin")))
        .ok_or("Player startup scene must be a production-cooked .mscene.bin")?;
    begin_player_session(&mut app, &project, script_entry)?;
    let step = probe::first_step(&mut app, &scene);
    end_player_session(&mut app);
    probe::write_report(output, "Player", vec![step?])
}
