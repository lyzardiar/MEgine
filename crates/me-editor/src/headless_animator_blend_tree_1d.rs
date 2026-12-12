//! Run the blend tree fixtures through the normal Editor Game Play and Step commands.

use crate::{scene_ops::PlayStartup, state::EditorState};
use me_scene::animation_2d::{AnimationRuntime2D, blend_tree_evidence::{DIRECTIONAL_SCENES, OVERRIDE_LAYER_SCENES, Replay, SCENES, SUB_STATE_MACHINE_SCENES}};
use std::path::Path;

mod sidebar;

const SSM_SIDEBAR: &str = "--verify-animator-sub-state-machine-2d-graph";
const SUB_STATE_MACHINE: &str = "--verify-animator-sub-state-machine-2d";
const VERIFY: &str = "--verify-animator-blend-tree-1d";
const DIRECTIONAL: &str = "--verify-animator-blend-tree-2d-directional";
const DIRECTIONAL_SIDEBAR: &str = "--verify-animator-blend-tree-2d-directional-sidebar";
const OVERRIDE_LAYER: &str = "--verify-animator-override-layer";
const OVERRIDE_LAYER_AUTHOR: &str = "--verify-animator-override-layer-authoring";
const SIDEBAR: &str = "--verify-animator-blend-tree-1d-sidebar";

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result<(), String>> {
    let index = args.iter().position(|arg| [VERIFY, DIRECTIONAL, SIDEBAR, DIRECTIONAL_SIDEBAR, SUB_STATE_MACHINE, SSM_SIDEBAR, OVERRIDE_LAYER, OVERRIDE_LAYER_AUTHOR].contains(&arg.as_str()))?;
    Some((|| {
        if !args.iter().any(|arg| arg == "--nographics") { return Err(format!("{} requires --nographics", args[index])); }
        let output = value(args, index)?;
        let option = |flag| args.iter().position(|arg| arg == flag).map(|index| value(args, index)).transpose();
        let project = Path::new(option("--project")?.unwrap_or(".")).canonicalize().map_err(|error| error.to_string())?;
        if args[index] == OVERRIDE_LAYER_AUTHOR {
            let width = args.iter().position(|arg| arg == "--width").map(|index| match args.get(index + 1).map(String::as_str) {
                Some("409") => Ok(409),
                Some("381") => Ok(381),
                Some("200") => Ok(200),
                _ => Err("--width requires 409, 381, or 200".to_owned()),
            }).transpose()?;
            return std::thread::scope(|scope| std::thread::Builder::new().name("animator-override-layer-authoring".into()).stack_size(8 * 1024 * 1024)
                .spawn_scoped(scope, || sidebar::run_override_layer(&project, Path::new(output), width)).map_err(|error| error.to_string())?
                .join().map_err(|_| "Animator override layer authoring replay panicked".to_owned())?);
        }
        if args[index] == SSM_SIDEBAR {
            return std::thread::scope(|scope| std::thread::Builder::new().name("animator-sub-state-machine-graph".into()).stack_size(8 * 1024 * 1024)
                .spawn_scoped(scope, || sidebar::run_sub_state_machine(&project, Path::new(output))).map_err(|error| error.to_string())?
                .join().map_err(|_| "Animator sub-state machine graph replay panicked".to_owned())?);
        }
        if [SIDEBAR, DIRECTIONAL_SIDEBAR].contains(&args[index].as_str()) {
            return std::thread::scope(|scope| {
                std::thread::Builder::new().name("animator-blend-tree-sidebar".into()).stack_size(8 * 1024 * 1024)
                    .spawn_scoped(scope, || if args[index] == SIDEBAR { sidebar::run(&project, Path::new(output)) } else { sidebar::run_directional(&project, Path::new(output)) }).map_err(|error| error.to_string())?
                    .join().map_err(|_| "Animator blend tree sidebar replay panicked".to_owned())?
            });
        }
        let selected = option("--scene")?;
        let scenes = match args[index].as_str() {
            DIRECTIONAL => DIRECTIONAL_SCENES,
            SUB_STATE_MACHINE => SUB_STATE_MACHINE_SCENES,
            OVERRIDE_LAYER => OVERRIDE_LAYER_SCENES,
            _ => SCENES,
        };
        for relative in selected.as_ref().map_or(scenes, std::slice::from_ref) {
            let replays = Replay::for_scene(Path::new(relative))?;
            let scene = me_project::contained_file(&project, Path::new(relative), "SceneMissing").map_err(|error| error.to_string())?;
            for &replay in replays { run(replay, &project, &scene, Path::new(output))?; }
        }
        Ok(())
    })())
}

fn value(args: &[String], index: usize) -> Result<&str, String> {
    args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--")).map(String::as_str)
        .ok_or_else(|| format!("{} requires a path", args[index]))
}

fn run(replay: Replay, project: &Path, scene: &Path, output: &Path) -> Result<(), String> {
    let (mut state, mut app) = open(project, scene)?;
    let initial = start(replay, &mut state, &mut app);
    let result = initial.and_then(|initial| replay.record(&mut app, initial, output, |app| {
        state.step_play_frame(app);
        Ok(())
    }));
    state.exit_play_mode(&mut app);
    result
}

fn open(project: &Path, scene: &Path) -> Result<(EditorState, me_app::App), String> {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.project_root = project.to_owned();
    state.open_project_assets_dir(me_project::asset_mount(project));
    state.open_scene_document(scene, &mut app).map_err(|error| error.to_string())?;
    Ok((state, app))
}

fn start(replay: Replay, state: &mut EditorState, app: &mut me_app::App)
    -> Result<me_scene::animation_2d::blend_tree_evidence::InitialFrame, String> {
    let mut initial = Err("Editor did not reach initial animation event dispatch".to_owned());
    state.enter_play_mode_dispatching(app, |_, app, stage| match stage {
        PlayStartup::Scripts(scripts) => me_script::begin_play_session(&mut app.world, scripts),
        PlayStartup::AnimationEvents => {
            initial = replay.initialize(app);
            if initial.is_ok() { AnimationRuntime2D::dispatch_initial_events(&mut app.world); }
            Ok(())
        }
    });
    initial
}

#[cfg(test)]
#[test]
fn headless_blend_tree_trace_records_f0_nan_and_legacy_cut() {
    use serde_json::{Value, json};
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let output = project.join("tmp/docs-artifacts/subtask_b0932188/editor-spot-check");
    let read = |name: &str| -> Value {
        serde_json::from_slice(&std::fs::read(output.join(name)).unwrap()).unwrap()
    };
    run(Replay::Weights, &project, &project.join(SCENES[0]), &output).unwrap();
    let report = read("weights.json");
    let rows = report["steps"].as_array().unwrap();
    assert_eq!(rows.len(), 10);
    assert_eq!(rows[0]["children"][1]["weight"], json!(0.0));
    assert_eq!(rows[0]["events"][0]["function"], "A0");
    assert_eq!(rows[6]["events"][0]["function"], "C6");
    assert_eq!(rows[6]["events"][1]["function"], "C0");
    assert_eq!(rows[9]["parameter_input"], "NaN");
    assert_eq!(rows[9]["parameter_effective"], json!(0.0));

    run(Replay::Legacy, &project, &project.join(SCENES[4]), &output).unwrap();
    let report = read("legacy.json");
    let rows = report["steps"].as_array().unwrap();
    for (step, state, slice) in [(29, "Idle", 7), (30, "Alert", 19)] {
        let row = &rows[step];
        assert_eq!(row["state"], state);
        assert!(row["transition"]["active"].is_null());
        let sprite = row["channels"].as_array().unwrap().iter().find(|channel| channel["slot"] == 1 && channel["property"] == "SpriteFrame").unwrap();
        assert_eq!(sprite["value"]["slice"], slice);
    }
    assert_eq!(rows[30]["local_tick"], json!(0.0));
}
