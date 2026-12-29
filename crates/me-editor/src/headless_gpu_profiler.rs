//! Offscreen acceptance through the native Editor compositor, input and profiler.

mod checks;
mod compute;

use crate::{compositor::EditorCompositor, controls::{EditorInputController, hover_name}, keyboard::EditorKeyInput,
    state::EditorState, tool_state::ProfilerFrameSample};
use me_app::App;
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, wgpu};
use me_project::StagingDir;
use me_render::gpu_profiler::LiveGpuProfiler;
use me_ui::{DockNode, DockTab, SplitAxis, UiRect, UiTree, WidgetKind};
use serde_json::{Value, json};
use std::{fs, path::Path, sync::Arc, time::Instant};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const LIGHTING: &str = "assets/lighting-2d-mvp/scenes/Main.mscene.ron";
const PBR: &str = "assets/pbr-showcase/scenes/Main.mscene";
const FULL: [u32; 2] = [1600, 900];
const COMPACT: [u32; 2] = [880, 640];
const GAME: [u32; 2] = [1280, 720];

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == "--verify-gpu-profiler")?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), "--verify-gpu-profiler requires --nographics")?;
        let output = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--"))
            .ok_or("expected --verify-gpu-profiler <output directory>")?;
        let output = std::path::absolute(output)?;
        let disabled = args.iter().any(|arg| arg == "--no-gpu-timestamps");
        std::thread::Builder::new().name("gpu-profiler-probe".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(&output, disabled).map_err(|err| err.to_string()))?
            .join().map_err(|_| "GPU Profiler verification thread panicked")??;
        Ok(())
    })())
}

fn verify(output: &Path, disabled: bool) -> Result {
    fs::create_dir_all(output)?;
    let source = std::env::current_dir()?;
    let project = StagingDir::new(output)?;
    let root = project.path().canonicalize()?;
    stage_scene_pack(&source, &root, LIGHTING)?;
    let mut results = Vec::new();
    let gpu = device(disabled, false)?;
    let mut editor = Probe::new(gpu, &root);
    let mut check = |id, result: Result<Value>| {
        results.push(match result {
            Ok(detail) => json!({"id": id, "status": "passed", "detail": detail}),
            Err(error) => json!({"id": id, "status": "failed", "point": error.to_string()}),
        });
    };
    if disabled {
        check("GP-05", checks::unavailable(&mut editor, true));
    } else {
        if editor.gpu.caps.supports_timestamp_query {
            check("GP-01", checks::lighting(&mut editor, output));
            check("GP-02", stage_scene_pack(&source, &root, PBR).and_then(|()| checks::pbr(&mut editor)));
            check("GP-03", checks::isolation(&mut editor));
            check("GP-04", checks::pause_and_freeze(&mut editor));
            check("GP-04-FD", checks::debugger(&mut editor));
            check("GP-08", checks::compact(&mut editor));
            check("GPU-UE-08-Compute", compute::verify(&mut editor, output));
        } else {
            let reason = "the selected device does not enable TIMESTAMP_QUERY";
            for id in ["GP-01", "GP-02", "GP-03", "GP-04", "GP-04-FD", "GP-08", "GPU-UE-08-Compute"] {
                results.push(json!({"id": id, "status": "not_executed", "point": reason}));
            }
        }
        let mut unsupported = Probe::new(device(false, true)?, &root);
        let result = checks::unavailable(&mut unsupported, false);
        results.push(match result {
            Ok(detail) => json!({"id": "GP-06", "status": "passed", "detail": detail}),
            Err(error) => json!({"id": "GP-06", "status": "failed", "point": error.to_string()}),
        });
        results.push(json!({"id": "GP-07", "status": "player_entry", "entry": "--gpu-profile-report <out.json> --benchmark-overhead"}));
    }
    let failed = results.iter().filter(|result| result["status"] == "failed").count();
    let passed = results.iter().filter(|result| result["status"] == "passed").count();
    let summary = json!({"schema_version": 1, "device": device_report(&editor.gpu), "passed": passed, "failed": failed, "checks": results});
    let path = output.join("summary.json");
    fs::write(&path, serde_json::to_vec_pretty(&summary)?)?;
    println!("Editor GPU Profiler: {passed} passed, {failed} failed; {}", path.display());
    require(failed == 0, "one or more GPU Profiler checks failed")
}

fn require(ok: bool, detail: impl Into<String>) -> Result {
    if ok { Ok(()) } else { Err(detail.into().into()) }
}

fn device(disabled: bool, inject_missing: bool) -> Result<Arc<GpuDevice>> {
    let mut gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true,
        disable_timestamp_query: disabled || inject_missing, ..Default::default() })?;
    if inject_missing {
        require(!gpu.device.features().contains(wgpu::Features::TIMESTAMP_QUERY), "unsupported test device enabled timestamp queries")?;
        Arc::get_mut(&mut gpu).ok_or("unshared probe device expected")?.caps.timestamp_query_disabled_by_config = false;
    }
    Ok(gpu)
}

fn device_report(gpu: &GpuDevice) -> Value {
    json!({"adapter": gpu.caps.adapter_name, "backend": format!("{:?}", gpu.caps.backend),
        "adapter_features": format!("{:?}", gpu.adapter.features()), "device_features": format!("{:?}", gpu.device.features()),
        "device_timestamp_query": gpu.device.features().contains(wgpu::Features::TIMESTAMP_QUERY),
        "disabled_by_flag": gpu.caps.timestamp_query_disabled_by_config })
}

fn stage_scene_pack(source: &Path, project: &Path, scene: &str) -> Result {
    require(source.join(scene).is_file(), format!("run from the repository root containing {scene}"))?;
    let pack = Path::new(scene).parent().and_then(Path::parent).ok_or("expected a fixture pack with a scenes directory")?;
    let target = project.join(pack);
    fs::create_dir_all(&target)?;
    for entry in fs::read_dir(source.join(pack))? {
        let entry = entry?;
        let name = entry.file_name();
        if name.eq_ignore_ascii_case("Library") { continue; }
        let target = target.join(name);
        if entry.file_type()?.is_dir() {
            crate::headless_canvas::copy_fixture(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn stages_only_requested_profiler_pack_and_discards_its_cache() {
    let source = StagingDir::new(&std::env::temp_dir()).unwrap();
    for relative in [LIGHTING, PBR, "assets/lighting-2d-mvp/Textures/tile.png.meta", "assets/lighting-2d-mvp/Library/source-cache"] {
        let path = source.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, relative).unwrap();
    }
    let project = StagingDir::new(source.path()).unwrap();
    let path = project.path().to_owned();
    stage_scene_pack(source.path(), &path, LIGHTING).unwrap();
    assert!(path.join(LIGHTING).is_file());
    assert!(path.join("assets/lighting-2d-mvp/Textures/tile.png.meta").is_file());
    assert!(!path.join("assets/lighting-2d-mvp/Library").exists());
    assert!(!path.join("assets/pbr-showcase").exists());

    stage_scene_pack(source.path(), &path, PBR).unwrap();
    assert!(path.join(PBR).is_file());
    fs::create_dir_all(path.join("assets/pbr-showcase/Library")).unwrap();
    fs::write(path.join("assets/pbr-showcase/Library/generated-cache"), b"cache").unwrap();
    drop(project);
    assert!(!path.exists());
    assert!(source.path().join("assets/lighting-2d-mvp/Library/source-cache").is_file());
}

struct Probe {
    app: App,
    compositor: EditorCompositor,
    controls: EditorInputController,
    state: EditorState,
    target: OffscreenCaptureTarget,
    gpu: Arc<GpuDevice>,
    pbr_effects: Option<(bool, bool, bool)>,
}

impl Probe {
    fn new(gpu: Arc<GpuDevice>, project: &Path) -> Self {
        let target = OffscreenCaptureTarget::new(&gpu, FULL[0], FULL[1]);
        let mut app = crate::build_editor_app(true);
        app.insert_resource(crate::game_input::GameViewportMetrics {
            texture_limit: gpu.device.limits().max_texture_dimension_2d, dpi_scale: 1.0,
        });
        let compositor = EditorCompositor::new(gpu.clone(), target.format);
        let mut state = EditorState::for_project(project.to_owned(), project.join("assets"));
        state.gpu_label = crate::gpu_label(&gpu);
        let mut editor = Self { app, compositor, controls: EditorInputController::default(), state, target, gpu, pbr_effects: None };
        editor.workspace(FULL, 280.0, false);
        editor
    }

    fn load(&mut self, name: &str) -> Result {
        self.pbr_effects = None;
        self.state.close_frame_debugger(None);
        let path = self.state.project_root.join(name);
        self.state.try_load_mscene_path_into_viewport(&path, &mut self.app, Some(&mut self.compositor.scene_renderer))?;
        self.app.tick_edit_only();
        Ok(())
    }

    fn workspace(&mut self, size: [u32; 2], height: f32, with_debugger: bool) {
        if [self.target.width, self.target.height] != size { self.target = OffscreenCaptureTarget::new(&self.gpu, size[0], size[1]); }
        let tabs = |id: &str, title: &str| DockNode::Tabs { tabs: vec![DockTab::new(id, title, true)], active: 0 };
        let split = |axis, ratio, first, second| DockNode::Split { axis, ratio, first: Box::new(first), second: Box::new(second) };
        let views = split(SplitAxis::Horizontal, 0.5, tabs("scene_view", "Scene"), tabs("game_view", "Game"));
        let top = if with_debugger { split(SplitAxis::Horizontal, 0.7, views, tabs("frame_debugger", "Frame Debugger")) } else { views };
        self.state.dock.main = split(SplitAxis::Vertical, 1.0 - height / size[1] as f32, top, tabs("profiler", "Profiler"));
        self.state.dock.maximized = None;
        for _ in 0..4 {
            let Some(panel) = crate::workspace::find_rect(&self.tree(), "ProfilerBody") else { break; };
            if (panel.height - height).abs() <= 0.5 { break; }
            if let DockNode::Split { ratio, .. } = &mut self.state.dock.main {
                *ratio = (*ratio + (panel.height - height) / size[1] as f32).clamp(0.2, 0.85);
            }
        }
    }

    fn tree(&mut self) -> UiTree {
        crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state,
            self.target.width as f32, self.target.height as f32)
    }

    fn click(&mut self, id: &str) -> Result {
        let tree = self.tree();
        let rect = hit_rect(&tree, id)?;
        let [x, y] = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        for edge in [ElementState::Pressed, ElementState::Released] {
            let tree = self.tree();
            self.controls.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
            let tree = self.tree();
            self.controls.handle_mouse_button(MouseButton::Left, edge, &tree, &mut self.state, &mut self.app, Some(&mut self.compositor.scene_renderer));
        }
        Ok(())
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.controls.modifiers = modifiers;
        for pressed in [true, false] {
            self.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None },
                &mut self.state, &mut self.app, Some(&mut self.compositor.scene_renderer));
        }
        self.controls.modifiers = ModifiersState::empty();
    }

    fn frame(&mut self) -> Result {
        use crate::tool_state::{CpuStage, CpuStageTimer, ProfilerCounters};

        let start = Instant::now();
        let mut cpu_profile = self.state.frame_timing.profiler_recording.then(|| CpuStageTimer::new(start));
        self.app.tick_edit_only();
        if let Some(profile) = &mut cpu_profile { profile.finish_stage(CpuStage::Update, Instant::now()); }
        let tree = self.tree();
        let paint = self.compositor.collect_ui_paint(&tree);
        if let Some(profile) = &mut cpu_profile { profile.finish_stage(CpuStage::Ui, Instant::now()); }
        let (scene, preview, mut game) = self.compositor.prepare_views(&mut self.app, &mut self.state, &paint);
        if let Some((scene, w, h)) = game.as_mut() {
            [*w, *h] = GAME;
            if let Some((ssao, fog, rotate_sun)) = self.pbr_effects {
                if rotate_sun {
                    let sun = scene.dir_light.as_mut().ok_or("GP-02 missing sun")?;
                    sun.direction = me_base::Vec3::new(0.8, -1.0, -0.5).normalize();
                }
                scene.env.bloom_enabled = true;
                scene.env.bloom_intensity = 0.3;
                scene.env.ssao_enabled = ssao;
                scene.env.ssao_radius = 0.5;
                scene.pipeline.ssao_intensity = 1.0;
                scene.env.fog_enabled = fog;
                scene.env.fog_density = 0.02;
            }
        }
        let views: Vec<_> = [scene.as_ref(), preview.as_ref(), game.as_ref()].into_iter().enumerate()
            .filter_map(|(id, slot)| slot.map(|(scene, w, h)| (id as u32, scene, *w, *h))).collect();
        let overlay = crate::overlay_cfg(&self.app, &self.state);
        if let Some(profile) = &mut cpu_profile { profile.finish_stage(CpuStage::PrepareViews, Instant::now()); }
        let stats = self.compositor.render_frame_with_debugger(&views, overlay, &mut self.state, &paint,
            &self.target.view, [self.target.width, self.target.height]);
        self.app.world.insert_resource(self.compositor.game_frame_stats(stats));
        let submit_end = Instant::now();
        let elapsed = submit_end.duration_since(start).as_secs_f32() * 1000.0;
        self.state.record_frame_timing(elapsed, 1000.0 / 60.0);
        let frame_no = self.state.tools.prof_frame_counter;
        self.state.tools.prof_frame_counter += 1;
        if let Some(mut profile) = cpu_profile {
            profile.finish_stage(CpuStage::EncodeSubmit, submit_end);
            let counters = ProfilerCounters::capture(&self.app, self.compositor.scene_renderer.all_meshes());
            self.state.tools.push_profiler_frame(ProfilerFrameSample::new(frame_no, profile.finish(), counters));
        }
        if let Some(error) = &self.state.tools.frame_dbg.error { return Err(error.clone().into()); }
        Ok(())
    }

    fn profiler(&self) -> &LiveGpuProfiler { &self.state.tools.live_gpu_profiler }
}

fn rect(tree: &UiTree, id: &str) -> Result<UiRect> {
    crate::workspace::find_rect(tree, id).ok_or_else(|| format!("missing widget {id}").into())
}

fn hit_rect(tree: &UiTree, id: &str) -> Result<UiRect> {
    let rect = rect(tree, id)?;
    let hit = hover_name(tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    require(rect.width > 0.0 && rect.height > 0.0 && hit == id,
        format!("{id}: centre of ({:.1},{:.1} {:.1}x{:.1}) resolved to {hit:?}", rect.x, rect.y, rect.width, rect.height))?;
    Ok(rect)
}

fn label_contains(tree: &UiTree, text: &str) -> bool {
    tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text: label, .. } if label.contains(text)))
}

#[test]
#[ignore = "requires a native GPU and an isolated ME_GPU_PROFILER_SMOKE_DIR"]
fn gpu_profiler_probe_smoke() {
    let output = std::path::PathBuf::from(std::env::var_os("ME_GPU_PROFILER_SMOKE_DIR").expect("set ME_GPU_PROFILER_SMOKE_DIR"));
    std::thread::Builder::new().stack_size(8 * 1024 * 1024).spawn(move || {
        let run = || -> Result {
            fs::create_dir_all(&output)?;
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let project = StagingDir::new(&output)?;
            let project_root = project.path().canonicalize()?;
            stage_scene_pack(&root, &project_root, LIGHTING)?;
            let mut rows = Vec::new();
            let check = |id, result: Result<Value>| match result {
                Ok(detail) => json!({"id": id, "status": "passed", "detail": detail}),
                Err(error) => json!({"id": id, "status": "failed", "point": error.to_string()}),
            };
            for (id, disabled) in [("GP-05", true), ("GP-06", false)] {
                let mut probe = Probe::new(device(disabled, !disabled)?, &project_root);
                rows.push(check(id, checks::unavailable(&mut probe, disabled)));
            }
            let mut probe = Probe::new(device(false, false)?, &project_root);
            if probe.gpu.caps.supports_timestamp_query {
                rows.push(check("GP-04-FD", checks::debugger(&mut probe)));
                rows.push(check("GPU-UE-08-Compute", compute::verify(&mut probe, &output)));
            } else {
                rows.push(json!({"id": "hardware", "status": "not_executed", "point": "TIMESTAMP_QUERY unavailable"}));
            }
            let failed: Vec<_> = rows.iter().filter(|r| r["status"] == "failed").collect();
            fs::write(output.join("editor-smoke.json"), serde_json::to_vec_pretty(&json!({"device": device_report(&probe.gpu), "checks": rows}))?)?;
            require(failed.is_empty(), format!("Editor GPU profiler smoke failures: {failed:?}"))
        };
        run().map_err(|error| error.to_string())
    }).unwrap().join().unwrap().unwrap();
}
