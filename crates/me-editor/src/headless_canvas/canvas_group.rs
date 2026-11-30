//! CanvasGroup acceptance through the production Editor authoring and Game entry points.

mod authoring;
mod playback;
mod truth;

use super::{Verification, VerifyResult, copy_fixture};
use crate::game_input::GameViewportMetrics;
use crate::state::GameAspect;
use me_ui::UiRect;
use me_ui_bridge::{CanvasRuntime, canvas_replay::load_event_script};
use std::{fs, path::Path};

const PACK: &str = "assets/canvas-group";
const MAIN: &str = "assets/canvas-group/scenes/Main.mscene.ron";
const CONTROLS: &str = "assets/canvas-group/scenes/Controls.mscene.ron";
const WIDE: [u32; 2] = [1280, 720];
const LEGACY: [&str; 3] = ["canvas-2d-mvp", "canvas-mask-scroll-input", "canvas-focus-navigation"];

pub(super) fn run(args: &[String], index: usize) -> bool {
    assert!(args.iter().any(|arg| arg == "--nographics"), "--verify-canvas-group requires --nographics");
    let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).expect("--verify-canvas-group requires an output directory");
    let work = std::thread::Builder::new().name("canvas-group-verification".into()).stack_size(8 * 1024 * 1024);
    let job = work.spawn({ let output = output.to_owned(); move || verify(Path::new(&output)).unwrap_or_else(|err| panic!("CanvasGroup Editor: {err}")) })
        .expect("spawn CanvasGroup verification");
    if let Err(panic) = job.join() { std::panic::resume_unwind(panic); }
    true
}

fn verify(output: &Path) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let project = output.join("project");
    copy_fixture(Path::new(PACK), &project.join(PACK))?;
    for name in LEGACY {
        let pack = Path::new("assets").join(name);
        copy_fixture(&pack, &project.join(&pack))?;
    }
    let repros = project.join(PACK).join("repros");
    let groups = truth::read_groups(&repros)?;
    let controls = truth::read_controls(&repros)?;
    let mut editor = Verification::new(&project)?;
    let texture_limit = editor.gpu.device.limits().max_texture_dimension_2d;
    editor.app.world.insert_resource(GameViewportMetrics { texture_limit, dpi_scale: 1.0 });
    editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    editor.state.game_aspect = GameAspect::Free;

    authoring::verify(&mut editor, &output)?;
    for (label, size) in [("720p", WIDE), ("540p", [960, 540])] {
        open(&mut editor, MAIN)?;
        let before = me_scene::capture_scene_document(&mut editor.app.world, "Canvas Group");
        let mut replay = playback::Replay::play(&mut editor, size);
        let mut steps = load_event_script(&repros.join(format!("events-{label}.ron")))?.into_iter();
        let mut evidence = Vec::new();
        let mut initial = None;
        for row in &groups {
            if row.step != 0 { replay.frame(&mut editor, steps.next().expect("missing G frame"))?; }
            evidence.push(row.verify(&mut editor, &mut replay));
            if row.step == 0 {
                let image = capture(&mut editor, size)?;
                truth::pixels(&image);
                image.save(output.join(format!("editor-{label}-G0.png")))?;
                initial = Some(image);
            }
        }
        assert!(steps.next().is_none(), "extra G replay frame");
        let image = capture(&mut editor, size)?;
        truth::pixels(&image);
        image.save(output.join(format!("editor-{label}-G23.png")))?;
        editor.state.exit_play_mode(&mut editor.app);
        assert_eq!(me_scene::capture_scene_document(&mut editor.app.world, "Canvas Group"), before, "CG-11 Stop snapshot");
        assert!(!editor.state.scene_dirty, "CG-11 Stop dirtied authorship");
        assert!(initial.as_ref().is_some_and(|image| capture(&mut editor, size).is_ok_and(|restored| restored == *image)), "CG-11 Stop pixels");
        fs::write(output.join(format!("editor-{label}-group.json")), serde_json::to_vec_pretty(&evidence)?)?;
        println!("CanvasGroup Editor {label} CG-08 CG-09 CG-10 CG-11 PASS: G0–G23, 28 events, pixels and Stop restoration");

        open(&mut editor, CONTROLS)?;
        let mut replay = playback::Replay::play(&mut editor, size);
        let steps = load_event_script(&repros.join(format!("controls-{label}.ron")))?;
        assert_eq!(steps.len(), 31, "controls replay frame count");
        let mut evidence = Vec::new();
        evidence.push(controls[&0].verify(&mut editor, &mut replay, 0));
        capture(&mut editor, size)?.save(output.join(format!("editor-{label}-C0.png")))?;
        for (index, events) in steps.into_iter().enumerate() {
            let step = index + 1;
            replay.frame(&mut editor, events)?;
            let observed = truth::observe_controls(&mut editor, &mut replay, step);
            if let Some(row) = controls.get(&step) { row.check(&observed, step); }
            else { assert_eq!(observed["invalid"], 0, "C{step} unexpected cancellation"); }
            if [13, 14, 17, 20, 24, 30, 31].contains(&step) {
                capture(&mut editor, size)?.save(output.join(format!("editor-{label}-C{step}.png")))?;
            }
            evidence.push(observed);
        }
        fs::write(output.join(format!("editor-{label}-controls.json")), serde_json::to_vec_pretty(&evidence)?)?;
        editor.state.exit_play_mode(&mut editor.app);
        println!("CanvasGroup Editor {label} controls PASS: slider capture, dropdown modality, gamepad and callbacks");
    }
    legacy(&mut editor, &output)?;
    println!("CanvasGroup Editor CG-12 PASS: three historical scenes round-tripped with unchanged first-frame pixels and input");
    Ok(())
}

fn open(editor: &mut Verification, scene: &str) -> VerifyResult {
    editor.state.open_scene_document(Path::new(scene), &mut editor.app)?;
    editor.state.console_logs.clear();
    editor.app.tick_edit_only();
    Ok(())
}

fn slot([width, height]: [u32; 2]) -> UiRect { UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 } }

fn capture(editor: &mut Verification, size: [u32; 2]) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
    editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot(size))
}

fn runtime(editor: &Verification) -> &CanvasRuntime { editor.app.world.resource::<CanvasRuntime>() }

fn legacy(editor: &mut Verification, output: &Path) -> VerifyResult {
    use me_scene::{capture_scene_document, load_scene_bin, load_scene_ron, save_scene_bin, save_scene_ron};
    let mut evidence = Vec::new();
    for name in LEGACY {
        let scene = format!("assets/{name}/scenes/Main.mscene.ron");
        open(editor, &scene)?;
        let before = capture_scene_document(&mut editor.app.world, name);
        assert!(before.entities.iter().all(|record| record.ui_canvas_group.is_none()), "CG-12 {name} acquired CanvasGroup");
        let ron_path = editor.state.project_root.join(format!("assets/{name}/scenes/RoundTrip.mscene.ron"));
        let bin_path = output.join(format!("{name}-round-trip.mscene"));
        save_scene_ron(&ron_path, &before)?;
        save_scene_bin(&bin_path, &before)?;
        assert_eq!(load_scene_ron(&ron_path)?, before, "CG-12 {name} RON");
        assert_eq!(load_scene_bin(&bin_path)?, before, "CG-12 {name} BIN");
        let check = |editor: &mut Verification| -> Result<_, Box<dyn std::error::Error>> {
            let mut replay = playback::Replay::play(editor, WIDE);
            let first = capture(editor, WIDE)?;
            let script = match name {
                "canvas-focus-navigation" => Some("repros/main-focus-events.ron"),
                "canvas-mask-scroll-input" => Some("repros/controls_flow.ron"),
                _ => None,
            };
            if let Some(script) = script {
                let steps = load_event_script(&editor.state.project_root.join(format!("assets/{name}/{script}")))?;
                let count = if name == "canvas-focus-navigation" { 12 } else { 10 };
                for events in steps.into_iter().take(count) { replay.frame(editor, events)?; }
            } else {
                let target = editor.entity("BottomCenter_SwapBtn");
                let bounds = runtime(editor).frame().node(target).expect("legacy button").target_rect;
                let point = Some([bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.5]);
                replay.frame(editor, vec![me_ui_bridge::canvas_replay::CanvasEvent::left(point, true), me_ui_bridge::canvas_replay::CanvasEvent::left(point, false)])?;
                assert_eq!(runtime(editor).click_count(target), 1, "legacy canvas click");
            }
            let last = capture(editor, WIDE)?;
            let observed = (replay.take_logs(editor), playback::focus(editor), last);
            assert!(!observed.0.is_empty() && first != observed.2, "CG-12 {name} replay had no observable effect");
            editor.state.exit_play_mode(&mut editor.app);
            Ok((first, observed))
        };
        let (initial, original) = check(editor)?;
        open(editor, &format!("assets/{name}/scenes/RoundTrip.mscene.ron"))?;
        let (reloaded, observed) = check(editor)?;
        assert!(initial == reloaded && original == observed, "CG-12 {name} changed on save/reopen");
        initial.save(output.join(format!("editor-legacy-{name}-G0.png")))?;
        evidence.push(serde_json::json!({"sample": name, "entities": before.entities.len(), "events": original.0.len(), "first_and_last_pixels_equal": true, "ron_and_bin_equal": true}));
    }
    fs::write(output.join("editor-legacy.json"), serde_json::to_vec_pretty(&evidence)?)?;
    Ok(())
}
