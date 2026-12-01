//! Fixed-step Editor replay of the four-track Physics 3D fixture.

mod archive;
mod evidence;
mod runtime;

use crate::{compositor::EditorCompositor, state::{EditorState, GameAspect}};
use evidence::{DIMENSIONS, FRAMES, Fixture, Result, SCENE, SIDE, frame, output_directory, require, write_json};
use me_app::{App, Time};
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use serde_json::{Value, json};
use std::{fs, path::Path, sync::Arc};

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == "--verify-physics-3d")?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), || "3D physics verification requires --nographics".into())?;
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("missing 3D physics proof directory")?.clone();
        let capture = args.iter().any(|arg| arg == "--physics-3d-capture");
        std::thread::Builder::new().name("physics-3d-verify".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(Path::new(&output), capture)).map_err(|err| err.to_string())?
            .join().map_err(|_| "physics 3D verification thread panicked".to_owned())?
    })())
}

struct Replay { app: App, state: EditorState }

impl Replay {
    fn open(project: &Path, scene: &Path) -> Result<Self> {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.project_root = project.to_path_buf();
        state.open_project_assets_dir(project.join("assets"));
        state.try_load_mscene_path_into_viewport(scene, &mut app, None)?;
        state.game_aspect = GameAspect::Free;
        Ok(Self { app, state })
    }

    fn pause_at_zero(&mut self) -> Result {
        self.state.enter_play_mode(&mut self.app);
        self.state.toggle_pause();
        require(self.state.is_playing && self.state.is_paused && frame(&self.app.world) == 0, || "Play/Pause did not hold at F0".into())
    }

    fn step(&mut self, expected: u64) -> Result {
        self.state.step_play_frame(&mut self.app);
        let time = self.app.world.resource::<Time>();
        require(self.state.is_paused && time.frame_count == expected && time.fixed_steps_this_frame == 1 && self.state.play_step_count as u64 == expected,
            || format!("Step expected one fixed step at F{expected}, got F{} ({} substeps)", time.frame_count, time.fixed_steps_this_frame))
    }
}

#[derive(Default)]
struct Report { checks: Vec<Value> }

impl Report {
    fn case(&mut self, id: &str, run: impl FnOnce() -> Result<Value>) {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).unwrap_or_else(|panic| {
            let details = panic.downcast_ref::<String>().map(String::as_str).or_else(|| panic.downcast_ref::<&str>().copied()).unwrap_or("assertion panicked");
            Err(details.lines().next().unwrap_or("assertion panicked").to_owned())
        });
        self.checks.push(match result {
            Ok(detail) => json!({ "case": id, "status": "pass", "detail": detail }),
            Err(error) => json!({ "case": id, "status": "fail", "error": error }),
        });
    }
}

fn verify(path: &Path, capture: bool) -> Result {
    let output = output_directory(path)?;
    let source = std::env::current_dir().map_err(|error| error.to_string())?;
    let project = output.join("project");
    stage(&source, &project)?;
    let scene = project.join(SCENE);
    let mut report = Report::default();
    report.case("P3D-04/06/08/11 four-track mutation, rigid handles and dirty Stop", || runtime::verify(&project, &scene, &output));
    report.case("P3D-08 collider removal, standalone conversion, sensor reclassification", || runtime::verify_mutations(&project, &scene));
    report.case("P3D-02 three fixed substeps in one rendered frame", || runtime::verify_multiple_substeps(&project, &scene));
    report.case("P3D-05/09 archives, sidecars, Layer 31 and undo/redo", || archive::round_trip(&project, &scene, &output));
    report.case("P3D-12 historical binary and old PBR scene", || archive::legacy(&source, &output, capture));
    report.case("P3D-01/02/03/06/07/09 Inspector authoring", || {
        crate::inspector_components::physics_3d::verify_authoring_ui().map(|()| json!({ "verified": true }))
    });
    report.case("P3D-05/12 200 px controls and keyboard", || {
        crate::inspector_components::physics_3d::verify_narrow_ui().map(|()| json!({ "verified": true }))
    });
    report.case("P3D-04/07/10 collider outlines by view and geometry", || runtime::verify_outlines(&project, &scene, capture));
    report.case("P3D-11 Editor baseline F0/F30/F60", || baseline(&project, &scene, &output, capture));
    let failed: Vec<_> = report.checks.iter().filter(|row| row["status"] == "fail").filter_map(|row| row["case"].as_str()).collect();
    let passed = report.checks.len() - failed.len();
    let receipt = output.join("editor-receipt.json");
    write_json(&receipt, &json!({
        "schema": 1, "passed": passed, "failed": failed.len(), "checks": report.checks, "project": project, "images_requested": capture,
        "native_manual": [
            "P3D-04 badge, dashed outline and Surface lock appearance",
            "P3D-07 Console warning counts during native editing",
            "P3D-10 native picking and Transform handle drag with gizmos on/off",
            "P3D-12 mixed-DPI 1600×900 / 1024×720 / 880×640 and old-scene visual/performance review"
        ],
        "cross_host": "Run verify.py on this fixed candidate to compare Editor/Player frames"
    }))?;
    println!("Physics 3D Editor: {passed} passed, {} failed; {}", failed.len(), receipt.display());
    require(failed.is_empty(), || format!("failed checks: {}", failed.join(" | ")))
}

fn stage(source: &Path, project: &Path) -> Result {
    fs::create_dir(project).map_err(|error| format!("create fresh project {}: {error}", project.display()))?;
    let scene = project.join(SCENE);
    fs::create_dir_all(scene.parent().unwrap()).map_err(|error| error.to_string())?;
    for relative in [SCENE, SIDE] {
        fs::copy(source.join(relative), project.join(relative)).map_err(|error| format!("copy {relative}: {error}"))?;
    }
    fs::write(project.join(me_project::PROJECT_FILE), format!("(name: \"Four 3D Physics Tracks\", engine_version: \"{}\", startup_scene: \"{SCENE}\")\n", env!("CARGO_PKG_VERSION")))
        .map_err(|error| error.to_string())
}

fn baseline(project: &Path, scene: &Path, output: &Path, capture: bool) -> Result<Value> {
    let mut replay = Replay::open(project, scene)?;
    let fixture = Fixture::read(&mut replay.app.world)?;
    let mut renderer = capture.then(new_renderer).transpose()?;
    let backend = renderer.as_ref().map(|(gpu, _)| format!("{:?}", gpu.adapter.get_info().backend));
    let before = me_scene::capture_scene_document(&mut replay.app.world, "baseline stop");
    replay.pause_at_zero()?;
    let mut events = Vec::new();
    let last_frame = *FRAMES.last().unwrap();
    for step in 0..=last_frame {
        if step != 0 { replay.step(step)?; }
        events.extend(fixture.events(&replay.app.world, step)?);
        if !FRAMES.contains(&step) { continue; }
        let mut snapshot = fixture.snapshot(&replay.app.world, fixture.audit(&replay.app.world, None, None, None)?, &events)?;
        snapshot["track_d"] = fixture.track_d_ray(&replay.app.world, false)?;
        if step == 0 { snapshot["rays_zero"] = fixture.rays_zero(&replay.app.world)?; }
        if let Some((gpu, compositor)) = &mut renderer {
            capture_game(compositor, &mut replay, &output.join(format!("editor-f{step}.png")))?;
            let info = gpu.adapter.get_info();
            snapshot["render"] = json!({ "backend": format!("{:?}", info.backend), "adapter": info.name, "dimensions": DIMENSIONS });
        }
        write_json(&output.join(format!("editor-f{step}.json")), &snapshot)?;
    }
    replay.state.exit_play_mode(&mut replay.app);
    require(me_scene::capture_scene_document(&mut replay.app.world, "baseline stop") == before && !replay.state.scene_dirty,
        || "clean Play/Stop changed the scene document or dirty flag".into())?;
    Ok(json!({ "frames": FRAMES, "events": events.len(), "backend": backend }))
}

fn new_renderer() -> Result<(Arc<GpuDevice>, EditorCompositor)> {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|error| error.to_string())?;
    let compositor = EditorCompositor::new(gpu.clone(), wgpu::TextureFormat::Rgba8UnormSrgb);
    Ok((gpu, compositor))
}

fn capture_game(compositor: &mut EditorCompositor, replay: &mut Replay, path: &Path) -> Result<Value> {
    let [width, height] = DIMENSIONS;
    let slot = me_ui::UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 };
    let image = compositor.capture_game(&mut replay.app, &mut replay.state, slot).map_err(|error| error.to_string())?;
    require(image.dimensions() == (width, height), || format!("Game capture expected {width}x{height}, got {:?}", image.dimensions()))?;
    let sample = image.get_pixel(0, 0);
    let changed = image.pixels().filter(|pixel| *pixel != sample).count();
    require(changed > 100, || format!("Game capture has only {changed} pixels differing from the corner"))?;
    image.save(path).map_err(|error| error.to_string())?;
    Ok(json!({ "dimensions": DIMENSIONS, "non_corner_pixels": changed }))
}
