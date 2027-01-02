//! Player input sampling and the game-visible snapshot.

use crate::canvas_events::{ImeEvent, KeyPhase};
use me_base::Vec2;
use me_ecs::{Resource, bevy_ecs};
use me_platform::{GamepadButton, GamepadId, GamepadState, InputState, KeyCode, Modifiers, MouseButton};
use me_ui_bridge::{CanvasNavConsumption, CanvasNavInput};
use std::collections::HashSet;

const SCRIPT_GAMEPAD: GamepadId = GamepadId(u32::MAX);
const PAD_BUTTONS: [GamepadButton; 12] = {
    use GamepadButton::*;
    [South, East, West, North, DPadUp, DPadDown, DPadLeft, DPadRight, LeftShoulder, RightShoulder, Start, Select]
};

/// Input available to the Player's game systems during the next simulation tick.
#[derive(Default, Resource)]
pub(crate) struct GameInputState {
    pub keyboard_pointer: InputState,
    pub gamepads: Vec<(GamepadId, GamepadState)>,
}

#[derive(Default)]
pub(crate) struct CanvasInput {
    raw: InputState,
    pressed: Vec<KeyCode>,
    edge_modifiers: Option<Modifiers>,
    tab_modifiers: Option<Modifiers>,
    ime_preedit: bool,
    typed_before_preedit: Option<usize>,
    composition_sample: Option<(String, Option<(usize, usize)>)>,
    ime_disabled: bool,
    pad: GamepadState,
    owned_buttons: HashSet<MouseButton>,
    masked_buttons: HashSet<MouseButton>,
    last_position: Option<Vec2>,
}

impl CanvasInput {
    pub fn key(&mut self, key: KeyCode, phase: KeyPhase, modifiers: Modifiers) {
        if matches!(phase, KeyPhase::Down | KeyPhase::Tap) && !self.raw.is_key_down(key) {
            if !self.pressed.contains(&key) { self.pressed.push(key); }
            if key == KeyCode::Tab { self.tab_modifiers.get_or_insert(modifiers); }
            if !matches!(key, KeyCode::ShiftLeft | KeyCode::ShiftRight | KeyCode::ControlLeft | KeyCode::ControlRight | KeyCode::AltLeft | KeyCode::AltRight) {
                self.edge_modifiers.get_or_insert(modifiers);
            }
            self.raw.set_key(key, true);
            if phase == KeyPhase::Tap { self.raw.set_key(key, false); }
        } else if phase == KeyPhase::Up {
            self.raw.set_key(key, false);
        }
    }

    pub fn modifiers(&mut self, modifiers: Modifiers) { self.raw.modifiers = modifiers; }

    pub fn key_down(&self, key: KeyCode) -> bool { self.raw.is_key_down(key) }

    pub fn keys_down(&self) -> Vec<KeyCode> { self.raw.keys_down().collect() }

    pub fn text(&mut self, text: &str) { self.raw.typed_chars.push_str(text); }

    pub fn has_ime_commit(&self) -> bool { !self.raw.ime.committed.is_empty() }

    pub fn clear_text_samples(&mut self) {
        self.raw.typed_chars.clear();
        self.raw.ime.committed.clear();
        self.ime_preedit = false;
        self.typed_before_preedit = None;
        self.composition_sample = None;
        self.ime_disabled = false;
    }

    pub fn ime(&mut self, event: ImeEvent) {
        let ime = &mut self.raw.ime;
        match event {
            ImeEvent::Preedit(text, cursor) => {
                ime.composing = !text.is_empty();
                if ime.composing {
                    self.typed_before_preedit.get_or_insert(self.raw.typed_chars.len());
                    self.composition_sample = Some((text.clone(), cursor));
                }
                ime.preedit = text;
                ime.cursor_range = cursor;
                self.ime_preedit = true;
            }
            ImeEvent::Commit(text) => {
                ime.composing = false;
                ime.preedit.clear();
                ime.cursor_range = None;
                ime.committed.push_str(&text);
                self.ime_preedit = false;
            }
            ImeEvent::Disabled => {
                ime.composing = false;
                ime.preedit.clear();
                ime.cursor_range = None;
                self.ime_preedit = false;
                self.ime_disabled = true;
            }
        }
    }

    pub fn pointer(&mut self, position: Option<[f32; 2]>, consumed: bool) {
        let Some(position) = position.map(Vec2::from_array) else {
            self.last_position = None;
            return;
        };
        self.raw.cursor_position = position;
        if let Some(last) = self.last_position.replace(position) && !consumed {
            self.raw.cursor_delta += position - last;
        }
    }

    pub fn mouse_button(&mut self, button: MouseButton, pressed: bool, consumed: bool) {
        if pressed && consumed && !self.raw.is_mouse_down(button) { self.owned_buttons.insert(button); }
        if self.owned_buttons.contains(&button) { self.masked_buttons.insert(button); }
        if !pressed { self.owned_buttons.remove(&button); }
        self.raw.set_mouse_button(button, pressed);
    }

    pub fn wheel(&mut self, delta: Vec2) { self.raw.scroll_delta += delta; }

    pub fn gamepad_button(&mut self, button: GamepadButton, pressed: bool) {
        let mut buttons = self.pad.pressed;
        if pressed { buttons.insert(button); } else { buttons.remove(button); }
        self.pad.update(buttons, self.pad.left_stick);
    }

    pub fn gamepad_stick(&mut self, axes: [f32; 2]) { self.pad.update(self.pad.pressed, Vec2::from_array(axes)); }

    pub fn nav_input(&self, dt: f32, pads: &[(GamepadId, GamepadState)], clipboard: Option<String>) -> CanvasNavInput {
        let gamepads = if pads.is_empty() && !self.pad.connected {
            Vec::new()
        } else {
            let mut gamepads = Vec::with_capacity(pads.len() + usize::from(self.pad.connected));
            gamepads.extend_from_slice(pads);
            if self.pad.connected { gamepads.push((SCRIPT_GAMEPAD, self.pad)); }
            gamepads
        };
        let mut modifiers = self.tab_modifiers.or(self.edge_modifiers).unwrap_or(self.raw.modifiers);
        modifiers.ctrl &= !modifiers.alt && !modifiers.super_key;
        let ime = &self.raw.ime;
        // An IME can deliver preedit, then clear it and commit, before the window redraws.
        let preedit = if !ime.committed.is_empty() && !ime.composing {
            self.composition_sample.clone()
        } else {
            self.ime_preedit.then(|| (ime.preedit.clone(), ime.cursor_range))
        };
        CanvasNavInput {
            unscaled_dt_sec: dt,
            modifiers,
            keys_down: self.raw.keys_down().collect(),
            keys_just_pressed: self.pressed.clone(),
            keys_just_released: self.raw.keys_just_released().collect(),
            typed_chars: self.raw.typed_chars.clone(),
            typed_before_preedit: self.typed_before_preedit.unwrap_or_default(),
            ime_preedit: preedit,
            ime_committed: self.raw.ime.committed.clone(),
            ime_disabled: self.ime_disabled,
            gamepads,
            publish_devices: true,
            pointer: Some(me_script::ScriptPointerInput::from_state(&self.raw, self.last_position.map(|position| position.to_array()),
                |button| !self.masked_buttons.contains(&button) && !self.owned_buttons.contains(&button))),
            clipboard,
        }
    }

    pub fn publish(&mut self, input: CanvasNavInput, consumption: &CanvasNavConsumption) -> GameInputState {
        if consumption.blocked {
            *self = Self::default();
            return GameInputState::default();
        }
        let raw = &self.raw;
        let mut clean = InputState::default();
        let keys = unique_samples(raw.keys_down(), raw.keys_just_pressed(), raw.keys_just_released());
        // Reconstruct the initial holds, then replay both edges of a same-frame tap.
        for &key in &keys {
            if !consumption.consumes_key(key) {
                clean.set_key(key, was_down(raw.is_key_down(key), raw.is_key_just_pressed(key), raw.is_key_just_released(key)));
            }
        }
        let is_masked = |button| self.masked_buttons.contains(&button) || self.owned_buttons.contains(&button);
        let buttons = unique_samples(raw.mouse_buttons_down(), raw.mouse_buttons_just_pressed(), raw.mouse_buttons_just_released());
        for &button in &buttons {
            if !is_masked(button) {
                clean.set_mouse_button(button, was_down(raw.is_mouse_down(button), raw.is_mouse_just_pressed(button), raw.is_mouse_just_released(button)));
            }
        }
        clean.begin_frame();
        for key in keys {
            if !consumption.consumes_key(key) {
                replay_edges(raw.is_key_down(key), raw.is_key_just_pressed(key), raw.is_key_just_released(key), |down| clean.set_key(key, down));
            }
        }
        for button in buttons {
            if !is_masked(button) {
                replay_edges(raw.is_mouse_down(button), raw.is_mouse_just_pressed(button), raw.is_mouse_just_released(button), |down| clean.set_mouse_button(button, down));
            }
        }
        clean.cursor_position = raw.cursor_position;
        clean.cursor_delta = raw.cursor_delta;
        clean.scroll_delta = raw.scroll_delta;
        clean.modifiers = raw.modifiers;
        if !consumption.typed_chars {
            clean.typed_chars.clone_from(&raw.typed_chars);
        }
        if !consumption.ime { clean.ime.clone_from(&raw.ime); }
        let gamepads = if input.gamepads.is_empty() {
            Vec::new()
        } else {
            input.gamepads.into_iter().filter(|(id, _)| !consumption.hides_gamepad(*id)).map(|(id, mut state)| {
                for button in PAD_BUTTONS {
                    if consumption.consumes_gamepad_button(id, button) {
                        state.pressed.remove(button);
                        state.just_pressed.remove(button);
                        state.just_released.remove(button);
                    }
                }
                if consumption.consumes_left_stick(id) { state.left_stick = Vec2::ZERO; }
                (id, state)
            }).collect()
        };
        if consumption.ime { self.raw.ime = Default::default(); }
        self.raw.begin_frame();
        self.pressed.clear();
        self.edge_modifiers = None;
        self.tab_modifiers = None;
        self.ime_preedit = false;
        self.typed_before_preedit = None;
        self.composition_sample = None;
        self.ime_disabled = false;
        self.pad.begin_frame();
        self.masked_buttons.clear();
        GameInputState { keyboard_pointer: clean, gamepads }
    }
}

fn unique_samples<T: Copy + Eq>(a: impl Iterator<Item = T>, b: impl Iterator<Item = T>, c: impl Iterator<Item = T>) -> Vec<T> {
    let mut out = Vec::new();
    for item in a.chain(b).chain(c) {
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

fn was_down(down: bool, pressed: bool, released: bool) -> bool {
    if pressed == released { down } else { released }
}

fn replay_edges(down: bool, pressed: bool, released: bool, mut set: impl FnMut(bool)) {
    if pressed && released { set(!down); }
    if pressed || released { set(down); }
}
