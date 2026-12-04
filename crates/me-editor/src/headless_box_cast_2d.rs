use me_scene::box_cast_2d_probe::{self as probe, Report};
use std::path::Path;

pub(crate) fn run(project: &Path) -> Result<Report, String> {
    me_base::init_telemetry(true);
    let mut app = crate::build_editor_app(true);
    let mut editor = crate::state::EditorState::for_project(project.to_owned(), me_project::asset_mount(project));
    editor.open_scene_document(&project.join(probe::SCENE), &mut app)?;
    let mut report = None;
    editor.enter_play_mode_with(&mut app, |_, app, scripts| {
        let result = me_script::begin_play_session(&mut app.world, scripts);
        // Editor publishes and drains startup diagnostics before returning from Play.
        report = Some(probe::collect(&mut app.world));
        result
    });
    if !editor.is_playing || editor.play_step_count != 0 { return Err("Editor did not enter Play at frame zero".into()); }
    report.ok_or_else(|| "Editor did not start the Play script session".into())
}
