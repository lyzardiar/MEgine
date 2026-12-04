use me_scene::box_cast_2d_probe::{self as probe, Report};
use std::path::Path;

pub(crate) fn run(project: &Path) -> Result<Report, String> {
    let mut app = crate::load_app(project, Some(Path::new(probe::SCENE)), true)?;
    crate::begin_player_session(&mut app, project, None)?;
    let report = probe::collect(&mut app.world);
    crate::end_player_session(&mut app);
    Ok(report)
}
