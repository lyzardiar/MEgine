//! Editor Game adapter for the shared Rigidbody2D replay.

mod author;
mod session;

use crate::compositor::EditorCompositor;
use crate::game_input::GameViewportMetrics;
use crate::state::{EditorState, GameAspect};
use me_app::{App, Time};
use me_ecs::SceneRecordId;
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_physics::{RigidBody2D, RigidBodyInterpolation2D};
use me_project::{Project, Role};
use me_render::{ExtractedScene, RenderPipelineAsset};
use me_scene::rigidbody_2d_interpolation_probe::{self as probe, MAX_FIXED_STEPS, Mode, OUTPUT_SIZE, ProbeHost, STEP_SECONDS as STEP};
use me_ui::UiRect;
use std::{ffi::OsString, fs, path::{Path, PathBuf}, sync::Arc};

const FLAG: &str = "--verify-rigidbody-2d-interpolation";
const SLOT: UiRect = UiRect { x: 0.0, y: 0.0, width: OUTPUT_SIZE[0] as f32, height: OUTPUT_SIZE[1] as f32 };
const ACTOR_ID: u64 = 2;
const INDEPENDENT_CHILD_ID: u64 = 7;

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    let index = args.iter().position(|arg| arg == FLAG)?;
    Some((|| {
        if !args.iter().any(|arg| arg == "--nographics") { return Err(format!("{FLAG} requires --nographics")); }
        let value = |index: usize, flag: &str| args.get(index).filter(|arg| !arg.is_empty() && !arg.to_string_lossy().starts_with("--"))
            .map(PathBuf::from).ok_or_else(|| format!("{flag} requires a directory"));
        let output = value(index + 1, FLAG)?;
        let project = args.iter().position(|arg| arg == "--project").map(|i| value(i + 1, "--project")).transpose()?;
        std::thread::Builder::new().name("rigidbody-2d-interpolation".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(&output, project.as_deref())).map_err(|error| error.to_string())?
            .join().map_err(|_| "Rigidbody2D Editor verification panicked".to_owned())?
    })())
}

fn verify(output: &Path, project: Option<&Path>) -> Result<(), String> {
    fs::create_dir_all(output).map_err(|error| format!("create {}: {error}", output.display()))?;
    let output = output.canonicalize().map_err(|error| error.to_string())?;
    let source = match project {
        Some(project) => project.to_owned(),
        None => {
            let source = output.join("project");
            crate::headless_canvas::copy_fixture(Path::new(probe::FIXTURE_PROJECT), &source)
                .map_err(|error| format!("prepare {} at {}: {error}", probe::FIXTURE_PROJECT, source.display()))?;
            source
        }
    };
    let project = Project::open(&source).map_err(|error| error.to_string())?;
    let scene = project.scene(None, Role::Editor, true).map_err(|error| error.to_string())?.absolute;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|error| error.to_string())?;
    let mut host = EditorHost::new(project, scene, output.clone(), gpu);
    let runtime = probe::run(&mut host, &output);
    let lifecycle = session::run(&mut host, &output);
    host.stop();
    let results = [runtime, lifecycle, author::run(&output)];
    let failed: Vec<_> = results.into_iter().filter_map(Result::err).collect();
    if failed.is_empty() { Ok(()) } else { Err(failed.join(" | ")) }
}

struct EditorHost {
    app: App,
    state: EditorState,
    compositor: EditorCompositor,
    gpu: Arc<GpuDevice>,
    project: Project,
    scene: PathBuf,
    output: PathBuf,
    mode: Mode,
    captured: [bool; 2],
}

impl EditorHost {
    fn new(project: Project, scene: PathBuf, output: PathBuf, gpu: Arc<GpuDevice>) -> Self {
        let state = EditorState::for_project(project.root.clone(), project.assets.clone());
        let compositor = EditorCompositor::new(gpu.clone(), wgpu::TextureFormat::Rgba8UnormSrgb);
        Self { app: crate::build_editor_app(true), state, compositor, gpu, project, scene, output,
            mode: Mode::None, captured: [false; 2] }
    }

    fn open(&mut self, mode: Mode) -> Result<(), String> {
        self.stop();
        self.app = crate::build_editor_app(true);
        self.state = EditorState::for_project(self.project.root.clone(), self.project.assets.clone());
        self.state.game_aspect = GameAspect::Free;
        self.app.insert_resource(GameViewportMetrics { texture_limit: self.gpu.device.limits().max_texture_dimension_2d, dpi_scale: 1.0 });
        self.state.open_scene_document(&self.scene, &mut self.app)?;
        self.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
        let mut time = self.app.world.resource_mut::<Time>();
        time.fixed_dt = STEP;
        time.max_fixed_substeps = MAX_FIXED_STEPS;
        let setting = match mode { Mode::None => RigidBodyInterpolation2D::None, Mode::Interpolate => RigidBodyInterpolation2D::Interpolate };
        for (id, mut body) in self.app.world.query::<(&SceneRecordId, &mut RigidBody2D)>().iter_mut(&mut self.app.world) {
            if matches!(id.0, ACTOR_ID | INDEPENDENT_CHILD_ID) { body.interpolation = setting; }
        }
        self.state.sync_game_slot(&mut self.app, SLOT);
        self.mode = mode;
        Ok(())
    }

    fn start(&mut self) -> Result<(), String> {
        if self.state.is_playing { return Err("Editor Play session already active".into()); }
        crate::control_actions::toggle_play(&mut self.state, &mut self.app);
        if !self.state.is_playing { return Err("Editor Play did not start".into()); }
        Ok(())
    }

    fn stop(&mut self) {
        if self.state.is_playing { crate::control_actions::toggle_play(&mut self.state, &mut self.app); }
    }

    fn prepare(&mut self) -> Result<(ExtractedScene, u32, u32), String> {
        self.compositor.prepare_game_capture(&mut self.app, &mut self.state, SLOT).ok_or_else(|| "Editor Game viewport unavailable".into())
    }

    fn capture(&mut self, scene: &ExtractedScene, width: u32, height: u32, path: &Path) -> Result<(), String> {
        self.compositor.capture_prepared_game(scene, width, height).map_err(|error| error.to_string())?
            .save(path).map_err(|error| format!("save {}: {error}", path.display()))
    }
}

impl ProbeHost for EditorHost {
    fn reset(&mut self, mode: Mode) -> Result<(), String> {
        self.open(mode)?;
        self.start()
    }

    fn app(&mut self) -> &mut App { &mut self.app }

    fn present(&mut self) -> Result<ExtractedScene, String> {
        let (scene, width, height) = self.prepare()?;
        let i = usize::from(self.mode == Mode::Interpolate);
        if !self.captured[i] && self.app.world.resource::<Time>().elapsed_seconds == f64::from(1.5 * STEP) {
            let path = self.output.join(format!("editor-game-{:?}-1.5H.png", self.mode));
            self.capture(&scene, width, height, &path)?;
            self.captured[i] = true;
        }
        Ok(scene)
    }
}
