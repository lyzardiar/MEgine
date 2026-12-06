//! Production Editor spatial-audio probes and offscreen capture.

use crate::{state::{EditorState, FocusPanel}, controls::EditorInputController};
use me_app::App;
use me_audio::{AudioEngine, AudioDeviceStatus};
use me_ecs::Entity;
use me_scene::{TransactionLog, spatial_audio_replay::{STEP_FRAMES, WINDOW, resolve_entity}};
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}};

mod capture;
mod runtime;
mod ui;

const PROJECT: &str = "assets/spatial-audio-mvp";
const ARTIFACTS: &str = "tmp/docs-artifacts/spatial-audio";
const SCENE: &str = "scenes/SpatialArena.mscene.ron";
type Result<T = ()> = std::result::Result<T, String>;

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let verify = args.iter().position(|arg| arg == "--verify-spatial-audio");
    let capture = args.iter().position(|arg| arg == "--capture-spatial-audio");
    let index = verify.or(capture)?;
    Some((|| {
        require(verify.is_none() || capture.is_none(), "choose one spatial audio mode")?;
        require(args.iter().any(|arg| arg == "--nographics"), "spatial audio probes require --nographics")?;
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("expected a spatial audio output path")?;
        let output = artifact_path(Path::new(output))?;
        let option = |flag| args.iter().position(|arg| arg == flag).map(|i| {
            args.get(i + 1).filter(|arg| !arg.starts_with("--")).cloned().ok_or_else(|| format!("missing value for {flag}"))
        }).transpose();
        let player = option("--spatial-player-reports")?.map(PathBuf::from);
        let view = option("--spatial-view")?.unwrap_or_else(|| "wide".into());
        let visual_fixes = args.iter().any(|arg| arg == "--spatial-visual-fixes");
        std::thread::Builder::new().name("spatial-audio-probe".into()).stack_size(8 * 1024 * 1024).spawn(move || {
            if verify.is_none() { capture::run(&output, &view) }
            else if visual_fixes { ui::visual::verify(&output) }
            else { verify_report(&output, player.as_deref()) }
        }).map_err(err)?.join().map_err(|_| "spatial audio probe panicked")?
    })())
}

fn artifact_path(path: &Path) -> Result<PathBuf> {
    let root = std::path::absolute(ARTIFACTS).map_err(err)?;
    let output = std::path::absolute(path).map_err(err)?;
    require(output != root && output.starts_with(&root) && !output.components().any(|part| part == std::path::Component::ParentDir),
        format!("output must be a file under {ARTIFACTS}"))?;
    let parent = output.parent().ok_or("missing artifact parent")?;
    let cwd = std::env::current_dir().map_err(err)?;
    let checkout = cwd.canonicalize().map_err(err)?;
    for ancestor in output.ancestors().take_while(|ancestor| *ancestor != cwd) {
        if let Ok(metadata) = fs::symlink_metadata(ancestor) {
            require(!metadata.file_type().is_symlink() && ancestor.canonicalize().map_err(err)?.starts_with(&checkout),
                format!("artifact path escapes the checkout: {}", ancestor.display()))?;
        }
    }
    fs::create_dir_all(parent).map_err(err)?;
    Ok(output)
}

fn verify_report(output: &Path, player: Option<&Path>) -> Result {
    let mut checks = serde_json::Map::new();
    let mut sampling = serde_json::Map::new();
    {
        let stage = me_project::StagingDir::new(output.parent().ok_or("missing report parent")?).map_err(err)?;
        let cases: [(&str, fn(&mut Editor) -> Result<Value>); 9] = [
            ("SAAU-01", ui::entrypoints), ("SAAU-02", ui::range), ("SAAU-03", ui::bypass),
            ("SAAU-04", ui::arbitration), ("SAAU-05", ui::conflict), ("SAAU-06", ui::fallback),
            ("SAAU-07", ui::scene_handles), ("SAAU-08", ui::roam), ("SAAU-11", runtime::lifecycle),
        ];
        for (id, check) in cases {
            checks.insert(id.into(), outcome(Editor::new(&stage.path().join(id)).and_then(|mut editor| check(&mut editor))));
        }
        if checks["SAAU-11"]["evidence"]["passed"] == false { checks.get_mut("SAAU-11").unwrap()["passed"] = json!(false); }
        for (case, count) in [("SP-01", 6), ("SP-02", 4), ("SP-03", 7), ("SP-04", 3), ("SP-05", 3)] {
            let mut rows = Vec::new();
            let verdict = Editor::new(&stage.path().join(case)).and_then(|mut editor| runtime::sample(&mut editor, case, count, player, &mut rows));
            sampling.insert(case.into(), json!({"result": outcome(verdict), "steps": rows}));
        }
        for (id, cases) in [("SAAU-09", &["SP-01", "SP-02"][..]), ("SAAU-10", &["SP-03", "SP-04", "SP-05"][..])] {
            checks.insert(id.into(), outcome(require(cases.iter().all(|case| {
                let run = &sampling[*case];
                run["result"]["passed"] == true && run["steps"].as_array().is_some_and(|steps| steps.iter().all(|row| row["inspector_readout"]["passed"] == true))
            }), "see fixed_steps and inspector_readout").map(|()| json!(cases))));
        }
        let layout = Editor::new(&stage.path().join("layout")).and_then(|mut editor| ui::narrow(&mut editor));
        let staging_path = stage.path().to_owned();
        drop(stage);
        checks.insert("SAAU-12".into(), outcome(layout.and_then(|layout| {
            require(!staging_path.exists(), "probe staging directory remains")?;
            Ok(json!({"layout": layout, "stage_removed": true}))
        })));
    }
    let failures = checks.values().filter(|row| row["passed"] != true).count();
    let sp06 = checks["SAAU-11"].clone();
    let report = json!({"version": 1, "host": "editor", "step_hz": 60, "sample_rate": me_audio::MOCK_SAMPLE_RATE,
        "frames_per_step": STEP_FRAMES, "window": [WINDOW.start, WINDOW.end], "tolerance": runtime::TOLERANCE,
        "player_reports": player, "passed": checks.len() - failures, "failed": failures, "checks": checks, "fixed_steps": sampling, "SP-06": sp06});
    fs::write(output, serde_json::to_vec_pretty(&report).map_err(err)?).map_err(err)?;
    println!("Spatial audio Editor: {} passed, {failures} failed ({})", checks.len() - failures, output.display());
    require(failures == 0, format!("spatial audio verification failed: {}", output.display()))
}

fn outcome(result: Result<Value>) -> Value {
    match result { Ok(evidence) => json!({"passed": true, "evidence": evidence}), Err(error) => json!({"passed": false, "error": error}) }
}

struct Editor {
    app: App,
    state: EditorState,
    controls: EditorInputController,
    root: PathBuf,
}

impl Editor {
    fn new(root: &Path) -> Result<Self> {
        let project = Path::new(PROJECT);
        for dir in ["audio", "scenes"] {
            fs::create_dir_all(root.join(dir)).map_err(err)?;
            for item in fs::read_dir(project.join(dir)).map_err(err)? {
                let item = item.map_err(err)?;
                if item.file_type().map_err(err)?.is_file() { fs::copy(item.path(), root.join(dir).join(item.file_name())).map_err(err)?; }
            }
        }
        fs::copy(project.join("meproject.ron"), root.join("meproject.ron")).map_err(err)?;
        let root = root.canonicalize().map_err(err)?;
        let mut app = crate::build_editor_app(true);
        let host = crate::state::audio::host(&app).ok_or("missing Editor audio host")?;
        host.import(&mut app, &root, &root.join("audio/sfx_beacon_tone.wav"), None).map_err(|error| error.message)?;
        let mut state = EditorState::for_project(root.clone(), root.clone());
        state.open_scene_document(&root.join(SCENE), &mut app)?;
        let mut editor = Self { app, state, controls: EditorInputController::default(), root };
        editor.app.tick_edit_only();
        require(editor.audio().device_status() == AudioDeviceStatus::Headless, "expected the headless audio backend")?;
        Ok(editor)
    }

    fn entity(&mut self, id: u64) -> Result<Entity> {
        resolve_entity(&mut self.app.world, id)?.ok_or_else(|| format!("missing scene record {id}"))
    }

    fn select(&mut self, id: u64) -> Result<Entity> {
        let entity = self.entity(id)?;
        crate::state::audio::actions::select(&mut self.state, &mut self.app, Some(entity), FocusPanel::Inspector);
        Ok(entity)
    }

    fn audio(&self) -> &AudioEngine { self.app.world.get_non_send::<AudioEngine>().expect("headless audio engine") }
    fn audio_mut(&mut self) -> impl std::ops::DerefMut<Target = AudioEngine> + '_ { self.app.world.get_non_send_mut::<AudioEngine>().expect("headless audio engine") }
    fn history(&self) -> [usize; 2] {
        let log = self.app.world.resource::<TransactionLog>();
        [log.undo_len(), log.redo_len()]
    }
    fn command(&mut self, id: &str) -> Result {
        require(crate::control_actions::handle_unity_command(id, &mut self.state, &mut self.app, None), format!("command {id} was not routed"))
    }
}

fn err(error: impl std::fmt::Display) -> String { error.to_string() }
fn require(ok: bool, message: impl Into<String>) -> Result { if ok { Ok(()) } else { Err(message.into()) } }
