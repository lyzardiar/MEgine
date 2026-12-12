//! Deterministic Editor Game captures and authoring controls for Camera Follow 2D.

mod polygon_scene;
mod ui;

use crate::compositor::EditorCompositor;
use crate::controls::EditorInputController;
use crate::controls_ctx::{find_named_rect, hover_name};
use crate::keyboard::EditorKeyInput;
use crate::state::{EditorState, FocusPanel, GameAspect};
use me_app::{App, Time};
use me_ecs::{Entity, LocalTransform};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_render::{CameraFollow2D, ExtractedScene, RenderPipelineAsset, RuntimeEntityBinding};
use me_scene::{SceneName, SceneOp, TransactionBatch, TransactionLog};
use me_ui::{DockNode, DockTab, SplitAxis, UiRect, UiTree};
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}, sync::Arc};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const PACK: &str = "assets/camera-follow-2d";
const EVIDENCE: &str = "tmp/docs-artifacts/testing-batches/camera-follow-2d";
const LEGACY: &str = "assets/sprite-atlas-pixel-perfect";
const SIZES: [[u32; 2]; 2] = [[1280, 720], [1024, 768]];

// Simulate every frame in the trace. Only frames listed here require GPU readback.
const SCENES: &[(&str, u32, &[u32])] = &[
    ("Case01_DeadZoneDamping", 150, &[30, 150]),
    ("Case02_BoundsClampAndCenter", 50, &[20]),
    ("Case02b_FractionalBounds", 50, &[20, 50]),
    ("Case03_SwitchSmooth", 30, &[10]),
    ("Case03_SwitchSnap", 30, &[10]),
    ("Case04_TargetLifecycle", 60, &[20, 30, 31]),
    ("Case05_LegacyOrtho", 60, &[0, 60]),
    ("Case05_StandardOrtho", 60, &[0, 60]),
    ("Case05_LegacyPerspective", 60, &[0, 60]),
    ("Case05_PerspectiveControl", 60, &[0, 60]),
];

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| matches!(arg.as_str(), "--verify-camera-follow-2d" | "--verify-camera-polygon-2d"))?;
    let polygon = args[index] == "--verify-camera-polygon-2d";
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), "requires --nographics")?;
        let output = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--"))
            .ok_or_else(|| format!("expected {} <output directory>", args[index]))?;
        let output = std::path::absolute(output)?;
        std::thread::Builder::new().name("camera-follow-verification".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || {
                let verify = if polygon { verify_polygon } else { verify };
                verify(&output).map_err(|error| error.to_string())
            })?
            .join().map_err(|_| "Camera Follow 2D verification thread panicked")??;
        Ok(())
    })())
}

fn verify_polygon(output: &Path) -> Result {
    let project = output.join("project");
    let scenarios = output.join("scenarios");
    let mut inputs = fs::read_dir(scenarios)?.collect::<std::io::Result<Vec<_>>>()?;
    inputs.retain(|entry| entry.path().extension().is_some_and(|extension| extension == "ron"));
    inputs.sort_by_key(|entry| entry.file_name());
    require(!inputs.is_empty(), "missing polygon replay scenarios")?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() })?;
    let mut editor = Editor::new(&project, gpu);
    let mut runs = Vec::new();
    for input in inputs {
        let path = input.path();
        let name = path.file_stem().and_then(|stem| stem.to_str()).ok_or("invalid polygon replay filename")?;
        let plan = me_scene::camera_polygon_replay::Plan::load(&path)?;
        let size = plan.initial_size;
        let scene = editor.path(name);
        println!("Camera Polygon Editor begin {name}");
        record_run(&mut runs, name, size, editor.trace_polygon(name, &scene, plan, output));
        println!("Camera Polygon Editor end {name}");
    }
    let mut checks = Vec::new();
    record_polygon_check(&mut checks, "CPC-U03 draft preview", editor.polygon_draft_preview());
    for width in [200, 260, 300] {
        record_polygon_check(&mut checks, &format!("CPC-U08 {width}px"), editor.polygon_narrow(width));
    }
    record_polygon_check(&mut checks, "CPC-U01/U02/U05/U06", editor.polygon_authoring().map(|_| Value::Null));
    record_polygon_check(&mut checks, "CPC-U07 archive reopen", editor.polygon_archive());
    let scene_failures = runs.iter().filter_map(|run| run["samples"].as_array()).flatten()
        .filter(|sample| sample["scene_guides"]["passed"] == false).count();
    let failed = scene_failures + runs.iter().chain(&checks).filter(|entry| entry["passed"] != true).count();
    fs::write(output.join("summary.json"), serde_json::to_vec_pretty(&json!({"runs": runs, "checks": checks, "failed": failed}))?)?;
    require(failed == 0, format!("{failed} Editor polygon replays failed. See summary.json"))
}

fn record_polygon_check(checks: &mut Vec<Value>, name: &str, result: Result<Value>) {
    match result {
        Ok(evidence) => {
            println!("Camera Polygon Editor {name}: passed");
            checks.push(json!({"name": name, "passed": true, "evidence": evidence}));
        }
        Err(error) => {
            println!("Camera Polygon Editor {name}: {error}");
            checks.push(json!({"name": name, "passed": false, "error": error.to_string()}));
        }
    }
}

fn verify(output: &Path) -> Result {
    let root = std::env::current_dir()?;
    let evidence = root.join(EVIDENCE);
    let output = std::path::absolute(output)?;
    require(output.starts_with(&evidence) && !output.components().any(|part| matches!(part, std::path::Component::ParentDir)), format!("output must be under {EVIDENCE}"))?;
    fs::create_dir_all(&output)?;
    let output = output.canonicalize()?;
    require(output.starts_with(evidence.canonicalize()?), "output resolves outside the evidence directory")?;
    let project = output.join("project");
    fs::create_dir_all(&project)?;
    fs::copy(root.join(PACK).join(me_project::PROJECT_FILE), project.join(me_project::PROJECT_FILE))?;
    for child in ["Scripts", "Textures", "scenes"] {
        crate::headless_canvas::copy_fixture(&root.join(PACK).join(child), &project.join(child))?;
    }
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() })?;
    let mut editor = Editor::new(&project, Arc::clone(&gpu));
    let mut runs = Vec::new();
    let mut checks = Vec::new();
    for size in SIZES {
        for &(name, end, captures) in SCENES {
            let path = project.join("scenes").join(format!("{name}.mscene.ron"));
            let result = editor.trace(name, &path, size, end, captures, &output, false);
            record_run(&mut runs, name, size, result);
        }
        let life = project.join("scenes/Case04_TargetLifecycle.mscene.ron");
        let name = "Case04_DespawnUndo";
        record_run(&mut runs, name, size, editor.trace(name, &life, size, 60, &[20, 30, 31], &output, true));
    }
    let legacy_project = output.join("legacy-project");
    crate::headless_canvas::copy_fixture(&root.join(LEGACY), &legacy_project.join(LEGACY))?;
    let mut legacy = Editor::new(&legacy_project, gpu);
    let path = legacy_project.join(LEGACY).join("scenes/Main.mscene.ron");
    for size in SIZES {
        let name = "ExistingPixelPerfect";
        record_run(&mut runs, name, size, legacy.trace(name, &path, size, 60, &[0, 60], &output, false));
    }

    let mut check = |name: &str, result: Result| {
        let error = result.err().map(|err| err.to_string());
        println!("Camera Follow Editor {name}: {}", error.as_deref().unwrap_or("passed"));
        checks.push(json!({"name": name, "passed": error.is_none(), "error": error}));
    };
    check("CF-UE-01", editor.creation_and_admission());
    check("CF-UE-02", editor.handles_and_align());
    check("CF-UE-03", editor.bounds_ui());
    check("CF-UE-04", editor.mapped_damping());
    check("CF-UE-05", editor.mapped_switch());
    check("CF-UE-06", editor.target_picker_and_undo());
    check("CF-UE-07", editor.guides_are_scene_only());
    check("CF-UE-08", editor.lifecycle());
    check("CF-UE-10", editor.narrow_archive(&root, &output));
    let failed = runs.iter().chain(&checks).filter(|entry| entry["passed"] != true).count();
    fs::write(output.join("summary.json"), serde_json::to_vec_pretty(&json!({"runs": runs, "checks": checks, "failed": failed}))?)?;
    require(failed == 0, format!("{failed} Editor checks failed; see summary.json"))
}

fn record_run(runs: &mut Vec<Value>, name: &str, size: [u32; 2], result: Result<Vec<Value>>) {
    match result {
        Ok(samples) => runs.push(json!({"scene": name, "size": size, "samples": samples, "passed": true})),
        Err(error) => {
            eprintln!("Camera Follow Editor {name} {size:?}: {error}");
            runs.push(json!({"scene": name, "size": size, "error": error.to_string(), "passed": false}));
        }
    }
}

struct Editor {
    app: App,
    state: EditorState,
    controls: EditorInputController,
    compositor: EditorCompositor,
    gpu: Arc<GpuDevice>,
    size: [u32; 2],
}

impl Editor {
    fn new(project: &Path, gpu: Arc<GpuDevice>) -> Self {
        let target = OffscreenCaptureTarget::new(&gpu, 1, 1);
        let compositor = EditorCompositor::new(gpu.clone(), target.format);
        let mut state = EditorState::for_project(project.to_owned(), me_project::asset_mount(project));
        state.game_aspect = GameAspect::Free;
        state.show_activity_bar = false;
        let mut app = crate::build_editor_app(true);
        app.insert_resource(crate::game_input::GameViewportMetrics { texture_limit: gpu.device.limits().max_texture_dimension_2d, dpi_scale: 1.0 });
        let mut editor = Self { app, state, controls: EditorInputController::default(), compositor, gpu, size: [1600, 900] };
        editor.layout([1600, 900], 360.0);
        editor
    }

    fn layout(&mut self, [w, h]: [u32; 2], inspector: f32) {
        let tabs = |id: &str| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, id, true)], active: 0 });
        let left = 120.0_f32.max((w as f32 - 3.0) * 0.12);
        let available = w as f32 - left - 6.0;
        self.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: left / (w as f32 - 3.0), first: tabs("hierarchy"),
            second: Box::new(DockNode::Split { axis: SplitAxis::Horizontal, ratio: (available - inspector) / available,
                first: tabs("scene_view"), second: tabs("inspector") }) };
        self.state.dock.maximized = None;
        self.size = [w, h];
    }

    fn open_path(&mut self, path: &Path) -> Result {
        if self.state.is_playing { self.state.exit_play_mode(&mut self.app); }
        self.state.close_menus();
        self.state.open_scene_document(path, &mut self.app)?;
        self.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
        self.app.tick_edit_only();
        Ok(())
    }

    fn path(&self, name: &str) -> PathBuf { self.state.project_root.join("scenes").join(format!("{name}.mscene.ron")) }

    fn open(&mut self, name: &str) -> Result {
        self.layout([1600, 900], 360.0);
        self.open_path(&self.path(name))
    }

    fn entity(&mut self, name: &str) -> Result<Entity> {
        self.app.world.query::<(Entity, &SceneName)>().iter(&self.app.world).find_map(|(entity, value)| (value.0 == name).then_some(entity))
            .ok_or_else(|| format!("missing entity {name}").into())
    }

    fn active(&self) -> Result<Entity> { self.app.world.resource::<ExtractedScene>().active_camera.ok_or_else(|| "no active camera".into()) }

    fn camera(&mut self) -> Result<Entity> { self.select("Camera") }

    fn select(&mut self, name: &str) -> Result<Entity> {
        let entity = self.entity(name)?;
        self.state.focus_panel = FocusPanel::Hierarchy;
        self.state.select_entity(Some(entity), &self.app);
        Ok(entity)
    }

    fn follow(&self, entity: Entity) -> Result<CameraFollow2D> {
        self.app.world.get::<CameraFollow2D>(entity).cloned().ok_or_else(|| "missing CameraFollow2D".into())
    }

    fn tree(&mut self) -> UiTree {
        crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, self.size[0] as f32, self.size[1] as f32)
    }

    fn reveal(&mut self, id: &str) -> Result<UiTree> {
        let tree = self.tree();
        let mut ancestor = tree.iter().find(|(_, node)| node.name == id).and_then(|(_, node)| node.parent);
        while let Some(parent) = ancestor.and_then(|id| tree.get(id)) {
            if parent.name == "InspectorBody" {
                let body = parent.computed_rect;
                let target = rect(&tree, id)?;
                let down = target.y + target.height + 2.0 - body.y - body.height;
                let up = target.y - body.y - 2.0;
                if down > 0.0 || up < 0.0 {
                    let scroll = self.state.script_ui.reveal_scroll.take().unwrap_or(self.state.insp_scroll);
                    self.state.insp_scroll = (scroll + down.max(0.0) + up.min(0.0)).max(0.0);
                    return Ok(self.tree());
                }
                break;
            }
            ancestor = parent.parent;
        }
        Ok(tree)
    }

    fn click(&mut self, id: &str) -> Result {
        let at = center(rect(&self.reveal(id)?, id)?);
        let hit = hover_name(&self.tree(), at[0], at[1]);
        require(hit == id, format!("{id} hit {hit:?}"))?;
        self.click_at(at);
        Ok(())
    }

    fn click_at(&mut self, at: [f32; 2]) {
        self.move_cursor(at);
        self.button(ElementState::Pressed);
        self.button(ElementState::Released);
        self.app.tick_edit_only();
    }

    fn move_cursor(&mut self, [x, y]: [f32; 2]) {
        let tree = self.tree();
        self.controls.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
    }

    fn button(&mut self, edge: ElementState) {
        let tree = self.tree();
        self.controls.handle_mouse_button(MouseButton::Left, edge, &tree, &mut self.state, &mut self.app, Some(&mut self.compositor.scene_renderer));
        self.state.flush_game_input(&mut self.app);
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.controls.modifiers = modifiers;
        for pressed in [true, false] {
            self.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
        self.controls.modifiers = ModifiersState::empty();
        self.app.tick_edit_only();
    }

    fn text(&mut self, text: &str) {
        self.controls.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(text) }, &mut self.state, &mut self.app, None);
    }

    fn number(&mut self, id: &str, value: &str) -> Result {
        self.click(id)?;
        self.key(KeyCode::KeyA, ModifiersState::CONTROL);
        self.text(value);
        self.key(KeyCode::Enter, ModifiersState::empty());
        Ok(())
    }

    fn sample(&self, size: [u32; 2]) -> Result<Value> {
        let scene = self.app.world.resource::<ExtractedScene>();
        let entity = self.active()?;
        let limit = self.gpu.device.limits().max_texture_dimension_2d;
        let grid = scene.pixel_perfect_layout(size, limit)?.and_then(|_| scene.pixel_perfect_world_frame(limit)).map(|[_, _, _, top_left]| {
            let ppu = scene.camera.pixel_perfect_2d.unwrap().assets_pixels_per_unit as f32;
            [(top_left.x * ppu).round() as i64, (top_left.y * ppu).round() as i64]
        });
        Ok(json!({
            "frame": self.app.world.resource::<Time>().frame_count,
            "size": size, "center": [scene.camera.position.x, scene.camera.position.y],
            "transform_bits": self.transform_bits(entity)?,
            "has_follow": self.app.world.get::<CameraFollow2D>(entity).is_some(),
            "grid": grid, "visible_rect": scene.frame_camera(size, limit).map(|camera| camera.visible_rect),
        }))
    }

    fn transform_bits(&self, entity: Entity) -> Result<Vec<u32>> {
        let local = self.app.world.get::<LocalTransform>(entity).ok_or("missing camera transform")?;
        Ok(local.translation.into_iter().chain(local.rotation).chain(local.scale).map(f32::to_bits).collect())
    }

    fn game(&mut self, [width, height]: [u32; 2]) -> Result<image::RgbaImage> {
        self.compositor.capture_game(&mut self.app, &mut self.state, UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 })
    }

    fn start(&mut self, [width, height]: [u32; 2]) {
        crate::game_input::sync_game_view(&mut self.app, &self.state, UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 });
        self.state.enter_play_mode(&mut self.app);
    }

    fn trace_polygon(&mut self, name: &str, path: &Path, plan: me_scene::camera_polygon_replay::Plan, output: &Path) -> Result<Vec<Value>> {
        use me_scene::camera_polygon_replay::{Tick, sample};
        self.open_path(path)?;
        self.scene_2d(30.0);
        self.state.clear_console();
        self.start(plan.initial_size);
        self.layout([1600, 900], 360.0);
        let camera = self.active()?;
        self.state.select_entity(Some(camera), &self.app);
        let verify_guides = !matches!(name, "CPC05-illegal" | "CPC06-rectangle");
        let sync = |editor: &mut Editor, [width, height]: [u32; 2]| {
            crate::game_input::sync_game_view(&mut editor.app, &editor.state, UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 }).1
        };
        let record = |editor: &Editor, view: me_ui_bridge::CanvasView| {
            let member = editor.app.world.get_resource::<crate::game_input::GameScreenPlan>().and_then(|plan| plan.0.as_ref())
                .and_then(|screen| screen.plan.members().first());
            sample(&editor.app.world, camera, view.viewport.target_size, member, view.camera)
        };
        let view = sync(self, plan.initial_size);
        let mut samples = vec![record(self, view)?];
        samples[0]["stage"] = json!("initial");
        if verify_guides { samples[0]["scene_guides"] = self.polygon_scene_evidence(&samples[0]); }
        for (index, stage) in plan.stages.into_iter().enumerate() {
            stage.apply(&mut self.app.world, camera)?;
            self.state.set_play_paused(matches!(stage.tick, Tick::Paused));
            let mut view = sync(self, stage.size);
            match stage.tick {
                Tick::Fixed => { self.state.step_play_frame(&mut self.app); view = sync(self, stage.size); }
                Tick::Update => { self.app.tick(0.0); view = sync(self, stage.size); }
                Tick::Paused | Tick::DisplayOnly => {}
            }
            let mut current = record(self, view)?;
            current["stage"] = json!(stage.label);
            if verify_guides { current["scene_guides"] = self.polygon_scene_evidence(&current); }
            if stage.capture {
                let file = format!("{name}.{}.png", index + 1);
                self.game(stage.size)?.save(output.join(&file))?;
                current["capture"] = json!(file);
            }
            samples.push(current);
        }
        self.state.exit_play_mode(&mut self.app);
        if let Some(error) = self.state.console_logs.iter().find(|entry| entry.level == "ERR") {
            return Err(format!("Editor console: {}", error.message).into());
        }
        Ok(samples)
    }

    fn trace(&mut self, name: &str, path: &Path, size: [u32; 2], end: u32, captures: &[u32], output: &Path, despawn: bool) -> Result<Vec<Value>> {
        println!("Camera Follow Editor trace begin {name} {}x{}", size[0], size[1]);
        self.open_path(path)?;
        self.state.clear_console();
        self.start(size);
        let mut samples = Vec::new();
        for frame in 0..=end {
            if despawn && frame == 31 {
                self.app.world.resource_scope(|world, mut log: me_ecs::Mut<TransactionLog>| log.undo(world))?;
                let target = self.entity("Target_A")?;
                require(matches!(self.follow(self.active()?)?.target, RuntimeEntityBinding::Entity { entity, stable_id: 2 } if entity == target), "runtime Undo failed to rebind target")?;
            }
            if frame > 0 { self.state.step_play_frame(&mut self.app); }
            samples.push(self.sample(size)?);
            if captures.contains(&frame) {
                self.game(size)?.save(output.join(format!("{name}_{}x{}_f{frame}.png", size[0], size[1])))?;
            }
            if despawn && frame == 20 {
                let target = self.entity("Target_A")?;
                self.app.world.resource_scope(|world, mut log: me_ecs::Mut<TransactionLog>| log.apply(world, TransactionBatch {
                    label: "Delete followed target".into(), ops: vec![SceneOp::Despawn { entity_bits: target.to_bits() }],
                }))?;
                require(self.follow(self.active()?)?.target == RuntimeEntityBinding::Missing(2), "despawn failed to retain missing stable ID")?;
            }
        }
        self.state.exit_play_mode(&mut self.app);
        if let Some(error) = self.state.console_logs.iter().find(|entry| entry.level == "ERR") {
            return Err(format!("Editor console: {}", error.message).into());
        }
        println!("Camera Follow Editor trace end {name} {}x{}", size[0], size[1]);
        Ok(samples)
    }
}

fn require(ok: bool, message: impl Into<String>) -> Result {
    if ok { Ok(()) } else { Err(message.into().into()) }
}

fn rect(tree: &UiTree, id: &str) -> Result<UiRect> { find_named_rect(tree, id).ok_or_else(|| format!("missing control {id}").into()) }

fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }
