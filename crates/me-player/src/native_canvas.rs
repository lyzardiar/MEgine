//! Window input translation and IME ownership for the standalone Player.

use crate::canvas::PlayerCanvas;
use crate::canvas_events::{CanvasEvent, ImeEvent, KeyPhase};
use me_app::App;
use me_ecs::{Entity, World};
use me_platform::{GamepadButtonSet, GamepadId, KeyCode, Modifiers, MouseButton, NativeGamepads, clipboard};
use me_platform::text_input::{ImeSession, logical_candidate_area, set_ime_cursor_area};
use me_ui_bridge::{CanvasRuntime, CanvasWheelDelta, PointerAction};
use std::collections::HashSet;
use winit::event::{Ime, MouseButton as NativeButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::PhysicalKey;
use winit::window::{CursorIcon, Window};

#[derive(Default)]
pub struct NativeCanvasInput {
    cursor: Option<[f32; 2]>,
    last_cursor: Option<[f32; 2]>,
    modifiers: Modifiers,
    focus: Option<Entity>,
    ime: ImeSession<Entity>,
    pending: Vec<CanvasEvent>,
    gamepads: NativeGamepads,
    focused: bool,
    reset_gamepads: bool,
    awaiting_neutral: HashSet<GamepadId>,
    candidate_area: Option<([f64; 2], [f64; 2])>,
    text_cursor: bool,
}

impl NativeCanvasInput {
    pub fn attach(&mut self, window: &Window) { self.focused = window.has_focus(); }

    pub fn handle(&mut self, window: &Window, canvas: &mut PlayerCanvas, app: &mut App, event: WindowEvent) {
        let event = match event {
            WindowEvent::Focused(focused) => {
                self.focused = focused;
                if !focused {
                    self.pending.retain(|event| matches!(event, CanvasEvent::Resize(..) | CanvasEvent::Dpi(_)));
                    self.modifiers = Modifiers::default();
                    self.cursor = None;
                    self.reset_gamepads = true;
                    canvas.focus_lost(app);
                    self.sync_window(window, app);
                }
                return;
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => CanvasEvent::Dpi(scale_factor as f32),
            WindowEvent::Resized(size) => CanvasEvent::Resize(size.width, size.height),
            _ if !self.focused => return,
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = Some([position.x as f32, position.y as f32]);
                self.last_cursor = self.cursor;
                CanvasEvent::Pointer(PointerAction::Move, self.cursor)
            }
            WindowEvent::CursorEntered { .. } => {
                self.cursor = self.last_cursor;
                return;
            }
            WindowEvent::CursorLeft { .. } => {
                self.cursor = None;
                CanvasEvent::Pointer(PointerAction::Move, None)
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state.is_pressed();
                match button {
                    NativeButton::Left => CanvasEvent::left(self.cursor, pressed),
                    NativeButton::Right => CanvasEvent::MouseButton(MouseButton::Right, pressed),
                    NativeButton::Middle => CanvasEvent::MouseButton(MouseButton::Middle, pressed),
                    NativeButton::Back => CanvasEvent::MouseButton(MouseButton::Back, pressed),
                    NativeButton::Forward => CanvasEvent::MouseButton(MouseButton::Forward, pressed),
                    NativeButton::Other(_) => return,
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let Some(position) = self.cursor else { return; };
                let delta = match delta {
                    MouseScrollDelta::LineDelta(x, y) => CanvasWheelDelta::Lines([x, y]),
                    MouseScrollDelta::PixelDelta(pos) => CanvasWheelDelta::PhysicalPixels([pos.x as f32, pos.y as f32]),
                };
                CanvasEvent::Wheel { position, delta, shift: self.modifiers.shift }
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = Modifiers::from_winit(modifiers.state());
                CanvasEvent::Modifiers(self.modifiers)
            }
            WindowEvent::KeyboardInput { event, is_synthetic: false, .. } => {
                let pressed = event.state.is_pressed();
                if let PhysicalKey::Code(key) = event.physical_key {
                    let phase = if !pressed { KeyPhase::Up } else if event.repeat { KeyPhase::Repeat } else { KeyPhase::Down };
                    self.pending.push(CanvasEvent::Key { key: KeyCode::from_winit(key), phase, modifiers: self.modifiers });
                }
                if pressed && let Some(text) = printable_text(event.text.as_deref(), self.modifiers) {
                    self.pending.push(CanvasEvent::Text(text));
                }
                return;
            }
            WindowEvent::Ime(event) => {
                if event == Ime::Enabled {
                    self.candidate_area = None;
                    self.sync_window(window, app);
                }
                let Some(event) = ime_event(&mut self.ime, self.focus, event) else { return; };
                CanvasEvent::Ime(event)
            }
            _ => return,
        };
        self.pending.push(event);
    }

    pub fn flush_frame(&mut self, window: &Window, canvas: &mut PlayerCanvas, app: &mut App, dt: f32,
        dispatch: impl FnOnce(&mut CanvasRuntime, &mut World)) -> Result<(), String>
    {
        if !self.focused && self.pending.is_empty() { return Ok(()); }
        let events = std::mem::take(&mut self.pending);
        let paste = events.iter().any(|event| matches!(event, CanvasEvent::Key { key: KeyCode::V, phase: KeyPhase::Down, modifiers }
            if modifiers.ctrl && !modifiers.alt && !modifiers.super_key)).then(|| clipboard::read(window)).flatten();
        let mut pads = Vec::new();
        if self.focused {
            let samples = self.gamepads.poll();
            let neutral = |state: &me_platform::GamepadState| state.pressed == GamepadButtonSet::EMPTY && state.left_stick.length() < 0.35;
            if std::mem::take(&mut self.reset_gamepads) {
                self.awaiting_neutral = samples.iter().filter(|(_, state)| state.connected && !neutral(state)).map(|(id, _)| *id).collect();
            }
            pads.extend(samples.iter().copied().filter(|(id, _)| !self.awaiting_neutral.contains(id)));
            self.awaiting_neutral.retain(|id| samples.iter().any(|(present, state)| present == id && state.connected && !neutral(state)));
        }
        if let Some(text) = canvas.apply_frame_with_a11y(app, events, dt, &pads, paste, dispatch)? { clipboard::write(window, &text); }
        self.sync_window(window, app);
        Ok(())
    }

    pub fn sync_window(&mut self, window: &Window, app: &App) {
        let canvas = app.world.resource::<CanvasRuntime>();
        let request = canvas.nav_ime_request(&app.world);
        let focus = if request.allowed && self.focused { canvas.focused_input() } else { None };
        if self.focus != focus {
            self.ime = ImeSession::default();
            self.candidate_area = None;
            if self.focus.is_some() { window.set_ime_allowed(false); }
            if focus.is_some() { window.set_ime_allowed(true); }
            self.focus = focus;
        }
        let caret = focus.and(request.cursor_area_px).map(|area| logical_candidate_area(area, window.scale_factor()));
        if self.candidate_area != caret {
            self.candidate_area = caret;
            if let Some(area) = caret {
                set_ime_cursor_area(window, area);
                tracing::trace!(?area, dpi = window.scale_factor(), "Canvas IME cursor area");
            }
        }
        let text_cursor = self.focused && canvas.hovered_input(&app.world).is_some();
        if self.text_cursor != text_cursor {
            self.text_cursor = text_cursor;
            window.set_cursor(if text_cursor { CursorIcon::Text } else { CursorIcon::Default });
        }
    }
}

fn ime_event(session: &mut ImeSession<Entity>, focus: Option<Entity>, event: Ime) -> Option<ImeEvent> {
    if !session.accepts(focus, &event) { return None; }
    Some(match event {
        Ime::Preedit(text, cursor) => ImeEvent::Preedit(text, cursor),
        Ime::Commit(text) => ImeEvent::Commit(text),
        Ime::Disabled => ImeEvent::Disabled,
        Ime::Enabled => unreachable!(),
    })
}

fn printable_text(text: Option<&str>, modifiers: Modifiers) -> Option<String> {
    if modifiers.ctrl || modifiers.alt || modifiers.super_key { return None; }
    let text = text?.chars().filter(|ch| !ch.is_control()).collect::<String>();
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printable_text_preserves_unicode_and_filters_shortcuts() {
        let modifiers = Modifiers::default();
        assert_eq!(printable_text(Some("é "), modifiers).as_deref(), Some("é "));
        assert_eq!(printable_text(Some("\r"), modifiers), None);
        for modifiers in [Modifiers { ctrl: true, ..modifiers }, Modifiers { alt: true, ..modifiers }, Modifiers { super_key: true, ..modifiers }] {
            assert_eq!(printable_text(Some("v"), modifiers), None);
        }
    }


    #[test]
    fn late_ime_cannot_follow_a_focus_handoff() {
        let first = Entity::from_raw_u32(1).unwrap();
        let second = Entity::from_raw_u32(2).unwrap();
        let mut session = ImeSession::default();
        ime_event(&mut session, Some(first), Ime::Enabled);
        assert!(ime_event(&mut session, Some(first), Ime::Preedit("zhang".into(), Some((0, 5)))).is_some());
        assert!(ime_event(&mut session, Some(second), Ime::Commit("张".into())).is_none());
        ime_event(&mut session, Some(second), Ime::Enabled);
        assert!(matches!(ime_event(&mut session, Some(second), Ime::Commit("三".into())), Some(ImeEvent::Commit(text)) if text == "三"));
        assert!(matches!(ime_event(&mut session, Some(second), Ime::Disabled), Some(ImeEvent::Disabled)));
        assert!(ime_event(&mut session, Some(second), Ime::Preedit("old".into(), None)).is_none());
    }

    #[test]
    fn candidate_rect_preserves_projected_offset_and_scales_once() {
        let area = [240.0, 72.0, 2.0, 36.0];
        assert_eq!(logical_candidate_area(area, 1.0), ([240.0, 72.0], [2.0, 36.0]));
        assert_eq!(logical_candidate_area(area, 1.5), ([160.0, 48.0], [2.0, 24.0]));
        assert_eq!(logical_candidate_area(area, 2.0), ([120.0, 36.0], [2.0, 18.0]));
    }
}
