use me_scene::overlap_point_2d_probe::{self as probe, Report};
use std::{ffi::OsString, path::Path};

#[path = "headless_capsule_cast_2d.rs"]
mod capsule;

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    if let Some(result) = me_scene::capsule_cast_2d_probe::run_if_requested(args, capsule::run) {
        return Some(result.map_err(|error| format!("Capsule Cast 2D verification failed: {error}")));
    }
    probe::run_if_requested(args, "editor-play", run_overlap_point)
        .map(|result| result.map_err(|error| format!("Overlap Point 2D verification failed: {error}")))
}

fn run_overlap_point(project: &Path, _: &Path) -> Result<Report, String> {
    me_base::init_telemetry(true);
    let mut app = crate::build_editor_app(true);
    let mut editor = crate::state::EditorState::for_project(project.to_owned(), me_project::asset_mount(project));
    editor.open_scene_document(&project.join(probe::SCENE), &mut app)?;
    editor.enter_play_mode_with(&mut app, |_, app, scripts| me_script::begin_play_session(&mut app.world, scripts));
    if !editor.is_playing || editor.play_step_count != 0 { return Err("Editor did not enter Play at frame zero".into()); }
    let report = probe::replay(&mut app, |app| editor.step_play_frame_with(app, |_, app| app.tick_fixed_once()));
    editor.exit_play_mode(&mut app);
    Ok(report)
}
