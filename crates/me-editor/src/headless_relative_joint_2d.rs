mod ui;

use crate::state::EditorState;
use me_app::App;
use me_project::Project;
use me_scene::{SceneAsset, relative_joint_2d_probe::{self as probe, Host}};
use std::{ffi::OsString, path::Path};

pub(crate) fn dispatch(args: &[OsString]) -> Option<(&'static str, Result<(), String>)> {
    crate::headless_area_force_2d::run_if_requested(args).map(|result| ("Area Directional Force 2D", result))
        .or_else(|| run_if_requested(args).map(|result| ("Relative Joint 2D", result)))
}

fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    if let Some(options) = probe::options(args, probe::VERIFY_UI) {
        return Some(options.and_then(|(report, project)| ui::run(&project, &report)));
    }
    probe::options(args, probe::VERIFY).map(|options| {
        let (report, root) = options?;
        let project = Project::open(&root).map_err(|error| error.to_string())?;
        let mut host = Editor {
            state: EditorState::for_project(project.root.clone(), project.assets.clone()),
            app: crate::build_editor_app(true),
        };
        probe::run(&mut host, &project, probe::Source::Author, &report)
    })
}

struct Editor {
    state: EditorState,
    app: App,
}

impl Host for Editor {
    fn reset(&mut self, path: &Path, _: &SceneAsset) -> Result<(), String> {
        self.stop();
        self.state.open_scene_document(path, &mut self.app)?;
        self.state.enter_play_mode(&mut self.app);
        if !self.state.is_playing || self.state.play_step_count != 0 { return Err("Editor failed to enter Play at F0".into()); }
        Ok(())
    }

    fn app(&mut self) -> &mut App { &mut self.app }
}

impl Editor {
    fn stop(&mut self) {
        if self.state.is_playing { self.state.exit_play_mode(&mut self.app); }
    }
}

impl Drop for Editor {
    fn drop(&mut self) { self.stop(); }
}
