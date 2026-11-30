//! Unified keyboard, pointer, and IME composition input state.

use me_base::Vec2;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum KeyCode {
    A, B, C, D, E, F, G, H, I, J, K, L, M,
    N, O, P, Q, R, S, T, U, V, W, X, Y, Z,
    Digit0, Digit1, Digit2, Digit3, Digit4,
    Digit5, Digit6, Digit7, Digit8, Digit9,
    Space, Enter, Escape, Tab, Backspace, Delete, Home, End,
    ArrowUp, ArrowDown, ArrowLeft, ArrowRight,
    ShiftLeft, ControlLeft, AltLeft,
    F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12,
    Other(u32),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub super_key: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ImeState {
    pub composing: bool,
    pub preedit: String,
    pub cursor_range: Option<(usize, usize)>,
    pub committed: String,
}

#[derive(Clone, Debug, Default)]
pub struct InputState {
    pressed_keys: HashSet<KeyCode>,
    just_pressed_keys: HashSet<KeyCode>,
    just_released_keys: HashSet<KeyCode>,
    pressed_mouse: HashSet<MouseButton>,
    just_pressed_mouse: HashSet<MouseButton>,
    just_released_mouse: HashSet<MouseButton>,
    pub cursor_position: Vec2,
    pub cursor_delta: Vec2,
    pub scroll_delta: Vec2,
    pub modifiers: Modifiers,
    pub ime: ImeState,
    pub typed_chars: String,
}

impl InputState {
    pub fn begin_frame(&mut self) {
        self.just_pressed_keys.clear();
        self.just_released_keys.clear();
        self.just_pressed_mouse.clear();
        self.just_released_mouse.clear();
        self.cursor_delta = Vec2::ZERO;
        self.scroll_delta = Vec2::ZERO;
        self.ime.committed.clear();
        self.typed_chars.clear();
    }

    pub fn set_key(&mut self, key: KeyCode, pressed: bool) {
        if pressed {
            if self.pressed_keys.insert(key) {
                self.just_pressed_keys.insert(key);
            }
        } else if self.pressed_keys.remove(&key) {
            self.just_released_keys.insert(key);
        }
    }

    pub fn set_mouse_button(&mut self, button: MouseButton, pressed: bool) {
        if pressed {
            if self.pressed_mouse.insert(button) {
                self.just_pressed_mouse.insert(button);
            }
        } else if self.pressed_mouse.remove(&button) {
            self.just_released_mouse.insert(button);
        }
    }

    #[inline]
    pub fn is_key_down(&self, key: KeyCode) -> bool {
        self.pressed_keys.contains(&key)
    }

    #[inline]
    pub fn is_key_just_pressed(&self, key: KeyCode) -> bool {
        self.just_pressed_keys.contains(&key)
    }

    #[inline]
    pub fn is_key_just_released(&self, key: KeyCode) -> bool {
        self.just_released_keys.contains(&key)
    }

    #[inline]
    pub fn is_mouse_down(&self, button: MouseButton) -> bool {
        self.pressed_mouse.contains(&button)
    }

    #[inline]
    pub fn is_mouse_just_pressed(&self, button: MouseButton) -> bool {
        self.just_pressed_mouse.contains(&button)
    }

    #[inline]
    pub fn is_mouse_just_released(&self, button: MouseButton) -> bool {
        self.just_released_mouse.contains(&button)
    }
}

impl KeyCode {
    pub fn from_winit(key: winit::keyboard::KeyCode) -> Self {
        use winit::keyboard::KeyCode as W;
        match key {
            W::KeyW => Self::W,
            W::KeyA => Self::A,
            W::KeyC => Self::C,
            W::KeyV => Self::V,
            W::KeyX => Self::X,
            W::KeyS => Self::S,
            W::KeyD => Self::D,
            W::KeyQ => Self::Q,
            W::KeyE => Self::E,
            W::KeyZ => Self::Z,
            W::KeyY => Self::Y,
            W::Space => Self::Space,
            W::Enter => Self::Enter,
            W::Escape => Self::Escape,
            W::Tab => Self::Tab,
            W::Backspace => Self::Backspace,
            W::Delete => Self::Delete,
            W::Home => Self::Home,
            W::End => Self::End,
            W::ArrowUp => Self::ArrowUp,
            W::ArrowDown => Self::ArrowDown,
            W::ArrowLeft => Self::ArrowLeft,
            W::ArrowRight => Self::ArrowRight,
            W::ShiftLeft => Self::ShiftLeft,
            W::ControlLeft => Self::ControlLeft,
            W::AltLeft => Self::AltLeft,
            W::F1 => Self::F1,
            W::F2 => Self::F2,
            W::F5 => Self::F5,
            other => Self::Other(other as u32),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_edit_keys_have_platform_mappings() {
        use winit::keyboard::KeyCode as W;
        for (native, expected) in [(W::Home, KeyCode::Home), (W::End, KeyCode::End), (W::KeyC, KeyCode::C), (W::KeyV, KeyCode::V), (W::KeyX, KeyCode::X)] {
            assert_eq!(KeyCode::from_winit(native), expected);
        }
    }

    #[test]
    fn release_is_visible_for_one_frame_after_a_press() {
        let mut state = InputState::default();
        state.set_key(KeyCode::End, false);
        state.set_mouse_button(MouseButton::Left, false);
        assert!(!state.is_key_just_released(KeyCode::End));
        assert!(!state.is_mouse_just_released(MouseButton::Left));

        state.set_key(KeyCode::End, true);
        state.set_mouse_button(MouseButton::Left, true);
        state.begin_frame();
        assert!(state.is_key_down(KeyCode::End));
        assert!(state.is_mouse_down(MouseButton::Left));

        state.set_key(KeyCode::End, false);
        state.set_mouse_button(MouseButton::Left, false);
        assert!(state.is_key_just_released(KeyCode::End));
        assert!(state.is_mouse_just_released(MouseButton::Left));
        assert!(!state.is_key_down(KeyCode::End));
        assert!(!state.is_mouse_down(MouseButton::Left));

        state.begin_frame();
        assert!(!state.is_key_just_released(KeyCode::End));
        assert!(!state.is_mouse_just_released(MouseButton::Left));
    }
}
