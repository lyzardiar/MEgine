//! AF-04 authoring and AF-05 Editor Game evidence using the production Play/Stop lifecycle.
mod authoring;

use crate::headless_physics_3d::evidence::{require, write_json};
use crate::state::{EditorState, ViewportTab};
use me_app::App;
use me_scene::{SceneAsset, area_force_2d_probe::{self as probe, ProbeHost}, save_scene_ron};
use serde_json::json;
use std::{ffi::OsString, fs, path::{Path, PathBuf}};

const VERIFY: &str = "--verify-physics-2d-area-force";

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    args.iter().any(|arg| arg == VERIFY).then(|| run(args))
}

fn run(args: &[OsString]) -> Result<(), String> {
    let (output, fixture) = parse(args)?;
    me_base::init_telemetry(true);
    let project = fs::canonicalize(&fixture).map_err(|error| format!("fixture {}: {error}", fixture.display()))?;
    fs::create_dir_all(&output).map_err(message)?;
    let output = fs::canonicalize(output).map_err(message)?;
    let stage = me_project::StagingDir::new(&output).map_err(message)?;
    let game = {
        let mut host = EditorGame { editor: Editor::new(project.clone(), me_project::asset_mount(&project)), stage: stage.path() };
        probe::run(&mut host, &project)
    };
    let game = game.and_then(|report| {
        let path = output.join(probe::REPORT_FILE);
        let data = serde_json::to_vec_pretty(&report).map_err(message)?;
        fs::write(&path, data).map_err(|error| format!("write {}: {error}", path.display()))?;
        probe::validate(&report)?;
        let samples: usize = report.tracks.iter().map(|track| track.steps.len()).sum();
        println!("Editor Game AreaDirectionalForce2D: {} tracks, {samples} step samples, {}", report.tracks.len(), path.display());
        Ok(())
    });

    let author = authoring::run(&project, stage.path());
    let path = output.join("af04-authoring.json");
    let executable = std::env::current_exe().map_err(message)?;
    let repro = [std::ffi::OsStr::new("--nographics"), std::ffi::OsStr::new(VERIFY), output.as_os_str(),
        std::ffi::OsStr::new("--area-force-project"), project.as_os_str()];
    write_json(&path, &json!({ "case": "AF-04", "passed": author.is_ok(), "evidence": author.as_ref().ok(), "error": author.as_ref().err(),
        "repro": { "executable": executable, "args": repro.map(|arg| arg.to_string_lossy()) } }))?;
    println!("AF-04 {}: {}", if author.is_ok() { "passed" } else { "failed" }, path.display());
    let quote = |path: &Path| {
        let value = path.to_string_lossy();
        let escaped = if cfg!(windows) { value.replace('\'', "''") } else { value.replace('\'', "'\\''") };
        format!("'{escaped}'")
    };
    let invoke = if cfg!(windows) { "& " } else { "" };
    println!("Repro: {invoke}{} --nographics {VERIFY} {} --area-force-project {}", quote(&executable), quote(&output), quote(&project));
    match (game, author) {
        (Err(game), Err(author)) => Err(format!("AF-05: {game}\nAF-04: {author}")),
        (Err(error), _) => Err(format!("AF-05: {error}")),
        (_, Err(error)) => Err(format!("AF-04: {error}")),
        _ => Ok(()),
    }
}

fn parse(args: &[OsString]) -> Result<(PathBuf, PathBuf), String> {
    let mut output = None;
    let mut project = None;
    let mut nographics = false;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let target = match arg.to_str() {
            Some("--nographics") if !nographics => { nographics = true; continue; }
            Some(VERIFY) if output.is_none() => &mut output,
            Some("--area-force-project") if project.is_none() => &mut project,
            _ => return Err(format!("unexpected area-force option {arg:?}")),
        };
        let value = args.next().filter(|value| !value.is_empty() && !value.to_string_lossy().starts_with("--"))
            .ok_or_else(|| format!("missing path for {arg:?}"))?;
        *target = Some(PathBuf::from(value));
    }
    if !nographics { return Err(format!("{VERIFY} requires --nographics")); }
    Ok((output.ok_or("missing area-force output directory")?, project.unwrap_or_else(|| probe::FIXTURE_PROJECT.into())))
}

fn message(error: impl std::fmt::Display) -> String { error.to_string() }

struct Editor {
    state: EditorState,
    app: App,
}

impl Editor {
    fn new(project: PathBuf, assets: PathBuf) -> Self {
        Self { state: EditorState::for_project(project, assets), app: crate::build_editor_app(true) }
    }

    fn open(&mut self, scene: &Path) -> Result<(), String> {
        self.state.open_scene_document(scene, &mut self.app)?;
        require(self.state.active_scene_path.as_deref() == Some(scene) && !self.state.is_playing, || format!("Editor did not open {}", scene.display()))
    }

    fn play(&mut self) -> Result<(), String> {
        self.state.enter_play_mode(&mut self.app);
        require(self.state.is_playing && !self.state.is_paused && self.state.viewport_tab == ViewportTab::Game && self.state.play_step_count == 0,
            || "Editor did not enter Game at fixed step zero".into())
    }

    fn stop(&mut self) {
        if self.state.is_playing { self.state.exit_play_mode(&mut self.app); }
    }
}

impl Drop for Editor {
    fn drop(&mut self) { self.stop(); }
}

struct EditorGame<'a> {
    editor: Editor,
    stage: &'a Path,
}

impl ProbeHost for EditorGame<'_> {
    fn reset(&mut self, scene_path: &Path, scene: &SceneAsset) -> Result<(), String> {
        self.editor.stop();
        let staged = self.stage.join(scene_path.file_name().ok_or("missing fixture scene filename")?);
        save_scene_ron(&staged, scene).map_err(message)?;
        self.editor.open(&staged)?;
        self.editor.play()
    }

    fn app(&mut self) -> &mut App { &mut self.editor.app }
}
