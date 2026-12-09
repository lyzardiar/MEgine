use crate::state::{EditorState, ViewportTab};
use me_app::App;
use me_project::{Project, Role, StartupReporter};
use me_scene::platform_effector_2d_probe as platform;
use me_scene::surface_effector_2d_probe::{self as probe, Host};
use std::{ffi::OsString, path::{Path, PathBuf}};

#[path = "headless_surface_effector_2d_capture.rs"]
mod capture;

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    // The fixed-step parser also claims the project flag shared by both commands.
    capture::capture_if_requested(args).map(|result| result.map_err(|error| format!("SFE-10 capture: {error}")))
        .or_else(|| probe::arguments(args).map(|options| options.and_then(|(output, project)| run(&output, &project, None))))
}

pub(super) fn run_platform_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    platform::arguments(args).map(|options| options.and_then(|options| run(&options.output, &options.project, Some(&options))))
}

fn run(output: &Path, root: &Path, verification: Option<&platform::Options>) -> Result<(), String> {
    me_base::init_telemetry(true);
    let project = Project::open(root).map_err(|error| error.to_string())?;
    let scene = project.scene(None, Role::Editor, true).map_err(|error| error.to_string())?;
    if !scene.relative.file_name().is_some_and(|name| name.to_string_lossy().ends_with(".mscene.ron")) {
        return Err("Editor startup scene must be an authored .mscene.ron".into());
    }
    if let Some(archive) = verification.and_then(|options| options.archive) {
        archive.validate_source(true, &std::fs::read(&scene.absolute).map_err(|error| error.to_string())?)?;
    }
    let mut reporter = StartupReporter::new(None, Role::Editor, root, None).map_err(|error| error.to_string())?;
    reporter.acquire_project_activity(&project.root).map_err(|error| error.to_string())?;
    let mut host = EditorGame { state: EditorState::for_project(project.root, project.assets), app: crate::build_editor_app(true), scene: scene.absolute };
    let result = match verification {
        Some(options) => platform::run(&mut host, options, "editor"),
        None => probe::run(&mut host, output),
    };
    host.stop();
    result
}

struct EditorGame { state: EditorState, app: App, scene: PathBuf }

impl EditorGame {
    fn stop(&mut self) {
        if self.state.is_playing { self.state.exit_play_mode(&mut self.app); }
    }
}

impl Host for EditorGame {
    fn reset(&mut self) -> Result<&mut App, String> {
        self.stop();
        self.state.open_scene_document(&self.scene, &mut self.app)?;
        if self.state.active_scene_path.as_deref() != Some(self.scene.as_path()) { return Err("Editor did not open the project startup scene".into()); }
        self.state.enter_play_mode(&mut self.app);
        if !self.state.game_live() || self.state.viewport_tab != ViewportTab::Game || self.state.play_step_count != 0 {
            return Err("Editor did not enter Game at fixed step zero".into());
        }
        Ok(&mut self.app)
    }

    fn app(&mut self) -> &mut App { &mut self.app }

    fn paused_frame(&mut self, dt: f32) -> Result<(), String> {
        self.state.toggle_pause();
        let paused = self.state.is_paused;
        if self.state.game_live() { self.app.tick(dt); }
        else { self.app.tick_edit_only(); }
        self.state.toggle_pause();
        if !paused || !self.state.game_live() { return Err("Editor failed the Game pause/resume transition".into()); }
        Ok(())
    }
}
