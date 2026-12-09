use crate::state::{EditorState, ViewportTab};
use me_app::App;
use me_project::{Project, Role, StartupReporter};
use me_scene::constant_force_2d_probe::{self as probe, Host, Options};
use std::{ffi::OsString, path::PathBuf};

#[path = "headless_surface_effector_2d.rs"]
mod surface;
#[path = "headless_constant_force_2d_ue.rs"]
mod inspector;

pub(crate) fn run_effectors_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    if let Some(result) = surface::run_platform_if_requested(args) {
        return Some(result.map_err(|error| format!("Platform Effector 2D verification failed: {error}")));
    }
    if let Some(result) = surface::run_if_requested(args) {
        return Some(result.map_err(|error| format!("Surface Effector 2D verification failed: {error}")));
    }
    probe::arguments(args).map(|options| options.and_then(run)).or_else(|| inspector::run_if_requested(args))
        .map(|result| result.map_err(|error| format!("Constant Force 2D verification failed: {error}")))
}

fn run(options: Options) -> Result<(), String> {
    me_base::init_telemetry(true);
    let project = Project::open(&options.project).map_err(|error| error.to_string())?;
    let scene = project.scene(None, Role::Editor, true).map_err(|error| error.to_string())?;
    if !scene.relative.to_string_lossy().ends_with(".mscene.ron") { return Err("Editor requires an authored .mscene.ron startup scene".into()); }
    let mut reporter = StartupReporter::new(None, Role::Editor, &options.project, None).map_err(|error| error.to_string())?;
    reporter.acquire_project_activity(&project.root).map_err(|error| error.to_string())?;
    let mut host = EditorGame { state: EditorState::for_project(project.root, project.assets), app: crate::build_editor_app(true), scene: scene.absolute };
    let metadata = probe::SceneInput::read("editor", &scene.relative, &host.scene)?;
    let result = probe::run(&mut host, &options, metadata);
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
        if self.state.active_scene_path.as_deref() != Some(self.scene.as_path()) { return Err("Editor did not open the startup scene".into()); }
        self.state.enter_play_mode(&mut self.app);
        if !self.state.game_live() || self.state.viewport_tab != ViewportTab::Game || self.state.play_step_count != 0 { return Err("Editor did not enter Game at fixed step zero".into()); }
        Ok(&mut self.app)
    }

    fn app(&mut self) -> &mut App { &mut self.app }

    fn paused_frame(&mut self, _: f32) -> Result<(), String> {
        self.state.toggle_pause();
        if !self.state.is_paused || self.state.game_live() { return Err("Editor Game did not pause".into()); }
        self.app.tick_edit_only();
        self.state.toggle_pause();
        if !self.state.game_live() { return Err("Editor Game did not resume".into()); }
        Ok(())
    }

    fn step_once(&mut self) -> Result<(), String> {
        let before = self.state.play_step_count;
        self.state.step_play_frame(&mut self.app);
        if self.state.play_step_count != before + 1 || !self.state.is_paused { return Err("Editor Game did not execute one manual step".into()); }
        Ok(())
    }
}
