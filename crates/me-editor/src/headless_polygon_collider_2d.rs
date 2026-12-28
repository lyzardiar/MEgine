//! Windowless replay of the production Scene editor and polygon runtime.

pub(crate) mod replay;
pub(crate) use replay::run_edge_author_cases;
mod runtime;

use crate::headless_physics_3d::evidence::{Result, output_directory_under, require, write_json};
use me_scene::format::SCENE_SCHEMA_VERSION;
use runtime::{EVIDENCE, FLAG, U};
use serde_json::json;
use std::{fs, path::Path};

const MAIN: [u32; 2] = [1280, 720];
const NARROW: [u32; 2] = [880, 640];
const CROSSING: [[f32; 2]; 4] = [[0., 0.], [2., 2.], [0., 2.], [2., 0.]];
const POLYGON_ID: u64 = 1;
const OTHER_ID: u64 = 2;

fn io(error: std::io::Error) -> String { error.to_string() }

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == FLAG)?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), || format!("{FLAG} requires --nographics"))?;
        let output = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--")).ok_or("missing polygon proof directory")?.clone();
        let capture = args.iter().any(|arg| arg == "--polygon-collider-capture");
        let narrow = args.iter().any(|arg| arg == "--polygon-collider-narrow");
        let args = args.to_vec();
        std::thread::Builder::new().name("polygon-collider-2d-verify".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(Path::new(&output), capture, narrow, &args)).map_err(io)?
            .join().map_err(|_| "polygon Scene verification thread panicked".to_owned())?
    })())
}

fn verify(requested: &Path, capture: bool, narrow: bool, args: &[String]) -> Result {
    let output = output_directory_under(requested, EVIDENCE)?;
    let author = verify_author(&output, capture, narrow);
    let saved = output.join("project/assets/restore.mscene.ron");
    let runtime = runtime::run(&mut EditorRuntime::default(), "editor", &output, &saved, args);
    match (author, runtime) {
        (Err(a), Err(b)) => Err(format!("{a}\n{b}")),
        (a, b) => a.and(b),
    }
}

#[derive(Default)]
pub(super) struct EditorRuntime(Option<(crate::state::EditorState, me_app::App)>);

impl runtime::Host for EditorRuntime {
    fn load(&mut self, root: &Path, scene: &Path) -> Result {
        let (state, app) = self.0.get_or_insert_with(|| (crate::state::EditorState::for_project(root.to_owned(), root.join("assets")), crate::build_editor_app(true)));
        if state.is_playing { state.exit_play_mode(app); }
        state.open_scene_document(scene, app)?;
        require(state.active_scene_path.as_deref() == Some(scene), || format!("Editor did not open {}", scene.display()))?;
        state.enter_play_mode(app);
        require(state.is_playing && !state.is_paused && state.play_step_count == 0, || "Editor failed to enter Play at zero steps".into())
    }

    fn app(&mut self) -> &mut me_app::App { &mut self.0.as_mut().expect("loaded Editor runtime").1 }
}

impl me_scene_importer::edge_collider_2d_probe::Host for EditorRuntime {
    fn load(&mut self, root: &Path, scene: &Path) -> Result { runtime::Host::load(self, root, scene) }
    fn app(&mut self) -> &mut me_app::App { runtime::Host::app(self) }
}

impl Drop for EditorRuntime {
    fn drop(&mut self) {
        if let Some((state, app)) = &mut self.0 && state.is_playing { state.exit_play_mode(app); }
    }
}

fn verify_author(output: &Path, capture: bool, narrow: bool) -> Result {
    // Reserve a fresh directory before opening a project, saving a scene or writing a frame.
    let project = output.join("project");
    fs::create_dir(&project).map_err(|error| format!("create fresh isolated project {}: {error}", project.display()))?;
    let size = if narrow { NARROW } else { MAIN };
    let mut cases = Vec::new();
    let mut fixture_hashes = json!({});
    let setup = (|| -> Result {
        let assets = project.join("assets");
        fs::create_dir(&assets).map_err(io)?;
        let max: Vec<_> = (0..64).map(|i| {
            let angle = i as f32 * std::f32::consts::TAU / 64.;
            [2. + 2. * angle.cos(), 2. + 2. * angle.sin()]
        }).collect();
        for (name, points) in [("crossing", CROSSING.as_slice()), ("u", U.as_slice()), ("restore", U.as_slice()),
            ("triangle", &[[0., 0.], [4., 0.], [0., 4.]]), ("max", max.as_slice()), ("flat", U.as_slice())] {
            let bytes = fixture_ron(name, points, if name == "flat" { 0. } else { 1. });
            fs::write(assets.join(format!("{name}.mscene.ron")), &bytes).map_err(io)?;
            fixture_hashes[name] = json!(blake3::hash(bytes.as_bytes()).to_hex().as_str());
        }
        let mut editor = replay::Editor::new(&project, output, size, capture)?;
        for (id, run) in replay::CASES {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&mut editor)))
                .unwrap_or_else(|panic| Err(panic.downcast_ref::<String>().cloned()
                    .or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).into())).unwrap_or_else(|| "replay panicked".into())));
            let steps = std::mem::take(&mut editor.steps);
            let status = if result.is_ok() { "passed" } else { "failed" };
            cases.push(json!({"id": id, "status": status, "error": result.err(), "steps": steps}));
        }
        Ok(())
    })();
    let passed = cases.iter().filter(|case| case["status"] == "passed").count();
    let failed = cases.len() - passed + usize::from(setup.is_err());
    let executable = std::env::current_exe().map_err(io)?;
    let mut rerun = vec!["--nographics", FLAG, "<fresh-output-dir-under-tmp/docs-artifacts/polygon-collider-2d>"];
    if capture { rerun.push("--polygon-collider-capture"); }
    if narrow { rerun.push("--polygon-collider-narrow"); }
    let report = output.join("editor-scene-receipt.json");
    write_json(&report, &json!({"schema_version": 1, "dimensions": {"logical": size, "output": size}, "capture": capture,
        "passed": passed, "failed": failed, "setup_error": setup.err(), "cases": cases, "fixture_blake3": fixture_hashes,
        "repro": {"executable": executable, "args": rerun}, "project": project}))?;
    println!("Polygon Scene Editor: {passed} passed, {failed} failed; {}", report.display());
    require(failed == 0, || format!("see {}", report.display()))
}

fn fixture_ron(name: &str, points: &[[f32; 2]], scale_x: f32) -> String {
    fixture_ron_for_shape(name, points, scale_x, "Polygon")
}

fn fixture_ron_for_shape(name: &str, points: &[[f32; 2]], scale_x: f32, shape: &str) -> String {
    let points = points.iter().map(|[x, y]| format!("({x:?}, {y:?})")).collect::<Vec<_>>().join(", ");
    format!(r#"(schema_version: {SCENE_SCHEMA_VERSION}, name: "{name}", entities: [
        (stable_id: {POLYGON_ID}, name: "{shape} probe", tag: "", translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0),
         scale: ({scale_x:?}, 1.0, 1.0), collider_2d: Some((shape: {shape}(vertices: [{points}]),
             offset: (0.0, 0.0), friction: 0.375, restitution: 0.125, density: 0.75, collision_mask: 5))),
        (stable_id: {OTHER_ID}, name: "Other entity", tag: "", translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0)),
    ])"#)
}
