//! Shared replay through the production Game pointer, navigation and IME host.

use super::{Verification, VerifyResult, runtime, slot};
use crate::{keyboard::EditorKeyInput, state::FocusPanel};
use me_platform::{GamepadId, GamepadState, KeyCode, Modifiers};
use me_scene::{SceneName, UiInputField};
use me_ui::{UiStyle, UiTree, WidgetKind};
use me_ui_bridge::{CanvasWheelDelta, canvas_replay::{CanvasEvent, ImeEvent, KeyPhase}};
use winit::{event::{Ime, MouseScrollDelta}, keyboard::KeyCode as NativeKey};

pub(super) struct Replay {
    size: [u32; 2],
    tree: UiTree,
    pad: GamepadState,
    modifiers: Modifiers,
    last_focus: Option<(Option<String>, String)>,
    value_changes: u32,
    logs: Vec<String>,
    pub(super) callbacks: [u32; 4],
}

impl Replay {
    pub(super) fn play(editor: &mut Verification, size: [u32; 2]) -> Self {
        editor.state.enter_play_mode(&mut editor.app);
        editor.state.game_window_focus(&mut editor.app, true);
        editor.state.focus_panel = FocusPanel::Game;
        editor.state.game_input.captured = true;
        let mut replay = Self { size, tree: game_tree(size), pad: GamepadState::default(), modifiers: Modifiers::default(),
            last_focus: None, value_changes: 0, logs: Vec::new(), callbacks: [0; 4] };
        editor.state.sync_game_slot(&mut editor.app, slot(size));
        replay.observe(editor);
        replay
    }

    pub(super) fn frame(&mut self, editor: &mut Verification, events: Vec<CanvasEvent>) -> VerifyResult {
        self.pad.begin_frame();
        let mut dt = 0.0;
        for event in events {
            match event {
                CanvasEvent::Resize(w, h) => {
                    self.size = [w, h];
                    self.tree = game_tree(self.size);
                    editor.state.sync_game_slot(&mut editor.app, slot(self.size));
                }
                CanvasEvent::Pointer(action, Some(position)) => { editor.state.game_pointer(&self.tree, position, action); }
                CanvasEvent::Wheel { position, delta: CanvasWheelDelta::Lines([x, y]), shift } => {
                    editor.state.flush_game_pointer(&mut editor.app);
                    assert!(editor.state.game_wheel(&self.tree, position, MouseScrollDelta::LineDelta(x, y), shift, &mut editor.app));
                }
                CanvasEvent::Modifiers(modifiers) => self.modifiers = modifiers,
                CanvasEvent::Key { key, phase, modifiers } => {
                    let code = Some(native_key(key)?);
                    let modifiers = if modifiers.shift { modifiers } else { self.modifiers };
                    let mut edge = |pressed, repeat| {
                        let input = EditorKeyInput { code, pressed, repeat, text: None };
                        editor.controls.route_captured_game_key(input, modifiers, &mut editor.state, &mut editor.app);
                    };
                    match phase {
                        KeyPhase::Tap => { edge(true, false); edge(false, false); }
                        KeyPhase::Down => edge(true, false),
                        KeyPhase::Repeat => edge(true, true),
                        KeyPhase::Up => edge(false, false),
                    }
                }
                CanvasEvent::Text(text) => {
                    editor.state.flush_game_pointer(&mut editor.app);
                    editor.state.sync_replay_ime(&mut editor.app);
                    let input = EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(&text) };
                    editor.controls.route_captured_game_key(input, self.modifiers, &mut editor.state, &mut editor.app);
                }
                CanvasEvent::Ime(event) => {
                    editor.state.flush_game_pointer(&mut editor.app);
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
                _ => return Err("unsupported Editor CanvasGroup replay event".into()),
            }
        }
        editor.state.flush_game_input_frame(&mut editor.app, dt, &[(GamepadId(0), self.pad)], None);
        self.observe(editor);
        editor.app.tick_fixed_once();
        editor.state.sync_game_slot(&mut editor.app, slot(self.size));
        editor.state.sync_replay_ime(&mut editor.app);
        self.observe(editor);
        Ok(())
    }

    fn observe(&mut self, editor: &mut Verification) {
        let (focus, mode) = focus(editor);
        for entry in editor.state.console_logs.drain(..) {
            let line = entry.message;
            for (index, name) in ["Slider_Interact", "Slider_Raycast", "Dropdown_Interact", "Dropdown_Raycast"].into_iter().enumerate() {
                if (line.starts_with("Canvas slider: ") || line.starts_with("Canvas dropdown: ")) && line.contains(&format!("entity={name:?} ")) {
                    self.callbacks[index] += 1;
                    assert!(line.ends_with(&format!("count={}", self.callbacks[index])), "callback counter for {name}");
                }
            }
            if ordered_log(&line) || line.starts_with("Canvas slider: ") || line.starts_with("Canvas dropdown: ") || line.starts_with("Canvas popup: ") {
                self.logs.push(line);
            } else if let Some(reason) = line.strip_prefix("Canvas pointer canceled in Game: Some(").and_then(|line| line.strip_suffix(')')) {
                self.logs.push(format!("Canvas cancel: reason={reason}"));
            }
        }
        let world = &editor.app.world;
        if let Some((entity, name)) = runtime(editor).frame().nodes.iter().find_map(|node| {
            let name = world.get::<SceneName>(node.entity)?;
            (name.0 == "S5_Name_Input" && world.get::<UiInputField>(node.entity).is_some()).then_some((node.entity, name))
        }) {
            let history = runtime(editor).input_history(world, entity);
            if history.value_changed != self.value_changes {
                self.value_changes = history.value_changed;
                self.logs.push(format!("Canvas value-changed: input={:?} text={:?} count={}", name.0, history.last_value.as_deref().unwrap_or(""), history.value_changed));
            }
        }
        if self.last_focus.as_ref() != Some(&(focus.clone(), mode.clone())) {
            let label = focus.as_ref().map_or("None".into(), |name| format!("{name:?}"));
            self.logs.push(format!("Canvas focus: entity={label} mode={mode}"));
            self.last_focus = Some((focus, mode));
        }
    }

    pub(super) fn take_logs(&mut self, editor: &mut Verification) -> Vec<String> {
        self.observe(editor);
        std::mem::take(&mut self.logs)
    }

    pub(super) fn scale(&self) -> f32 { self.size[0] as f32 / 1280.0 }
}

pub(super) fn ordered_log(line: &str) -> bool {
    ["Canvas focus: ", "Canvas click: ", "Canvas value-changed: ", "Canvas cancel: "].iter().any(|prefix| line.starts_with(prefix))
}

pub(super) fn focus(editor: &Verification) -> (Option<String>, String) {
    let runtime = runtime(editor);
    let entity = runtime.focused_entity().map(|entity| editor.app.world.get::<SceneName>(entity).expect("focused fixture entity name").0.clone());
    (entity, format!("{:?}", runtime.focus_state()))
}

fn game_tree([width, height]: [u32; 2]) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: "Game".into() },
        UiStyle { width: Some(width as f32), height: Some(height as f32), corner_radius: 0.0, ..Default::default() });
    tree.set_root(root);
    tree.compute_layout(width as f32, height as f32);
    tree
}

fn native_key(key: KeyCode) -> Result<NativeKey, Box<dyn std::error::Error>> {
    Ok(match key {
        KeyCode::Tab => NativeKey::Tab,
        KeyCode::Enter => NativeKey::Enter,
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
        _ => return Err(format!("unsupported CanvasGroup key {key:?}").into()),
    })
}
