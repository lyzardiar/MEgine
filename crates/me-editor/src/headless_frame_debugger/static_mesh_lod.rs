//! LD-07 replay through the production Editor's input, compositor and scene document paths.

mod authoring;
mod fixture;
mod frames;
mod input;
mod lifecycle;
mod plan;
mod presentation;

use super::{Editor, Result, require};
use me_ecs::{Entity, SceneRecordId};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_render::{LodGroup, LodMemberRef};
use me_scene::TransactionLog;
use me_ui::{DockNode, DockTab, SplitAxis};
use serde::Serialize;
use serde_json::{Value, json};
use std::{fs, path::Path};
use winit::keyboard::{KeyCode, ModifiersState};

const FLAG: &str = "--verify-static-mesh-lod";
const PLAN_FLAG: &str = "--static-mesh-lod-plan";
const OUTPUT_ROOT: &str = "tmp/docs-artifacts/static-mesh-lod";
const WINDOW: [u32; 2] = [880, 640];
const INSPECTOR: f32 = 200.0;
const CTRL: ModifiersState = ModifiersState::CONTROL;

pub(super) fn run_if_requested(args: &[String]) -> Option<Result> {
    let plan_index = args.iter().position(|arg| arg == PLAN_FLAG);
    let Some(index) = args.iter().position(|arg| arg == FLAG) else {
        return plan_index.map(|_| Err(format!("{PLAN_FLAG} requires {FLAG}").into()));
    };
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), format!("{FLAG} requires --nographics"))?;
        let path = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--")).ok_or("expected --verify-static-mesh-lod <output directory>")?;
        let output = crate::headless_physics_3d::evidence::output_directory_under(Path::new(path), OUTPUT_ROOT)?;
        let plan_path = plan_index.map(|index| args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--"))
            .ok_or("expected --static-mesh-lod-plan <JSON>")).transpose()?;
        let no_timestamps = args.iter().any(|arg| arg == "--no-gpu-timestamps");
        let executable = std::env::current_exe()?;
        let mut binary = blake3::Hasher::new();
        std::io::copy(&mut fs::File::open(&executable)?, &mut binary)?;
        let mut rerun = vec!["--nographics", FLAG, path.as_str()];
        if no_timestamps { rerun.push("--no-gpu-timestamps"); }
        if let Some(path) = plan_path { rerun.extend([PLAN_FLAG, path.as_str()]); }
        let mut report = Report::default();
        let result: Result = std::thread::scope(|scope| {
            let worker = std::thread::Builder::new().name("static-mesh-lod-verification".into()).stack_size(16 * 1024 * 1024)
                .spawn_scoped(scope, || trapped(|| run(&output, no_timestamps, plan_path.map(Path::new), &mut report)).map_err(|error| error.to_string()))?;
            worker.join().map_err(|_| "LODGroup verification worker panicked")?.map_err(Into::into)
        });
        let error = result.as_ref().err().map(ToString::to_string);
        let exit_code = u8::from(result.is_err());
        let saved = output.join("ld-07-editor-report.json");
        fs::write(&saved, serde_json::to_vec_pretty(&json!({
            "schema_version": 1, "id": "LD-07", "visual_spec": "LD-UE-01", "window": WINDOW,
            "inspector_width": INSPECTOR, "exit_code": exit_code, "error": error,
            "engine": me_project::EngineInfo::current(me_project::Role::Editor), "binary_blake3": binary.finalize().to_hex().as_str(),
            "repro": {"cwd": std::env::current_dir()?, "executable": executable, "args": rerun},
            "probe": report,
        }))?)?;
        println!("LODGroup LD-07: {} passed, {} failed; {}", report.cases.iter().filter(|case| case.passed).count(),
            report.cases.iter().filter(|case| !case.passed).count() + usize::from(result.is_err() && report.cases.is_empty()), saved.display());
        result
    })())
}

fn trapped(run: impl FnOnce() -> Result) -> Result {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).unwrap_or_else(|panic| {
        let message = panic.downcast_ref::<String>().map(String::as_str).or_else(|| panic.downcast_ref::<&str>().copied()).unwrap_or("unknown panic");
        Err(format!("Editor probe panicked: {message}").into())
    })
}

#[derive(Default, Serialize)]
struct Report {
    adapter: String,
    backend: String,
    fixture: Value,
    cases: Vec<Case>,
}

#[derive(Serialize)]
struct Case { name: &'static str, passed: bool, error: Option<String>, steps: Vec<Value> }

fn run(output: &Path, no_timestamps: bool, plan_path: Option<&Path>, report: &mut Report) -> Result {
    let project = output.join("project");
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, disable_timestamp_query: no_timestamps, ..Default::default() })?;
    report.adapter = gpu.caps.adapter_name.clone();
    report.backend = format!("{:?}", gpu.caps.backend);
    let mut editor = Editor::new(gpu, project);
    report.fixture = fixture::stage(&mut editor, plan_path.is_some())?;
    let mut probe = Probe { editor, output, steps: Vec::new() };
    run_case(&mut probe, report, "add-component", Probe::add_component);
    run_case(&mut probe, report, "author-input-and-bounds", Probe::author_fields);
    run_case(&mut probe, report, "level-count-and-undo", Probe::level_controls);
    run_case(&mut probe, report, "scene-preview-and-member-identity", Probe::preview_and_member_identity);
    run_case(&mut probe, report, "archives-and-play-stop", Probe::archives_and_play);
    let author_ok = report.cases.iter().all(|case| case.passed);
    if let Some(path) = plan_path { frames::run(&mut probe.editor, output, path, &report.fixture, author_ok)?; }
    require(author_ok, "see ld-07-editor-report.json for failed cases")
}

fn run_case<'a>(probe: &mut Probe<'a>, report: &mut Report, name: &'static str, case: impl FnOnce(&mut Probe<'a>) -> Result) {
    let result = trapped(|| { probe.reset(fixture::SOURCE)?; case(probe) });
    report.cases.push(Case { name, passed: result.is_ok(), error: result.err().map(|error| error.to_string()), steps: std::mem::take(&mut probe.steps) });
}

struct Probe<'a> { editor: Editor, output: &'a Path, steps: Vec<Value> }

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Author { center: [f32; 3], diameter: f32, levels: Vec<Level> }

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Level { threshold: f32, members: Vec<Member> }

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Member { id: u64, resolved: bool }

#[derive(Clone, Debug, PartialEq, Serialize)]
struct State { author: Option<Author>, undo: usize, redo: usize, dirty: bool, playing: bool, paused: bool }

impl Probe<'_> {
    fn reset(&mut self, path: &str) -> Result {
        self.editor.load(path)?;
        self.editor.state.mesh_registry_snapshot = self.editor.compositor.scene_renderer.all_meshes().to_vec();
        self.editor.state.game_maximize_on_play = false;
        self.editor.state.scene_is_iso = true;
        self.editor.state.cam_yaw = 0.0;
        self.editor.state.cam_pitch = 0.0;
        self.editor.state.cam_distance = 8.0 / 0.45;
        self.editor.state.cam_target = me_base::Vec3::Z * (4.0 - self.editor.state.cam_distance);
        self.editor.target = OffscreenCaptureTarget::new(&self.editor.gpu, WINDOW[0], WINDOW[1]);
        self.editor.state.show_activity_bar = false;
        self.editor.state.dock.maximized = None;
        let tabs = |id, label| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, label, true)], active: 0 });
        let split = crate::workspace::SPLIT;
        let hierarchy = 160.0;
        let remaining = WINDOW[0] as f32 - hierarchy - 2.0 * split;
        self.editor.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: hierarchy / (WINDOW[0] as f32 - split), first: tabs("hierarchy", "Hierarchy"),
            second: Box::new(DockNode::Split { axis: SplitAxis::Horizontal, ratio: (remaining - INSPECTOR) / remaining,
                first: Box::new(DockNode::Split { axis: SplitAxis::Vertical, ratio: 0.5, first: tabs("scene_view", "Scene"), second: tabs("game_view", "Game") }),
                second: tabs("inspector", "Inspector") }) };
        self.select(fixture::GROUP)
    }

    fn entity(&mut self, id: u64) -> Result<Entity> {
        let world = &mut self.editor.app.world;
        world.query::<(Entity, &SceneRecordId)>().iter(world).find_map(|(entity, record)| (record.0 == id).then_some(entity))
            .ok_or_else(|| format!("fixture has no entity #{id}").into())
    }

    fn select(&mut self, id: u64) -> Result {
        let entity = self.entity(id)?;
        self.editor.state.select_entity(Some(entity), &self.editor.app);
        Ok(())
    }

    fn state_for(&mut self, id: u64) -> Result<State> {
        let entity = self.entity(id)?;
        let world = &self.editor.app.world;
        let author = world.get::<LodGroup>(entity).map(|group| Author { center: group.local_center, diameter: group.local_diameter,
            levels: group.levels.iter().map(|level| Level { threshold: level.min_screen_height, members: level.members.iter().map(|member| match *member {
                LodMemberRef::Resolved { entity, stable_id } => Member { id: stable_id, resolved: me_scene::scene_record_id(world, entity) == Some(stable_id) },
                LodMemberRef::Missing(id) => Member { id, resolved: false },
            }).collect() }).collect() });
        let history = world.resource::<TransactionLog>();
        Ok(State { author, undo: history.undo_len(), redo: history.redo_len(), dirty: self.editor.state.scene_dirty,
            playing: self.editor.state.is_playing, paused: self.editor.state.is_paused })
    }

    fn record(&mut self, name: &str) -> Result<State> {
        let state = self.state_for(fixture::GROUP)?;
        self.steps.push(json!({"step": name, "state": state}));
        Ok(state)
    }

    fn tap(&mut self, key: KeyCode) { self.editor.key(key, ModifiersState::empty()); }

    fn capture(&mut self, file: &str) -> Result {
        self.editor.screenshot(&self.output.join(file))?;
        self.steps.push(json!({"frame": file, "simulation_frame": self.editor.app.world.resource::<me_app::Time>().frame_count}));
        Ok(())
    }
}
