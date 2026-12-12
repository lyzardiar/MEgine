//! Headless acceptance for the authored 3D Spot Light project.

mod authoring;
mod fixture;
mod photometry;

use crate::{compositor::EditorCompositor, controls::EditorInputController, state::{EditorState, GameAspect}, tool_state::frame_debugger_actions::Target};
use fixture::{CASES, LEGACY, MAIN, PACK, SHOWCASE};
use me_app::App;
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_render::RenderPipelineAsset;
use me_scene::{SceneAsset, load_scene_ron, restore_scene_snapshot, save_scene_ron};
use me_ui::UiRect;
use serde_json::{Value, json};
use std::{fs, path::{Component, Path}, sync::Arc};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const EVIDENCE: &str = "tmp/docs-artifacts";
const STANDARD: [u32; 2] = [640, 360];
const LARGE: [u32; 2] = [1280, 720];

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == "--verify-spot-light-3d")?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), "--verify-spot-light-3d requires --nographics")?;
        let output = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--"))
            .ok_or("expected --verify-spot-light-3d <output directory>")?.clone();
        me_base::init_telemetry(true);
        std::thread::Builder::new().name("spot-light-3d-verification".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(Path::new(&output)).map_err(|error| error.to_string()))?
            .join().map_err(|_| "Spot Light verification thread panicked")??;
        Ok(())
    })())
}

fn verify(output: &Path) -> Result {
    let root = std::env::current_dir()?;
    let evidence = root.join(EVIDENCE);
    let output = std::path::absolute(output)?;
    require(output.starts_with(&evidence) && output != evidence && !output.components().any(|part| matches!(part, Component::ParentDir)),
        format!("output must be a run directory under {EVIDENCE}"))?;
    fs::create_dir_all(&evidence)?;
    require(evidence.canonicalize()? == root.canonicalize()?.join(EVIDENCE), "evidence directory resolves outside the checkout")?;
    fs::create_dir_all(output.parent().ok_or("output has no parent directory")?)?;
    fs::create_dir(&output)?;
    let output = output.canonicalize()?;
    require(output.starts_with(evidence.canonicalize()?), "output resolves outside the evidence directory")?;
    let project = output.join("project");
    me_project::Project::open(&root.join(PACK))?;
    crate::headless_canvas::copy_fixture(&root.join(PACK), &project)?;
    let source = load_scene_ron(&project.join(MAIN))?;
    fixture::verify_source(&source)?;
    let legacy = fixture::legacy(&project.join(LEGACY))?;

    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() })?;
    let mut editor = Editor::new(&project, gpu);
    let mut results = Vec::new();
    let mut inputs = Vec::new();
    let mut run = |name: &str, result: Result<Value>| {
        let (passed, detail) = match result { Ok(metrics) => (true, metrics), Err(error) => (false, json!(error.to_string())) };
        if !passed { eprintln!("Spot Light Editor {name}: {detail}"); }
        results.push(json!({"name": name, "passed": passed, "detail": detail}));
    };
    for &case in CASES {
        let relative = format!("scenes/{case}.mscene.ron");
        let path = project.join(&relative);
        if case != "Main" { save_scene_ron(&path, &fixture::variant(&source, case)?)?; }
        let sizes: &[[u32; 2]] = if matches!(case, "Main" | "Rotated") { &[STANDARD, LARGE] } else { &[STANDARD] };
        inputs.push(json!({"case": case, "scene": relative, "sizes": sizes}));
        run(case, editor.capture_scene(&path, case, sizes, &output));
    }
    inputs.push(json!({"case": "Legacy", "scene": LEGACY, "sizes": [STANDARD]}));
    run("Legacy", editor.capture_legacy(&legacy, &output));
    run("Game photometry", photometry::verify(&output));
    run("Menu and Inspector transactions", editor.authoring(&project.join(MAIN), &output));
    run("Play/Stop script", editor.play_stop(&project.join(MAIN)));
    run("Scene-only Gizmo", editor.gizmo(&project.join(MAIN)));
    run("PBR Showcase", editor.showcase(&root, &output));
    let failed = results.iter().filter(|result| result["passed"].as_bool() != Some(true)).count();
    let report = json!({
        "version": me_project::ENGINE_VERSION, "build": me_project::BUILD_ID, "gpu": crate::gpu_label(&editor.gpu),
        "project": "project", "inputs": inputs, "cases": results, "failed": failed,
    });
    fs::write(output.join("summary.json"), serde_json::to_vec_pretty(&report)?)?;
    println!("Spot Light Editor: {} passed, {failed} failed", results.len() - failed);
    require(failed == 0, format!("{failed} Editor checks failed; see summary.json"))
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
        let mut state = EditorState::for_project(project.to_owned(), project.join("assets"));
        state.game_aspect = GameAspect::Free;
        state.show_activity_bar = false;
        let mut app = crate::build_editor_app(true);
        app.insert_resource(crate::game_input::GameViewportMetrics { texture_limit: gpu.device.limits().max_texture_dimension_2d, dpi_scale: 1.0 });
        Self { app, state, controls: EditorInputController::default(), compositor, gpu, size: [1600, 900] }
    }

    fn dark_room(&mut self) {
        let tools = &mut self.state.tools;
        tools.ambient_intensity = 0.0;
        tools.ibl_intensity = 0.0;
        tools.exposure_ev = 0.0;
        tools.bloom_enabled = false;
        tools.ssao_enabled = false;
        tools.fog_enabled = false;
        let mut pipeline = self.app.world.resource_mut::<RenderPipelineAsset>();
        pipeline.render_scale = 1.0;
        pipeline.fallback_directional_light = false;
        pipeline.additional_light_shadows = true;
    }

    fn open(&mut self, path: &Path) -> Result {
        self.state.open_scene_document(path, &mut self.app)?;
        self.dark_room();
        Ok(())
    }

    fn game(&mut self, [width, height]: [u32; 2]) -> Result<image::RgbaImage> {
        let frame = self.compositor.capture_game(&mut self.app, &mut self.state, UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 })?;
        require(frame.dimensions() == (width, height), "Editor Game capture returned incorrect dimensions")?;
        Ok(frame)
    }

    fn capture_scene(&mut self, path: &Path, case: &str, sizes: &[[u32; 2]], output: &Path) -> Result<Value> {
        self.open(path)?;
        for &[width, height] in sizes {
            let frame = self.game([width, height])?;
            frame.save(output.join(format!("{case}-{width}x{height}.png")))?;
            if matches!(case, "Angle170" | "Angle170Pair") {
                require(frame == self.game([width, height])?, format!("{case} repeated Game render changed"))?;
            }
        }
        let expected_slots = match case {
            "Point" | "Shadow" | "Angle160" => Some(1),
            "ShadowsOff" | "Angle170" | "Angle170Off" | "Angle170Pair" | "ParentOff" | "PointParentOff" => Some(0),
            _ => None,
        };
        let shadow_slots = if let Some(expected) = expected_slots { Some(self.check_shadow_slots(expected)?) } else { None };
        Ok(json!({"sizes": sizes, "local_shadow_slots": shadow_slots}))
    }

    fn capture_legacy(&mut self, scene: &SceneAsset, output: &Path) -> Result<Value> {
        restore_scene_snapshot(&mut self.app.world, scene);
        self.app.tick_edit_only();
        require(self.app.world.query::<&me_render::PointLight>().iter(&self.app.world).count() == 1, "legacy archive did not restore exactly one PointLight")?;
        let [w, h] = STANDARD;
        self.game(STANDARD)?.save(output.join(format!("Legacy-{w}x{h}.png")))?;
        Ok(json!({"archive": LEGACY, "legacy_entity": "SpotLight_0", "local_shadow_slots": self.check_shadow_slots(1)?}))
    }

    fn check_shadow_slots(&mut self, expected: usize) -> Result<usize> {
        let trace = self.trace(Target::Game)?;
        let slots = trace.passes.iter().filter(|pass| pass.pass_label.starts_with("shadow_local_pass[")).count();
        require(slots == expected, format!("expected {expected} local shadow slots, saw {slots}"))?;
        Ok(slots)
    }

    fn showcase(&mut self, root: &Path, output: &Path) -> Result<Value> {
        let imported = crate::asset_import::load_mscene_file(root, &root.join(SHOWCASE), &mut self.app, &mut self.compositor.scene_renderer)?;
        self.state.apply_loaded_orca_scene(&mut self.app, imported);
        self.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
        self.app.tick_edit_only();
        let extracted = self.app.world.resource::<me_render::ExtractedScene>();
        let point_count = extracted.point_lights.len();
        let draw_count = extracted.draws.len();
        require(point_count > 0 && extracted.dir_light.is_some() && draw_count > 0, "PBR Showcase lost its legacy lights or meshes")?;
        let [w, h] = STANDARD;
        self.game(STANDARD)?.save(output.join(format!("Showcase-{w}x{h}.png")))?;
        Ok(json!({"scene": SHOWCASE, "draws": draw_count, "point_lights": point_count}))
    }
}

fn require(ok: bool, message: impl Into<String>) -> Result { if ok { Ok(()) } else { Err(message.into().into()) } }
