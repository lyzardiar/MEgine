//! Editor Game host for the shared Canvas navigation state machine.

#[cfg(test)]
mod tests;

use crate::controls::EditorInputController;
use crate::game_input::{GameInput, GameInputState};
use crate::keyboard::EditorKeyInput;
use crate::state::{EditorState, FocusPanel};
use me_app::App;
use me_platform::{GamepadButton, GamepadId, GamepadState, InputState, KeyCode, Modifiers, MouseButton};
use me_ui_bridge::canvas_replay::{CanvasEvent, KeyPhase};
use me_ui_bridge::input_actions::CanvasActionFeedback;
use me_ui_bridge::{CanvasCancelSource, CanvasNavConsumption, CanvasNavInput, CanvasNavOutput, CanvasRuntime};
use winit::keyboard::KeyCode as NativeKey;
use winit::window::Window;

impl EditorInputController {
    pub(crate) fn route_captured_game_key(&mut self, input: EditorKeyInput<'_>, modifiers: Modifiers, state: &mut EditorState, app: &mut App) -> bool {
        let EditorKeyInput { code, pressed, repeat, .. } = input;
        let Modifiers { ctrl, shift, alt, super_key } = modifiers;
        state.sync_game_action_gate(app);
        let game_owned = state.game_capture_owned();
        let phase = if !pressed { KeyPhase::Up } else if repeat { KeyPhase::Repeat } else { KeyPhase::Down };
        let event = code.map(|code| CanvasEvent::Key { key: KeyCode::from_winit(code), phase, modifiers });
        if !game_owned && let Some(code) = code {
            state.game_input.actions.event(&mut app.world, CanvasEvent::Key { key: KeyCode::from_winit(code), phase, modifiers }, true, |_, _| CanvasActionFeedback::default());
        }
        if let Some(code) = code {
            let was_game_key = state.game_input.held_keys.contains(&code);
            if !pressed || !repeat { state.game_input.held_keys.remove(&code); }
            if code == NativeKey::Tab && !pressed { state.game_input.canvas_tab_shift = None; }
            if !game_owned && was_game_key && (!pressed || repeat) { return true; }
        }
        if game_owned {
            // Resolve earlier pointer movement before Escape can cancel its drag.
            if state.game_captured() && pressed && !repeat && code == Some(NativeKey::Escape) && !state.game_input.pointer.is_empty() {
                state.flush_game_pointer(app);
                if !state.game_captured() {
                    if let Some(event) = event { state.game_input.actions.event(&mut app.world, event, true, |_, _| Default::default()); }
                    return true;
                }
            }
            let editing = state.game_editing(app);
            let listening = state.game_input.actions.listening(&app.world);
            let plain_escape = code == Some(NativeKey::Escape) && !shift && !ctrl && !alt && !super_key;
            let conflict_escape = plain_escape && state.game_input.actions.conflict_owns_escape(&app.world);
            if pressed && !repeat && let Some(code) = code {
                use crate::external_project_ui::Shortcut;
                let prefs = &state.external_projects.preferences;
                let shortcut = prefs.shortcut(code, self.modifiers);
                let playback = shortcut == Some(Shortcut::Play)
                    || (prefs.is_default(Shortcut::Play) || shift || alt) && crate::keyboard::playback_shortcut(code, modifiers);
                let panel = ctrl && matches!(code, NativeKey::Digit1 | NativeKey::Digit2 | NativeKey::Digit3 | NativeKey::Digit4 | NativeKey::Digit5 | NativeKey::Digit8);
                let maximize = !editing && !listening && (shortcut == Some(Shortcut::Maximize)
                    || prefs.is_default(Shortcut::Maximize) && shift && !ctrl && !alt && !super_key && code == NativeKey::Space);
                if playback || panel || maximize {
                    if let Some(event) = event { state.game_input.actions.event(&mut app.world, event, true, |_, _| CanvasActionFeedback::default()); }
                    if playback && editing { state.end_game_editing(app); }
                    self.handle_global_shortcut(code, state, app);
                    self.editor_shortcut_keys.insert(code);
                    state.sync_game_lifecycle(app);
                    return true;
                }
                if code == NativeKey::Escape && !editing && !listening && !conflict_escape && self.dismiss_editor_escape(state, app) {
                    self.editor_shortcut_keys.insert(code);
                    return true;
                }
                if plain_escape && !listening && !conflict_escape && !state.game_captured() {
                    // A paused Game still owns capture, but has no Canvas input pass to release it.
                    if let Some(event) = event { state.game_input.actions.event(&mut app.world, event, true, |_, _| Default::default()); }
                    state.release_game_input();
                    state.flush_game_pointer(app);
                    self.editor_shortcut_keys.insert(code);
                    return true;
                }
                state.game_input.held_keys.insert(code);
            }
            if listening || conflict_escape || !state.game_captured() {
                if let Some(event) = event {
                    state.game_input.actions.event(&mut app.world, event, false, |_, _| CanvasActionFeedback::default());
                }
                return true;
            }
            if state.game_captured() {
                if editing && pressed && code == Some(NativeKey::Escape) && !state.game_input.platform.ime.committed.is_empty() {
                    // Keep the commit delivered before Escape and return keyboard focus to Game.
                    state.publish_game_input(app, 0.0, true, None, |_, _, _, _| {});
                    app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.set_input_focus(world, None));
                    if let Some(event) = event { state.game_input.actions.event(&mut app.world, event, true, |_, _| Default::default()); }
                    self.editor_shortcut_keys.insert(NativeKey::Escape);
                    return true;
                }
                if let Some(event) = event.filter(|_| state.game_input.actions.running()) { state.game_input.actions.pending_keys.push(event); }
                state.game_input.record_key(input, modifiers, editing);
            }
            return true;
        }
        false
    }
}

impl EditorState {
    pub(crate) fn game_live(&self) -> bool { self.is_playing && !self.external_projects.active() && !self.is_paused && self.code.debugger.paused.is_none() && !self.tools.frame_dbg.frozen(2) }

    pub(crate) fn game_captured(&self) -> bool { self.game_live() && self.game_capture_owned() }

    pub(crate) fn game_capture_owned(&self) -> bool {
        self.game_input.captured && self.focus_panel == FocusPanel::Game && self.active_modal == crate::state::ActiveModal::None
    }

    pub(crate) fn game_editing(&self, app: &App) -> bool {
        let canvas = app.world.resource::<CanvasRuntime>();
        self.game_captured() && (canvas.focused_input().is_some() || canvas.input_is_composing())
    }

    pub(crate) fn sync_game_action_gate(&mut self, app: &mut App) {
        let captured = self.game_captured();
        self.game_input.actions.set_enabled(&mut app.world, captured);
        if captured && self.game_input.actions.listening(&app.world) {
            // Rebinding takes physical ups away from the raw Game snapshot. Cancel
            // prior holds here, without synthesizing submit/release edges.
            self.game_input.platform.clear_all_holds();
            self.game_input.clear_key_and_mouse_frame();
            self.game_input.canvas_tab_shift = None;
            for event in std::mem::take(&mut self.game_input.actions.pending_keys) {
                self.game_input.actions.event(&mut app.world, event, true, |_, _| Default::default());
            }
        }
    }

    pub(crate) fn flush_game_action_save(&mut self, app: &mut App) {
        if let Err(error) = crate::game_actions::flush_save(app) { self.log("WARN", error.to_string()); }
    }

    pub(crate) fn game_modifiers(&mut self, app: &mut App, modifiers: Modifiers) {
        self.game_input.actions.modifiers = modifiers;
        if self.game_capture_owned() { self.game_input.platform.modifiers = modifiers; }
        if let Some(shift) = &mut self.game_input.canvas_tab_shift { *shift = modifiers.shift; }
        let event = CanvasEvent::Modifiers(modifiers);
        if !self.game_input.actions.pending_keys.is_empty() {
            self.game_input.actions.pending_keys.push(event);
            return;
        }
        self.game_input.actions.event(&mut app.world, event, false, |world, _| {
            CanvasActionFeedback::from_canvas(world.resource::<CanvasRuntime>(), false, Default::default())
        });
    }

    pub(crate) fn sync_game_lifecycle(&mut self, app: &mut App) {
        if self.game_input.captured && (!self.game_capture_owned() || !self.dock.is_tab_active("game_view")) { self.release_game_input(); }
        let frozen = self.sync_particle_play_pause();
        let ordinary_pause = self.is_paused && self.code.debugger.paused.is_none() && !self.tools.frame_dbg.frozen(2);
        if (frozen || self.game_input.frozen) && (!ordinary_pause || self.game_input.actions.listening(&app.world)) {
            self.game_input.canvas_tab_shift = None;
        }
        if frozen && !self.game_input.frozen {
            self.game_input.clear_frozen_input();
            self.game_input.routed_mouse_buttons.clear();
            me_ui_bridge::cancel_game_touches(&mut app.world, 0);
            *app.world.resource_mut::<GameInputState>() = GameInputState::default();
        }
        if frozen != self.game_input.frozen {
            self.game_input.frozen = frozen;
            self.play_clock = None;
            set_nav_paused(app, frozen);
        }
        if self.is_playing && let Some(paused) = &mut self.play_audio_paused && *paused != frozen {
            *paused = frozen;
            crate::state::audio::lifecycle(app, crate::state::audio::Lifecycle::Pause(frozen));
        }
        self.sync_game_action_gate(app);
    }

    pub(crate) fn end_game_editing(&mut self, app: &mut App) {
        self.game_input.clear_pending_text();
        app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.end_nav_editing(world));
    }

    pub(crate) fn flush_game_input(&mut self, app: &mut App) { self.flush_game_input_frame(app, 0.0, &[], None); }

    pub(crate) fn flush_game_input_frame(&mut self, app: &mut App, dt: f32, pads: &[(GamepadId, GamepadState)], window: Option<&Window>) {
        self.flush_game_input_frame_with(app, dt, pads, window, |_, _, _, _| {});
    }

    pub(crate) fn flush_game_input_frame_with(&mut self, app: &mut App, dt: f32, pads: &[(GamepadId, GamepadState)], window: Option<&Window>,
        dispatch: impl FnOnce(&Self, &mut CanvasRuntime, &mut me_ecs::World, &CanvasNavOutput),
    ) {
        self.game_input.gamepads.clear();
        self.game_input.gamepads.extend_from_slice(pads);
        use crate::profiler_cpu::{Scope, measure};
        measure(Scope::Pointer, || self.flush_game_pointer(app));
        measure(Scope::PublishInput, || self.publish_game_input(app, dt, self.game_captured(), window, dispatch));
        self.game_input.actions.finish();
    }

    pub(crate) fn flush_game_step(&mut self, app: &mut App, dt: f32) {
        self.flush_game_pointer(app);
        let captured = self.game_capture_owned() && !self.tools.frame_dbg.frozen(2);
        if captured { set_nav_paused(app, false); }
        self.publish_game_input(app, dt, captured, None, |_, _, _, _| {});
        if captured { set_nav_paused(app, true); }
        self.game_input.actions.finish();
    }

    pub(crate) fn publish_game_input(&mut self, app: &mut App, dt: f32, captured: bool, window: Option<&Window>,
        dispatch: impl FnOnce(&Self, &mut CanvasRuntime, &mut me_ecs::World, &CanvasNavOutput),
    ) {
        let mut snapshot = GameInputState::default();
        if captured {
            if app.world.get_resource::<crate::game_input::GameScreenPlan>().is_some_and(|plan| plan.0.is_some())
                || me_ui_bridge::CanvasScreenPresentation::is_configured(&mut app.world)
            { self.refresh_canvas_reference(app); }
            let mut input = self.game_input.nav_frame(dt);
            // A manual Step samples the previously consumed Tab hold without a new key edge.
            if self.is_paused && self.game_input.frozen && let Some(shift) = self.game_input.canvas_tab_shift {
                input.keys_down.push(KeyCode::Tab);
                input.modifiers.shift = shift;
            }
            if input.modifiers.ctrl && input.keys_just_pressed.contains(&KeyCode::V)
                && app.world.resource::<CanvasRuntime>().nav_ime_request(&app.world).allowed
                && !app.world.resource::<CanvasRuntime>().input_is_composing()
            {
                input.clipboard = window.and_then(me_platform::clipboard::read);
            }
            let editing = self.game_editing(app);
            let escape = input.keys_just_pressed.contains(&KeyCode::Escape);
            let output = app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| {
                let mut output = canvas.route_nav_input_with_a11y(world, &input, |canvas, world, output| dispatch(self, canvas, world, output));
                if escape && output.cancel_consumed {
                    output.consumption.keys.insert(KeyCode::Escape);
                    // Once Escape ends text editing, return the next key to Game instead of leaving a Canvas submit target.
                    if editing && canvas.focused_input().is_none() { canvas.set_input_focus(world, None); }
                }
                output
            });
            if !self.game_input.frozen {
                self.game_input.canvas_tab_shift = (input.keys_down.contains(&KeyCode::Tab) && output.consumption.keys.contains(&KeyCode::Tab))
                    .then_some(self.game_input.platform.modifiers.shift);
            }
            let mut feedback = CanvasActionFeedback::from_canvas(app.world.resource::<CanvasRuntime>(), false, output.consumption.clone());
            feedback.text_editing |= editing;
            if output.canvas_cancel == Some(CanvasCancelSource::Escape) { feedback.nav.keys.insert(KeyCode::Escape); }
            self.game_input.actions.finish_keys(&mut app.world, &feedback);
            self.log_canvas_diagnostics(app);
            for click in output.clicks.iter().copied() { self.log_canvas_click(app, click); }
            if let (Some(window), Some(text)) = (window, output.clipboard) { me_platform::clipboard::write(window, &text); }
            for diagnostic in output.diagnostics {
                let name = entity_name(app, diagnostic.entity);
                if let Some(direction) = diagnostic.direction {
                    self.log("WARN", format!("Canvas nav-missing: entity={name:?} dir={direction:?} target_id={}", diagnostic.stable_id));
                } else {
                    self.log("WARN", format!("Canvas first-selected invalid: entity={name:?} target_id={} issue={:?}", diagnostic.stable_id, diagnostic.issue));
                }
            }
            if output.layout_changed && let Some(view) = app.world.resource::<CanvasRuntime>().frame().view() {
                self.sync_game_slot(app, view.viewport.window_slot);
            }
            if output.canvas_cancel == Some(CanvasCancelSource::Escape) && !output.cancel_consumed {
                self.release_game_input();
                self.flush_game_pointer(app);
            }
            if self.game_capture_owned() && !output.consumption.blocked {
                snapshot = self.game_input.filtered_snapshot(&output.consumption);
            }
        } else {
            let mut output = CanvasNavOutput::default();
            output.consumption.blocked = true;
            app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| dispatch(self, &mut canvas, world, &output));
        }
        if !self.game_capture_owned() || !captured {
            if let Some(mut input) = app.world.get_resource_mut::<me_script::ScriptGameInput>() { *input = Default::default(); }
        }
        let mut published = app.world.resource_mut::<GameInputState>();
        published.0 = snapshot.0;
        published.1 = snapshot.1;
        // The runner publishes the IME caret once, in the focused client's physical coordinates.
        self.game_input.finish_input_frame();
    }
}

fn set_nav_paused(app: &mut App, paused: bool) {
    app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| { canvas.set_nav_paused_with_world(world, paused); });
}

fn entity_name(app: &App, entity: me_ecs::Entity) -> &str {
    app.world.get::<me_scene::SceneName>(entity).map_or("<unnamed>", |name| name.0.as_str())
}

pub(crate) fn game_focus_label(app: &App) -> String {
    let canvas = app.world.resource::<CanvasRuntime>();
    canvas.focused_entity().map_or_else(|| "Focus: None".into(), |entity| format!("Focus: {} ({:?})", entity_name(app, entity), canvas.focus_state()))
}

impl GameInput {
    pub(crate) fn record_key(&mut self, input: EditorKeyInput<'_>, modifiers: Modifiers, accept_repeat_text: bool) {
        let EditorKeyInput { code, pressed, repeat, text } = input;
        self.platform.modifiers = modifiers;
        let key = code.map(KeyCode::from_winit);
        if let Some(key) = key {
            let held = self.platform.is_key_down(key);
            if repeat && !held { return; }
            if pressed && !repeat && !held && !self.key_presses.contains(&key) {
                self.key_presses.push(key);
                if !matches!(key, KeyCode::ShiftLeft | KeyCode::ShiftRight | KeyCode::ControlLeft | KeyCode::ControlRight | KeyCode::AltLeft | KeyCode::AltRight) {
                    self.key_modifiers = Some(modifiers);
                }
            }
            self.platform.set_key_event(key, pressed, repeat);
        }
        if pressed && (!repeat || accept_repeat_text) && !modifiers.ctrl && !modifiers.alt && !modifiers.super_key && let Some(text) = text {
            let start = self.platform.typed_chars.len();
            self.platform.typed_chars.extend(text.chars().filter(|ch| !ch.is_control()));
            let end = self.platform.typed_chars.len();
            if end > start { self.typed_samples.push((key, start..end)); }
        }
    }

    fn nav_frame(&mut self, dt: f32) -> CanvasNavInput {
        let mut frame = CanvasNavInput {
            unscaled_dt_sec: dt, modifiers: self.key_modifiers.unwrap_or(self.platform.modifiers),
            keys_down: self.platform.keys_down().collect(), keys_just_pressed: std::mem::take(&mut self.key_presses),
            keys_just_released: self.platform.keys_just_released().collect(),
            typed_chars: self.platform.typed_chars.clone(), ime_committed: self.platform.ime.committed.clone(),
            gamepads: self.gamepads.clone(), publish_devices: true,
            pointer: Some(self.script_pointer()),
            ..Default::default()
        };
        self.take_game_ime(&mut frame);
        frame
    }

    fn filtered_snapshot(&self, consumed: &CanvasNavConsumption) -> GameInputState {
        let mut platform = self.copy_buttons(|key| !consumed.consumes_key(key), |button| !self.hidden_mouse_releases.contains(&button) || self.platform.is_mouse_down(button));
        platform.cursor_delta = self.platform.cursor_delta;
        platform.scroll_delta = self.platform.scroll_delta;
        if !consumed.typed_chars {
            for (key, range) in &self.typed_samples {
                if key.is_none_or(|key| !consumed.consumes_key(key)) { platform.typed_chars.push_str(&self.platform.typed_chars[range.clone()]); }
            }
        }
        if !consumed.ime { platform.ime.clone_from(&self.platform.ime); }
        let mut pads: Vec<_> = self.gamepads.iter().copied().filter(|(id, _)| !consumed.hides_gamepad(*id)).collect();
        for (id, pad) in &mut pads {
            if let Some(buttons) = consumed.gamepad_buttons.get(id) {
                for button in PAD_BUTTONS.into_iter().filter(|&button| buttons.contains(button)) {
                    pad.pressed.remove(button);
                    pad.just_pressed.remove(button);
                    pad.just_released.remove(button);
                }
            }
            if consumed.consumes_left_stick(*id) { pad.left_stick = me_base::Vec2::ZERO; }
        }
        GameInputState(platform, pads)
    }

    fn clear_frozen_input(&mut self) {
        self.platform.clear_all_holds();
        self.cancel_touch_contacts();
        self.finish_input_frame();
        self.pointer.retain(|(action, _, _)| *action == me_ui::pointer::PointerAction::Cancel);
        self.last_hit = None;
    }

    fn finish_input_frame(&mut self) {
        self.platform.begin_frame();
        self.clear_key_and_mouse_frame();
        for (_, pad) in &mut self.gamepads { pad.begin_frame(); }
    }

    fn clear_key_and_mouse_frame(&mut self) {
        self.key_presses.clear();
        self.key_modifiers = None;
        self.typed_samples.clear();
        self.hidden_mouse_releases.clear();
        self.clear_pending_text();
    }

    /// Recreate only the admitted controls, preserving both edges of a within-frame tap.
    fn copy_buttons(&self, keep_key: impl Fn(KeyCode) -> bool, mouse_edge: impl Fn(MouseButton) -> bool) -> InputState {
        let raw = &self.platform;
        let keys = raw.keys_down().chain(raw.keys_just_released()).filter(|&key| keep_key(key));
        let mouse = raw.mouse_buttons_down().chain(raw.mouse_buttons_just_released()).filter(|&button| mouse_edge(button));
        let mut state = InputState::default();
        state.cursor_position = raw.cursor_position;
        state.modifiers = raw.modifiers;
        for key in keys.filter(|&key| !raw.is_key_just_pressed(key) || (raw.is_key_down(key) && raw.is_key_just_released(key))) { state.set_key(key, true); }
        for button in mouse.filter(|&button| !raw.is_mouse_just_pressed(button) || (raw.is_mouse_down(button) && raw.is_mouse_just_released(button))) { state.set_mouse_button(button, true); }
        state.begin_frame();
        for key in raw.keys_just_released().filter(|&key| keep_key(key) && (!raw.is_key_just_pressed(key) || raw.is_key_down(key))) { state.set_key(key, false); }
        for key in raw.keys_just_pressed().filter(|&key| keep_key(key)) { state.set_key(key, true); }
        for key in raw.keys_just_released().filter(|&key| keep_key(key) && raw.is_key_just_pressed(key) && !raw.is_key_down(key)) { state.set_key(key, false); }
        for button in raw.mouse_buttons_just_released().filter(|&button| mouse_edge(button) && (!raw.is_mouse_just_pressed(button) || raw.is_mouse_down(button))) { state.set_mouse_button(button, false); }
        for button in raw.mouse_buttons_just_pressed().filter(|&button| mouse_edge(button)) { state.set_mouse_button(button, true); }
        for button in raw.mouse_buttons_just_released().filter(|&button| mouse_edge(button) && raw.is_mouse_just_pressed(button) && !raw.is_mouse_down(button)) { state.set_mouse_button(button, false); }
        state
    }
}

const PAD_BUTTONS: [GamepadButton; 12] = {
    use GamepadButton::*;
    [South, East, West, North, DPadUp, DPadDown, DPadLeft, DPadRight, LeftShoulder, RightShoulder, Start, Select]
};
