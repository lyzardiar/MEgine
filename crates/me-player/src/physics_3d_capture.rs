//! Player proof capture routed before normal option parsing by the application entry point.

#[path = "../../me-editor/src/headless_physics_3d/evidence.rs"]
pub(crate) mod evidence;

use crate::{canvas::PlayerCanvas, presentation::{HEADLESS_FORMAT, Presentation}};
use evidence::{BASELINE_FRAMES, DIMENSIONS, FixedStepHost, MUTATED_FRAMES, Result, SCENE, checkpoint_name, output_directory, require, write_json};
use me_app::App;
use me_ecs::World;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use serde_json::{Value, json};
use std::{ffi::OsString, path::{Path, PathBuf}};

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result> {
    if !args.iter().any(|arg| arg == "--verify-physics-3d") { return None; }
    let args = args.to_vec();
    Some((|| {
        std::thread::Builder::new().name("physics-3d-player-proof".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || run(&args)).map_err(|err| err.to_string())?.join()
            .map_err(|_| "Player physics 3D proof thread panicked".to_owned())?
    })())
}

struct Options { output: PathBuf, project: PathBuf, frames: u64, mutate: bool, png: Option<PathBuf> }

impl Options {
    fn parse(mut args: std::slice::Iter<'_, OsString>) -> Result<Self> {
        let mut output = None;
        let mut project = None;
        let mut frames = None;
        let mut png = None;
        let mut nographics = false;
        let mut mutate = false;
        while let Some(argument) = args.next() {
            let flag = argument.to_str().ok_or("expected a UTF-8 Player option")?;
            if flag == "--nographics" { nographics = true; continue; }
            if flag == "--physics-3d-mutate" { mutate = true; continue; }
            let value = args.next().filter(|value| !value.to_string_lossy().starts_with("--")).ok_or_else(|| format!("missing value for {flag}"))?;
            match flag {
                "--verify-physics-3d" => output = Some(PathBuf::from(value)),
                "--project" => project = Some(PathBuf::from(value)),
                "--headless-capture" => png = Some(PathBuf::from(value)),
                "--frames" => frames = Some(value.to_str().and_then(|value| value.parse::<u64>().ok()).ok_or("invalid --frames")?),
                "--scene" => require(Path::new(value) == Path::new(SCENE), || format!("expected four-track fixture {SCENE}"))?,
                "--width" => require(value == "1280", || "proof width is 1280".into())?,
                "--height" => require(value == "720", || "proof height is 720".into())?,
                _ => return Err(format!("unknown Player physics 3D verification option {flag}")),
            }
        }
        require(nographics, || "Physics 3D proof requires --nographics".into())?;
        let checkpoints: &[u64] = if mutate { &MUTATED_FRAMES } else { &BASELINE_FRAMES };
        let frames = frames.ok_or("missing --frames for physics 3D proof")?;
        require(checkpoints.contains(&frames), || format!("physics 3D proof frame must be one of {checkpoints:?}"))?;
        let output = output_directory(&output.ok_or("missing --verify-physics-3d directory")?)?;
        let project = project.ok_or("missing --project directory")?;
        let expected = format!("player-{}.png", checkpoint_name(frames, mutate));
        if let Some(requested) = &png {
            let parent = requested.parent().ok_or("missing capture directory")?;
            require(requested.file_name().and_then(|name| name.to_str()) == Some(expected.as_str()) && output_directory(parent)? == output,
                || format!("capture must be {expected} inside the proof directory"))?;
        }
        let png = png.map(|_| output.join(expected));
        Ok(Self { output, project, frames, mutate, png })
    }
}

fn run(args: &[OsString]) -> Result {
    let options = Options::parse(args.iter())?;
    let report = options.output.join(format!("player-{}.json", checkpoint_name(options.frames, options.mutate)));
    match sample(&options, &report) {
        Ok(events) => {
            println!("Physics 3D Player F{}: {events} events; {}", options.frames, report.display());
            Ok(())
        }
        Err(error) => {
            write_json(&report, &json!({ "schema": 1, "frame": options.frames, "status": "fail", "error": error }))?;
            Err(error)
        }
    }
}

struct PlayerReplay { app: App, canvas: PlayerCanvas }

impl FixedStepHost for PlayerReplay {
    fn world(&mut self) -> &mut World { &mut self.app.world }

    fn step(&mut self) -> Result {
        require(self.canvas.tick_fixed(&mut self.app), || "Player viewport suspended its fixed tick".into())
    }
}

fn sample(options: &Options, report: &Path) -> Result<usize> {
    let project = me_project::Project::open(&options.project).map_err(|err| err.to_string())?;
    let scene = project.scene(Some(Path::new(SCENE)), me_project::Role::Player, false).map_err(|err| err.to_string())?;
    let mut app = crate::load_app(&project.root, Some(&scene.absolute), true)?;
    let gpu = options.png.as_ref().map(|_| GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|err| err.to_string())).transpose()?;
    let texture_limit = gpu.as_ref().map_or(4096, |gpu| gpu.device.limits().max_texture_dimension_2d);
    let [width, height] = DIMENSIONS;
    let canvas = PlayerCanvas::new(&mut app, width, height, 1.0, texture_limit)?;
    crate::begin_player_session(&mut app, &project.root, Some(project.manifest.script_entry))?;
    let mut presentation = gpu.as_ref().map(|gpu| Presentation::new(&mut app, gpu.clone(), HEADLESS_FORMAT, &project.root, None)).transpose()?;
    me_scene::camera_follow_2d::begin_play_camera_follow_2d(&mut app.world);
    canvas.refresh(&mut app);
    let mut host = PlayerReplay { app, canvas };
    let events = evidence::replay(&mut host, &[options.frames], options.mutate, |host, _, mut snapshot: Value| {
        if let (Some(gpu), Some(renderer), Some(path)) = (&gpu, &mut presentation, &options.png) {
            let (rgba, _) = renderer.capture(&mut host.app, gpu, width, height)?;
            crate::write_png(path, &rgba, width, height)?;
            let info = gpu.adapter.get_info();
            snapshot["render"] = json!({ "backend": format!("{:?}", info.backend), "adapter": info.name, "dimensions": DIMENSIONS });
        }
        write_json(report, &snapshot)
    });
    me_script::end_play_session(&mut host.app.world);
    events.map(|events| events.len())
}
