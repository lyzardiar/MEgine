//! Per-controller ownership for digital button and signed-axis bindings.

use crate::{GamepadId, GamepadState, action_model::InputTrigger, gamepad::{STICK_ENTER_THRESHOLD, STICK_EXIT_THRESHOLD}};
use std::collections::{HashMap, HashSet};

type Source = (GamepadId, InputTrigger);

#[derive(Clone, Default)]
pub(super) struct GamepadHolds {
    active: HashMap<Source, bool>,
    previous: HashMap<Source, bool>,
    canceled: HashSet<InputTrigger>,
    taps: HashSet<InputTrigger>,
}

pub(super) struct Transition {
    pub before: bool,
    pub after: bool,
    pub canceled: bool,
    pub tap: bool,
}

impl GamepadHolds {
    pub fn sample(&mut self, pads: &[(GamepadId, GamepadState)], blocked: impl Fn(GamepadId, InputTrigger) -> bool) {
        std::mem::swap(&mut self.active, &mut self.previous);
        self.active.clear();
        self.taps.clear();
        self.canceled.clear();
        for &(id, state) in pads.iter().filter(|(_, pad)| pad.connected) {
            for trigger in InputTrigger::gamepad_triggers() {
                let source = (id, trigger);
                let previous = self.previous.get(&source).copied();
                let blocked = blocked(id, trigger);
                let held = match trigger {
                    InputTrigger::GamepadButton(button) => {
                        if state.just_pressed.contains(button) && state.just_released.contains(button) && !blocked && previous.is_none() {
                            self.taps.insert(trigger);
                        }
                        state.pressed.contains(button)
                    }
                    InputTrigger::GamepadAxis(axis, direction) => {
                        let threshold = if previous.is_some() { STICK_EXIT_THRESHOLD } else { STICK_ENTER_THRESHOLD };
                        direction.directed(axis.value(&state)) >= threshold
                    }
                    _ => unreachable!(),
                };
                if previous == Some(true) && blocked { self.canceled.insert(trigger); }
                if held { self.active.insert(source, !blocked && previous.unwrap_or(true)); }
            }
        }
        for (&(id, trigger), &allowed) in &self.previous {
            if allowed && !pads.iter().any(|(connected, pad)| *connected == id && pad.connected) {
                self.canceled.insert(trigger);
            }
        }
    }

    pub fn transition(&self, trigger: InputTrigger) -> Transition {
        let present = |set: &HashMap<Source, bool>| set.iter().any(|(&(_, control), &allowed)| allowed && control == trigger);
        let after = present(&self.active);
        Transition { before: present(&self.previous), after, canceled: !after && self.canceled.contains(&trigger), tap: self.taps.contains(&trigger) }
    }
}
