//! Unified keyboard, pointer, and IME composition input state.

use me_base::Vec2;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
#[cfg(feature = "winit")]
use winit::{error::EventLoopError, event_loop::EventLoop};

#[cfg(feature = "winit")]
pub fn build_touch_event_loop<T: 'static>() -> Result<EventLoop<T>, EventLoopError> {
    let mut builder = EventLoop::<T>::with_user_event();
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        use winit::platform::windows::EventLoopBuilderExtWindows;

        #[repr(C)]
        struct MessageHeader {
            hwnd: *mut c_void,
            message: u32,
        }

        #[link(name = "user32")]
        unsafe extern "system" { fn GetMessageExtraInfo() -> isize; }

        builder.with_msg_hook(|message| {
            // Winit passes a Win32 MSG immediately after dequeuing it.
            let message = unsafe { (*message.cast::<MessageHeader>()).message };
            const WM_MOUSEFIRST: u32 = 0x0200;
            const WM_MOUSELAST: u32 = 0x020e;
            if !(WM_MOUSEFIRST..=WM_MOUSELAST).contains(&message) { return false; }
            // Bit 7 distinguishes touch from pen. Ignore the low seven bits.
            (unsafe { GetMessageExtraInfo() } as u32) & 0xffff_ff80 == 0xff51_5780
        });
    }
    builder.build()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Deserialize, Serialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum KeyCode {
    A, B, C, D, E, F, G, H, I, J, K, L, M,
    N, O, P, Q, R, S, T, U, V, W, X, Y, Z,
    Digit0, Digit1, Digit2, Digit3, Digit4,
    Digit5, Digit6, Digit7, Digit8, Digit9,
    Space, Enter, NumpadEnter, Escape, Tab, Backspace, Delete, Home, End,
    ArrowUp, ArrowDown, ArrowLeft, ArrowRight,
    ShiftLeft, ShiftRight, ControlLeft, ControlRight, AltLeft, AltRight,
    F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12,
    Other(u32),
    Period, NumpadDecimal, Numpad0, Numpad1, Numpad2, Numpad3, Numpad4, Numpad5, Numpad6, Numpad7, Numpad8, Numpad9,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Deserialize, Serialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputEdge {
    Key { key: KeyCode, pressed: bool },
    Mouse { button: MouseButton, pressed: bool },
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub super_key: bool,
}

#[cfg(feature = "winit")]
impl Modifiers {
    pub fn from_winit(state: winit::keyboard::ModifiersState) -> Self {
        Self { shift: state.shift_key(), ctrl: state.control_key(), alt: state.alt_key(), super_key: state.super_key() }
    }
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
    edges: Vec<InputEdge>,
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
        self.edges.clear();
        self.just_pressed_keys.clear();
        self.just_released_keys.clear();
        self.just_pressed_mouse.clear();
        self.just_released_mouse.clear();
        self.cursor_delta = Vec2::ZERO;
        self.scroll_delta = Vec2::ZERO;
        self.ime.committed.clear();
        self.typed_chars.clear();
    }

    /// Cancel held input on focus loss. Cancellation must not look like a submit release.
    pub fn clear_all_holds(&mut self) {
        self.begin_frame();
        self.pressed_keys.clear();
        self.pressed_mouse.clear();
        self.modifiers = Modifiers::default();
        self.ime = ImeState::default();
    }

    pub fn keys_down(&self) -> impl Iterator<Item = KeyCode> + '_ {
        self.pressed_keys.iter().copied()
    }

    /// Physical edges in arrival order. Ups are retained after a focus clear so
    /// consumers can distinguish physical neutral from synthetic hold cleanup.
    pub fn edges(&self) -> &[InputEdge] { &self.edges }

    pub fn keys_just_pressed(&self) -> impl Iterator<Item = KeyCode> + '_ {
        self.just_pressed_keys.iter().copied()
    }

    pub fn keys_just_released(&self) -> impl Iterator<Item = KeyCode> + '_ {
        self.just_released_keys.iter().copied()
    }

    pub fn mouse_buttons_down(&self) -> impl Iterator<Item = MouseButton> + '_ {
        self.pressed_mouse.iter().copied()
    }

    pub fn mouse_buttons_just_pressed(&self) -> impl Iterator<Item = MouseButton> + '_ {
        self.just_pressed_mouse.iter().copied()
    }

    pub fn mouse_buttons_just_released(&self) -> impl Iterator<Item = MouseButton> + '_ {
        self.just_released_mouse.iter().copied()
    }

    /// Apply a physical key event, excluding operating-system auto-repeat presses.
    pub fn set_key_event(&mut self, key: KeyCode, pressed: bool, repeat: bool) {
        if !pressed || !repeat {
            self.set_key(key, pressed);
        }
    }

    pub fn set_key(&mut self, key: KeyCode, pressed: bool) {
        if pressed {
            if self.pressed_keys.insert(key) {
                self.just_pressed_keys.insert(key);
                self.edges.push(InputEdge::Key { key, pressed });
            }
        } else {
            if self.pressed_keys.remove(&key) { self.just_released_keys.insert(key); }
            self.edges.push(InputEdge::Key { key, pressed });
        }
    }

    pub fn set_mouse_button(&mut self, button: MouseButton, pressed: bool) {
        if pressed {
            if self.pressed_mouse.insert(button) {
                self.just_pressed_mouse.insert(button);
                self.edges.push(InputEdge::Mouse { button, pressed });
            }
        } else {
            if self.pressed_mouse.remove(&button) { self.just_released_mouse.insert(button); }
            self.edges.push(InputEdge::Mouse { button, pressed });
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

#[cfg(feature = "winit")]
impl KeyCode {
    pub fn from_winit(key: winit::keyboard::KeyCode) -> Self {
        use winit::keyboard::KeyCode as W;
        match key {
            W::KeyA => Self::A,
            W::KeyB => Self::B,
            W::KeyC => Self::C,
            W::KeyD => Self::D,
            W::KeyE => Self::E,
            W::KeyF => Self::F,
            W::KeyG => Self::G,
            W::KeyH => Self::H,
            W::KeyI => Self::I,
            W::KeyJ => Self::J,
            W::KeyK => Self::K,
            W::KeyL => Self::L,
            W::KeyM => Self::M,
            W::KeyN => Self::N,
            W::KeyO => Self::O,
            W::KeyP => Self::P,
            W::KeyQ => Self::Q,
            W::KeyR => Self::R,
            W::KeyS => Self::S,
            W::KeyT => Self::T,
            W::KeyU => Self::U,
            W::KeyV => Self::V,
            W::KeyW => Self::W,
            W::KeyX => Self::X,
            W::KeyY => Self::Y,
            W::KeyZ => Self::Z,
            W::Digit0 => Self::Digit0,
            W::Digit1 => Self::Digit1,
            W::Digit2 => Self::Digit2,
            W::Digit3 => Self::Digit3,
            W::Digit4 => Self::Digit4,
            W::Digit5 => Self::Digit5,
            W::Digit6 => Self::Digit6,
            W::Digit7 => Self::Digit7,
            W::Digit8 => Self::Digit8,
            W::Digit9 => Self::Digit9,
            W::Period => Self::Period,
            W::NumpadDecimal => Self::NumpadDecimal,
            W::Numpad0 => Self::Numpad0,
            W::Numpad1 => Self::Numpad1,
            W::Numpad2 => Self::Numpad2,
            W::Numpad3 => Self::Numpad3,
            W::Numpad4 => Self::Numpad4,
            W::Numpad5 => Self::Numpad5,
            W::Numpad6 => Self::Numpad6,
            W::Numpad7 => Self::Numpad7,
            W::Numpad8 => Self::Numpad8,
            W::Numpad9 => Self::Numpad9,
            W::Space => Self::Space,
            W::Enter => Self::Enter,
            W::NumpadEnter => Self::NumpadEnter,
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
            W::ShiftRight => Self::ShiftRight,
            W::ControlLeft => Self::ControlLeft,
            W::ControlRight => Self::ControlRight,
            W::AltLeft => Self::AltLeft,
            W::AltRight => Self::AltRight,
            W::F1 => Self::F1,
            W::F2 => Self::F2,
            W::F3 => Self::F3,
            W::F4 => Self::F4,
            W::F5 => Self::F5,
            W::F6 => Self::F6,
            W::F7 => Self::F7,
            W::F8 => Self::F8,
            W::F9 => Self::F9,
            W::F10 => Self::F10,
            W::F11 => Self::F11,
            W::F12 => Self::F12,
            other => Self::Other(other as u32),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "winit")]
    #[test]
    fn text_edit_and_navigation_keys_have_platform_mappings() {
        use winit::keyboard::KeyCode as W;
        for (native, expected) in [(W::Home, KeyCode::Home), (W::End, KeyCode::End), (W::KeyC, KeyCode::C), (W::KeyV, KeyCode::V), (W::KeyX, KeyCode::X), (W::NumpadEnter, KeyCode::NumpadEnter), (W::ShiftRight, KeyCode::ShiftRight), (W::ControlRight, KeyCode::ControlRight), (W::AltRight, KeyCode::AltRight), (W::KeyB, KeyCode::B), (W::Digit9, KeyCode::Digit9), (W::F12, KeyCode::F12), (W::Period, KeyCode::Period), (W::NumpadDecimal, KeyCode::NumpadDecimal), (W::Numpad7, KeyCode::Numpad7)] {
            assert_eq!(KeyCode::from_winit(native), expected);
        }
    }

    #[test]
    fn keyboard_repeat_and_focus_loss_do_not_fabricate_edges() {
        let mut state = InputState::default();
        let key = KeyCode::NumpadEnter;
        state.set_key_event(key, true, true);
        assert_eq!(state.keys_down().next(), None);
        state.set_key_event(key, true, false);
        state.set_mouse_button(MouseButton::Left, true);
        assert_eq!(state.keys_just_pressed().next(), Some(key));
        assert_eq!(state.mouse_buttons_just_pressed().next(), Some(MouseButton::Left));
        state.clear_all_holds();
        state.set_key_event(key, false, false);
        state.set_mouse_button(MouseButton::Left, false);
        assert_eq!(state.keys_just_released().next(), None);
        assert_eq!(state.mouse_buttons_just_released().next(), None);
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
