//! Windowless particle script emission replay using the Editor Play lifecycle.
mod shared;

use crate::state::{EditorLayout, EditorState};
use me_app::App;
use std::ffi::OsString;
use std::path::Path;

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    shared::dispatch(args, |project, output| shared::run("Editor", project, output, open, start, stop))
}

fn open(project: &Path, scene: &str) -> shared::Result<(EditorState, App)> {
    let mut app = crate::build_editor_app(true);
    app.insert_resource(crate::script_ui::AdditiveProbeReadsScriptLogs);
    let mut state = EditorState::for_project(project.to_owned(), project.join("assets"));
    state.apply_layout(EditorLayout::Default);
    state.game_maximize_on_play = false;
    state.open_scene_document(&project.join(scene), &mut app)?;
    Ok((state, app))
}

fn start(state: &mut EditorState, app: &mut App) -> shared::Result {
    state.enter_play_mode(app);
    if !state.is_playing { return Err("Editor failed to enter Play".into()); }
    Ok(())
}

fn stop(state: &mut EditorState, app: &mut App) -> shared::Result {
    state.exit_play_mode(app);
    if state.is_playing { return Err("Editor failed to Stop".into()); }
    Ok(())
}
