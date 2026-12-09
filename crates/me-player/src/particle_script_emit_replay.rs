//! Windowless particle script emission replay using the Native Player lifecycle.
#[path = "../../me-editor/src/headless_particles_2d_script_emit/shared.rs"]
mod shared;

use me_app::{App, Time};
use std::{ffi::OsString, path::{Path, PathBuf}};

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    shared::dispatch(args, |project, output| shared::run("Player", project, output, open, start, stop))
}

fn open(project: &Path, scene: &str) -> shared::Result<(PathBuf, App)> {
    Ok((project.to_owned(), crate::load_app(project, Some(Path::new(scene)), true)?))
}

fn start(project: &mut PathBuf, app: &mut App) -> shared::Result {
    app.world.resource_mut::<Time>().reset();
    let script = me_project::Project::open(project)?.manifest.script_entry;
    crate::begin_player_session(app, project, Some(script))?;
    Ok(())
}

fn stop(_: &mut PathBuf, app: &mut App) -> shared::Result {
    crate::end_player_session(app);
    Ok(())
}
