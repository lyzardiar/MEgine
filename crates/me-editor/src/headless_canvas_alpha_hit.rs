//! Replay the shared Alpha fixtures through the actual Editor Game slot.

use crate::{compositor::EditorCompositor, game_input::GameViewportMetrics, state::{EditorState, FocusPanel, GameAspect}};
use me_app::App;
use me_ecs::World;
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_project::Project;
use me_scene::UiImage;
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind};
use me_ui_bridge::{canvas_alpha_hit_replay::{self as replay, Host, ReplayResult, Scenario, Truth}, canvas_replay::CanvasEvent};
use serde_json::{Value, json};
use std::{cell::RefCell, ffi::OsString, path::{Path, PathBuf}, rc::Rc, sync::Arc, time::Instant};

const FLAG: &str = "--verify-canvas-image-alpha-hit";

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    let index = args.iter().position(|arg| arg == FLAG)?;
    Some((|| {
        let output = replay::path_after(args, index).ok_or("expected --verify-canvas-image-alpha-hit DIR")?;
        let job_args = args.to_vec();
        std::thread::Builder::new().name("canvas-alpha-editor".into()).stack_size(8 * 1024 * 1024).spawn(move || {
            replay::run_report("editor", &output, &job_args, |output, report| {
                let capture_flag = "--canvas-image-alpha-hit-capture";
                let capture = job_args.iter().any(|arg| arg == capture_flag);
                let replay_args: Vec<_> = job_args.iter().filter(|arg| *arg != capture_flag).cloned().collect();
                let (project, case) = replay::parse_args(&replay_args, FLAG)?;
                let source = project.unwrap_or_else(|| PathBuf::from(replay::EDITOR_PROJECT));
                let source = source.canonicalize().map_err(|error| format!("open Alpha fixture {}: {error}", source.display()))?;
                if output.starts_with(&source) { return Err("report directory must be outside the fixture project".into()); }
                let mut device = None;
                replay::replay(&source, &source, output, report, case, |root, scenario| {
                    if device.is_none() {
                        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
                        let compositor = EditorCompositor::new(Arc::clone(&gpu), wgpu::TextureFormat::Rgba8UnormSrgb);
                        device = Some((gpu, Rc::new(RefCell::new(compositor))));
                    }
                    let (gpu, compositor) = device.as_ref().ok_or("Editor compositor was not created")?;
                    gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
                    EditorGame::open(root, scenario, gpu.device.limits().max_texture_dimension_2d, Rc::clone(compositor), capture)
                })
            }).map_err(|error| error.to_string())
        }).map_err(|error| error.to_string())?.join().map_err(|_| "Alpha Editor replay thread panicked".to_owned())?
    })())
}

struct EditorGame {
    app: App,
    state: EditorState,
    compositor: Rc<RefCell<EditorCompositor>>,
    slot: UiRect,
    tree: UiTree,
    scene: Value,
    capture: bool,
}

impl EditorGame {
    fn open(root: &Path, scenario: &Scenario, texture_limit: u32, compositor: Rc<RefCell<EditorCompositor>>, capture: bool) -> ReplayResult<Self> {
        me_asset::bake_sprite_atlases(root, false)?;
        let project = Project::open(root)?;
        let path = project.scene(Some(&scenario.scene), me_project::Role::Editor, true)?.absolute;
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::for_project(project.root, project.assets);
        state.open_scene_document(&path, &mut app)?;
        state.game_aspect = GameAspect::Free;
        app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
        app.world.insert_resource(GameViewportMetrics { texture_limit, dpi_scale: 1.0 });
        let [width, height] = scenario.target_size.map(|axis| axis as f32);
        let slot = UiRect { x: 0.0, y: 0.0, width, height };
        let mut tree = UiTree::new();
        let game = tree.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: String::new() },
            UiStyle { width: Some(width), height: Some(height), ..Default::default() });
        tree.set_root(game);
        tree.compute_layout(width, height);
        let scene = json!({"path": scenario.scene, "format": "RON", "blake3": replay::fingerprint(&path)?});
        let mut replay = Self { app, state, compositor, slot, tree, scene, capture };
        replay::start_trace(&mut replay.app.world);
        crate::font_watcher::frame_start(&mut replay.state, &mut replay.app, &mut replay.compositor.borrow_mut(), Instant::now());
        if scenario.player_start_after.is_none() { replay.play()?; }
        replay.refresh(false)?;
        Ok(replay)
    }

    fn play(&mut self) -> ReplayResult {
        self.state.enter_play_mode(&mut self.app);
        if !self.state.is_playing { return Err("Editor failed to enter Play".into()); }
        self.state.focus_panel = FocusPanel::Game;
        self.state.game_window_focus(&mut self.app, true);
        Ok(())
    }
}

impl Host for EditorGame {
    const NAME: &'static str = "editor";

    fn world(&mut self) -> &mut World { &mut self.app.world }

    fn set_atlas_draw_filter(&mut self, reference: &me_render::sprite_assets::SpriteReference, filter: me_asset::SpriteFilterMode) -> ReplayResult<me_gpu::QuadFilter> {
        let mut compositor = self.compositor.borrow_mut();
        let EditorCompositor { canvas, scene_renderer, .. } = &mut *compositor;
        Ok(canvas.set_replay_atlas_draw_filter(&mut self.state, scene_renderer, reference, filter)?)
    }

    fn scene_evidence(&self) -> &Value { &self.scene }

    fn capture_step(&mut self, scenario: &Scenario, step: usize, output: &Path) -> ReplayResult<Option<Value>> {
        if !self.capture || !matches!(scenario.id.as_str(), "ReferenceOverlay" | "RelativeOverlay" | "AncestorRect" | "AncestorTemplate") { return Ok(None); }
        let entity = scenario.entity(&mut self.app.world, "Top")?;
        let frame = self.app.world.resource::<me_ui_bridge::CanvasRuntime>().frame();
        let rect = frame.node(entity).ok_or("AH-05 crop target unavailable")?.target_rect;
        let image = self.compositor.borrow_mut().capture_game(&mut self.app, &mut self.state, self.slot)?;
        let [width, height] = [image.width(), image.height()];
        if [width, height] != scenario.target_size { return Err("AH-05 readback differs from replay viewport size".into()); }
        let x = (rect.x.floor() - 6.0).clamp(0.0, width as f32) as u32;
        let y = (rect.y.floor() - 6.0).clamp(0.0, height as f32) as u32;
        let right = ((rect.x + rect.width).ceil() + 6.0).clamp(0.0, width as f32) as u32;
        let bottom = ((rect.y + rect.height).ceil() + 6.0).clamp(0.0, height as f32) as u32;
        if right <= x || bottom <= y { return Err("AH-05 crop is outside Game viewport".into()); }
        let crop = [x, y, right - x, bottom - y];
        let file = format!("AH-05-{}-step-{step:02}.png", scenario.id);
        let path = output.join(&file);
        image::imageops::crop_imm(&image, crop[0], crop[1], crop[2], crop[3]).to_image().save(&path)?;
        Ok(Some(json!({"png": file, "target_size": [width, height], "crop_xywh": crop, "blake3": replay::fingerprint(&path)?})))
    }

    fn refresh(&mut self, files_changed: bool) -> ReplayResult {
        if files_changed { self.state.refresh_assets(); }
        self.app.tick_edit_only();
        let mut compositor = self.compositor.borrow_mut();
        let EditorCompositor { canvas, scene_renderer, .. } = &mut *compositor;
        canvas.sync_mask_assets(&mut self.app, &mut self.state, scene_renderer);
        self.state.sync_game_slot(&mut self.app, self.slot);
        Ok(())
    }

    fn dispatch(&mut self, event: CanvasEvent) -> ReplayResult {
        if !self.state.is_playing { self.play()?; self.refresh(false)?; }
        let CanvasEvent::Pointer(action, Some(window)) = event else { return Err("expected a positioned Game pointer event".into()); };
        self.state.game_pointer(&self.tree, window, action);
        self.state.flush_game_input(&mut self.app);
        Ok(())
    }

    fn authoring(&mut self, operation: &str, scenario: &Scenario, truth: &Truth, output: &Path) -> ReplayResult<Option<Value>> {
        if operation != "SaveReopenScene" { return Ok(None); }
        let entity = scenario.entity(&mut self.app.world, "Top")?;
        let mut image = self.app.world.get::<UiImage>(entity).ok_or("AH-07 Top has no UiImage")?.clone();
        // The 200 px Inspector input and Prefab transaction receipt is owned by the authoring task.
        // Set the recovered threshold on the same authoring component before exercising save/open.
        image.alpha_hit_threshold = Some(128.0 / 255.0);
        crate::canvas_ops::edit_components(&mut self.state, &mut self.app, entity, "Restore fixture Alpha threshold",
            [me_scene::CanvasComponentEdit::Image(Some(image))]);
        let path = self.state.active_scene_path.clone().ok_or("no active AH-07 scene")?;
        self.state.save_current_scene(&mut self.app);
        if self.state.scene_dirty { return Err("Editor failed to save AH-07 RON".into()); }
        self.state.open_scene_document(&path, &mut self.app)?;
        let entity = scenario.entity(&mut self.app.world, "Top")?;
        let threshold = self.app.world.get::<UiImage>(entity).and_then(|image| image.alpha_hit_threshold);
        let expected = truth.authoring.as_ref().and_then(|check| check["threshold"].as_f64()).map(|alpha| alpha as f32);
        if threshold != expected { return Err(format!("AH-07 saved/reopened threshold {threshold:?}, expected {expected:?}").into()); }
        let artifact = output.join("ah07-reopened.mscene.ron");
        std::fs::copy(&path, &artifact)?;
        let result = json!({"artifact": artifact, "format": "ron", "threshold": threshold, "blake3": replay::fingerprint(&path)?});
        self.scene["reopened"] = result.clone();
        Ok(Some(result))
    }
}
