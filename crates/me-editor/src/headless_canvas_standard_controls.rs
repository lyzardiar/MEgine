//! Offscreen acceptance for the fixed Slider, Toggle and Dropdown fixture.

#[path = "headless_canvas_standard_controls/authoring.rs"]
mod authoring;
#[path = "headless_canvas_standard_controls/game.rs"]
mod game;

use super::{Verification, VerifyResult, copy_fixture};
use crate::game_input::GameViewportMetrics;
use me_scene::{CanvasBindingSlot, SceneAsset, SceneName, TransactionLog, UiDropdown, UiSlider, UiText, UiToggle, capture_scene_document};
use me_ui_bridge::{CanvasPrimitive, CanvasRuntime};
use me_ui_bridge::canvas_replay::load_event_script;
use me_ui_bridge::canvas_replay_trace::CanvasTrace;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{fs, path::Path};

pub(super) fn sprite_swap_with_worker(paths: &[String], size: [u32; 2]) -> Result<(), String> {
    std::thread::scope(|scope| {
        std::thread::Builder::new().name("canvas-sprite-swap".into()).stack_size(8 * 1024 * 1024)
            .spawn_scoped(scope, || sprite_swap(paths, size).map_err(|error| error.to_string())).map_err(|error| error.to_string())?
            .join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

fn sprite_swap(paths: &[String], size: [u32; 2]) -> VerifyResult {
    let [project, scene, script, output] = paths else { return Err("expected four paths".into()); };
    let output = Path::new(output);
    fs::create_dir_all(output)?;
    me_asset::bake_sprite_atlases(Path::new(project), false)?;
    let mut editor = Verification::with_dimensions(Path::new(project), size)?;
    let texture_limit = editor.gpu.device.limits().max_texture_dimension_2d;
    editor.app.world.insert_resource(GameViewportMetrics { texture_limit, dpi_scale: 1.0 });
    editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    editor.state.open_scene_document(Path::new(scene), &mut editor.app)?;
    editor.state.console_logs.clear();
    let mut game = game::Replay::play(&mut editor, size);
    game.frame(&mut editor, Vec::new())?;
    let record = |step, editor: &mut Verification, game: &game::Replay| -> VerifyResult {
        game.capture(editor)?.save(output.join(format!("step-{step:02}.png")))?;
        let rows = me_ui_bridge::canvas_sprite_swap_probe::observe(&editor.app.world, |reference| {
            editor.compositor.resolved_sprite(reference).map(|sprite| (sprite.texture, editor.compositor.sprite_atlas_binding(reference).cloned()))
        });
        let events = fixture_logs(editor);
        let adapter = editor.gpu.adapter.get_info();
        fs::write(output.join(format!("step-{step:02}.json")), serde_json::to_vec_pretty(&json!({
            "step": step, "adapter": adapter.name, "backend": format!("{:?}", adapter.backend), "controls": rows, "events": events
        }))?)?;
        Ok(())
    };
    record(0, &mut editor, &game)?;
    for (index, events) in load_event_script(Path::new(script))?.into_iter().enumerate() {
        game.frame(&mut editor, events)?;
        record(index + 1, &mut editor, &game)?;
    }
    Ok(())
}

const PACK: &str = "assets/canvas-standard-controls";
const SCENE: &str = "assets/canvas-standard-controls/scenes/Main.mscene.ron";
const WIDE: [u32; 2] = [1280, 720];
const SMALL: [u32; 2] = [960, 540];
const MASKED: &str = "Masked_Dropdown";
const BOTTOM: &str = "BottomOverflow_Dropdown";
const UNDER: &str = "Under_Popup_Btn";
const SLIDERS: [&str; 4] = ["Volume_Slider", "Degenerate_Slider", "VerticalMix_Slider", "Disabled_Slider"];
const TOGGLES: [&str; 4] = ["Toggle_Low", "Toggle_Med", "Toggle_High", "Mute_Toggle"];
const DROPDOWNS: [&str; 4] = [MASKED, "Empty_Dropdown", "Disabled_Dropdown", BOTTOM];
const ECHOES: [&str; 8] = ["Volume_Echo", "Degenerate_Echo", "Mix_Echo", "Quality_Echo", "Mute_Echo", "Weapon_Echo", "Under_Echo", "Res_Echo"];
const LOG_PREFIXES: [&str; 5] = ["Canvas slider: ", "Canvas toggle: ", "Canvas dropdown: ", "Canvas popup: ", "Canvas click: "];

#[derive(Deserialize)]
struct Truth {
    step: usize,
    frame: usize,
    log_end: usize,
    focus: Option<String>,
    sliders: [f32; 4],
    toggles: [bool; 4],
    dropdowns: [i32; 4],
    echoes: [String; 8],
    captions: [String; 4],
    popup: Option<(usize, String, usize, usize, f64)>,
    counts: [usize; 4],
    cancel: bool,
}

pub(super) fn verify_with_worker(output: &Path) {
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new().name("canvas-standard-controls-verification".into()).stack_size(8 * 1024 * 1024);
        let job = worker.spawn_scoped(scope, || verify(output).unwrap_or_else(|err| panic!("Canvas standard controls: {err}")))
            .expect("spawn Canvas standard controls verification");
        if let Err(panic) = job.join() { std::panic::resume_unwind(panic); }
    });
}

fn verify(output: &Path) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let project = output.join("project");
    copy_fixture(Path::new(PACK), &project.join(PACK))?;
    for pack in ["canvas-2d-mvp", "canvas-render-modes"] {
        let path = Path::new("assets").join(pack);
        copy_fixture(&path, &project.join(&path))?;
    }
    let fixture = project.join(PACK).join("repros");
    let truth: Vec<Truth> = serde_json::from_slice(&fs::read(fixture.join("steps-truth.json"))?)?;
    let events = fs::read_to_string(fixture.join("events-truth.txt"))?;
    let expected: Vec<_> = events.lines().collect();
    assert_eq!(truth.len(), 34);
    assert_eq!(expected.len(), 29);
    let mut editor = Verification::new(&project)?;
    let texture_limit = editor.gpu.device.limits().max_texture_dimension_2d;
    editor.app.world.insert_resource(GameViewportMetrics { texture_limit, dpi_scale: 1.0 });
    editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    editor.state.console_auto_clear.play = false;

    authoring::creation_and_persistence(&mut editor, &project, &output)?;
    println!("Canvas standard Editor group 1: menu templates, RON/BIN, sidecar, diagnostic dedup PASS");
    authoring::transactions_and_bindings(&mut editor)?;
    authoring::narrow(&mut editor, &output)?;
    println!("Canvas standard Editor group 2: atomic edits, Missing/undo, 200 px layout PASS");
    for (size, label) in [(WIDE, "720p"), (SMALL, "540p")] {
        verify_replay(&mut editor, &fixture, &output, &truth, &expected, size, label)?;
    }
    println!("Canvas standard Editor group 3: 2 x 33 steps, popup pixels and callbacks PASS");
    game::exits(&mut editor, &fixture)?;
    println!("Canvas standard Editor group 4: E01–E10 input and invalidation PASS");
    game::stop(&mut editor)?;
    println!("Canvas standard Editor group 5: Pause, capture and clean Stop snapshot PASS");
    game::legacy(&mut editor)?;
    drop(editor);
    super::modes::verify(&output.join("legacy-render-modes"))?;
    println!("Canvas standard Editor group 6: legacy Canvas MVP and three render modes PASS");
    Ok(())
}

fn open(editor: &mut Verification) -> VerifyResult {
    editor.state.open_scene_document(Path::new(SCENE), &mut editor.app)?;
    editor.state.console_logs.clear();
    Ok(())
}

fn runtime(editor: &Verification) -> &CanvasRuntime { editor.app.world.resource::<CanvasRuntime>() }

fn fixture_logs(editor: &Verification) -> Vec<&str> {
    editor.state.console_logs.iter().map(|log| log.message.as_str())
        .filter(|line| LOG_PREFIXES.iter().any(|prefix| line.starts_with(prefix))).collect()
}

fn verify_replay(editor: &mut Verification, fixture: &Path, output: &Path, truth: &[Truth], expected: &[&str], size: [u32; 2], label: &str) -> VerifyResult {
    open(editor)?;
    let before = capture_scene_document(&mut editor.app.world, "");
    let undo = editor.app.world.resource::<TransactionLog>().undo_labels();
    let mut game = game::Replay::play(editor, size);
    let mut trace = CanvasTrace::default();
    let mut frames = load_event_script(&fixture.join(format!("events-{label}.ron")))?.into_iter();
    let mut receipts = Vec::new();
    let mut frame = 0;
    let mut closed = None;
    println!("Canvas standard fixture: {label}");
    for (index, row) in truth.iter().enumerate() {
        assert_eq!(row.step, index, "{label} truth sequence");
        while frame < row.frame {
            game.frame(editor, frames.next().ok_or_else(|| format!("{label} missing input frame {}", frame + 1))?)?;
            frame += 1;
        }
        if index == 0 { game::host_geometry(editor, size); }
        receipts.push(check_step(editor, &mut trace, size, row, expected, label));
        check_non_destructive(editor, &before, label, index);
        if matches!(index, 16 | 17 | 26 | 27) {
            if index == 17 || index == 27 { game::popup_geometry(editor, size, index); }
            let image = game.capture(editor)?;
            image.save(output.join(format!("editor-{label}-step{index}.png")))?;
            if index == 16 || index == 26 { closed = Some(image); }
            else { game::pixels(closed.take().as_ref().unwrap(), &image, size, index); }
        }
    }
    assert!(frames.next().is_none(), "{label} has an extra input frame");
    assert_eq!(truth.last().unwrap().counts, [8, 4, 2, 1]);
    game.capture(editor)?.save(output.join(format!("editor-{label}-final.png")))?;
    fs::write(output.join(format!("editor-{label}-events.txt")), fixture_logs(editor).join("\n") + "\n")?;
    fs::write(output.join(format!("editor-{label}-steps.json")), serde_json::to_vec_pretty(&receipts)?)?;
    editor.state.exit_play_mode(&mut editor.app);
    assert_eq!(capture_scene_document(&mut editor.app.world, ""), before, "{label} Stop snapshot");
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_labels(), undo, "{label} Stop undo history");
    assert!(!editor.state.scene_dirty);
    Ok(())
}

fn check_step(editor: &mut Verification, trace: &mut CanvasTrace, size: [u32; 2], row: &Truth, expected: &[&str], label: &str) -> Value {
    let step = row.step;
    let focus = runtime(editor).focused_entity().and_then(|entity| editor.app.world.get::<SceneName>(entity)).map(|name| name.0.clone());
    assert_eq!(focus, row.focus, "{label} step {step} focus");
    let sliders = SLIDERS.map(|name| { let e = editor.entity(name); editor.app.world.get::<UiSlider>(e).unwrap().value });
    let toggles = TOGGLES.map(|name| { let e = editor.entity(name); editor.app.world.get::<UiToggle>(e).unwrap().is_on });
    let dropdowns = DROPDOWNS.map(|name| { let e = editor.entity(name); editor.app.world.get::<UiDropdown>(e).unwrap().value });
    let echoes = ECHOES.map(|name| { let e = editor.entity(name); editor.app.world.get::<UiText>(e).unwrap().text.clone() });
    let hosts = DROPDOWNS.map(|name| editor.entity(name));
    let world = &editor.app.world;
    let commands = runtime(editor).draw_commands(world, |_, _, _| None);
    let captions = hosts.map(|host| {
        let caption = CanvasBindingSlot::DropdownCaptionText.resolve(world, host).unwrap();
        let image = CanvasBindingSlot::DropdownCaptionImage.resolve(world, host).unwrap();
        assert!(!commands.iter().any(|cmd| cmd.entity == image), "{label} step {step} caption image must be hidden");
        commands.iter().find_map(|cmd| match cmd.primitive {
            CanvasPrimitive::Text { text, .. } if cmd.entity == caption => Some(text.to_owned()),
            _ => None,
        }).unwrap_or_else(|| panic!("{label} step {step} missing drawn caption for {host:?}"))
    });
    assert_eq!(sliders, row.sliders, "{label} step {step} sliders");
    assert!(sliders.iter().all(|x| x.is_finite() && x.to_bits() != (-0.0_f32).to_bits()), "{label} step {step} non-canonical slider");
    assert_eq!(toggles, row.toggles, "{label} step {step} toggles");
    assert_eq!(dropdowns, row.dropdowns, "{label} step {step} dropdowns");
    assert_eq!(echoes, row.echoes, "{label} step {step} echoes");
    assert_eq!(captions, row.captions, "{label} step {step} drawn captions");
    let popup = game::popup(editor);
    assert_eq!(popup, row.popup, "{label} step {step} popup (owner/placement/visible/highlight/scroll)");
    let logs = fixture_logs(editor);
    assert_eq!(logs, expected[..row.log_end], "{label} step {step} ordered callback/popup output");
    let counts = LOG_PREFIXES.map(|prefix| logs.iter().filter(|line| line.starts_with(prefix)).count());
    assert_eq!([counts[0], counts[1], counts[2], counts[4]], row.counts, "{label} step {step} callbacks");
    if row.cancel { assert!(editor.state.game_input.captured, "{label} step {step} Game capture"); }
    trace.observe_editor_history(&editor.app.world, 0);
    trace.step(&editor.app.world, size, step);
    json!({"step": step, "frame": row.frame, "focus": focus, "sliders": sliders, "toggles": toggles,
        "dropdowns": dropdowns, "echoes": echoes, "captions": captions, "popup": popup, "counts": row.counts,
        "log_end": row.log_end, "cancel": row.cancel})
}

fn check_non_destructive(editor: &mut Verification, before: &SceneAsset, label: &str, step: usize) {
    let live = capture_scene_document(&mut editor.app.world, "");
    assert_eq!(before.entities.len(), live.entities.len(), "{label} step {step} transient popup leaked into ECS");
    for (was, now) in before.entities.iter().zip(&live.entities) {
        assert_eq!((now.stable_id, now.active, now.rect_transform), (was.stable_id, was.active, was.rect_transform),
            "{label} step {step} mutated authored geometry / active state on {}", was.name);
        assert_eq!(now.ui_image.as_ref().map(|image| image.color), was.ui_image.as_ref().map(|image| image.color),
            "{label} step {step} mutated authored image color on {}", was.name);
    }
}
