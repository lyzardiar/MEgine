//! Replay the shared Alpha fixtures through the native Player's input and presentation.

use crate::{canvas::PlayerCanvas, presentation::{HEADLESS_FORMAT, Presentation}};
use me_app::App;
use me_ecs::World;
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_project::{Project, Role};
use me_ui_bridge::{CanvasRuntime, canvas_alpha_hit_replay::{self as replay, AlphaDiagnostics, Host, ReplayResult, Scenario}, canvas_replay::CanvasEvent};
use serde_json::{Value, json};
use std::{ffi::OsString, path::{Path, PathBuf}, sync::Arc};

const FLAG: &str = "--canvas-image-alpha-hit-report";

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    let index = args.iter().position(|arg| arg == FLAG)?;
    Some((|| {
        let output = replay::path_after(args, index).ok_or("expected --canvas-image-alpha-hit-report DIR")?;
        let job_args = args.to_vec();
        std::thread::Builder::new().name("canvas-alpha-player".into()).stack_size(8 * 1024 * 1024).spawn(move || {
            replay::run_report("player", &output, &job_args, |output, report| {
                let (project, case) = replay::parse_args(&job_args, FLAG)?;
                let project = project.ok_or("Player Alpha replay requires --project <shared Cook>")?.canonicalize()?;
                if output.starts_with(&project) { return Err("report directory must be outside the shared Cook".into()); }
                let fixture = if project.join("manifest.json").is_file() { project.clone() } else { PathBuf::from(replay::EDITOR_PROJECT).canonicalize()? };
                let mut gpu = None;
                replay::replay(&fixture, &project, output, report, case, |root, scenario| {
                    let gpu = match &gpu { Some(gpu) => Arc::clone(gpu), None => {
                        let device = GpuDevice::new_headless(GpuDeviceConfig::default())?;
                        gpu = Some(Arc::clone(&device));
                        device
                    }};
                    // Input-only replays never render, so pending uploads retain the previous renderer's buffers.
                    let submission = gpu.queue.submit([]);
                    gpu.device.poll(wgpu::PollType::Wait { submission_index: Some(submission), timeout: None })?;
                    PlayerGame::open(root, scenario, gpu)
                })
            }).map_err(|error| error.to_string())
        }).map_err(|error| error.to_string())?.join().map_err(|_| "Alpha Player replay thread panicked".to_owned())?
    })())
}

struct PlayerGame {
    app: App,
    canvas: PlayerCanvas,
    presentation: Presentation,
    scene: Value,
}

impl PlayerGame {
    fn open(root: &Path, scenario: &Scenario, gpu: Arc<GpuDevice>) -> ReplayResult<Self> {
        let project = Project::open(root)?;
        let cooked = scenario.scene.with_extension("bin");
        let path = project.scene(Some(&cooked), Role::Player, true)?.absolute;
        let data = std::fs::read(&path)?;
        let header = data.get(..8).and_then(|header| std::str::from_utf8(header).ok()).ok_or("missing Cook scene header")?;
        if header != format!("MSCENE{}", me_scene::format::SCENE_SCHEMA_VERSION) {
            return Err(format!("expected current native Cook archive, got {header}").into());
        }
        let mut app = crate::load_app(root, Some(&path), true)?;
        replay::start_trace(&mut app.world);
        let [width, height] = scenario.target_size;
        let mut canvas = PlayerCanvas::new(&mut app, width, height, 1.0, gpu.device.limits().max_texture_dimension_2d)?;
        canvas.redact_input_trace();
        crate::begin_player_session(&mut app, root, Some(project.manifest.script_entry))?;
        let presentation = Presentation::new(&mut app, gpu, HEADLESS_FORMAT, root, None)?;
        me_scene::animation_2d::AnimationRuntime2D::dispatch_initial_events(&mut app.world);
        me_scene::camera_follow_2d::begin_play_camera_follow_2d(&mut app.world);
        let mut scene = json!({"path": cooked, "format": header, "blake3": replay::fingerprint(&path)?});
        if scenario.player_start_after.as_deref() == Some("cook_reopened_scene") {
            let entity = scenario.entity(&mut app.world, "Top")?;
            let threshold = app.world.get::<me_scene::UiImage>(entity).and_then(|image| image.alpha_hit_threshold);
            let expected = Some(128.0 / 255.0);
            if threshold != expected { return Err(format!("AH-07 Cook threshold {threshold:?}, expected {expected:?}; Cook the Editor's ah07-reopened.mscene.ron").into()); }
            scene["reopened_threshold"] = json!(threshold);
        }
        let mut host = Self { app, canvas, presentation, scene };
        host.refresh(false)?;
        Ok(host)
    }

    fn diagnostics(&mut self) {
        let items = self.app.world.resource_mut::<CanvasRuntime>().take_control_diagnostics();
        AlphaDiagnostics::record(&mut self.app.world, &items);
    }
}

impl Host for PlayerGame {
    const NAME: &'static str = "player";

    fn world(&mut self) -> &mut World { &mut self.app.world }

    fn set_atlas_draw_filter(&mut self, reference: &me_render::sprite_assets::SpriteReference, filter: me_asset::SpriteFilterMode) -> ReplayResult<me_gpu::QuadFilter> {
        Ok(self.presentation.set_replay_atlas_draw_filter(reference, filter)?)
    }

    fn scene_evidence(&self) -> &Value { &self.scene }

    fn refresh(&mut self, _files_changed: bool) -> ReplayResult {
        self.presentation.sync_canvas_mask_assets(&mut self.app);
        self.canvas.refresh(&mut self.app);
        self.diagnostics();
        Ok(())
    }

    fn dispatch(&mut self, event: CanvasEvent) -> ReplayResult {
        self.canvas.apply_frame(&mut self.app, vec![event], 0.0, &[], None)?;
        self.diagnostics();
        Ok(())
    }
}

impl Drop for PlayerGame {
    fn drop(&mut self) { crate::end_player_session(&mut self.app); }
}
