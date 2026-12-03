//! CO-01 through CO-07 replay through production Editor sessions and authoring input.

mod archive;
mod author;
mod input;
mod play_scene;
mod runtime;
mod scene;
mod shared;

use crate::headless_physics_3d::evidence::{Result, output_directory_under, require, sha256, write_json};
use crate::headless_polygon_collider_2d::replay::Editor;
use crate::state::EditorState;
use input::Probe;
use me_app::App;
use runtime::{EVIDENCE, FLAG};
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}};

const CAPTURE: &str = "--composite-collider-capture";
const SCENE_ONLY: &str = "--composite-collider-scene-only";
const PLAY_SCENE_ONLY: &str = "--composite-collider-play-scene-only";
const SIZE: [u32; 2] = [880, 640];
const INSPECTOR_WIDTH: f32 = 200.0;

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == FLAG)?;
    let capture = args.iter().any(|arg| arg == CAPTURE);
    let scene_only = args.iter().any(|arg| arg == SCENE_ONLY);
    let play_scene_only = args.iter().any(|arg| arg == PLAY_SCENE_ONLY);
    let mut repro = repro_args(capture, scene_only);
    if play_scene_only { repro.push(PLAY_SCENE_ONLY.into()); }
    let verify_args = repro.clone();
    let result = (|| {
        require(args.iter().any(|arg| arg == "--nographics"), || format!("{FLAG} requires --nographics"))?;
        let output = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--")).ok_or("missing composite collider proof directory")?.clone();
        std::thread::Builder::new().name("composite-collider-2d-verify".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || {
                if play_scene_only { return play_scene::verify(&output_directory_under(Path::new(&output), EVIDENCE)?, &verify_args); }
                verify(Path::new(&output), capture, scene_only)
            }).map_err(message)?
            .join().map_err(|_| "composite collider verification thread panicked".to_owned())?
    })();
    Some(result.map_err(|err| {
        let exe = std::env::current_exe().map_or_else(|_| "me-editor".into(), |path| path.display().to_string());
        format!("{err}; rerun: \"{exe}\" {}", repro.join(" "))
    }))
}

fn verify(path: &Path, capture: bool, scene_only: bool) -> Result {
    let output = output_directory_under(path, EVIDENCE)?;
    let args = repro_args(capture, scene_only);
    if scene_only { return scene::verify(&output, true, &args); }
    let project = output.join("project");
    fs::create_dir(&project).map_err(|err| format!("create fresh verification project {}: {err}", project.display()))?;
    let author = verify_author(&output, &project, capture);
    let runtime = runtime::run(&mut EditorRuntime::default(), "editor", &output, &args);
    let scene = if capture { scene::verify(&output, true, &repro_args(false, true)) } else { Ok(()) };
    let errors: Vec<_> = [author, runtime, scene].into_iter().filter_map(std::result::Result::err).collect();
    require(errors.is_empty(), || errors.join("\n"))
}

#[derive(Default)]
struct EditorRuntime(Option<(EditorState, App)>);

impl runtime::Host for EditorRuntime {
    fn load(&mut self, root: &Path, scene: &Path) -> Result {
        let (state, app) = self.0.get_or_insert_with(|| (EditorState::for_project(root.to_owned(), root.join("assets")), crate::build_editor_app(true)));
        state.open_scene_document(scene, app)?;
        require(state.active_scene_path.as_deref() == Some(scene), || format!("Editor did not open {}", scene.display()))?;
        state.enter_play_mode(app);
        require(state.is_playing && !state.is_paused && state.play_step_count == 0, || "Editor failed to enter Play at fixed step 0".into())
    }

    fn app(&mut self) -> &mut App { &mut self.0.as_mut().expect("loaded Editor runtime").1 }
}

impl Drop for EditorRuntime {
    fn drop(&mut self) {
        if let Some((state, app)) = &mut self.0 && state.is_playing { state.exit_play_mode(app); }
    }
}

fn verify_author(output: &Path, project: &Path, capture: bool) -> Result {
    let mut fixtures = Vec::new();
    let mut cases = Vec::new();
    let setup = (|| -> Result {
        let assets = project.join("assets");
        fs::create_dir(&assets).map_err(message)?;
        let fixture = project.join("author-source.mscene.ron");
        fs::write(&fixture, author::fixture()).map_err(message)?;
        fs::copy(&fixture, assets.join("author.mscene.ron")).map_err(message)?;
        fixtures.push(fixture);
        fixtures.extend(shared::install(project)?);
        let editor = Editor::new(project, output, SIZE, capture)?;
        let mut probe = Probe::new(editor, capture);
        for (id, check) in [("CO-UE-03", author::run as fn(&mut Probe) -> Result), ("CO-07.legacy", archive::legacy), ("CO-07.tilemap-slot", archive::tilemap_slot)] {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(&mut probe)))
                .unwrap_or_else(|panic| Err(panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).into())).unwrap_or_else(|| "probe panicked".into())));
            cases.push(json!({"id": id, "requirement": "CO-07", "passed": result.is_ok(), "error": result.err(), "steps": std::mem::take(&mut probe.steps)}));
        }
        Ok(())
    })();
    let passed = cases.iter().filter(|case| case["passed"] == true).count();
    let failed = cases.len() - passed + usize::from(setup.is_err());
    let executable = std::env::current_exe().map_err(message)?;
    let args = repro_args(capture, false);
    let hash = |path: &Path| -> Value {
        match fs::File::open(path).map_err(message).and_then(sha256) {
            Ok(digest) => json!({"path": path, "sha256": digest}),
            Err(error) => json!({"path": path, "error": error}),
        }
    };
    fixtures.extend(["author.mscene.ron", "author-saved.mscene.bin"].into_iter().map(|name| project.join("assets").join(name)).filter(|path| path.exists()));
    let hashes: Vec<_> = fixtures.iter().map(|path| hash(path)).collect();
    let bin = hash(&executable);
    let failed = failed + usize::from(bin.get("error").is_some() || hashes.iter().any(|item| item.get("error").is_some()));
    let report = output.join("editor-author-receipt.json");
    write_json(&report, &json!({"schema_version": 1, "viewport": SIZE, "inspector_width": INSPECTOR_WIDTH, "capture": capture, "debug_assertions": cfg!(debug_assertions),
        "passed": passed, "failed": failed, "exit_code": usize::from(failed != 0), "setup_error": setup.err(), "cases": cases,
        "fixture_sha256": hashes, "executable": bin, "repro": {"executable": executable, "args": args}}))?;
    println!("Composite Collider 2D Editor: {passed} passed, {failed} failed; {}", report.display());
    require(failed == 0, || format!("see {}", report.display()))
}

fn repro_args(capture: bool, scene_only: bool) -> Vec<String> {
    let mut args = vec!["--nographics".into(), FLAG.into(), format!("{EVIDENCE}/rerun-{}", std::process::id())];
    if capture { args.push(CAPTURE.into()); }
    if scene_only { args.push(SCENE_ONLY.into()); }
    args
}

fn asset(probe: &Probe, name: &str) -> PathBuf { probe.editor.state.assets_root.join(name) }
fn message(error: impl std::fmt::Display) -> String { error.to_string() }
