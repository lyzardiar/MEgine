//! RectMask2D fixture replay through Editor Game input and offscreen capture.

use super::{Editor, Result, replay_inputs, require, start_game};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_ui_bridge::{canvas_rect_mask_softness_probe::{FixturePack, Probe, read_stencil, valid_id, write_json}, canvas_replay::load_event_script,
    canvas_text_overflow_report::TextOverflowEventTrace};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashSet, fs, path::{Component, Path, PathBuf}, time::Instant};

const FLAG: &str = "--verify-canvas-rect-mask-softness";

#[derive(Deserialize)]
struct Manifest {
    schema_version: u32,
    frames: Option<Vec<Case>>,
}

#[derive(Deserialize)]
struct Case {
    id: String,
    project: PathBuf,
    scene: PathBuf,
    replay: PathBuf,
    size: [u32; 2],
}

pub(super) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == FLAG)?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), format!("{FLAG} requires --nographics"))?;
        let value = |i: usize| args.get(i + 1).filter(|arg| !arg.is_empty() && !arg.starts_with("--")).map(PathBuf::from);
        let first = value(index).ok_or("expected output directory after --verify-canvas-rect-mask-softness")?;
        let (manifest, output) = if let Some(output) = value(index + 1) { (first, output) } else {
            let manifest = if let Some(index) = args.iter().position(|arg| arg == "--manifest") {
                value(index).ok_or("expected fixture path after --manifest")?
            } else {
                let candidates = [first.join("softness-fixtures/manifest.json"), first.join("manifest.json"),
                    first.join("../softness-fixtures/manifest.json"), PathBuf::from("tmp/docs-artifacts/canvas-rect-mask-softness/softness-fixtures/manifest.json"),
                    PathBuf::from("assets/canvas-rect-mask-softness/manifest.json")];
                candidates.into_iter().find(|path| path.is_file()).ok_or("softness-fixtures/manifest.json missing; provide --manifest <path>")?
            };
            (manifest, first)
        };
        std::thread::Builder::new().name("rect-mask-softness-game".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(&manifest, &output).map_err(|err| err.to_string()))?.join().map_err(|_| "RectMask2D Editor Game replay worker panicked")??;
        Ok(())
    })())
}

fn relative(root: &Path, path: &Path) -> Result<PathBuf> {
    require(!path.as_os_str().is_empty() && path.components().all(|part| matches!(part, Component::Normal(_) | Component::CurDir)),
        format!("expected fixture-relative path, got {}", path.display()))?;
    Ok(root.join(path))
}

fn verify(path: &Path, output: &Path) -> Result {
    let bytes = fs::read(path)?;
    let manifest: Manifest = serde_json::from_slice(&bytes)?;
    require(manifest.schema_version == 1, "expected version 1 fixture manifest")?;
    let (cases, native) = if let Some(cases) = manifest.frames { (cases, None) } else {
        let pack = FixturePack::parse(&bytes)?;
        let cases = pack.cases.iter().map(|case| Case {
            id: case.id.clone(), project: ".".into(), scene: case.scene.clone(), replay: case.replay.clone(), size: case.viewport,
        }).collect();
        (cases, Some(pack))
    };
    require(!cases.is_empty(), "fixture manifest has no cases")?;
    let mut ids = HashSet::new();
    for case in &cases {
        require(valid_id(&case.id) && ids.insert(&case.id) && !case.size.contains(&0), format!("invalid or duplicate fixture case {}", case.id))?;
    }
    fs::create_dir_all(output)?;
    let root = std::path::absolute(path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new(".")))?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
    let mut frames = Vec::new();
    for (index, case) in cases.iter().enumerate() {
        let project = relative(&root, &case.project)?;
        let scene = relative(&project, &case.scene)?;
        let script = relative(&root, &case.replay)?;
        let dir = output.join(&case.id);
        let probe = match &native {
            Some(pack) => pack.cases[index].probe(load_event_script(&script)?)?,
            None => Probe::load(&script)?,
        };
        let rows = run_case(Editor::new(gpu.clone(), project), &scene, &script, &dir, case, probe)
            .map_err(|err| format!("Editor fixture {}: {err}", case.id))?;
        for mut row in rows {
            row["png"] = json!(Path::new(&case.id).join(row["png"].as_str().ok_or("missing frame PNG path")?));
            if let Some(planes) = row.get_mut("template_planes") {
                for kind in ["stencil", "cpu"] {
                    planes[kind] = json!(Path::new(&case.id).join(planes[kind].as_str().ok_or("missing template plane path")?));
                }
            }
            frames.push(row);
        }
    }
    let report = output.join("frames.json");
    write_json(&report, &json!({"schema_version": 1, "host": "editor", "frames": frames}))?;
    println!("RectMask2D Softness Editor Game: {} frames -> {}", frames.len(), report.display());
    Ok(())
}

fn run_case(mut editor: Editor, scene: &Path, script: &Path, output: &Path, case: &Case, mut probe: Probe) -> Result<Vec<Value>> {
    require(probe.frames.last().is_some_and(|step| step.id == case.id), "last replay frame must match the manifest ID")?;
    editor.load(scene.to_str().ok_or("fixture scene path must be UTF-8")?)?;
    let (mut slot, mut tree) = start_game(&mut editor, case.size)?;
    crate::font_watcher::frame_start(&mut editor.state, &mut editor.app, &mut editor.compositor, Instant::now());
    editor.state.sync_game_slot(&mut editor.app, slot);
    let mut replay = probe.resolve(&editor.app.world, scene)?;
    editor.app.world.init_resource::<TextOverflowEventTrace>();
    fs::create_dir_all(output)?;
    let count = probe.frames.len();
    let mut rows = Vec::with_capacity(count);
    for (index, step) in probe.frames.iter_mut().enumerate() {
        let row = (|| -> Result<Value> {
            let events = step.input(script)?;
            let expected = events.len();
            replay.apply(&mut editor.app.world, step)?;
            if step.softness.is_some() { editor.state.sync_game_slot(&mut editor.app, slot); }
            replay_inputs(&mut editor, &mut slot, &mut tree, events)?;
            require(editor.state.is_playing, "Editor Game lost Play session")?;
            if !step.initial { editor.app.tick_fixed_once(); }
            let game = editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot)?;
            let size = [game.width(), game.height()];
            require(size == case.size, format!("Game capture {size:?} differs from fixture size {:?}", case.size))?;
            let stencil = if step.needs_stencil() {
                let mask = replay.template.ok_or("missing template entity")?;
                let mut frozen = editor.compositor.freeze_game_capture(&mut editor.app, &mut editor.state, slot)?;
                Some(read_stencil(&mut frozen, &mut editor.compositor.scene_renderer, &editor.gpu, mask.to_bits(), size)?)
            } else { None };
            editor.state.log_canvas_diagnostics(&mut editor.app);
            let input = replay.observe_input(&mut editor.app.world, expected)?;
            let final_step = index + 1 == count;
            let stem = if final_step { "frame".to_owned() } else { format!("frame-{:03}", index + 1) };
            let png = PathBuf::from(format!("{stem}.png"));
            let mut evidence = replay.sample(&editor.app.world, step, "editor", size, game.as_raw(), stencil.as_deref(), input, &png)?;
            game.save(output.join(&png))?;
            if let (Some(stencil), Some(cpu)) = (stencil, evidence.cpu_plane) {
                for (kind, pixels) in [("stencil", stencil), ("cpu", cpu)] {
                    let png = format!("{stem}-{kind}.png");
                    image::save_buffer(output.join(&png), &pixels, size[0], size[1], image::ColorType::Rgba8)?;
                    evidence.row["template_planes"][kind] = json!(png);
                }
            }
            evidence.row["case_id"] = json!(case.id);
            evidence.row["frame"] = json!(index);
            if final_step { write_json(&output.join("frame.json"), &evidence.row)?; }
            Ok(evidence.row)
        })().map_err(|err| format!("frame {:?}: {err}", step.id))?;
        rows.push(row);
    }
    Ok(rows)
}
