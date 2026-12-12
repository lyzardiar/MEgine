//! Editor headless replay and preview session evidence for CPU particle sub-emitters.

use super::{Camera, Contract, Editor, Result, Tolerance, require};
use me_app::Time;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_scene::particle_subemitter_evidence::{self as evidence, ACTIONS, Budgets, COLLISION_QUERY_BUDGET, ReplayActions, SESSION_CAPACITY, STEP_BUDGET, TRAIL_BUDGET, TRAIL_EVIDENCE};
use me_vfx::ParticleRuntime2D;
use std::{collections::BTreeMap, fs::File, path::{Path, PathBuf}};

mod session;
mod trail_archive;

struct Options {
    output: PathBuf,
    project: PathBuf,
    scene: PathBuf,
    capture: Option<PathBuf>,
    actions: Option<PathBuf>,
    preview_session: bool,
    trail_evidence: bool,
    save_reopen: bool,
    frames: u32,
    budgets: Budgets,
}

impl Options {
    fn parse(args: &[String], index: usize) -> Result<Self> {
        require(args.iter().any(|arg| arg == "--nographics"), "--verify-particles-2d-subemitters requires --nographics")?;
        let value = |arg: Option<&String>, flag| arg.filter(|arg| !arg.is_empty() && !arg.starts_with("--")).cloned().ok_or_else(|| format!("{flag} requires a value"));
        let output = value(args.get(index + 1), "--verify-particles-2d-subemitters")?.into();
        let mut options = Self { output, project: ".".into(), scene: PathBuf::new(), capture: None, actions: None, preview_session: false,
            trail_evidence: false, save_reopen: false, frames: 1, budgets: Budgets::default() };
        let mut args = args.iter().enumerate().filter_map(|(position, arg)| (position != index && position != index + 1).then_some(arg));
        while let Some(arg) = args.next() {
            let flag = arg.as_str();
            match flag {
                "--nographics" => {}
                "--project" => options.project = value(args.next(), flag)?.into(),
                "--scene" => options.scene = value(args.next(), flag)?.into(),
                "--frames" => options.frames = value(args.next(), flag)?.parse()?,
                "--headless-capture" => options.capture = Some(value(args.next(), flag)?.into()),
                ACTIONS => options.actions = Some(value(args.next(), flag)?.into()),
                "--particle-2d-subemitter-preview-session" => options.preview_session = true,
                TRAIL_EVIDENCE => options.trail_evidence = true,
                "--particle-2d-trail-save-reopen" => options.save_reopen = true,
                STEP_BUDGET | SESSION_CAPACITY | COLLISION_QUERY_BUDGET | TRAIL_BUDGET => options.budgets.set(flag, value(args.next(), flag)?.parse()?)?,
                _ => return Err(format!("unknown sub-emitter verification option {flag}").into()),
            }
        }
        require(!options.scene.as_os_str().is_empty(), "--verify-particles-2d-subemitters requires --scene")?;
        require(!options.save_reopen || options.trail_evidence, "--particle-2d-trail-save-reopen requires trail evidence")?;
        if options.preview_session {
            require(options.scene.file_name().is_some_and(|name| name == "Lethal.mscene.ron") && options.frames == 4,
                "--particle-2d-subemitter-preview-session requires Lethal.mscene.ron and --frames 4")?;
            require(options.actions.is_none() && options.budgets.is_default() && !options.trail_evidence,
                "--particle-2d-subemitter-preview-session uses the unmodified Lethal fixture and default budgets")?;
        }
        Ok(options)
    }
}

pub(super) fn run_requested(args: &[String], index: usize) -> Result {
    let options = Options::parse(args, index)?;
    std::thread::Builder::new().name("particle-2d-subemitter-verification".into()).stack_size(8 * 1024 * 1024)
        .spawn(move || run(options).map_err(|error| error.to_string()))?
        .join().map_err(|_| "Particle 2D sub-emitter verification thread panicked")??;
    Ok(())
}

fn run(options: Options) -> Result {
    let output = evidence::prepare_output(&options.output, "json")?;
    let capture = options.capture.as_deref().map(|path| evidence::prepare_output(path, "png")).transpose()?;
    let actions = options.actions.as_deref().map(|path| ReplayActions::load(path, u64::from(options.frames))).transpose()?;
    let project = options.project.canonicalize()?;
    let scene = me_project::contained_file(&project, &options.scene, "SceneFileMissing")?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
    let contract = Contract { camera: Camera { size: [320, 180], format: "Rgba8UnormSrgb".into(), orthographic_half_height: 4.5 },
        tolerance: Tolerance { channel: 1, world_units: 1e-4 }, seed7_shape_samples: [0.0; 2], frames: BTreeMap::new() };
    let mut editor = Editor::new(project, output.parent().ok_or("missing evidence parent")?.into(), contract, gpu)?;
    let archive = if options.save_reopen { Some(trail_archive::save_reopen(&mut editor, &scene)?) } else { None };
    editor.state.open_scene_document(&scene, &mut editor.app)?;
    editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    if options.preview_session {
        let (report, passed) = session::run(&mut editor, &options, capture.as_deref())?;
        serde_json::to_writer_pretty(File::create(&output)?, &report)?;
        println!("Particle 2D Editor SE-06 preview session -> {}", output.display());
        return require(passed, "SE-06 preview session failed; see preview_session.checks");
    }
    let report = replay(&mut editor, &options, actions, capture.as_deref(), |_, _| Ok(()))?;
    let mut report = serde_json::to_value(report)?;
    if let Some(archive) = archive { report["archive"] = archive; }
    serde_json::to_writer_pretty(File::create(&output)?, &report)?;
    println!("Particle 2D Editor sub-emitter report F0..F{} -> {}", options.frames, output.display());
    Ok(())
}

fn replay(editor: &mut Editor, options: &Options, mut actions: Option<ReplayActions>, capture: Option<&Path>, mut checkpoint: impl FnMut(&mut Editor, u64) -> Result) -> Result<evidence::Report> {
    editor.state.enter_play_mode(&mut editor.app);
    require(editor.state.is_playing, "Editor did not enter Play")?;
    let result = (|| -> Result<_> {
        let mut report = evidence::Report::begin(&mut editor.app.world, options.budgets)?;
        for frame in 0..=u64::from(options.frames) {
            if frame != 0 { editor.state.step_play_frame(&mut editor.app); }
            require(editor.app.world.resource::<Time>().frame_count == frame, format!("Editor did not reach fixed step {frame}"))?;
            let trails = if options.trail_evidence {
                let slot = editor.slot();
                let (image, _) = editor.compositor.capture_game_with_particles(&mut editor.app, &mut editor.state, slot)?;
                let render = editor.compositor.freeze_game_capture(&mut editor.app, &mut editor.state, slot)?;
                Some(evidence::trails::sample(&editor.app.world, render.report(), image.as_raw())?)
            } else { None };
            report.sample_with_trails(&mut editor.app.world, frame, actions.as_mut(), trails)?;
            checkpoint(editor, frame)?;
        }
        if let Some(path) = capture {
            let slot = editor.slot();
            let (image, _) = editor.compositor.capture_game_with_particles(&mut editor.app, &mut editor.state, slot)?;
            image.save(path)?;
        }
        Ok(report)
    })();
    editor.state.exit_play_mode(&mut editor.app);
    require(!editor.app.world.contains_resource::<ParticleRuntime2D>(), "Stop left a particle runtime")?;
    result
}
