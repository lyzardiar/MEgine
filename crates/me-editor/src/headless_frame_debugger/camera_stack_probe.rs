//! Replay a scene through the Editor Game routing and offscreen presentation.

mod mixed_mask;
mod aspect_ratio;
mod frame_events;
mod rect_mask_softness;
mod text_links;
mod text_overflow;
mod image_gradient;

use super::{Editor, Result, require, write_ron};
use crate::{game_input::{GameViewportMetrics, GameWheelTrace, game_viewport_metrics}, keyboard::EditorKeyInput};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_platform::KeyCode;
use me_render::frame_debugger::PreviewOptions;
use me_ui::{DockNode, DockTab, UiRect, UiStyle, UiTree, WidgetKind};
use me_ui_bridge::{CanvasRuntime, CanvasWheelDelta, canvas_replay::{CanvasEvent, KeyPhase}, canvas_stack_probe::{CameraStackProbe, snapshot}};
use serde_json::{Value, json};
use std::{fs, path::Path};
use winit::{dpi::PhysicalPosition, event::MouseScrollDelta, keyboard::KeyCode as NativeKey};

pub(super) fn run_if_requested(args: &[String]) -> Option<Result> {
    if let Some(result) = image_gradient::run_if_requested(args) { return Some(result); }
    if let Some(result) = frame_events::run_if_requested(args) { return Some(result); }
    if let Some(result) = rect_mask_softness::run_if_requested(args) { return Some(result); }
    if let Some(result) = aspect_ratio::run_if_requested(args) { return Some(result); }
    if let Some(result) = text_links::run_if_requested(args) { return Some(result); }
    if let Some(result) = text_overflow::run_if_requested(args) { return Some(result); }
    let index = args.iter().position(|arg| arg == "--canvas-stack-probe")?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), "--canvas-stack-probe requires --nographics")?;
        let Some([project, scene, width, height, script, output]) = args.get(index + 1..index + 7) else {
            return Err("expected --canvas-stack-probe <project> <scene> <width> <height> <script> <output directory>".into());
        };
        let replay_step = args.iter().position(|arg| arg == "--replay-step").map(|index| -> Result<usize> {
            Ok(args.get(index + 1).ok_or("expected --replay-step <index>")?.parse()?)
        }).transpose()?;
        let mixed_mask = args.iter().any(|arg| arg == "--verify-mixed-canvas-mask");
        let debug = args.iter().any(|arg| arg == "--frame-debug-capture") || replay_step.is_some() || mixed_mask;
        me_base::init_telemetry(false);
        let gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: args.iter().any(|arg| arg == "--no-gpu-timestamps"),
            ..Default::default() })?;
        let mut editor = Editor::new(gpu, std::path::absolute(project)?);
        editor.load(scene)?;
        run(&mut editor, [width.parse()?, height.parse()?], Path::new(script), Path::new(output), debug, replay_step, mixed_mask)
    })())
}

fn run(editor: &mut Editor, size: [u32; 2], script: &Path, output: &Path, debug: bool, replay_step: Option<usize>, mixed_mask: bool) -> Result {
    let source = fs::read_to_string(script)?;
    let probe: CameraStackProbe = ron::from_str(source.trim_start_matches('\u{feff}'))?;
    let (mut slot, mut tree) = start_game(editor, size)?;
    for (index, frame) in probe.frames.into_iter().enumerate() {
        let events = frame.events(script)?;
        if index != 0 || !frame.before.is_empty() {
            for edit in frame.before { edit.apply(&mut editor.app.world)?; }
            editor.compositor.canvas.sync_mask_assets(&mut editor.app, &mut editor.state, &mut editor.compositor.scene_renderer);
            editor.state.sync_game_slot(&mut editor.app, slot);
        }
        let input = replay_inputs(editor, &mut slot, &mut tree, events)?;
        for entry in editor.state.console_logs.drain(..) {
            if let Some(reason) = entry.message.strip_prefix("Canvas pointer canceled in Game: Some(").and_then(|reason| reason.strip_suffix(')')) {
                println!("Canvas cancel: reason={}", if reason == "ViewUnavailable" { "ZeroViewport" } else { reason });
            }
        }
        let size = editor.app.world.resource::<CanvasRuntime>().frame().view().map_or([0; 2], |view| view.viewport.target_size);
        let mut observed = snapshot(&mut editor.app.world, size, index + 1);
        if !input.wheels.is_empty() { observed["wheel"] = json!(input.wheels); }
        if !input.pointers.is_empty() { observed["pointer"] = json!(input.pointers); }
        if !input.clicks.is_empty() { observed["clicks"] = json!(input.clicks); }
        println!("Canvas stack: {observed}");
        if !size.contains(&0) { editor.app.tick_fixed_once(); }
    }
    if slot.width == 0.0 || slot.height == 0.0 { return Ok(()); }
    fs::create_dir_all(output)?;
    let game = editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot)?;
    game.save(output.join("game.png"))?;
    if debug {
        let mut capture = editor.compositor.freeze_game_capture(&mut editor.app, &mut editor.state, slot)?;
        let last = capture.report().events.len().checked_sub(1).ok_or("frame debugger reported no events")?;
        let step = replay_step.unwrap_or(last);
        require(step <= last, format!("--replay-step {step} is out of range (valid steps 0..={last})"))?;
        let view = capture.replay(&editor.gpu, &mut editor.compositor.scene_renderer, None, step, PreviewOptions::default())?;
        let rgba = capture.preview().read_rgba8(&editor.gpu)?;
        image::save_buffer(output.join("preview.png"), &rgba, view.texture().width(), view.texture().height(), image::ColorType::Rgba8)?;
        write_ron(&output.join("report.ron"), capture.report())?;
        if mixed_mask { mixed_mask::verify(editor, slot, &mut tree, &mut capture, &game, output)?; }
    }
    Ok(())
}

pub(super) fn start_game(editor: &mut Editor, size: [u32; 2]) -> Result<(UiRect, UiTree)> {
    editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    editor.state.enter_play_mode(&mut editor.app);
    require(editor.state.is_playing, "Editor Game replay could not enter Play")?;
    editor.state.dock.main = DockNode::Tabs { tabs: vec![DockTab::new("game_view", "Game", true)], active: 0 };
    editor.state.dock.maximized = None;
    editor.state.game_window_focus(&mut editor.app, true);
    editor.compositor.canvas.sync_mask_assets(&mut editor.app, &mut editor.state, &mut editor.compositor.scene_renderer);
    Ok(game_slot(editor, size))
}

pub(crate) fn capture_trail_legacy(
    gpu: std::sync::Arc<GpuDevice>, project: std::path::PathBuf, archive: &me_scene_importer::trail_legacy_evidence::Archive,
    scene: &me_scene::SceneAsset, output: &Path,
) -> std::result::Result<std::collections::HashMap<u64, u64>, String> {
    (|| -> Result<_> {
        let mut editor = Editor::new(gpu, project);
        editor.load(archive.relative_scene)?;
        me_scene_importer::trail_legacy_evidence::instantiated_ids(&mut editor.app.world, scene)?;
        let (slot, _) = start_game(&mut editor, me_scene::trail_evidence::SIZE)?;
        let result = (|| -> Result<_> {
            let game = editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot)?;
            let capture = editor.compositor.freeze_game_capture(&mut editor.app, &mut editor.state, slot)?;
            let ids = me_scene_importer::trail_legacy_evidence::instantiated_ids(&mut editor.app.world, scene)?;
            game.save(output.join("game.png"))?;
            write_ron(&output.join("report.ron"), capture.report())?;
            Ok(ids)
        })();
        editor.state.exit_play_mode(&mut editor.app);
        result
    })().map_err(|err| err.to_string())
}

struct GameInputReport {
    wheels: Vec<Value>,
    pointers: Vec<Value>,
    clicks: Vec<Value>,
}

fn replay_inputs(editor: &mut Editor, slot: &mut UiRect, tree: &mut UiTree, events: Vec<CanvasEvent>) -> Result<GameInputReport> {
    let mut dt = 0.0;
    let mut pointers = Vec::new();
    let mut clicks = Vec::new();
    editor.app.world.init_resource::<GameWheelTrace>();
    for event in events {
        match event {
            CanvasEvent::Resize(w, h) => { (*slot, *tree) = game_slot(editor, [w, h]); }
            CanvasEvent::Dpi(dpi_scale) => {
                let metrics = game_viewport_metrics(&editor.app.world);
                editor.app.world.insert_resource(GameViewportMetrics { dpi_scale, ..metrics });
                editor.state.sync_game_slot(&mut editor.app, *slot);
            }
            CanvasEvent::Pointer(action, Some(position)) => {
                editor.state.game_pointer(tree, position, action);
                let start = pointers.len();
                editor.state.flush_game_pointer_observed(&mut editor.app, |world, result| {
                    let identify = |entity| json!({"id": me_scene::scene_record_id(world, entity), "name": world.get::<me_scene::SceneName>(entity).map(|name| &name.0)});
                    let click = result.click.map(|click| json!({"button": identify(click.button), "count": click.count}));
                    pointers.push(json!({"position_px": result.sample.position, "action": format!("{:?}", result.sample.action), "routed": true,
                        "hit": result.hit.map(|hit| identify(hit.entity)), "canvas_consumed": result.consumed, "click": click}));
                    if let Some(click) = click { clicks.push(click); }
                });
                if pointers.len() == start {
                    pointers.push(json!({"position_px": position, "action": format!("{action:?}"), "routed": false, "hit": null, "canvas_consumed": false, "click": null}));
                }
            }
            CanvasEvent::Wheel { position, delta, shift } => {
                let delta = match delta {
                    CanvasWheelDelta::Lines([x, y]) => MouseScrollDelta::LineDelta(x, y),
                    CanvasWheelDelta::PhysicalPixels([x, y]) => MouseScrollDelta::PixelDelta(PhysicalPosition::new(f64::from(x), f64::from(y))),
                };
                editor.state.game_wheel(tree, position, delta, shift, &mut editor.app);
            }
            CanvasEvent::Key { key, phase, modifiers } => {
                let code = Some(native_key(key)?);
                let mut edge = |pressed, repeat| editor.controls.route_captured_game_key(EditorKeyInput { code, pressed, repeat, text: None },
                    modifiers, &mut editor.state, &mut editor.app);
                match phase {
                    KeyPhase::Tap => { edge(true, false); edge(false, false); }
                    KeyPhase::Down => { edge(true, false); }
                    KeyPhase::Repeat => { edge(true, true); }
                    KeyPhase::Up => { edge(false, false); }
                }
            }
            CanvasEvent::StepMs(ms) => dt += ms as f32 * 0.001,
            CanvasEvent::FocusLost => editor.state.game_window_focus(&mut editor.app, false),
            _ => return Err("unsupported Editor Game replay event".into()),
        }
    }
    editor.state.flush_game_input_frame(&mut editor.app, dt, &[], None);
    let wheels = std::mem::take(&mut editor.app.world.resource_mut::<GameWheelTrace>().0);
    Ok(GameInputReport { wheels, pointers, clicks })
}

pub(super) fn game_slot(editor: &mut Editor, [width, height]: [u32; 2]) -> (UiRect, UiTree) {
    let slot = UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 };
    let mut tree = UiTree::new();
    let root = tree.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: "Game".into() },
        UiStyle { width: Some(slot.width), height: Some(slot.height), corner_radius: 0.0, ..Default::default() });
    tree.set_root(root);
    tree.compute_layout(slot.width, slot.height);
    editor.state.sync_game_slot(&mut editor.app, slot);
    (slot, tree)
}

fn native_key(key: KeyCode) -> Result<NativeKey> {
    Ok(match key {
        KeyCode::Backspace => NativeKey::Backspace,
        KeyCode::Tab => NativeKey::Tab,
        KeyCode::Enter => NativeKey::Enter,
        KeyCode::Space => NativeKey::Space,
        KeyCode::Escape => NativeKey::Escape,
        _ => return Err(format!("unsupported Editor camera stack probe key {key:?}").into()),
    })
}
