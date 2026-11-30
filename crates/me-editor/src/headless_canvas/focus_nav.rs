use super::{Verification, VerifyResult, copy_fixture};
use crate::game_input::{GameInputState, GameViewportMetrics};
use crate::keyboard::EditorKeyInput;
use crate::state::FocusPanel;
use me_base::Vec2;
use me_platform::{GamepadId, GamepadState, KeyCode, Modifiers};
use me_scene::{TransactionLog, capture_scene_document, load_scene_bin, load_scene_ron, save_scene_bin, save_scene_ron};
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind};
use me_ui_bridge::canvas_replay::{CanvasEvent, ImeEvent, KeyPhase, load_event_script};
use me_ui_bridge::canvas_replay_trace::CanvasTrace;
use me_ui_bridge::{CanvasRuntime, CanvasWheelDelta, PointerAction};
use std::{fs, path::Path};
use winit::event::{Ime, MouseScrollDelta};
use winit::keyboard::KeyCode as NativeKey;

const PACK: &str = "assets/canvas-focus-navigation";
const WIDE: [u32; 2] = [1280, 720];

pub(super) fn verify(output: &Path) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let project = output.join("project");
    copy_fixture(Path::new(PACK), &project.join(PACK))?;
    let mut editor = Verification::new(&project)?;
    let texture_limit = editor.gpu.device.limits().max_texture_dimension_2d;
    editor.app.world.insert_resource(GameViewportMetrics { texture_limit, dpi_scale: 1.0 });
    editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;

    for (scene, events) in [("LegacyWake", "legacy-wake"), ("Main", "main-focus")] {
        let path = format!("{PACK}/scenes/{scene}.mscene.ron");
        let script = load_event_script(&project.join(format!("{PACK}/repros/{events}-events.ron")))?;
        editor.state.open_scene_document(Path::new(&path), &mut editor.app)?;
        let before = capture_scene_document(&mut editor.app.world, scene);
        let saved = project.join(format!("{PACK}/scenes/{scene}-roundtrip.mscene.ron"));
        let asset = project.join(&path);
        let meta = me_asset::AssetMeta::sidecar_path(&asset);
        let meta_bytes = fs::read(&meta)?;
        save_scene_ron(&saved, &before)?;
        let bin = output.join(format!("{scene}-roundtrip.mscene.bin"));
        save_scene_bin(&bin, &before)?;
        assert_eq!(load_scene_bin(&bin)?, before);
        assert_eq!(load_scene_ron(&saved)?, before);
        editor.state.open_scene_document(saved.strip_prefix(&project)?, &mut editor.app)?;
        assert_eq!(capture_scene_document(&mut editor.app.world, scene), before);
        editor.state.open_scene_document(Path::new(&path), &mut editor.app)?;
        assert_eq!(fs::read(meta)?, meta_bytes);
        assert_eq!(capture_scene_document(&mut editor.app.world, scene), before);
        let undo = editor.app.world.resource::<TransactionLog>().undo_labels();
        let dirty = editor.state.scene_dirty;
        editor.state.enter_play_mode(&mut editor.app);
        editor.state.game_window_focus(&mut editor.app, true);
        // Start with Game capture so the initial layout is observable without an extra Canvas click.
        editor.state.focus_panel = FocusPanel::Game;
        editor.state.game_input.captured = true;
        let mut replay = Replay { size: WIDE, tree: game_tree(WIDE), pad: GamepadState::default(), modifiers: Modifiers::default() };
        editor.state.sync_game_slot(&mut editor.app, replay.slot());
        let mut trace = CanvasTrace::default();
        println!("Canvas fixture: {scene}");
        step(&editor, &mut trace, replay.size, 0);
        capture(&mut editor, replay.slot(), &output, scene, "first")?;
        for (index, frame) in script.into_iter().enumerate() {
            replay.frame(&mut editor, frame)?;
            step(&editor, &mut trace, replay.size, index + 1);
        }
        capture(&mut editor, replay.slot(), &output, scene, "last")?;
        if scene == "Main" {
            replay.frame(&mut editor, vec![CanvasEvent::Key { key: KeyCode::Escape, phase: KeyPhase::Tap, modifiers: Modifiers::default() }])?;
            assert!(!editor.state.game_input.captured);
            assert_eq!(editor.app.world.resource::<CanvasRuntime>().focused_entity(), None);
        }
        editor.state.exit_play_mode(&mut editor.app);
        assert_eq!(capture_scene_document(&mut editor.app.world, scene), before);
        assert_eq!(editor.app.world.resource::<TransactionLog>().undo_labels(), undo);
        assert_eq!(editor.state.scene_dirty, dirty);
        assert_eq!(editor.app.world.resource::<CanvasRuntime>().focused_entity(), None);
        println!("Canvas Editor save/reopen and Play/Stop: {scene} PASS");
    }
    Ok(())
}

fn capture(editor: &mut Verification, slot: UiRect, output: &Path, scene: &str, label: &str) -> VerifyResult {
    editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot)?.save(output.join(format!("{scene}-{label}.png")))?;
    Ok(())
}

fn step(editor: &Verification, trace: &mut CanvasTrace, size: [u32; 2], index: usize) {
    let missing: Vec<_> = editor.state.console_logs.iter().filter(|log| log.message.starts_with("Canvas nav-missing:")).collect();
    for log in missing.iter().skip(trace.missing_count() as usize) { println!("{}", log.message); }
    trace.observe_editor_history(&editor.app.world, missing.len() as u32);
    trace.step(&editor.app.world, size, index);
    println!("Canvas capture: step={index} captured={}", editor.state.game_input.captured);
}

fn game_tree([w, h]: [u32; 2]) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: "Game".into() },
        UiStyle { width: Some(w as f32), height: Some(h as f32), corner_radius: 0.0, ..Default::default() });
    tree.set_root(root);
    tree.compute_layout(w as f32, h as f32);
    tree
}

struct Replay {
    size: [u32; 2],
    tree: UiTree,
    pad: GamepadState,
    modifiers: Modifiers,
}

impl Replay {
    fn slot(&self) -> UiRect { UiRect { x: 0.0, y: 0.0, width: self.size[0] as f32, height: self.size[1] as f32 } }

    fn frame(&mut self, editor: &mut Verification, events: Vec<CanvasEvent>) -> VerifyResult {
        self.pad.begin_frame();
        let mut dt = 0.0;
        for event in events {
            match event {
                CanvasEvent::Resize(w, h) => {
                    self.size = [w, h];
                    self.tree = game_tree(self.size);
                    editor.state.sync_game_slot(&mut editor.app, self.slot());
                }
                CanvasEvent::Pointer(action, Some(position)) => { editor.state.game_pointer(&self.tree, position, action); }
                CanvasEvent::Pointer(PointerAction::Move, None) => { editor.state.game_pointer_left(&mut editor.app); }
                CanvasEvent::Wheel { position, delta, shift } => {
                    let delta = match delta {
                        CanvasWheelDelta::Lines([x, y]) => MouseScrollDelta::LineDelta(x, y),
                        CanvasWheelDelta::PhysicalPixels([x, y]) => MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(x as f64, y as f64)),
                    };
                    assert!(editor.state.game_wheel(&self.tree, position, delta, shift, &mut editor.app));
                    assert_eq!(editor.state.game_input.platform.scroll_delta, Vec2::ZERO);
                }
                CanvasEvent::Key { key, phase, modifiers } => {
                    let key = Some(native_key(key)?);
                    let modifiers = if modifiers.shift { modifiers } else { self.modifiers };
                    let mut edge = |pressed, repeat| {
                        let input = EditorKeyInput { code: key, pressed, repeat, text: None };
                        editor.controls.route_captured_game_key(input, modifiers, &mut editor.state, &mut editor.app);
                    };
                    match phase {
                        KeyPhase::Tap => { edge(true, false); edge(false, false); }
                        KeyPhase::Down => edge(true, false),
                        KeyPhase::Repeat => edge(true, true),
                        KeyPhase::Up => edge(false, false),
                    }
                }
                CanvasEvent::Modifiers(modifiers) => self.modifiers = modifiers,
                CanvasEvent::Text(text) => {
                    let input = EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(&text) };
                    editor.controls.route_captured_game_key(input, self.modifiers, &mut editor.state, &mut editor.app);
                }
                CanvasEvent::Ime(event) => {
                    editor.state.sync_replay_ime(&mut editor.app);
                    let event = match event {
                        ImeEvent::Preedit(text, cursor) => Ime::Preedit(text, cursor),
                        ImeEvent::Commit(text) => Ime::Commit(text),
                        ImeEvent::Disabled => Ime::Disabled,
                    };
                    editor.state.route_native_ime(&mut editor.app, event);
                }
                CanvasEvent::GamepadButton(button, down) => {
                    let mut pressed = self.pad.pressed;
                    if down { pressed.insert(button); } else { pressed.remove(button); }
                    self.pad.update(pressed, self.pad.left_stick);
                }
                CanvasEvent::GamepadStick(axes) => self.pad.update(self.pad.pressed, axes.into()),
                CanvasEvent::StepMs(ms) => dt += ms as f32 * 0.001,
                CanvasEvent::FocusLost => editor.state.game_window_focus(&mut editor.app, false),
                _ => return Err("event is not supported by the Editor focus fixture".into()),
            }
        }
        let pads = [(GamepadId(0), self.pad)];
        editor.state.flush_game_input_frame(&mut editor.app, dt, &pads, None);
        let input = &editor.app.world.resource::<GameInputState>().0;
        assert!(!input.is_key_just_pressed(KeyCode::Space) && !input.is_key_just_pressed(KeyCode::Enter));
        let fixed_dt = editor.app.world.resource::<me_app::Time>().fixed_dt;
        editor.app.tick(fixed_dt);
        editor.state.sync_game_slot(&mut editor.app, self.slot());
        Ok(())
    }
}

fn native_key(key: KeyCode) -> Result<NativeKey, Box<dyn std::error::Error>> {
    Ok(match key {
        KeyCode::Tab => NativeKey::Tab,
        KeyCode::Enter => NativeKey::Enter,
        KeyCode::NumpadEnter => NativeKey::NumpadEnter,
        KeyCode::Space => NativeKey::Space,
        KeyCode::Escape => NativeKey::Escape,
        KeyCode::ArrowUp => NativeKey::ArrowUp,
        KeyCode::ArrowDown => NativeKey::ArrowDown,
        KeyCode::ArrowLeft => NativeKey::ArrowLeft,
        KeyCode::ArrowRight => NativeKey::ArrowRight,
        KeyCode::Backspace => NativeKey::Backspace,
        KeyCode::Delete => NativeKey::Delete,
        KeyCode::Home => NativeKey::Home,
        KeyCode::End => NativeKey::End,
        _ => return Err(format!("unsupported Canvas fixture key {key:?}").into()),
    })
}
