//! Ordered physical-edge evaluation shared by action hosts.

use crate::action_model::{ActionBindings, BindingError, ConflictPolicy, InputBinding, InputTrigger, ModifierMask, SLOTS_PER_ACTION};
use crate::action_rebind::{DEFAULT_REBIND_TIMEOUT, RebindCancelReason, RebindSession, RebindStatus};
use crate::input::{InputEdge, KeyCode};
use crate::{GamepadId, GamepadState};
mod gamepad;
use gamepad::GamepadHolds;
use parking_lot::Mutex;
use std::collections::HashSet;
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ActionState {
    pub just_pressed: bool,
    pub is_pressed: bool,
    pub just_released: bool,
    pub just_canceled: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActionPhase { Started, Pressed, Released, Canceled }

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActionEvent {
    pub action_id: String,
    pub phase: ActionPhase,
    pub frame: u64,
}

#[derive(Clone, Debug)]
struct LiveAction {
    id: String,
    bindings: [InputBinding; SLOTS_PER_ACTION],
    latched: [bool; SLOTS_PER_ACTION],
    state: ActionState,
}

impl LiveAction {
    fn edge(&mut self, trigger: InputTrigger, pressed: bool, modifiers: ModifierMask) -> Option<ActionPhase> {
        for (binding, latched) in self.bindings.iter().zip(&mut self.latched) {
            if binding.trigger == trigger && (!pressed || binding.modifiers == modifiers) { *latched = pressed; }
        }
        let was_pressed = self.state.is_pressed;
        self.state.is_pressed = self.latched.iter().any(|&held| held);
        match (was_pressed, self.state.is_pressed) {
            (false, true) => { self.state.just_pressed = true; Some(ActionPhase::Started) }
            (true, false) => { self.state.just_released = true; Some(ActionPhase::Released) }
            _ => None,
        }
    }

    fn cancel(&mut self) -> bool {
        if !self.state.is_pressed { return false; }
        self.latched.fill(false);
        self.state.is_pressed = false;
        self.state.just_released = false;
        self.state.just_canceled = true;
        true
    }
}

#[derive(Clone, Debug)]
struct LiveMap {
    enabled: bool,
    actions: Vec<LiveAction>,
}

pub struct ActionEvaluator {
    bindings: ActionBindings,
    maps: Vec<LiveMap>,
    held: HashSet<InputTrigger>,
    gamepads: GamepadHolds,
    awaiting_neutral: HashSet<InputTrigger>,
    focused: bool,
    rebind: RebindSession,
    frame: u64,
    now: Duration,
    events: Vec<ActionEvent>,
    unknown_ids: Mutex<HashSet<String>>,
}

impl Clone for ActionEvaluator {
    fn clone(&self) -> Self {
        Self {
            bindings: self.bindings.clone(), maps: self.maps.clone(), held: self.held.clone(),
            gamepads: self.gamepads.clone(), awaiting_neutral: self.awaiting_neutral.clone(), focused: self.focused, rebind: self.rebind.clone(),
            frame: self.frame, now: self.now, events: self.events.clone(), unknown_ids: Mutex::new(self.unknown_ids.lock().clone()),
        }
    }
}

impl ActionEvaluator {
    pub fn new(bindings: ActionBindings) -> Self {
        let maps = bindings.effective().maps.iter().map(|map| LiveMap {
            enabled: map.default_enabled,
            actions: map.actions.iter().map(|action| LiveAction {
                id: format!("{}/{}", map.name, action.name), bindings: action.bindings,
                latched: [false; SLOTS_PER_ACTION], state: ActionState::default(),
            }).collect(),
        }).collect();
        Self { bindings, maps, held: HashSet::new(), gamepads: GamepadHolds::default(), awaiting_neutral: HashSet::new(), focused: true,
            rebind: RebindSession::default(), frame: 0, now: Duration::ZERO,
            events: Vec::new(), unknown_ids: Mutex::default() }
    }

    pub fn bindings(&self) -> &ActionBindings { &self.bindings }
    pub fn acknowledge_saved_overrides(&mut self) { self.bindings.acknowledge_saved_overrides(); }

    pub fn rebind_status(&self) -> &RebindStatus { self.rebind.status() }
    pub fn rebind_remaining_fraction(&self) -> f64 { self.rebind.remaining_fraction(self.now) }
    pub fn rebind_warned_unsupported(&self) -> bool { self.rebind.warned_unsupported() }

    /// Hosts check this before routing any remaining keyboard/mouse edges to Canvas.
    pub fn rebind_owns_input(&self) -> bool { self.rebind.is_listening() }

    /// `now` is monotonic session time supplied by the host (or replay clock).
    pub fn begin_frame(&mut self, frame: u64, now: Duration) {
        self.frame = frame;
        self.now = now;
        // Every transition that sets a one-frame flag also publishes an event.
        if !self.events.is_empty() {
            self.events.clear();
            for action in self.maps.iter_mut().flat_map(|map| &mut map.actions) {
                action.state = ActionState { is_pressed: action.state.is_pressed, ..ActionState::default() };
            }
        }
        self.rebind.tick(now);
    }

    /// Ordered transitions only. `is_pressed` exposes the continuous Pressed phase.
    pub fn events(&self) -> &[ActionEvent] { &self.events }

    /// Current pressed actions in asset declaration order.
    pub fn pressed_actions(&self) -> impl Iterator<Item = &str> {
        self.maps.iter().flat_map(|map| &map.actions).filter(|action| action.state.is_pressed).map(|action| action.id.as_str())
    }

    pub fn binding_label(&self, action_id: &str, slot: usize) -> Option<String> {
        self.effective_binding(action_id, slot).map(InputBinding::label)
    }

    pub fn state(&self, action_id: &str) -> Option<ActionState> {
        match self.bindings.slot_key(action_id, 0) {
            Ok((m, a, _)) => Some(self.maps[m].actions[a].state),
            Err(_) => {
                if self.unknown_ids.lock().insert(action_id.into()) { tracing::warn!(action_id, "UnknownOrInvalidActionId"); }
                None
            }
        }
    }

    pub fn effective_binding(&self, action_id: &str, slot: usize) -> Option<InputBinding> {
        self.state(action_id)?;
        self.bindings.effective_binding(action_id, slot)
    }

    pub fn is_action_map_enabled(&self, map_name: &str) -> bool {
        self.bindings.baseline().maps.iter().position(|map| map.name == map_name).is_some_and(|index| self.maps[index].enabled)
    }

    pub fn set_action_map_enabled(&mut self, map_name: &str, enabled: bool) -> Result<(), BindingError> {
        let index = self.bindings.baseline().maps.iter().position(|map| map.name == map_name).ok_or_else(|| BindingError::InvalidMap(map_name.into()))?;
        let map = &mut self.maps[index];
        map.enabled = enabled;
        if !enabled {
            for action in &mut map.actions { Self::cancel_action(action, &mut self.events, self.frame); }
        }
        Ok(())
    }

    /// Cancel latched actions whose ownership is being taken away by Canvas or the host.
    /// Call before processing edges from the affected layer; still forward physical ups.
    pub fn cancel_where(&mut self, mut blocked: impl FnMut(InputTrigger) -> bool) {
        for action in self.maps.iter_mut().flat_map(|map| &mut map.actions) {
            if action.bindings.iter().zip(action.latched).any(|(binding, latched)| latched && blocked(binding.trigger)) {
                Self::cancel_action(action, &mut self.events, self.frame);
            }
        }
    }

    pub fn interrupt(&mut self) {
        self.cancel_where(|_| true);
        self.rebind.cancel(RebindCancelReason::Interrupted);
    }

    /// Focus loss clears the modifier state but keeps track of keys awaiting a real up.
    pub fn set_focused(&mut self, focused: bool) {
        if self.focused && !focused {
            self.cancel_where(|_| true);
            self.awaiting_neutral.extend(self.held.drain());
        }
        if !focused { self.rebind.dismiss(RebindCancelReason::FocusLost); }
        self.focused = focused;
    }

    pub fn start_interactive_rebind(&mut self, action_id: &str, slot: usize, policy: ConflictPolicy, timeout: Option<Duration>) -> Result<(), BindingError> {
        self.bindings.slot_key(action_id, slot)?;
        self.rebind.start(action_id, slot, policy, self.modifiers(), self.now, timeout.unwrap_or(DEFAULT_REBIND_TIMEOUT));
        if !self.focused {
            self.rebind.cancel(RebindCancelReason::FocusLost);
            return Ok(());
        }
        self.cancel_where(|_| true);
        Ok(())
    }

    pub fn cancel_interactive_rebind(&mut self) { self.rebind.dismiss(RebindCancelReason::Explicit); }

    pub fn resolve_rebind_conflict(&mut self, policy: ConflictPolicy) -> Result<bool, BindingError> {
        let resolved = self.rebind.resolve(policy, |id, slot, binding, policy| self.bindings.bind_action(id, slot, binding, policy))?;
        if resolved { self.sync_bindings(); }
        Ok(resolved)
    }

    pub fn rebind_owns_escape(&self) -> bool { matches!(self.rebind.status(), RebindStatus::RejectedConflict { .. }) }

    /// Raw keyboard entry point for hosts whose events include OS auto-repeat.
    pub fn key_event(&mut self, key: KeyCode, pressed: bool, repeat: bool, consumed: bool) {
        if !pressed || !repeat { self.process_edge(InputEdge::Key { key, pressed }, consumed); }
    }

    /// Feed raw edges in order even if an upstream layer consumed them, so the physical
    /// hold tracker can detect neutral. `consumed` applies to L0 and Canvas ownership.
    pub fn process_edge(&mut self, edge: InputEdge, consumed: bool) {
        self.process_edge_with_modifiers(edge, consumed, ModifierMask::NONE);
    }

    /// Supplement tracked physical modifier edges with the host's hardware sample.
    pub fn process_edge_with_modifiers(&mut self, edge: InputEdge, consumed: bool, hardware: ModifierMask) {
        let (trigger, pressed) = match edge {
            InputEdge::Key { key, pressed } => (InputTrigger::Key(key), pressed),
            InputEdge::Mouse { button, pressed } => (InputTrigger::Mouse(button), pressed),
        };
        self.process_trigger(trigger, pressed, consumed, hardware);
    }

    fn process_trigger(&mut self, trigger: InputTrigger, pressed: bool, consumed: bool, hardware: ModifierMask) {
        if !self.focused {
            if pressed { self.awaiting_neutral.insert(trigger); } else { self.awaiting_neutral.remove(&trigger); }
            return;
        }
        if consumed && !self.rebind.is_listening() { self.cancel_where(|active| active == trigger); }
        if pressed {
            if self.awaiting_neutral.contains(&trigger) || !self.held.insert(trigger) { return; }
        } else if self.awaiting_neutral.remove(&trigger) || !self.held.remove(&trigger) {
            return;
        }
        let held = self.modifiers();
        let modifiers = ModifierMask { ctrl: held.ctrl || hardware.ctrl, shift: held.shift || hardware.shift, alt: held.alt || hardware.alt };
        if !consumed && pressed && trigger == InputTrigger::Key(KeyCode::Escape) && modifiers == ModifierMask::NONE && self.rebind_owns_escape() {
            self.rebind.dismiss(RebindCancelReason::Escape);
            return;
        }
        if self.rebind.is_listening() {
            if let Some(candidate) = self.rebind.capture(trigger, pressed, consumed, self.held.len(), modifiers) {
                self.rebind.complete(candidate, |id, slot, binding, policy| self.bindings.bind_action(id, slot, binding, policy));
                self.sync_bindings();
            }
            return;
        }
        if consumed { return; }
        let modifiers = modifiers.without_trigger(trigger);
        for map in self.maps.iter_mut().filter(|map| map.enabled) {
            for action in &mut map.actions {
                if let Some(phase) = action.edge(trigger, pressed, modifiers) {
                    self.events.push(ActionEvent { action_id: action.id.clone(), phase, frame: self.frame });
                }
            }
        }
    }

    /// Sample each controller once per frame after Canvas has assigned ownership.
    pub fn process_gamepads(&mut self, pads: &[(GamepadId, GamepadState)], blocked: impl Fn(GamepadId, InputTrigger) -> bool) {
        let mut holds = std::mem::take(&mut self.gamepads);
        let binding = self.rebind.is_listening();
        holds.sample(pads, |id, trigger| !self.focused || blocked(id, trigger));
        let hardware = ModifierMask::NONE;
        for trigger in InputTrigger::gamepad_triggers() {
            let sample = holds.transition(trigger);
            if sample.canceled { self.cancel_where(|active| active == trigger); }
            if sample.before && !sample.after { self.process_trigger(trigger, false, sample.canceled, hardware); }
            if sample.tap && !sample.before && !sample.after && (!binding || self.rebind.is_listening()) {
                self.process_trigger(trigger, true, false, hardware);
                self.process_trigger(trigger, false, false, hardware);
            }
            if !sample.before && sample.after {
                self.process_trigger(trigger, true, binding && !self.rebind.is_listening(), hardware);
            }
        }
        self.gamepads = holds;
    }

    pub fn bind_action(&mut self, action_id: &str, slot: usize, binding: InputBinding, policy: ConflictPolicy) -> Result<(), BindingError> {
        self.bindings.bind_action(action_id, slot, binding, policy)?;
        self.sync_bindings();
        Ok(())
    }

    pub fn reset_binding_slot(&mut self, action_id: &str, slot: usize) -> Result<(), BindingError> {
        self.bindings.reset_binding_slot(action_id, slot)?;
        self.sync_bindings();
        Ok(())
    }

    pub fn reset_action_bindings(&mut self, action_id: &str) -> Result<(), BindingError> {
        self.bindings.reset_action_bindings(action_id)?;
        self.sync_bindings();
        Ok(())
    }

    pub fn reset_all_bindings(&mut self, map: Option<&str>) -> Result<(), BindingError> {
        self.bindings.reset_all_bindings(map)?;
        self.sync_bindings();
        Ok(())
    }

    fn modifiers(&self) -> ModifierMask { ModifierMask::from_held(|key| self.held.contains(&InputTrigger::Key(key))) }

    fn sync_bindings(&mut self) {
        for (live, map) in self.maps.iter_mut().zip(&self.bindings.effective().maps) {
            for (action, def) in live.actions.iter_mut().zip(&map.actions) {
                if action.latched.iter().enumerate().any(|(slot, &held)| held && action.bindings[slot] != def.bindings[slot]) {
                    Self::cancel_action(action, &mut self.events, self.frame);
                }
                action.bindings = def.bindings;
            }
        }
    }

    fn cancel_action(action: &mut LiveAction, events: &mut Vec<ActionEvent>, frame: u64) {
        if action.cancel() { events.push(ActionEvent { action_id: action.id.clone(), phase: ActionPhase::Canceled, frame }); }
    }
}
