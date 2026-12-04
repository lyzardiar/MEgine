//! Offscreen acceptance of the native Editor's authoring, Scene preview and Game paths.

mod game;
mod ui;

use crate::{compositor::EditorCompositor, game_input::GameViewportMetrics, state::{EditorState, GameAspect}};
use me_app::App;
use me_ecs::Entity;
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_render::RenderPipelineAsset;
use me_scene::{SceneName, TransactionLog};
use me_ui::UiRect;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}, sync::Arc};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const FLAG: &str = "--verify-particles-3d";
const PACK: &str = "assets/particles-3d";
const EVIDENCE: &str = "tmp/docs-artifacts";

#[derive(Deserialize)]
struct Contract {
    fixed_dt: f64,
    dimensions: [u32; 2],
    main_emitter_stable_id: u64,
    main_frames: Vec<[u64; 6]>,
    main_spawned_ordinals: Vec<u64>,
    loop_emitter_stable_id: u64,
    loop_frames: Vec<[u64; 6]>,
    world_emitter_stable_id: u64,
    world_samples: Vec<WorldSample>,
    world_zero_emitters: Vec<u64>,
    world_visibility: Vec<[u64; 3]>,
    billboard_fixed_step: u64,
    billboard_probes: BTreeMap<String, Vec<(u64, [u32; 2], u32, [[u32; 2]; 4])>>,
    billboard_quadrant_linear_rgba8: [[u8; 4]; 4],
    billboard_extra_probes: Vec<(String, [u32; 2], [u8; 4])>,
    depth_blend_fixed_step: u64,
    depth_blend_baseline_fixed_step: u64,
    depth_blend_expected_alive: u64,
    depth_blend_expected_submitted_quads: usize,
    depth_blend_probes: Vec<(String, [u32; 2], String, Vec<(u64, String, String)>, [u8; 4])>,
    depth_unchanged_pixels: BTreeMap<String, [u32; 2]>,
}

type WorldSample = (u64, u64, u64, [f64; 3], [f64; 4], f64);

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == FLAG)?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), format!("{FLAG} requires --nographics"))?;
        let output = path_arg(args, index)?;
        if let Some(cooked) = args.iter().position(|arg| arg == "--cooked-authoring") {
            let output = output_dir(&std::env::current_dir()?, &output)?;
            return ui::verify_cooked_authoring(&output, &path_arg(args, cooked)?);
        }
        let project = args.iter().position(|arg| arg == "--project").map(|index| path_arg(args, index)).transpose()?;
        let workspace_replay = args.iter().any(|arg| arg == "--workspace-replay");
        std::thread::Builder::new().name("particles-3d-verification".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(&output, project.as_deref(), workspace_replay).map_err(|error| error.to_string()))?
            .join().map_err(|_| "Particle 3D verification thread panicked")??;
        Ok(())
    })())
}

fn path_arg(args: &[String], index: usize) -> Result<PathBuf> {
    args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--")).map(PathBuf::from)
        .ok_or_else(|| format!("{} requires a directory", args[index]).into())
}

fn require(condition: bool, message: impl Into<String>) -> Result {
    if condition { Ok(()) } else { Err(message.into().into()) }
}

fn write_json(path: &Path, value: &impl serde::Serialize) -> Result {
    fs::write(path, serde_json::to_vec_pretty(value)?)?;
    Ok(())
}

fn output_dir(root: &Path, output: &Path) -> Result<PathBuf> {
    let evidence = root.join(EVIDENCE);
    let output = std::path::absolute(output)?;
    require(output.starts_with(&evidence) && output != evidence && !output.components().any(|part| part == std::path::Component::ParentDir),
        format!("output must be a subdirectory of {EVIDENCE}"))?;
    fs::create_dir_all(&output)?;
    let output = output.canonicalize()?;
    require(output.starts_with(evidence.canonicalize()?), "output resolves outside the evidence directory")?;
    Ok(output)
}

fn fingerprint_inputs(base: &Path, dir: &Path, hashes: &mut BTreeMap<PathBuf, String>) -> Result {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() { fingerprint_inputs(base, &path, hashes)?; }
        else if entry.file_type()?.is_file() { hashes.insert(path.strip_prefix(base)?.to_owned(), blake3::hash(&fs::read(&path)?).to_hex().to_string()); }
    }
    Ok(())
}

fn verify(output: &Path, project: Option<&Path>, workspace_replay: bool) -> Result {
    let root = std::env::current_dir()?;
    let source = project.unwrap_or(Path::new(PACK)).canonicalize()?;
    let output = output_dir(&root, output)?;
    require(!output.starts_with(&source), "evidence directory must be outside the fixture source")?;
    let mut inputs = BTreeMap::new();
    fingerprint_inputs(&source, &source.join("assets"), &mut inputs)?;
    for name in ["contract.json", me_project::PROJECT_FILE] {
        inputs.insert(name.into(), blake3::hash(&fs::read(source.join(name))?).to_hex().to_string());
    }
    let contract: Contract = serde_json::from_slice(&fs::read(source.join("contract.json"))?)?;
    let project = output.join("project");
    fs::create_dir_all(&project)?;
    require(project.canonicalize()?.starts_with(&output), "project copy resolves outside the evidence directory")?;
    crate::headless_canvas::copy_fixture(&source.join("assets"), &project.join("assets"))?;
    fs::copy(source.join(me_project::PROJECT_FILE), project.join(me_project::PROJECT_FILE))?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
    let info = gpu.adapter.get_info();
    let mut editor = Editor::new(project, output.clone(), contract, gpu)?;
    if workspace_replay {
        let groups = ui::replay_workspace(&mut editor);
        let passed = groups.values().filter(|group| group["passed"] == true).count();
        let report = output.join("p3d-04-workspace.json");
        write_json(&report, &json!({
            "schema_version": 1, "host": "editor", "build_id": me_project::BUILD_ID,
            "args": std::env::args().skip(1).collect::<Vec<_>>(), "inputs_blake3": inputs,
            "adapter": info.name, "backend": format!("{:?}", info.backend), "driver_info": info.driver_info,
            "fixed_dt": editor.contract.fixed_dt, "groups": groups, "exit_code": u8::from(passed != groups.len()),
        }))?;
        println!("P3D-04 workspace replay {passed}/{}; {}", groups.len(), report.display());
        return require(passed == groups.len(), "see p3d-04-workspace.json for failed checks");
    }
    let mut groups = BTreeMap::new();
    for (name, run) in [
        ("authoring", ui::authoring as fn(&mut Editor, &mut Vec<Value>) -> Result),
        ("playback", ui::playback), ("scrub", ui::scrub), ("layout", ui::layout), ("isolation", ui::isolation),
    ] {
        let mut observations = Vec::new();
        let result = run(&mut editor, &mut observations);
        groups.insert(name, json!({"passed": result.is_ok(), "error": result.err().map(|e| e.to_string()), "observations": observations}));
    }
    let game = game::run(&mut editor);
    let passed = groups.values().filter(|group| group["passed"] == true).count();
    write_json(&output.join("p3d-04.json"), &json!({
        "schema_version": 1, "host": "editor", "build_id": me_project::BUILD_ID,
        "args": std::env::args().skip(1).collect::<Vec<_>>(), "inputs_blake3": inputs,
        "adapter": info.name, "backend": format!("{:?}", info.backend), "driver": info.driver, "driver_info": info.driver_info,
        "vendor": info.vendor, "device": info.device, "format": format!("{:?}", editor.format),
        "fixed_dt": editor.contract.fixed_dt, "dimensions": editor.contract.dimensions,
        "groups": groups, "game": game, "exit_code": u8::from(passed != 5 || game.iter().any(|row| row["passed"] != true)),
    }))?;
    let game_passed = game.iter().filter(|row| row["passed"] == true).count();
    println!("P3D-04 Editor groups {passed}/5; Game scenes {game_passed}/{}; {}", game.len(), output.join("p3d-04.json").display());
    require(passed == 5 && game_passed == game.len(), "see p3d-04.json for failed checks")
}

struct Editor {
    app: App,
    state: EditorState,
    compositor: EditorCompositor,
    gpu: Arc<GpuDevice>,
    format: me_gpu::wgpu::TextureFormat,
    output: PathBuf,
    contract: Contract,
}

impl Editor {
    fn new(project: PathBuf, output: PathBuf, contract: Contract, gpu: Arc<GpuDevice>) -> Result<Self> {
        let [width, height] = contract.dimensions;
        let format = OffscreenCaptureTarget::try_new(&gpu, width, height)?.format;
        let compositor = EditorCompositor::new(Arc::clone(&gpu), format);
        let mut state = EditorState::for_project(project.clone(), project.join("assets"));
        state.game_aspect = GameAspect::Free;
        state.game_maximize_on_play = false;
        state.show_grid = false;
        state.show_gizmos = false;
        let mut app = crate::build_editor_app(true);
        app.insert_resource(GameViewportMetrics { texture_limit: gpu.device.limits().max_texture_dimension_2d, dpi_scale: 1.0 });
        Ok(Self { app, state, compositor, gpu, format, output, contract })
    }

    fn open(&mut self, name: &str) -> Result<PathBuf> {
        self.state.exit_play_mode(&mut self.app);
        let path = self.state.project_root.join("assets/scenes").join(format!("{name}.mscene.ron"));
        self.state.open_scene_document(&path, &mut self.app)?;
        let mut pipeline = self.app.world.resource_mut::<RenderPipelineAsset>();
        pipeline.render_scale = 1.0;
        pipeline.anti_aliasing = me_render::AntiAliasingMode::Disabled;
        self.app.tick_edit_only();
        Ok(path)
    }

    fn entity(&mut self, name: &str) -> Result<Entity> {
        self.app.world.query::<(Entity, &SceneName)>().iter(&self.app.world)
            .find_map(|(entity, label)| (label.0 == name).then_some(entity)).ok_or_else(|| format!("missing entity {name}").into())
    }

    fn select(&mut self, name: &str) -> Result<Entity> {
        let entity = self.entity(name)?;
        self.state.select_entity(Some(entity), &self.app);
        Ok(entity)
    }

    fn slot(&self) -> UiRect {
        let [width, height] = self.contract.dimensions;
        UiRect { width: width as f32, height: height as f32, ..Default::default() }
    }

    fn history(&self) -> (usize, usize, bool) {
        let log = self.app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len(), self.state.scene_dirty)
    }
}
