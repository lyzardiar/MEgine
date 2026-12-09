use me_scene::capsule_cast_2d_probe::{self as probe, Report};
use std::path::Path;

pub(crate) fn run(project: &Path, _: &Path) -> Result<Report, String> {
    me_base::init_telemetry(true);
    let mut app = crate::build_editor_app(true);
    let mut editor = crate::state::EditorState::for_project(project.to_owned(), me_project::asset_mount(project));
    editor.open_scene_document(&project.join(probe::SCENE), &mut app)?;
    let mut report = Report::default();
    editor.enter_play_mode_with(&mut app, |_, app, scripts| {
        let result = me_script::begin_play_session(&mut app.world, scripts);
        // Read F0 before the Editor console drains startup diagnostics.
        report.collect(&mut app.world, 0);
        result
    });
    if !editor.is_playing || editor.play_step_count != 0 { return Err("Editor did not enter Play at frame zero".into()); }
    for step in 1..=probe::LAST_STEP {
        editor.step_play_frame_with(&mut app, |_, app| {
            app.tick_fixed_once();
            report.collect(&mut app.world, step);
        });
    }
    editor.exit_play_mode(&mut app);
    Ok(report)
}
