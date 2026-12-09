use me_app::App;
use me_project::Project;
use me_scene::{SceneAsset, relative_joint_2d_probe::{self as probe, Host}};
use me_scene::wheel_joint_2d_probe as wheel;
use std::{ffi::OsString, path::Path};

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    let wheel_requested = wheel::options(args);
    let is_wheel = wheel_requested.is_some();
    wheel_requested.or_else(|| probe::options(args, probe::VERIFY)).map(|options| {
        let (report, root) = options?;
        let project = Project::open(&root).map_err(|error| error.to_string())?;
        let mut host = Player { root: &project.root, app: None };
        if is_wheel { wheel::run(&mut host, &project, probe::Source::Cooked, &report) }
        else { probe::run(&mut host, &project, probe::Source::Cooked, &report) }
    })
}

struct Player<'a> {
    root: &'a Path,
    app: Option<App>,
}

impl Host for Player<'_> {
    fn reset(&mut self, path: &Path, scene: &SceneAsset) -> Result<(), String> {
        if let Some(mut previous) = self.app.take() { crate::end_player_session(&mut previous); }
        let mut app = crate::new_player_app(true);
        crate::restore_player_scene(&mut app, self.root, path, scene)?;
        crate::begin_player_session(&mut app, self.root, None)?;
        self.app = Some(app);
        Ok(())
    }

    fn app(&mut self) -> &mut App { self.app.as_mut().expect("Player initialized by reset") }
}

impl Drop for Player<'_> {
    fn drop(&mut self) {
        if let Some(mut app) = self.app.take() { crate::end_player_session(&mut app); }
    }
}
