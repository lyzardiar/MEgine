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
    pending: Vec<(CanvasEvent, Option<String>)>,
    gamepads: NativeGamepads,
    focused: bool,
    reset_gamepads: bool,
    awaiting_neutral: HashSet<GamepadId>,
    candidate_area: Option<([f64; 2], [f64; 2])>,
    text_cursor: bool,
}

impl NativeCanvasInput {
    pub fn attach(&mut self, window: &Window) {
        self.focused = window.has_focus();
        if !self.focused { self.pending.push((CanvasEvent::FocusLost, None)); }
    }

    fn change_focus(&mut self, canvas: &mut PlayerCanvas, app: &mut App, focused: bool) -> Result<(), String> {
        self.focused = focused;
        if focused {
            self.pending.retain(|(event, _)| !matches!(event, CanvasEvent::FocusLost));
            canvas.focus_gained(app);
        } else {
            self.modifiers = Modifiers::default();
            self.cursor = None;
            self.reset_gamepads = true;
            self.pending.push((CanvasEvent::FocusLost, None));
            canvas.apply_native_frame(app, std::mem::take(&mut self.pending), 0.0, &[], None, |_, _| {})?;
        }
        Ok(())
    }

    pub fn handle(&mut self, window: &Window, canvas: &mut PlayerCanvas, app: &mut App, event: WindowEvent) -> Result<(), String> {
        let event = match event {
            WindowEvent::Focused(focused) => {
                self.change_focus(canvas, app, focused)?;
                if !focused { self.sync_window(window, app); }
                return Ok(());
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => CanvasEvent::Dpi(scale_factor as f32),
            WindowEvent::Resized(size) => CanvasEvent::Resize(size.width, size.height),
            _ if !self.focused => return Ok(()),
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = Some([position.x as f32, position.y as f32]);
                self.last_cursor = self.cursor;
                CanvasEvent::Pointer(PointerAction::Move, self.cursor)
            }
            WindowEvent::CursorEntered { .. } => {
                self.cursor = self.last_cursor;
                return Ok(());
            }
            WindowEvent::CursorLeft { .. } => {
                self.cursor = None;
                CanvasEvent::Pointer(PointerAction::Move, None)
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state.is_pressed();
                let button = match button {
                    NativeButton::Left => MouseButton::Left,
                    NativeButton::Right => MouseButton::Right,
                    NativeButton::Middle => MouseButton::Middle,
                    NativeButton::Back => MouseButton::Back,
                    NativeButton::Forward => MouseButton::Forward,
                    NativeButton::Other(_) => return Ok(()),
                };
                CanvasEvent::Pointer(if pressed { PointerAction::Press(button) } else { PointerAction::Release(button) }, self.cursor)
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let Some(position) = self.cursor else { return Ok(()); };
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
                let text = pressed.then(|| printable_text(event.text.as_deref(), self.modifiers)).flatten();
                if let PhysicalKey::Code(key) = event.physical_key {
                    let phase = if !pressed { KeyPhase::Up } else if event.repeat { KeyPhase::Repeat } else { KeyPhase::Down };
                    self.pending.push((CanvasEvent::Key { key: KeyCode::from_winit(key), phase, modifiers: self.modifiers }, text));
                } else if let Some(text) = text {
                    self.pending.push((CanvasEvent::Text(text), None));
                }
                return Ok(());
            }
            WindowEvent::Ime(event) => {
                if event == Ime::Enabled {
                    self.candidate_area = None;
                    self.sync_window(window, app);
                }
                let Some(event) = ime_event(&mut self.ime, self.focus, event) else { return Ok(()); };
                CanvasEvent::Ime(event)
            }
            _ => return Ok(()),
        };
        self.pending.push((event, None));
        Ok(())
    }

    pub fn flush_frame(&mut self, window: &Window, canvas: &mut PlayerCanvas, app: &mut App, dt: f32,
        dispatch: impl FnOnce(&mut CanvasRuntime, &mut World)) -> Result<(), String>
    {
        let events = std::mem::take(&mut self.pending);
        let paste = events.iter().any(|(event, _)| matches!(event, CanvasEvent::Key { key: KeyCode::V, phase: KeyPhase::Down, modifiers }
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
        if let Some(text) = canvas.apply_native_frame(app, events, dt, &pads, paste, dispatch)? { clipboard::write(window, &text); }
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
    fn native_focus_loss_drains_the_pointer_prefix_before_cancelling() {
        use me_ecs::ParentEntity;
        use me_platform::MouseButton;
        use me_scene::{CanvasScaleMode, CanvasScaler, RectTransform, UiButton, UiCanvas, UiImage};
        use std::path::Path;

        let mut app = crate::build_app(Path::new("."), None, None).unwrap();
        let root = app.world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
        let button = app.world.spawn((ParentEntity(root), RectTransform { size_delta: [90.0, 40.0], ..Default::default() }, UiButton::default(), UiImage::default())).id();
        let mut canvas = PlayerCanvas::new(&mut app, 300, 180, 1.0, 4096).unwrap();
        canvas.refresh(&mut app);
        let pos = Some([150.0, 90.0]);
        let pending = [true, false, true].into_iter().map(|pressed| (CanvasEvent::left(pos, pressed), None)).collect();
        let mut input = NativeCanvasInput { focused: true, pending, ..Default::default() };
        input.change_focus(&mut canvas, &mut app, false).unwrap();
        assert!(!input.focused && input.pending.is_empty());
        assert_eq!(app.world.resource::<CanvasRuntime>().click_count(button), 1);
        assert!(!app.world.resource::<crate::canvas_input::GameInputState>().keyboard_pointer.is_mouse_down(MouseButton::Left));

        input.change_focus(&mut canvas, &mut app, true).unwrap();
        canvas.apply_frame(&mut app, vec![CanvasEvent::left(pos, false)], 0.0, &[], None).unwrap();
        assert_eq!(app.world.resource::<CanvasRuntime>().click_count(button), 1);
    }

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
