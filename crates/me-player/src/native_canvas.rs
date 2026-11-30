//! Window input translation and IME ownership for the standalone Player.

use crate::canvas::PlayerCanvas;
use crate::canvas_events::{CanvasEvent, ImeEvent};
use crate::clipboard;
use me_app::App;
use me_ecs::Entity;
use me_platform::{KeyCode, Modifiers};
use me_scene::UiInputField;
use me_ui::UiRect;
use me_ui_bridge::{CanvasRuntime, CanvasWheelDelta, PointerAction};
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::{Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::{Key, NamedKey, PhysicalKey};
use winit::window::{CursorIcon, Window};

#[derive(Default)]
pub struct NativeCanvasInput {
    cursor: Option<[f32; 2]>,
    last_cursor: Option<[f32; 2]>,
    modifiers: Modifiers,
    focus: Option<Entity>,
    ime: ImeSession,
    batch_time: Option<u64>,
    pending_keys: Vec<CanvasEvent>,
    candidate_area: Option<([f64; 2], [f64; 2])>,
    text_cursor: bool,
}

impl NativeCanvasInput {
    pub fn handle(&mut self, window: &Window, canvas: &mut PlayerCanvas, app: &mut App, event: WindowEvent) -> Result<(), String> {
        let event = match event {
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = Some([position.x as f32, position.y as f32]);
                self.last_cursor = self.cursor;
                CanvasEvent::Pointer(PointerAction::Move, self.cursor)
            }
            WindowEvent::CursorEntered { .. } => {
                // Winit can omit a move when the cursor re-enters at its last pixel.
                self.cursor = self.last_cursor;
                return Ok(());
            }
            WindowEvent::CursorLeft { .. } => {
                self.cursor = None;
                CanvasEvent::Pointer(PointerAction::Move, None)
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => CanvasEvent::left(self.cursor, state.is_pressed()),
            WindowEvent::MouseWheel { delta, .. } => {
                let Some(position) = self.cursor else { return Ok(()); };
                let delta = match delta {
                    MouseScrollDelta::LineDelta(x, y) => CanvasWheelDelta::Lines([x, y]),
                    MouseScrollDelta::PixelDelta(pos) => CanvasWheelDelta::PhysicalPixels([pos.x as f32, pos.y as f32]),
                };
                CanvasEvent::Wheel { position, delta, shift: self.modifiers.shift }
            }
            WindowEvent::Focused(false) => {
                self.modifiers = Modifiers::default();
                CanvasEvent::FocusLost
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                let state = modifiers.state();
                self.modifiers = Modifiers { shift: state.shift_key(), ctrl: state.control_key(), alt: state.alt_key(), super_key: state.super_key() };
                return Ok(());
            }
            WindowEvent::KeyboardInput { event, is_synthetic: false, .. } if event.state.is_pressed() => {
                if let Some(event) = keyboard_event(&event.logical_key, event.physical_key, event.text.as_deref(), self.modifiers) {
                    self.pending_keys.push(event);
                }
                return Ok(());
            }
            WindowEvent::Ime(event) => {
                let phase = match &event {
                    Ime::Enabled => "enabled",
                    Ime::Preedit(text, _) if text.is_empty() => "preedit cleared",
                    Ime::Preedit(..) => "preedit",
                    Ime::Commit(_) => "commit",
                    Ime::Disabled => "disabled",
                };
                if event == Ime::Enabled { self.candidate_area = None; }
                tracing::trace!(phase, focused = self.focus.is_some(), "Canvas native IME notification");
                if let Some(event) = self.ime.route(self.focus, event) {
                    // Winit may deliver the selection/cancel key alongside the IME event.
                    // Apply composition first and share the runtime's guard timestamp.
                    let time = *self.batch_time.get_or_insert_with(|| canvas.next_sample_time());
                    canvas.apply_at(app, CanvasEvent::Ime(event), time, None)?;
                }
                self.sync_window(window, app);
                return Ok(());
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => CanvasEvent::Dpi(scale_factor as f32),
            WindowEvent::Resized(size) => CanvasEvent::Resize(size.width, size.height),
            _ => return Ok(()),
        };
        self.flush_keys(window, canvas, app)?;
        canvas.apply(app, event)?;
        self.sync_window(window, app);
        Ok(())
    }

    pub fn flush_keys(&mut self, window: &Window, canvas: &mut PlayerCanvas, app: &mut App) -> Result<(), String> {
        let batch_time = self.batch_time.take();
        if self.pending_keys.is_empty() { return Ok(()); }
        let time = batch_time.unwrap_or_else(|| canvas.next_sample_time());
        for event in self.pending_keys.drain(..) {
            let runtime = app.world.resource::<CanvasRuntime>();
            let read_clipboard = !runtime.input_is_composing()
                && runtime.focused_input().and_then(|entity| app.world.get::<UiInputField>(entity)).is_some_and(|field| !field.read_only)
                && matches!(&event, CanvasEvent::Key { key: KeyCode::V, modifiers } if modifiers.ctrl);
            let paste = if read_clipboard { clipboard::read(window) } else { None };
            if let Some(text) = canvas.apply_at(app, event, time, paste.as_deref())? {
                clipboard::write(window, &text);
            }
        }
        self.sync_window(window, app);
        Ok(())
    }

    pub fn sync_window(&mut self, window: &Window, app: &App) {
        let canvas = app.world.resource::<CanvasRuntime>();
        let focus = canvas.focused_input();
        if self.focus != focus {
            self.ime = ImeSession::default();
            self.candidate_area = None;
            if self.focus.is_some() { window.set_ime_allowed(false); }
            if focus.is_some() { window.set_ime_allowed(true); }
            self.focus = focus;
        }
        let caret = canvas.ime_cursor_area(&app.world).map(|area| logical_candidate_area(area, window.scale_factor()));
        if self.candidate_area != caret {
            self.candidate_area = caret;
            if let Some(([x, y], [width, height])) = caret {
                window.set_ime_cursor_area(LogicalPosition::new(x, y), LogicalSize::new(width, height));
                tracing::trace!(x, y, width, height, dpi = window.scale_factor(), "Canvas IME cursor area");
            }
        }
        let text_cursor = canvas.hovered_input(&app.world).is_some();
        if self.text_cursor != text_cursor {
            self.text_cursor = text_cursor;
            window.set_cursor(if text_cursor { CursorIcon::Text } else { CursorIcon::Default });
        }
    }
}

#[derive(Default)]
struct ImeSession(Option<Entity>);

impl ImeSession {
    fn route(&mut self, focus: Option<Entity>, event: Ime) -> Option<ImeEvent> {
        if event == Ime::Enabled {
            self.0 = focus;
            return None;
        }
        if focus.is_none() || self.0 != focus { return None; }
        Some(match event {
            Ime::Preedit(text, cursor) => ImeEvent::Preedit(text, cursor),
            Ime::Commit(text) => ImeEvent::Commit(text),
            Ime::Disabled => {
                self.0 = None;
                ImeEvent::Disabled
            }
            Ime::Enabled => unreachable!(),
        })
    }
}

fn keyboard_event(logical: &Key, physical: PhysicalKey, text: Option<&str>, modifiers: Modifiers) -> Option<CanvasEvent> {
    let shortcut = modifiers.ctrl && !modifiers.alt && !modifiers.super_key;
    let key = match logical {
        Key::Named(NamedKey::Enter) => Some(KeyCode::Enter),
        Key::Named(NamedKey::Escape) => Some(KeyCode::Escape),
        Key::Named(NamedKey::Backspace) => Some(KeyCode::Backspace),
        Key::Named(NamedKey::Delete) => Some(KeyCode::Delete),
        Key::Named(NamedKey::ArrowLeft) => Some(KeyCode::ArrowLeft),
        Key::Named(NamedKey::ArrowRight) => Some(KeyCode::ArrowRight),
        Key::Named(NamedKey::Home) => Some(KeyCode::Home),
        Key::Named(NamedKey::End) => Some(KeyCode::End),
        _ if shortcut => match physical {
            PhysicalKey::Code(code) => Some(KeyCode::from_winit(code)).filter(|key| matches!(key, KeyCode::A | KeyCode::C | KeyCode::V | KeyCode::X)),
            PhysicalKey::Unidentified(_) => None,
        },
        _ => None,
    };
    if let Some(key) = key { return Some(CanvasEvent::Key { key, modifiers }); }
    if shortcut || modifiers.super_key { return None; }
    let text = text?.chars().filter(|ch| !ch.is_control()).collect::<String>();
    (!text.is_empty()).then_some(CanvasEvent::Text(text))
}

fn logical_candidate_area(area: UiRect, dpi: f64) -> ([f64; 2], [f64; 2]) {
    // Runtime already projects through the camera and maps RT pixels into the client area.
    ([f64::from(area.x) / dpi, f64::from(area.y) / dpi], [(f64::from(area.width) / dpi).max(2.0), (f64::from(area.height) / dpi).max(16.0)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::keyboard::KeyCode as NativeKey;

    #[test]
    fn editing_keys_and_printable_text_take_exclusive_paths() {
        let modifiers = Modifiers::default();
        assert!(matches!(keyboard_event(&Key::Named(NamedKey::Enter), PhysicalKey::Code(NativeKey::NumpadEnter), Some("\r"), modifiers),
            Some(CanvasEvent::Key { key: KeyCode::Enter, .. })));
        assert!(matches!(keyboard_event(&Key::Character("é".into()), PhysicalKey::Code(NativeKey::KeyE), Some("é"), modifiers),
            Some(CanvasEvent::Text(text)) if text == "é"));
        let ctrl = Modifiers { ctrl: true, ..modifiers };
        assert!(matches!(keyboard_event(&Key::Character("v".into()), PhysicalKey::Code(NativeKey::KeyV), Some("v"), ctrl),
            Some(CanvasEvent::Key { key: KeyCode::V, .. })));
    }

    #[test]
    fn late_ime_cannot_follow_a_focus_handoff() {
        let first = Entity::from_raw_u32(1).unwrap();
        let second = Entity::from_raw_u32(2).unwrap();
        let mut session = ImeSession::default();
        session.route(Some(first), Ime::Enabled);
        assert!(session.route(Some(first), Ime::Preedit("zhang".into(), Some((0, 5)))).is_some());
        assert!(session.route(Some(second), Ime::Commit("张".into())).is_none());
        session.route(Some(second), Ime::Enabled);
        assert!(matches!(session.route(Some(second), Ime::Commit("三".into())), Some(ImeEvent::Commit(text)) if text == "三"));
        assert!(matches!(session.route(Some(second), Ime::Disabled), Some(ImeEvent::Disabled)));
        assert!(session.route(Some(second), Ime::Preedit("old".into(), None)).is_none());
    }

    #[test]
    fn candidate_rect_preserves_projected_offset_and_scales_once() {
        let area = UiRect { x: 240.0, y: 72.0, width: 2.0, height: 36.0 };
        assert_eq!(logical_candidate_area(area, 1.0), ([240.0, 72.0], [2.0, 36.0]));
        assert_eq!(logical_candidate_area(area, 1.5), ([160.0, 48.0], [2.0, 24.0]));
        assert_eq!(logical_candidate_area(area, 2.0), ([120.0, 36.0], [2.0, 18.0]));
    }
}
