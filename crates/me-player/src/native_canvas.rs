//! Window input translation and IME ownership for the standalone Player.

use crate::canvas::PlayerCanvas;
use crate::canvas_events::{CanvasEvent, ImeEvent, KeyPhase};
use me_app::App;
use me_ecs::{Entity, World};
use me_platform::{GamepadId, KeyCode, Modifiers, MouseButton, NativeGamepads, clipboard};
use me_platform::text_input::{ImeSession, logical_candidate_area, set_ime_cursor_area};
use me_ui_bridge::{CanvasRuntime, CanvasTouchInput, CanvasTouchKey, CanvasTouchPhase, CanvasWheelDelta, PointerAction};
use std::collections::HashSet;
use winit::event::{DeviceId, Ime, MouseButton as NativeButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::keyboard::PhysicalKey;
use winit::window::{CursorGrabMode, CursorIcon, Window};

#[derive(Default)]
pub struct NativeCanvasInput {
    cursor: Option<[f32; 2]>,
    last_cursor: Option<[f32; 2]>,
    modifiers: Modifiers,
    focus: Option<Entity>,
    ime: ImeSession<Entity>,
    pending: Vec<(CanvasEvent, Option<String>)>,
    touches: CanvasTouchInput<DeviceId>,
    touch_view: Option<(u64, [u32; 2])>,
    gamepads: NativeGamepads,
    pads: Vec<(GamepadId, me_platform::GamepadState)>,
    focused: bool,
    reset_gamepads: bool,
    awaiting_neutral: HashSet<GamepadId>,
    candidate_area: Option<([f64; 2], [f64; 2])>,
    text_cursor: bool,
    locked: bool,
    motion: [f32; 2],
    locked_wheel: [f32; 2],
}

impl NativeCanvasInput {
    pub fn attach(&mut self, window: &Window) {
        self.focused = window.has_focus();
        if !self.focused { self.pending.push((CanvasEvent::FocusLost, None)); }
    }

    pub fn relative_motion(&mut self, dx: f64, dy: f64) {
        if self.locked && self.focused {
            self.motion[0] += dx as f32;
            self.motion[1] += dy as f32;
        }
    }

    fn change_focus(&mut self, canvas: &mut PlayerCanvas, app: &mut App, focused: bool) -> Result<(), String> {
        self.focused = focused;
        if focused {
            self.pending.retain(|(event, _)| !matches!(event, CanvasEvent::FocusLost));
            canvas.focus_gained(app);
        } else {
            self.motion = [0.0; 2];
            self.locked_wheel = [0.0; 2];
            self.modifiers = Modifiers::default();
            self.cursor = None;
            self.gamepads.stop_vibration();
            self.reset_gamepads = true;
            self.pending.push((CanvasEvent::FocusLost, None));
            canvas.apply_native_frame(app, std::mem::take(&mut self.pending), 0.0, &[], None, |_, _| {})?;
        }
        Ok(())
    }

    pub fn handle(&mut self, window: &Window, canvas: &mut PlayerCanvas, app: &mut App, event: WindowEvent) -> Result<(), String> {
        self.route_window_event(Some(window), canvas, app, event)
    }

    fn route_window_event(&mut self, window: Option<&Window>, canvas: &mut PlayerCanvas, app: &mut App, event: WindowEvent) -> Result<(), String> {
        let window_id = window.map_or(0, |window| u64::from(window.id()));
        let event = match event {
            WindowEvent::Focused(focused) => {
                self.change_focus(canvas, app, focused)?;
                if !focused {
                    self.touches.cancel_window(window_id, 0);
                    self.sync_window_state(window, app);
                }
                return Ok(());
            }
            WindowEvent::KeyboardInput { event, is_synthetic, .. } => {
                self.queue_keyboard(event.physical_key, event.state.is_pressed(), event.repeat, event.text.as_deref(), is_synthetic);
                return Ok(());
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => CanvasEvent::Dpi(scale_factor as f32),
            WindowEvent::Resized(size) => {
                let (view_id, slot) = self.touch_view.get_or_insert_with(|| (canvas.view_id(), canvas.target_size()));
                let next = [size.width, size.height];
                if next.contains(&0) != slot.contains(&0) {
                    *view_id = view_id.checked_add(1).expect("Player Canvas view ID exhausted");
                    self.touches.cancel_window(window_id, 0);
                }
                *slot = next;
                CanvasEvent::Resize(size.width, size.height)
            }
            _ if !self.focused => return Ok(()),
            WindowEvent::Touch(touch) => {
                let phase = match touch.phase {
                    TouchPhase::Started => CanvasTouchPhase::Down,
                    TouchPhase::Moved => CanvasTouchPhase::Move,
                    TouchPhase::Ended => CanvasTouchPhase::Up,
                    TouchPhase::Cancelled => CanvasTouchPhase::Cancel,
                };
                let position = [touch.location.x as f32, touch.location.y as f32];
                let (view_id, size) = self.touch_view.unwrap_or_else(|| (canvas.view_id(), canvas.target_size()));
                let inside = position.into_iter().zip(size).all(|(point, extent)| (0.0..extent as f32).contains(&point));
                let key = CanvasTouchKey { window: window_id, device: touch.device_id, raw_id: touch.id.into() };
                let Some(event) = self.touches.ingest(key, phase, Some(position), 0, inside.then_some(view_id)) else { return Ok(()); };
                CanvasEvent::Touch(event)
            }
            WindowEvent::CursorMoved { .. } | WindowEvent::CursorEntered { .. } | WindowEvent::CursorLeft { .. } if self.locked => return Ok(()),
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
                if self.locked { CanvasEvent::MouseButton(button, pressed) }
                else { CanvasEvent::Pointer(if pressed { PointerAction::Press(button) } else { PointerAction::Release(button) }, self.cursor) }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let delta = match delta {
                    MouseScrollDelta::LineDelta(x, y) => CanvasWheelDelta::Lines([x, y]),
                    MouseScrollDelta::PixelDelta(pos) => CanvasWheelDelta::PhysicalPixels([pos.x as f32, pos.y as f32]),
                };
                if self.locked {
                    let (CanvasWheelDelta::Lines(axes) | CanvasWheelDelta::PhysicalPixels(axes)) = delta;
                    for (axis, value) in self.locked_wheel.iter_mut().zip(axes) { *axis += value; }
                    return Ok(());
                }
                let Some(position) = self.cursor else { return Ok(()); };
                CanvasEvent::Wheel { position, delta, shift: self.modifiers.shift }
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = Modifiers::from_winit(modifiers.state());
                CanvasEvent::Modifiers(self.modifiers)
            }
            WindowEvent::Ime(event) => {
                if event == Ime::Enabled {
                    self.candidate_area = None;
                    self.sync_window_state(window, app);
                }
                let Some(event) = ime_event(&mut self.ime, self.focus, event) else { return Ok(()); };
                CanvasEvent::Ime(event)
            }
            _ => return Ok(()),
        };
        self.pending.push((event, None));
        Ok(())
    }

    fn queue_keyboard(&mut self, physical_key: PhysicalKey, pressed: bool, repeat: bool, text: Option<&str>, is_synthetic: bool) {
        if !self.focused || is_synthetic { return; }
        let text = pressed.then(|| printable_text(text, self.modifiers)).flatten();
        if let PhysicalKey::Code(key) = physical_key {
            let phase = if !pressed { KeyPhase::Up } else if repeat { KeyPhase::Repeat } else { KeyPhase::Down };
            self.pending.push((CanvasEvent::Key { key: KeyCode::from_winit(key), phase, modifiers: self.modifiers }, text));
        } else if let Some(text) = text {
            self.pending.push((CanvasEvent::Text(text), None));
        }
    }

    pub fn flush_frame(&mut self, window: &Window, canvas: &mut PlayerCanvas, app: &mut App, dt: f32,
        dispatch: impl FnOnce(&mut CanvasRuntime, &mut World)) -> Result<(), String>
    {
        self.flush_queued_frame(Some(window), canvas, app, dt, dispatch)
    }

    fn flush_queued_frame(&mut self, window: Option<&Window>, canvas: &mut PlayerCanvas, app: &mut App, dt: f32,
        dispatch: impl FnOnce(&mut CanvasRuntime, &mut World)) -> Result<(), String>
    {
        let events = std::mem::take(&mut self.pending);
        let paste = window.filter(|_| events.iter().any(|(event, _)| matches!(event, CanvasEvent::Key { key: KeyCode::V, phase: KeyPhase::Down, modifiers }
            if modifiers.ctrl && !modifiers.alt && !modifiers.super_key))).and_then(clipboard::read);
        self.pads.clear();
        if self.focused && window.is_some() {
            let samples = self.gamepads.poll();
            let neutral = me_platform::GamepadState::is_neutral;
            if std::mem::take(&mut self.reset_gamepads) {
                self.awaiting_neutral = samples.iter().filter(|(_, state)| state.connected && !neutral(state)).map(|(id, _)| *id).collect();
            }
            self.pads.extend(samples.iter().copied().filter(|(id, _)| !self.awaiting_neutral.contains(id)));
            self.awaiting_neutral.retain(|id| samples.iter().any(|(present, state)| present == id && state.connected && !neutral(state)));
        }
        if let Some(text) = canvas.apply_native_frame(app, events, dt, &self.pads, paste, dispatch)?
            && let Some(window) = window { clipboard::write(window, &text); }
        if self.locked && let Some(mut input) = app.world.get_resource_mut::<me_script::ScriptGameInput>() {
            input.add_cursor_delta(std::mem::take(&mut self.motion));
            input.add_wheel_delta(std::mem::take(&mut self.locked_wheel));
        }
        self.sync_window_state(window, app);
        Ok(())
    }

    pub fn sync_window(&mut self, window: &Window, app: &mut App) {
        if let Some(mut input) = app.world.get_resource_mut::<me_script::ScriptGameInput>() {
            for command in input.take_gamepad_vibration().filter(|_| self.focused) {
                self.gamepads.vibrate(command.id, command.low, command.high, std::time::Duration::from_millis(command.duration_ms.into()));
            }
        }
        self.sync_window_state(Some(window), app);
    }

    fn sync_window_state(&mut self, window: Option<&Window>, app: &App) {
        let canvas = app.world.resource::<CanvasRuntime>();
        let request = canvas.nav_ime_request(&app.world);
        let focus = if request.allowed && self.focused { canvas.focused_input() } else { None };
        if self.focus != focus {
            self.ime = ImeSession::default();
            self.candidate_area = None;
            if let Some(window) = window {
                if self.focus.is_some() { window.set_ime_allowed(false); }
                if focus.is_some() { window.set_ime_allowed(true); }
            }
            self.focus = focus;
        }
        let Some(window) = window else { return; };
        let lock = self.focused && focus.is_none() && app.world.get_resource::<me_script::ScriptGameInput>().is_some_and(|input| input.pointer_lock_requested());
        if self.locked != lock {
            if lock {
                // Win32 locks the current screen pixel, which may still be on another window after Alt+Tab.
                #[cfg(windows)]
                {
                    let size = window.inner_size();
                    let _ = window.set_cursor_position(winit::dpi::PhysicalPosition::new(size.width / 2, size.height / 2));
                }
                self.locked = window.set_cursor_grab(CursorGrabMode::Locked).or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined)).is_ok();
            } else {
                let _ = window.set_cursor_grab(CursorGrabMode::None);
                self.locked = false;
            }
            self.cursor = None;
            self.last_cursor = None;
            self.motion = [0.0; 2];
            self.locked_wheel = [0.0; 2];
            window.set_cursor_visible(!self.locked);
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
    use me_platform::action_eval::{ActionEvaluator, ActionPhase, ActionState};
    use me_platform::action_model::{ActionBindings, ActionDef, InputActionAsset, InputBinding, InputTrigger};
    use winit::{dpi::PhysicalPosition, event::{DeviceId, ElementState}, keyboard::{KeyCode as NativeKey, ModifiersState}};

    struct Probe {
        input: NativeCanvasInput,
        canvas: PlayerCanvas,
        app: App,
    }

    impl Probe {
        fn new(mut app: App) -> Self {
            let mut asset = InputActionAsset::builtin_default();
            for (name, button) in [("Middle", MouseButton::Middle), ("Back", MouseButton::Back), ("Forward", MouseButton::Forward)] {
                asset.maps[0].actions.push(ActionDef { name: name.into(), bindings: [InputBinding::new(InputTrigger::Mouse(button)), InputBinding::UNBOUND] });
            }
            let evaluator = ActionEvaluator::new(ActionBindings::new(asset).unwrap());
            app.world.insert_resource(me_script::ScriptActionState::new(evaluator, None));
            let canvas = PlayerCanvas::new(&mut app, 300, 180, 1.0, 4096).unwrap();
            canvas.refresh(&mut app);
            let mut probe = Self { input: NativeCanvasInput::default(), canvas, app };
            probe.event(WindowEvent::Focused(true));
            probe
        }

        fn event(&mut self, event: WindowEvent) {
            self.input.route_window_event(None, &mut self.canvas, &mut self.app, event).unwrap();
        }

        fn mouse(&mut self, button: NativeButton, state: ElementState) {
            self.event(WindowEvent::MouseInput { device_id: DeviceId::dummy(), state, button });
        }

        fn touch(&mut self, id: u64, phase: TouchPhase, x: f64, y: f64) {
            self.event(WindowEvent::Touch(winit::event::Touch { device_id: DeviceId::dummy(), phase, location: PhysicalPosition::new(x, y), force: None, id }));
        }

        fn key(&mut self, key: NativeKey, pressed: bool, repeat: bool, text: Option<&str>) {
            self.input.queue_keyboard(PhysicalKey::Code(key), pressed, repeat, text, false);
        }

        fn flush(&mut self) {
            self.input.flush_queued_frame(None, &mut self.canvas, &mut self.app, 0.0, |_, _| {}).unwrap();
        }

        fn actions(&self) -> &ActionEvaluator {
            self.app.world.resource::<me_script::ScriptActionState>().evaluator()
        }

        fn expect(&mut self, events: &[(&str, ActionPhase)], pressed: &[&str]) {
            let actions = self.actions();
            assert_eq!(actions.events().iter().map(|event| (event.action_id.as_str(), event.phase)).collect::<Vec<_>>(), events);
            assert_eq!(actions.pressed_actions().collect::<Vec<_>>(), pressed);
            assert!(self.canvas.tick_fixed(&mut self.app));
        }
    }

    #[test]
    fn locked_mouse_uses_relative_motion_and_keeps_action_buttons() {
        let mut probe = Probe::new(crate::build_app(std::path::Path::new("."), None, None).unwrap());
        probe.input.locked = true;
        probe.input.relative_motion(9.0, -6.0);
        probe.input.relative_motion(2.0, 1.0);
        probe.event(WindowEvent::CursorMoved { device_id: DeviceId::dummy(), position: PhysicalPosition::new(250.0, 150.0) });
        assert_eq!(probe.input.motion, [11.0, -5.0]);
        assert!(probe.input.cursor.is_none());
        probe.mouse(NativeButton::Left, ElementState::Pressed);
        probe.flush();
        probe.expect(&[("Gameplay/PrimaryFire", ActionPhase::Started)], &["Gameplay/PrimaryFire"]);
        probe.event(WindowEvent::Focused(false));
        probe.input.relative_motion(7.0, 3.0);
        assert_eq!(probe.input.motion, [0.0; 2]);
    }

    #[test]
    fn offscreen_window_mouse_press_and_release_routes_five_buttons() {
        use ActionPhase::{Released, Started};
        let mut probe = Probe::new(crate::build_app(std::path::Path::new("."), None, None).unwrap());
        probe.event(WindowEvent::CursorMoved { device_id: DeviceId::dummy(), position: PhysicalPosition::new(250.0, 150.0) });
        for (button, action) in [
            (NativeButton::Left, "Gameplay/PrimaryFire"), (NativeButton::Right, "Gameplay/SecondaryAction"),
            (NativeButton::Middle, "Gameplay/Middle"), (NativeButton::Back, "Gameplay/Back"), (NativeButton::Forward, "Gameplay/Forward"),
        ] {
            probe.mouse(button, ElementState::Pressed);
            probe.flush();
            probe.expect(&[(action, Started)], &[action]);
            probe.mouse(button, ElementState::Released);
            probe.flush();
            assert_eq!(probe.actions().state(action), Some(ActionState { just_released: true, ..Default::default() }));
            probe.expect(&[(action, Released)], &[]);
            println!("Player native mouse {button:?}: Started / Released");
        }
    }

    #[test]
    fn offscreen_window_touch_recycles_contacts_without_mouse_edges() {
        use me_ui_bridge::{CanvasGameTouches, CanvasTouchPhase};
        let mut probe = Probe::new(crate::build_app(std::path::Path::new("."), None, None).unwrap());
        probe.touch(0, TouchPhase::Started, 0.0, 0.0);
        probe.touch(9, TouchPhase::Started, 20.0, 20.0);
        probe.touch(0, TouchPhase::Started, 30.0, 30.0);
        probe.event(WindowEvent::Focused(false));
        assert_eq!(probe.input.touches.active_count(), 0);
        let game = probe.app.world.resource::<CanvasGameTouches>();
        let got = game.edges().iter().map(|event| (event.phase, event.raw_id, event.sample.pointer_id)).collect::<Vec<_>>();
        let [(CanvasTouchPhase::Down, 0, a), (CanvasTouchPhase::Down, 9, b), (CanvasTouchPhase::Cancel, 0, ca), (CanvasTouchPhase::Cancel, 9, cb)] = got.as_slice() else {
            panic!("unexpected native touch sequence: {got:?}");
        };
        assert!(*a > 0 && *b > *a && a == ca && b == cb);
        assert_eq!(game.held().count(), 0);
        assert!(probe.actions().events().is_empty());
        assert_eq!(probe.app.world.resource::<crate::canvas_input::GameInputState>().keyboard_pointer.mouse_buttons_down().count(), 0);
        let old_id = *a;
        assert!(probe.canvas.tick_fixed(&mut probe.app));

        probe.event(WindowEvent::Focused(true));
        probe.touch(0, TouchPhase::Ended, 25.0, 25.0);
        probe.touch(0, TouchPhase::Started, 25.0, 25.0);
        probe.touch(0, TouchPhase::Ended, 25.0, 25.0);
        probe.flush();
        let game = probe.app.world.resource::<CanvasGameTouches>();
        let [down, up] = game.edges() else { panic!("expected one fresh native touch tap"); };
        assert_eq!((down.phase, up.phase), (CanvasTouchPhase::Down, CanvasTouchPhase::Up));
        assert!(down.sample.pointer_id > old_id);
        assert_eq!(down.sample.pointer_id, up.sample.pointer_id);
        assert!(probe.actions().events().is_empty());
    }

    #[test]
    fn offscreen_window_focus_cancels_keyboard_and_requires_a_fresh_press() {
        use ActionPhase::{Canceled, Released, Started};
        const JUMP: &str = "Gameplay/Jump";
        let mut probe = Probe::new(crate::build_app(std::path::Path::new("."), None, None).unwrap());
        probe.key(NativeKey::Space, true, false, None);
        probe.flush();
        probe.expect(&[(JUMP, Started)], &[JUMP]);
        probe.key(NativeKey::Space, true, true, None);
        probe.flush();
        probe.expect(&[], &[JUMP]);
        probe.event(WindowEvent::ModifiersChanged(ModifiersState::SHIFT.into()));
        assert!(probe.input.modifiers.shift);
        probe.event(WindowEvent::Focused(false));
        assert_eq!(probe.actions().state(JUMP), Some(ActionState { just_canceled: true, ..Default::default() }));
        let physical = &probe.app.world.resource::<crate::canvas_input::GameInputState>().keyboard_pointer;
        assert_eq!(physical.keys_down().count(), 0);
        assert_eq!(physical.mouse_buttons_down().count(), 0);
        assert_eq!(probe.input.modifiers, Modifiers::default());
        probe.expect(&[(JUMP, Canceled)], &[]);

        probe.key(NativeKey::Space, true, false, None);
        probe.mouse(NativeButton::Right, ElementState::Pressed);
        assert!(probe.input.pending.is_empty());
        probe.flush();
        probe.expect(&[], &[]);
        probe.event(WindowEvent::Focused(true));
        probe.key(NativeKey::Space, true, true, None);
        probe.flush();
        probe.expect(&[], &[]);
        probe.key(NativeKey::Space, false, false, None);
        probe.flush();
        probe.expect(&[], &[]);
        probe.input.queue_keyboard(PhysicalKey::Code(NativeKey::Space), true, false, None, true);
        assert!(probe.input.pending.is_empty());
        probe.key(NativeKey::Space, true, false, None);
        probe.flush();
        probe.expect(&[(JUMP, Started)], &[JUMP]);
        probe.key(NativeKey::Space, false, false, None);
        probe.flush();
        probe.expect(&[(JUMP, Released)], &[]);
        println!("Player native keyboard/focus: repeat suppressed, Canceled, unfocused/synthetic input ignored, fresh Started / Released");
    }

    #[test]
    fn offscreen_window_ime_preedit_and_commit_mask_keyboard_actions() {
        use ActionPhase::{Canceled, Released, Started};
        use me_ecs::ParentEntity;
        use me_scene::{CanvasScaleMode, CanvasScaler, RectTransform, UiCanvas, UiInputField};
        const MOVE: &str = "Gameplay/MoveRight";
        let mut app = crate::build_app(std::path::Path::new("."), None, None).unwrap();
        let root = app.world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
        let chat = app.world.spawn((ParentEntity(root), RectTransform { size_delta: [120.0, 40.0], ..Default::default() }, UiInputField::default())).id();
        let mut probe = Probe::new(app);
        probe.key(NativeKey::KeyD, true, false, None);
        probe.flush();
        probe.expect(&[(MOVE, Started)], &[MOVE]);
        probe.event(WindowEvent::CursorMoved { device_id: DeviceId::dummy(), position: PhysicalPosition::new(150.0, 90.0) });
        probe.mouse(NativeButton::Left, ElementState::Pressed);
        probe.mouse(NativeButton::Left, ElementState::Released);
        probe.flush();
        assert_eq!(probe.input.focus, Some(chat));
        assert_eq!(probe.actions().state(MOVE), Some(ActionState { just_canceled: true, ..Default::default() }));
        probe.expect(&[(MOVE, Canceled)], &[]);

        probe.event(WindowEvent::Ime(Ime::Enabled));
        probe.key(NativeKey::Space, true, false, Some(" "));
        probe.key(NativeKey::Space, false, false, None);
        probe.event(WindowEvent::Ime(Ime::Preedit("ni".into(), Some((0, 2)))));
        probe.flush();
        let runtime = probe.app.world.resource::<CanvasRuntime>();
        assert_eq!(runtime.focused_input(), Some(chat));
        assert!(runtime.input_is_composing());
        assert_eq!(probe.app.world.get::<UiInputField>(chat).unwrap().text, " ");
        probe.expect(&[], &[]);

        probe.event(WindowEvent::Ime(Ime::Commit("你好".into())));
        probe.key(NativeKey::Escape, true, false, None);
        probe.key(NativeKey::Escape, false, false, None);
        probe.flush();
        let runtime = probe.app.world.resource::<CanvasRuntime>();
        assert_eq!(runtime.focused_input(), None);
        assert_eq!(runtime.focused_entity(), None);
        assert_eq!(probe.input.focus, None);
        assert!(!runtime.input_is_composing());
        assert_eq!(probe.app.world.get::<UiInputField>(chat).unwrap().text, " 你好");
        probe.expect(&[], &[]);

        probe.key(NativeKey::KeyD, true, true, None);
        probe.flush();
        probe.expect(&[], &[]);
        probe.key(NativeKey::KeyD, false, false, None);
        probe.key(NativeKey::Space, true, false, None);
        probe.flush();
        probe.expect(&[("Gameplay/Jump", Started)], &["Gameplay/Jump"]);
        probe.key(NativeKey::Space, false, false, None);
        probe.key(NativeKey::KeyD, true, false, None);
        probe.flush();
        probe.expect(&[("Gameplay/Jump", Released), (MOVE, Started)], &[MOVE]);
        println!("Player native IME: MoveRight Canceled, preedit active, committed text and Escape unfocus, Jump/Pause masked, fresh Down recovers");
    }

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
