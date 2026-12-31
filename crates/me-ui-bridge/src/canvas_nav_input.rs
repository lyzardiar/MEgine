//! Unified keyboard, gamepad and IME frame routing for Editor Game and Player.

use crate::canvas_focus::{self, FocusMove};
use crate::canvas_dropdown::DropdownNav;
use crate::canvas_slider::{SliderNavInput, slider_nav};
use crate::canvas_scrollbar_input::{CanvasScrollbarChangeSource, actionable_status, direction_step};
use crate::canvas_toggle::ToggleActivation;
use crate::{CanvasClick, CanvasFocusDiagnostic, CanvasFocusState, CanvasImeEvent, CanvasKeySample, CanvasRuntime, CanvasTextResult};
use bevy_ecs::prelude::*;
use me_platform::{DirectionRepeatState, GamepadButton, GamepadButtonSet, GamepadId, GamepadState, KeyCode, Modifiers, NavDirection, NavMove, NavMoveSet, StickCardinalState};
use me_scene::{UiButton, UiDropdown, UiInputField, UiCanvas, UiSlider, UiToggle};
use me_script::{ScriptCanvasState, ScriptGameInput, ScriptInputSample, call_canvas_input};
use std::collections::{HashMap, HashSet};
use std::time::Duration;
mod device_routes;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CanvasImeRequest {
    pub allowed: bool,
    /// Host-window physical pixels: x, y, width, height. The host applies its DPI conversion.
    pub cursor_area_px: Option<[f32; 4]>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CanvasNavInput {
    /// Real elapsed seconds, independent of simulation time scale.
    pub unscaled_dt_sec: f32,
    pub modifiers: Modifiers,
    pub keys_down: Vec<KeyCode>,
    /// First physical presses only. The host filters OS repeats and global shortcuts.
    pub keys_just_pressed: Vec<KeyCode>,
    pub keys_just_released: Vec<KeyCode>,
    pub typed_chars: String,
    /// Byte length of the typed prefix received before the first preedit update in this batch.
    pub typed_before_preedit: usize,
    /// None means no update. An empty preedit clears an active composition.
    pub ime_preedit: Option<(String, Option<(usize, usize)>)>,
    pub ime_committed: String,
    pub ime_disabled: bool,
    pub gamepads: Vec<(GamepadId, GamepadState)>,
    /// Hosts set this on the final sample, after ordered pointer and keyboard dispatch.
    pub publish_devices: bool,
    pub pointer: Option<me_script::ScriptPointerInput>,
    /// Clipboard contents supplied by the host for Paste.
    pub clipboard: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CanvasNavConsumption {
    /// All runtime input is gated by the view or lifecycle.
    pub blocked: bool,
    /// Apply to held state and both edges, including releases of previously consumed keys.
    pub keys: HashSet<KeyCode>,
    pub gamepad_buttons: HashMap<GamepadId, GamepadButtonSet>,
    pub left_sticks: HashSet<GamepadId>,
    pub hidden_gamepads: HashSet<GamepadId>,
    pub typed_chars: bool,
    pub ime: bool,
}

impl CanvasNavConsumption {
    pub fn consumes_key(&self, key: KeyCode) -> bool { self.blocked || self.keys.contains(&key) }

    pub fn consumes_gamepad_button(&self, id: GamepadId, button: GamepadButton) -> bool {
        self.hides_gamepad(id) || self.gamepad_buttons.get(&id).is_some_and(|buttons| buttons.contains(button))
    }

    pub fn consumes_left_stick(&self, id: GamepadId) -> bool { self.hides_gamepad(id) || self.left_sticks.contains(&id) }

    pub fn hides_gamepad(&self, id: GamepadId) -> bool { self.blocked || self.hidden_gamepads.contains(&id) }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CanvasCancelSource { Escape, GamepadEast(GamepadId) }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CanvasNavOutput {
    pub clicks: Vec<CanvasClick>,
    /// Re-extract the host presentation in this frame. Canvas layout already converged.
    pub layout_changed: bool,
    /// Escape leaves Game capture only if Canvas did not consume it.
    pub cancel_consumed: bool,
    /// Level 3 request. Player retains focus. Editor releases Game capture for Escape.
    pub canvas_cancel: Option<CanvasCancelSource>,
    pub ime_request: CanvasImeRequest,
    pub consumption: CanvasNavConsumption,
    pub focused_entity: Option<Entity>,
    pub focus_state: CanvasFocusState,
    pub diagnostics: Vec<CanvasFocusDiagnostic>,
    /// Clipboard write request (never provided for a password field).
    pub clipboard: Option<String>,
}

#[derive(Clone, Copy)]
enum SubmitSource { Key(KeyCode), GamepadSouth(GamepadId) }

#[derive(Clone, Copy)]
pub(crate) struct SubmitLatch {
    pub entity: Entity,
    source: SubmitSource,
}

#[derive(Default)]
pub(crate) struct CanvasNavState {
    pub paused: bool,
    pub submit: Option<SubmitLatch>,
    pub toggle_confirmed: Option<Entity>,
    pub layout_changed: bool,
    repeat: DirectionRepeatState,
    sticks: HashMap<GamepadId, StickCardinalState>,
    suppress_stick_edges: bool,
    owned: CanvasNavConsumption,
    rebind_pads: HashSet<GamepadId>,
    pub(crate) time: u64,
}

const SUBMIT_KEYS: [KeyCode; 3] = [KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space];
const DIRECTIONS: [(KeyCode, GamepadButton, NavMove); 4] = [
    (KeyCode::ArrowUp, GamepadButton::DPadUp, NavMove::Up),
    (KeyCode::ArrowDown, GamepadButton::DPadDown, NavMove::Down),
    (KeyCode::ArrowLeft, GamepadButton::DPadLeft, NavMove::Left),
    (KeyCode::ArrowRight, GamepadButton::DPadRight, NavMove::Right),
];
const PAD_BUTTONS: [GamepadButton; 12] = {
    use GamepadButton::*;
    [South, East, West, North, DPadUp, DPadDown, DPadLeft, DPadRight, LeftShoulder, RightShoulder, Start, Select]
};

impl CanvasNavState {
    pub fn clear_holds(&mut self) {
        self.repeat.reset();
        self.sticks.clear();
        self.submit = None;
        self.owned = CanvasNavConsumption::default();
        self.suppress_stick_edges = false;
    }

    fn take_ownership(&mut self, input: &CanvasNavInput, pads: &[(GamepadId, GamepadState)], consumed: &mut CanvasNavConsumption) {
        let owned = &mut self.owned;
        for &key in &owned.keys {
            if input.key_active(key) { consumed.keys.insert(key); }
        }
        owned.keys = consumed.keys.iter().copied().filter(|key| input.keys_down.contains(key)
            || (input.keys_just_pressed.contains(key) && !input.keys_just_released.contains(key))).collect();
        for &(id, state) in pads {
            let mask = consumed.gamepad_buttons.entry(id).or_default();
            let old = owned.gamepad_buttons.get(&id).copied().unwrap_or_default();
            let mut still_owned = GamepadButtonSet::EMPTY;
            for button in PAD_BUTTONS {
                if old.contains(button) && pad_active(state, button) { mask.insert(button); }
                if mask.contains(button) && state.connected && (state.pressed.contains(button)
                    || (state.just_pressed.contains(button) && !state.just_released.contains(button))) { still_owned.insert(button); }
            }
            owned.gamepad_buttons.insert(id, still_owned);
        }
        owned.gamepad_buttons.retain(|id, buttons| *buttons != GamepadButtonSet::EMPTY && pads.iter().any(|(present, _)| present == id));
        consumed.gamepad_buttons.retain(|_, buttons| *buttons != GamepadButtonSet::EMPTY);
    }
}

impl CanvasRuntime {
    /// Close the text session for host playback controls, keeping committed text and selection.
    pub fn end_nav_editing(&mut self, world: &mut World) {
        self.pointer_ended_edit |= self.input_is_composing();
        self.inputs.blur(world);
        self.inputs.refresh(&self.frame, world);
    }

    /// Freeze focus and repeat phase, cancel transient presses and discard preedit.
    /// For a host Step, resume, route one frame, then pause again.
    pub fn set_nav_paused(&mut self, world: &World, paused: bool) -> CanvasImeRequest {
        if self.nav.paused != paused { self.a11y_input_epoch += 1; }
        if paused && !self.nav.paused {
            self.cancel_pointer();
            self.nav.submit = None;
            self.nav.toggle_confirmed = None;
            self.inputs.cancel_preedit();
            self.inputs.refresh_visuals(&self.frame, world);
        }
        if self.nav.paused && !paused { self.nav.suppress_stick_edges = true; }
        self.standard.dropdown.set_paused(paused);
        self.nav.paused = paused;
        self.nav_ime_request(world)
    }

    pub fn set_nav_paused_with_world(&mut self, world: &mut World, paused: bool) -> CanvasImeRequest {
        self.set_nav_paused(world, paused);
        if self.restore_cancelled_sliders(world) && let Some(view) = self.frame.view() { self.relayout(world, view); }
        self.drag_drop.flush(&self.frame, world);
        self.nav_ime_request(world)
    }

    /// Also usable after a pointer, wheel, layout or lifecycle event with no navigation frame.
    pub fn nav_ime_request(&self, world: &World) -> CanvasImeRequest {
        let allowed = !self.nav.paused && self.focused_input().is_some_and(|entity| {
            self.frame().group_interactable(entity)
                && world.get::<UiInputField>(entity).is_some_and(|field| field.interactable && !field.read_only)
                && self.frame().clipped_screen_rect(entity).is_some()
        });
        let cursor_area_px = if allowed { self.ime_cursor_area(world).map(|rect| [rect.x, rect.y, rect.width, rect.height]) } else { None };
        CanvasImeRequest { allowed, cursor_area_px }
    }

    /// The host lays out first and routes queued pointer/wheel samples before calling once per input frame.
    pub fn route_nav_input(&mut self, world: &mut World, input: &CanvasNavInput) -> CanvasNavOutput {
        self.route_nav_input_with_a11y(world, input, |_, _, _| {})
    }

    /// Drain semantic actions after physical navigation/IME and before frame-end slider coalescing.
    /// The callback runs on blocked frames as well, so the host can reject already queued requests.
    pub fn route_nav_input_with_a11y(&mut self, world: &mut World, input: &CanvasNavInput,
        dispatch: impl FnOnce(&mut Self, &mut World, &CanvasNavOutput),
    ) -> CanvasNavOutput {
        self.begin_nav_frame();
        let output = self.route_nav_samples(world, input, dispatch);
        self.end_nav_frame();
        output
    }

    /// Start a frame for hosts that route ordered edges before the final input sample.
    pub fn begin_nav_frame(&mut self) {
        self.nav.toggle_confirmed = None;
    }

    /// Release confirmation history after the last physical and semantic samples in the frame.
    pub fn end_nav_frame(&mut self) {
        self.confirmed_this_tick.clear();
        self.semantic_confirmed_this_tick.clear();
    }

    /// Route samples within the current frame, retaining confirmations across its samples.
    pub fn route_nav_samples(&mut self, world: &mut World, input: &CanvasNavInput,
        dispatch: impl FnOnce(&mut Self, &mut World, &CanvasNavOutput),
    ) -> CanvasNavOutput {
        self.route_nav_samples_with_tooltip_dt(world, input, input.unscaled_dt_sec, dispatch)
    }

    pub fn route_nav_samples_with_tooltip_dt(&mut self, world: &mut World, input: &CanvasNavInput, tooltip_seconds: f32,
        dispatch: impl FnOnce(&mut Self, &mut World, &CanvasNavOutput),
    ) -> CanvasNavOutput {
        me_base::canvas_layout_probe::input_dispatch();
        self.refresh_sibling_order(world);
        let trigger_boundary = self.begin_trigger_input();
        let mut output = CanvasNavOutput::default();
        let gamepad_frame = input.publish_devices || !input.gamepads.is_empty();
        let raw_pads = &input.gamepads;
        let mut rebinding = false;
        let filtered;
        let input = if gamepad_frame {
            rebinding = self.nav.route_gamepad_rebind(world, raw_pads, &mut output.consumption);
            filtered = CanvasNavInput { gamepads: raw_pads.iter().copied().filter(|(id, _)| !output.consumption.hides_gamepad(*id)).collect(), ..input.clone() };
            &filtered
        } else { input };
        let end_revision = self.inputs.end_callback_revision;
        let pointer_clicked = std::mem::take(&mut self.pointer_clicked);
        let pointer_ended_edit = std::mem::take(&mut self.pointer_ended_edit);
        if self.nav.paused || self.frame().view().is_none_or(|view| !view.viewport.is_valid()) {
            output.consumption.blocked = true;
            output.consumption.typed_chars = true;
            output.consumption.ime = true;
            dispatch(self, world, &output);
        } else {
            let mut pads = input.gamepads.clone();
            me_base::sort::sort_unstable_by_key(&mut pads, |(id, _)| *id);
            self.nav.time = self.nav.time.wrapping_add(1);
            let view = self.frame().view().unwrap();
            self.sync_focus(world, view);
            let filtered;
            let effective = if pointer_ended_edit && input.has_ime_event() {
                output.consumption.ime = true;
                let mut clean = CanvasNavInput { ime_preedit: None, ime_committed: String::new(), ime_disabled: false, ..input.clone() };
                if !input.ime_committed.is_empty() || input.ime_preedit.is_some() {
                    // A late composition batch belongs to the previous receiver,
                    // including platform echoes of its text and confirmation key.
                    output.consumption.typed_chars = true;
                    clean.typed_chars.clear();
                    clean.keys_just_pressed.retain(|&key| {
                        if !matches!(key, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Escape) { return true; }
                        output.consumption.keys.insert(key);
                        output.cancel_consumed |= key == KeyCode::Escape;
                        false
                    });
                }
                filtered = clean;
                &filtered
            } else { input };
            let focus_before = self.focused_entity();
            self.route_nav_frame(world, effective, &pads, pointer_clicked, &mut output);
            if self.focused_entity() != focus_before { self.commit_pointer_focus(crate::MOUSE_POINTER_ID); }
            self.finish_trigger_boundary(world, trigger_boundary);
            dispatch(self, world, &output);
            let trigger_boundary = self.begin_trigger_input();
            if self.standard.playing && self.flush_standard_values(world) {
                self.refresh_after_nav_callback(world, true);
                output.layout_changed = true;
            }
            self.nav.take_ownership(input, &pads, &mut output.consumption);
            self.finish_trigger_boundary(world, trigger_boundary);
        }
        if gamepad_frame && !rebinding { device_routes::route_gamepad_actions(world, raw_pads, &output.consumption); }
        let touch = (input.publish_devices && !output.consumption.blocked).then(|| crate::canvas_touch_input::take_script_touches(world));
        if let Some(mut published) = world.get_resource_mut::<ScriptGameInput>() {
            if output.consumption.blocked { *published = ScriptGameInput::default(); }
            else {
                let sample = ScriptInputSample { touch, ..script_input(input, &output.consumption) };
                if gamepad_frame { published.submit(sample); } else { published.submit_keys(sample); }
            }
        }
        if self.inputs.end_callback_revision != end_revision && !output.layout_changed {
            self.refresh_after_nav_callback(world, true);
            output.layout_changed = true;
        }
        output.layout_changed |= self.refresh_sibling_order(world);
        output.layout_changed |= std::mem::take(&mut self.nav.layout_changed);
        output.clicks.append(&mut self.semantic_clicks);
        output.focused_entity = self.focused_entity();
        output.focus_state = self.focus_state();
        output.ime_request = self.nav_ime_request(world);
        output.diagnostics = self.take_focus_diagnostics();
        self.advance_tooltip(world, tooltip_seconds * 1000.0);
        output
    }

    fn route_nav_frame(&mut self, world: &mut World, input: &CanvasNavInput, pads: &[(GamepadId, GamepadState)], pointer_clicked: bool, output: &mut CanvasNavOutput) {
        if !input.keys_just_pressed.is_empty() || !input.keys_just_released.is_empty() || !input.typed_chars.is_empty()
            || input.ime_preedit.is_some() || !input.ime_committed.is_empty() || input.ime_disabled
            || pads.iter().any(|(_, pad)| pad.just_pressed != GamepadButtonSet::EMPTY || pad.just_released != GamepadButtonSet::EMPTY || pad.left_stick != me_base::Vec2::ZERO)
        { self.tooltip_require_move(); }
        let cancel = input.cancel_source(pads);
        let editing = self.focused_input().is_some();
        if !editing && cancel == Some(CanvasCancelSource::Escape) && self.consume_canvas_drag_cancel(world, crate::CanvasDragCancel::Escape) {
            output.consumption.keys.insert(KeyCode::Escape);
            output.cancel_consumed = true;
            return;
        }
        let script_canvas = if crate::SCRIPT_CALLBACKS && self.standard.playing {
            let stacked = self.frame().screen.as_ref().is_some_and(|plan| plan.stacked);
            let focused_root = self.focused_entity().and_then(|entity| self.frame().node(entity)).map(|node| node.canvas);
            self.frame().roots.iter().rev().filter(|root| !stacked || focused_root == Some(root.entity)).find_map(|root| {
                world.get::<ScriptCanvasState>(root.entity).filter(|state| state.input_enabled).map(|state| (root.entity, state.modal.is_some()))
            })
        } else { None };
        let script_modal = script_canvas.is_some_and(|(_, modal)| modal);
        let composing = editing && (self.input_is_composing() || !input.ime_committed.is_empty() || input.ime_preedit.as_ref().is_some_and(|(text, _)| !text.is_empty()));
        if composing {
            self.consume_composing(input, pads, &mut output.consumption);
            if cancel.is_some() && input.ime_committed.is_empty() {
                self.inputs.cancel_preedit();
                self.inputs.refresh(&self.frame, world);
                output.cancel_consumed = true;
            } else {
                // An IME may send Commit and its confirmation key in the same batch.
                // Consume that key without submitting or reverting the field.
                self.route_text_samples(world, input, true, output);
                output.cancel_consumed |= cancel.is_some();
            }
            return;
        }

        let navigable = if let Some(entity) = self.focused_input() { canvas_focus::focusable(self.frame(), world, entity) }
            else { self.open_dropdown().is_some() || canvas_focus::has_focus_candidates(self.frame(), world) };
        // Sample directions even when text owns the frame, so a held stick cannot leak a fresh edge.
        let directions = script_canvas.is_none() || script_modal || self.focused_entity().is_some() || self.open_dropdown().is_some();
        let in_virtual_input = self.focused_input().is_some_and(|entity| self.frame().virtual_row_identity(world, entity).is_some());
        let movement = self.sample_movement(input, pads, editing, navigable, directions, in_virtual_input, &mut output.consumption);
        if editing { consume_editing(input, pads, &mut output.consumption); }
        if !editing && self.standard.playing && self.open_dropdown().is_some() {
            consume_submit(input, pads, &mut output.consumption);
            output.consumption.typed_chars |= SUBMIT_KEYS.into_iter().any(|key| input.key_active(key));
            let edge = consume_home_end(input, &mut output.consumption);
            let command = if cancel.is_some() { Some(DropdownNav::Cancel) }
                else if let Some(movement) = movement { Some(DropdownNav::Move(nav_move(movement))) }
                else if let Some(home) = edge { Some(if home { DropdownNav::Home } else { DropdownNav::End }) }
                else { input.submit_source(pads).map(|_| DropdownNav::Confirm) };
            if input.key_active(KeyCode::Escape) { output.consumption.keys.insert(KeyCode::Escape); }
            consume_pad_button(pads, GamepadButton::East, &mut output.consumption);
            if let Some(command) = command {
                let result = self.standard.dropdown.navigate(&self.frame, world, command);
                output.cancel_consumed = result.cancel_consumed;
                let changed = self.apply_dropdown(world, result);
                self.refresh_after_nav_callback(world, changed);
                output.layout_changed |= changed;
                if let Some(movement @ FocusMove::Tab { .. }) = movement && matches!(command, DropdownNav::Move(_)) { self.move_focus(world, movement); }
            }
            return;
        }
        if let Some((canvas, _)) = script_canvas.filter(|_| !editing && !pointer_clicked)
            && (!input.keys_just_pressed.is_empty() || pads.iter().any(|(_, pad)| pad.just_pressed != GamepadButtonSet::EMPTY))
            && call_canvas_input(world, canvas, &ScriptInputSample {
                touch: input.publish_devices.then(|| world.get_resource::<crate::CanvasGameTouches>().map_or_else(Default::default, |touches| touches.script_snapshot())),
                ..script_input(input, &output.consumption)
            }, self.focused_entity())
        {
            output.consumption.keys.extend(input.keys_just_pressed.iter().copied());
            for &(id, pad) in pads {
                let consumed = output.consumption.gamepad_buttons.entry(id).or_default();
                for button in PAD_BUTTONS.into_iter().filter(|&button| pad.just_pressed.contains(button)) { consumed.insert(button); }
            }
            output.cancel_consumed = cancel.is_some();
            self.refresh_after_nav_callback(world, true);
            output.layout_changed = true;
            return;
        }
        if let Some(cancel) = cancel {
            self.nav.submit = None;
            if editing {
                let time = self.nav.time;
                let result = self.inputs.route_key(&self.frame, world, CanvasKeySample { key: KeyCode::Escape, modifiers: input.modifiers, time }, None);
                self.apply_text_result(world, result, output);
                output.cancel_consumed = true;
            } else {
                output.canvas_cancel = Some(cancel);
                if let CanvasCancelSource::GamepadEast(id) = cancel
                    && self.frame().roots.iter().any(|root| world.get::<UiCanvas>(root.entity).is_some_and(|canvas| canvas.send_navigation_events))
                {
                    output.consumption.gamepad_buttons.entry(id).or_default().insert(GamepadButton::East);
                    output.cancel_consumed = true;
                }
            }
            return;
        }

        if script_modal || (script_canvas.is_some() && pointer_clicked) { consume_submit(input, pads, &mut output.consumption); }
        if let Some(entity) = self.focused_entity() && canvas_focus::focusable(self.frame(), world, entity) {
            consume_submit(input, pads, &mut output.consumption);
            if self.standard.playing && crate::canvas_standard_controls::interactable(world, entity).is_some() {
                output.consumption.typed_chars |= SUBMIT_KEYS.into_iter().any(|key| input.key_active(key));
            }
        }
        if editing && !navigable && input.keys_just_pressed.contains(&KeyCode::Tab) {
            self.inputs.blur(world);
            self.refresh_after_nav_callback(world, false);
            self.inputs.refresh(&self.frame, world);
            return;
        }
        if !editing && self.standard.playing && let Some(entity) = self.focused_entity()
            && canvas_focus::focusable(self.frame(), world, entity)
            && let Some(status) = actionable_status(self.frame(), world, entity)
        {
            let adjustment = match movement {
                Some(FocusMove::Direction(direction)) => direction_step(status.axis, direction).map(|step| {
                    let keyboard = DIRECTIONS.iter().any(|&(key, _, nav)| nav == NavMove::from(direction) && input.key_active(key));
                    let source = if keyboard { CanvasScrollbarChangeSource::Keyboard } else { CanvasScrollbarChangeSource::Gamepad };
                    (status.progress + step, source)
                }),
                Some(FocusMove::Tab { .. }) => None,
                None => consume_home_end(input, &mut output.consumption)
                    .map(|home| (if home { 0.0 } else { 1.0 }, CanvasScrollbarChangeSource::Keyboard)),
            };
            if let Some((progress, source)) = adjustment {
                if !self.scrollbar_busy(world, None, status) { output.layout_changed |= self.set_scrollbar_progress(world, entity, progress, source); }
                return;
            }
        }
        if !editing && self.standard.playing && let Some(entity) = self.focused_entity()
            && world.get::<UiSlider>(entity).is_some() && canvas_focus::focusable(self.frame(), world, entity)
        {
            let home = consume_home_end(input, &mut output.consumption);
            let command = match movement {
                Some(FocusMove::Direction(dir)) => Some(SliderNavInput::Direction(dir)),
                Some(FocusMove::Tab { .. }) => None,
                None => home.map(|home| if home { SliderNavInput::Home } else { SliderNavInput::End })
                    .or_else(|| input.submit_source(pads).map(|_| SliderNavInput::Submit)),
            };
            if let Some(command) = command && let Some(node) = self.frame().node(entity) {
                let receiver = crate::CanvasReceiver { entity, canvas: node.canvas };
                let result = slider_nav(self.frame(), world, receiver, command);
                if self.slider_writer(entity).is_none() && let Some(change) = result.change { self.stage_slider(world, change); }
                if result.consumed { return; }
            }
        }
        if let Some(movement) = movement {
            if let FocusMove::Direction(direction) = movement && self.move_virtual_focus(world, direction) {
                output.layout_changed = true;
                return;
            }
            let before = self.focused_entity();
            self.move_focus(world, movement);
            if before != self.focused_entity() || matches!(movement, FocusMove::Tab { .. }) {
                if script_canvas.is_some() && self.focused_entity().is_some() { consume_submit(input, pads, &mut output.consumption); }
                return;
            }
        }
        if editing {
            self.route_editing(world, input, pads, output);
            return;
        }
        let Some(entity) = self.focused_entity() else { return; };
        if !canvas_focus::focusable(self.frame(), world, entity) { return; }
        let pressed = input.submit_source(pads);
        if world.get::<UiInputField>(entity).is_some() {
            let text_pending = !input.typed_chars.is_empty() || !input.ime_committed.is_empty()
                || input.ime_preedit.as_ref().is_some_and(|(text, _)| !text.is_empty());
            if pressed.is_some() || text_pending {
                self.select_focus(world, entity, true);
                consume_editing(input, pads, &mut output.consumption);
                let typed = match pressed {
                    Some(SubmitSource::Key(KeyCode::Space)) => input.typed_chars.strip_prefix(' ').unwrap_or(&input.typed_chars),
                    Some(SubmitSource::Key(KeyCode::Enter | KeyCode::NumpadEnter)) => input.typed_chars.trim_start_matches(['\r', '\n']),
                    _ => &input.typed_chars,
                };
                self.route_text_samples_with_chars(world, input, typed, input.ime_preedit.as_ref().is_some_and(|(text, _)| !text.is_empty()), output);
            }
        } else if self.standard.playing && pressed.is_some() && !pointer_clicked
            && crate::canvas_standard_controls::interactable(world, entity) == Some(true)
        {
            let changed = if world.get::<UiToggle>(entity).is_some() {
                self.nav.toggle_confirmed = Some(entity);
                self.toggle_control(world, entity, ToggleActivation::Confirm { just_pressed: true })
            } else if world.get::<UiDropdown>(entity).is_some() { self.open_dropdown_control(world, entity) } else { false };
            self.refresh_after_nav_callback(world, changed);
            output.layout_changed |= changed;
        } else if world.get::<UiButton>(entity).is_some() {
            self.route_submit(world, input, pads, entity, pressed, pointer_clicked, output);
        }
    }

    fn route_submit(&mut self, world: &mut World, input: &CanvasNavInput, pads: &[(GamepadId, GamepadState)], entity: Entity,
        pressed: Option<SubmitSource>, pointer_clicked: bool, output: &mut CanvasNavOutput)
    {
        // Hosts may deliver key edges first and the gamepad snapshot at frame end.
        // A release that already clicked this button must not arm a second source.
        if pointer_clicked || self.pointer_press_active() || self.confirmed_this_tick.contains(&entity) {
            self.nav.submit = None;
            return;
        }
        if self.nav.submit.is_none() && let Some(source) = pressed {
            self.nav.submit = Some(SubmitLatch { entity, source });
            self.virtual_submit = crate::PressedRowIdentity::capture(&self.frame, world, entity);
        }
        self.refresh_virtual_input(world);
        let Some(latch) = self.nav.submit else { return; };
        if let SubmitSource::GamepadSouth(id) = latch.source && !pads.iter().any(|(present, state)| *present == id && state.connected) {
            self.nav.submit = None;
            return;
        }
        let released = match latch.source {
            SubmitSource::Key(key) => input.keys_just_released.contains(&key),
            SubmitSource::GamepadSouth(id) => pads.iter().any(|(present, state)| *present == id && state.just_released.contains(GamepadButton::South)),
        };
        if released {
            self.nav.submit = None;
            if latch.entity == entity {
                let (click, changed) = self.dispatch_button_click(world, entity);
                output.clicks.push(click);
                self.refresh_after_nav_callback(world, changed);
                output.layout_changed |= changed;
            }
        }
    }

    fn route_editing(&mut self, world: &mut World, input: &CanvasNavInput, pads: &[(GamepadId, GamepadState)], output: &mut CanvasNavOutput) {
        for &key in &input.keys_just_pressed {
            if key == KeyCode::Tab { continue; }
            let key = if key == KeyCode::NumpadEnter { KeyCode::Enter } else { key };
            let result = self.inputs.route_key(&self.frame, world, CanvasKeySample { key, modifiers: input.modifiers, time: self.nav.time }, input.clipboard.as_deref());
            self.apply_text_result(world, result, output);
            if self.focused_input().is_none() { return; }
        }
        if pads.iter().any(|(_, state)| state.connected && state.just_pressed.contains(GamepadButton::South)) {
            let result = self.inputs.route_key(&self.frame, world, CanvasKeySample { key: KeyCode::Enter, modifiers: input.modifiers, time: self.nav.time }, None);
            self.apply_text_result(world, result, output);
            if self.focused_input().is_none() { return; }
        }
        self.route_text_samples(world, input, false, output);
    }

    fn route_text_samples(&mut self, world: &mut World, input: &CanvasNavInput, composing: bool, output: &mut CanvasNavOutput) {
        self.route_text_samples_with_chars(world, input, &input.typed_chars, composing, output);
    }

    fn route_text_samples_with_chars(&mut self, world: &mut World, input: &CanvasNavInput, typed: &str, composing: bool, output: &mut CanvasNavOutput) {
        let time = self.nav.time;
        output.consumption.typed_chars |= !input.typed_chars.is_empty();
        output.consumption.ime |= input.has_ime_event();
        if input.ime_disabled {
            self.inputs.cancel_preedit();
            self.inputs.refresh(&self.frame, world);
        }
        if let Some((text, cursor)) = &input.ime_preedit {
            if !text.is_empty() && !self.input_is_composing() {
                let skipped = input.typed_chars.len() - typed.len();
                let end = input.typed_before_preedit.saturating_sub(skipped);
                if let Some(prefix) = typed.get(..end).filter(|prefix| !prefix.is_empty()) {
                    let result = self.inputs.route_text(&self.frame, world, prefix, time);
                    self.apply_text_result(world, result, output);
                }
            }
            self.inputs.route_ime(&self.frame, world, CanvasImeEvent::Preedit(text, *cursor), time);
        }
        let result = if !input.ime_committed.is_empty() {
            self.inputs.route_ime(&self.frame, world, CanvasImeEvent::Commit(&input.ime_committed), time)
        } else if !composing && !typed.is_empty() {
            self.inputs.route_text(&self.frame, world, typed, time)
        } else {
            return;
        };
        self.apply_text_result(world, result, output);
    }

    fn apply_text_result(&mut self, world: &mut World, result: CanvasTextResult, output: &mut CanvasNavOutput) {
        self.record_virtual_text_result(world, &result);
        if result.clipboard.is_some() { output.clipboard = result.clipboard; }
        let changed = result.value_changed || result.submitted;
        self.refresh_after_nav_callback(world, changed);
        output.layout_changed |= changed;
    }

    pub(crate) fn refresh_after_nav_callback(&mut self, world: &mut World, changed: bool) {
        let Some(view) = self.frame().view() else { return; };
        if changed { self.relayout(world, view); } else { self.sync_focus(world, view); }
    }

    fn consume_composing(&mut self, input: &CanvasNavInput, pads: &[(GamepadId, GamepadState)], consumed: &mut CanvasNavConsumption) {
        consumed.keys.extend(input.all_keys());
        consumed.ime = true;
        consumed.typed_chars = true;
        for &(id, state) in pads {
            consumed.gamepad_buttons.insert(id, PAD_BUTTONS.into_iter().filter(|&button| pad_active(state, button)).collect());
            consumed.left_sticks.insert(id);
        }
        self.sample_sticks(pads);
        self.nav.repeat.reset();
    }

    fn sample_movement(&mut self, input: &CanvasNavInput, pads: &[(GamepadId, GamepadState)], editing: bool, enabled: bool, directions: bool, in_virtual_input: bool,
        consumed: &mut CanvasNavConsumption) -> Option<FocusMove>
    {
        let mut held = NavMoveSet::EMPTY;
        let mut edges = NavMoveSet::EMPTY;
        let mut digital = NavMoveSet::EMPTY;
        let sticks = self.sample_sticks(pads);
        if !enabled {
            self.nav.repeat.reset();
            return None;
        }
        let tab = if input.modifiers.shift { NavMove::Prev } else { NavMove::Next };
        if input.keys_down.contains(&KeyCode::Tab) { held.insert(tab); }
        if input.keys_just_pressed.contains(&KeyCode::Tab) { edges.insert(tab); }
        if input.key_active(KeyCode::Tab) { consumed.keys.insert(KeyCode::Tab); }
        if directions && (!editing || in_virtual_input) {
            for (key, button, movement) in DIRECTIONS {
                if editing && !matches!(movement, NavMove::Up | NavMove::Down) { continue; }
                if input.keys_down.contains(&key) || pads.iter().any(|(_, state)| state.connected && state.pressed.contains(button)) {
                    held.insert(movement);
                    digital.insert(movement);
                }
                if input.keys_just_pressed.contains(&key) || pads.iter().any(|(_, state)| state.connected && state.just_pressed.contains(button)) {
                    edges.insert(movement);
                }
                if input.key_active(key) { consumed.keys.insert(key); }
                consume_pad_button(pads, button, consumed);
            }
            for (id, direction, edge) in sticks {
                if editing && !matches!(direction, NavDirection::Up | NavDirection::Down) { continue; }
                consumed.left_sticks.insert(id);
                held.insert(direction.into());
                if edge { edges.insert(direction.into()); }
            }
        }
        let seconds = input.unscaled_dt_sec;
        let elapsed = if seconds.is_finite() { Duration::from_secs_f32(seconds.clamp(0.0, 1.0)) } else { Duration::ZERO };
        self.nav.repeat.update(elapsed, held, edges, digital).map(|movement| match movement {
            NavMove::Up => FocusMove::Direction(NavDirection::Up),
            NavMove::Down => FocusMove::Direction(NavDirection::Down),
            NavMove::Left => FocusMove::Direction(NavDirection::Left),
            NavMove::Right => FocusMove::Direction(NavDirection::Right),
            NavMove::Next => FocusMove::Tab { backwards: false },
            NavMove::Prev => FocusMove::Tab { backwards: true },
        })
    }

    fn sample_sticks(&mut self, pads: &[(GamepadId, GamepadState)]) -> Vec<(GamepadId, NavDirection, bool)> {
        let resume = std::mem::take(&mut self.nav.suppress_stick_edges);
        self.nav.sticks.retain(|id, _| pads.iter().any(|(present, state)| present == id && state.connected));
        pads.iter().filter(|(_, state)| state.connected).filter_map(|(id, state)| {
            let stick = self.nav.sticks.entry(*id).or_default();
            let edge = stick.update(state.left_stick).is_some();
            Some((*id, stick.current()?, !resume && edge))
        }).collect()
    }
}

fn script_input(input: &CanvasNavInput, consumed: &CanvasNavConsumption) -> ScriptInputSample {
    let mut gamepads = input.gamepads.clone();
    for (id, pad) in &mut gamepads {
        for button in PAD_BUTTONS.into_iter().filter(|&button| consumed.consumes_gamepad_button(*id, button)) {
            pad.pressed.remove(button);
            pad.just_pressed.remove(button);
            pad.just_released.remove(button);
        }
        if consumed.consumes_left_stick(*id) { pad.left_stick = me_base::Vec2::ZERO; }
    }
    ScriptInputSample {
        cursor_delta: input.pointer.as_ref().map_or([0.0; 2], |pointer| pointer.delta),
        pointer: input.pointer.clone(),
        touch: None,
        keys_down: input.keys_down.iter().copied().filter(|&key| !consumed.consumes_key(key)).collect(),
        keys_pressed: input.keys_just_pressed.iter().copied().filter(|&key| !consumed.consumes_key(key)).collect(),
        gamepads,
    }
}

fn nav_move(movement: FocusMove) -> NavMove {
    match movement {
        FocusMove::Direction(direction) => direction.into(),
        FocusMove::Tab { backwards: true } => NavMove::Prev,
        FocusMove::Tab { backwards: false } => NavMove::Next,
    }
}

fn consume_home_end(input: &CanvasNavInput, consumed: &mut CanvasNavConsumption) -> Option<bool> {
    for key in [KeyCode::Home, KeyCode::End] {
        if input.key_active(key) { consumed.keys.insert(key); }
    }
    [KeyCode::Home, KeyCode::End].into_iter().find(|key| input.keys_just_pressed.contains(key)).map(|key| key == KeyCode::Home)
}

impl CanvasNavInput {
    fn has_ime_event(&self) -> bool { self.ime_disabled || self.ime_preedit.is_some() || !self.ime_committed.is_empty() }

    fn all_keys(&self) -> impl Iterator<Item = KeyCode> + '_ {
        self.keys_down.iter().chain(&self.keys_just_pressed).chain(&self.keys_just_released).copied()
    }

    fn key_active(&self, key: KeyCode) -> bool { self.all_keys().any(|active| active == key) }

    fn cancel_source(&self, pads: &[(GamepadId, GamepadState)]) -> Option<CanvasCancelSource> {
        if self.keys_just_pressed.contains(&KeyCode::Escape) { return Some(CanvasCancelSource::Escape); }
        pads.iter().find(|(_, state)| state.connected && state.just_pressed.contains(GamepadButton::East))
            .map(|&(id, _)| CanvasCancelSource::GamepadEast(id))
    }

    fn submit_source(&self, pads: &[(GamepadId, GamepadState)]) -> Option<SubmitSource> {
        if let Some(key) = SUBMIT_KEYS.into_iter().find(|key| self.keys_just_pressed.contains(key)) { return Some(SubmitSource::Key(key)); }
        pads.iter().find(|(_, state)| state.connected && state.just_pressed.contains(GamepadButton::South))
            .map(|&(id, _)| SubmitSource::GamepadSouth(id))
    }
}

fn pad_active(state: GamepadState, button: GamepadButton) -> bool {
    state.just_released.contains(button) || (state.connected && (state.pressed.contains(button) || state.just_pressed.contains(button)))
}

fn consume_pad_button(pads: &[(GamepadId, GamepadState)], button: GamepadButton, consumed: &mut CanvasNavConsumption) {
    for &(id, state) in pads {
        if pad_active(state, button) { consumed.gamepad_buttons.entry(id).or_default().insert(button); }
    }
}

fn consume_submit(input: &CanvasNavInput, pads: &[(GamepadId, GamepadState)], consumed: &mut CanvasNavConsumption) {
    consumed.keys.extend(SUBMIT_KEYS.into_iter().filter(|&key| input.key_active(key)));
    consume_pad_button(pads, GamepadButton::South, consumed);
}

fn consume_editing(input: &CanvasNavInput, pads: &[(GamepadId, GamepadState)], consumed: &mut CanvasNavConsumption) {
    use KeyCode::*;
    consumed.typed_chars = true;
    consumed.ime = true;
    consumed.keys.extend(input.all_keys().filter(|key| !matches!(key, F1 | F2 | F3 | F4 | F5 | F6 | F7 | F8 | F9 | F10 | F11 | F12)));
    consume_pad_button(pads, GamepadButton::South, consumed);
    consume_pad_button(pads, GamepadButton::East, consumed);
}
