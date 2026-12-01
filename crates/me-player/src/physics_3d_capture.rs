//! Player proof capture routed before normal option parsing by the application entry point.

#[allow(dead_code)]
#[path = "../../me-editor/src/headless_physics_3d/evidence.rs"]
mod evidence;

use crate::{canvas::PlayerCanvas, presentation::{HEADLESS_FORMAT, Presentation}};
use evidence::{DIMENSIONS, FRAMES, Fixture, Result, SCENE, frame, output_directory, require, write_json};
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

struct Options { output: PathBuf, project: PathBuf, frames: u64, png: Option<PathBuf> }

impl Options {
    fn parse(mut args: std::slice::Iter<'_, OsString>) -> Result<Self> {
        let mut output = None;
        let mut project = None;
        let mut frames = None;
        let mut png = None;
        let mut nographics = false;
        while let Some(argument) = args.next() {
            let flag = argument.to_str().ok_or("expected a UTF-8 Player option")?;
            if flag == "--nographics" { nographics = true; continue; }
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
        let frames = frames.ok_or("provide --frames 0, 30, or 60")?;
        require(FRAMES.contains(&frames), || format!("unsupported physics 3D proof frame {frames}"))?;
        let output = output_directory(&output.ok_or("missing --verify-physics-3d directory")?)?;
        let project = project.ok_or("missing --project directory")?;
        if let Some(requested) = &png {
            let expected = format!("player-f{frames}.png");
            let parent = requested.parent().ok_or("missing capture directory")?;
            require(requested.file_name().and_then(|name| name.to_str()) == Some(expected.as_str()) && output_directory(parent)? == output,
                || format!("capture must be {expected} inside the proof directory"))?;
        }
        let png = png.map(|_| output.join(format!("player-f{frames}.png")));
        Ok(Self { output, project, frames, png })
    }
}

fn run(args: &[OsString]) -> Result {
    let options = Options::parse(args.iter())?;
    let report = options.output.join(format!("player-f{}.json", options.frames));
    match sample(&options) {
        Ok(value) => {
            write_json(&report, &value)?;
            println!("Physics 3D Player F{}: {} events; {}", options.frames, value["events"].as_array().unwrap().len(), report.display());
            Ok(())
        }
        Err(error) => {
            write_json(&report, &json!({ "schema": 1, "frame": options.frames, "status": "fail", "error": error }))?;
            Err(error)
        }
    }
}

fn sample(options: &Options) -> Result<Value> {
    let project = me_project::Project::open(&options.project).map_err(|err| err.to_string())?;
    let scene = project.scene(Some(Path::new(SCENE)), me_project::Role::Player, false).map_err(|err| err.to_string())?;
    let mut app = crate::build_app(&project.root, Some(&scene.absolute), Some(project.manifest.script_entry.clone()))?;
    let fixture = Fixture::read(&mut app.world)?;
    let gpu = options.png.as_ref().map(|_| GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|err| err.to_string())).transpose()?;
    let texture_limit = gpu.as_ref().map_or(4096, |gpu| gpu.device.limits().max_texture_dimension_2d);
    let [width, height] = DIMENSIONS;
    let canvas = PlayerCanvas::new(&mut app, width, height, 1.0, texture_limit)?;
    let mut presentation = gpu.as_ref().map(|gpu| Presentation::new(&mut app, gpu.clone(), HEADLESS_FORMAT, &project.root, None)).transpose()?;
    canvas.refresh(&mut app);
    require(frame(&app.world) == 0 && fixture.events(&app.world, 0)?.is_empty(), || "Player F0 unexpectedly stepped or emitted an event".into())?;
    fixture.audit(&app.world, None, None, None)?;
    let rays_zero = fixture.rays_zero(&app.world)?;
    let mut events = Vec::new();
    for step in 1..=options.frames {
        require(canvas.tick_fixed(&mut app) && frame(&app.world) == step, || format!("Player failed to execute exactly one fixed update at F{step}"))?;
        events.extend(fixture.events(&app.world, step)?);
    }
    let mut report = fixture.snapshot(&app.world, fixture.audit(&app.world, None, None, None)?, &events)?;
    report["track_d"] = fixture.track_d_ray(&app.world, false)?;
    if options.frames == 0 { report["rays_zero"] = rays_zero; }
    if let (Some(gpu), Some(renderer), Some(path)) = (&gpu, &mut presentation, &options.png) {
        let (rgba, _) = renderer.capture(&mut app, gpu, width, height)?;
        crate::write_png(path, &rgba, width, height)?;
        let info = gpu.adapter.get_info();
        report["render"] = json!({ "backend": format!("{:?}", info.backend), "adapter": info.name, "dimensions": DIMENSIONS });
    }
    me_script::end_play_session(&mut app.world);
    Ok(report)
}
