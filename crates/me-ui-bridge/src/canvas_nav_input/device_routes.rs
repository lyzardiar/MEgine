use super::{CanvasNavConsumption, CanvasNavState};
use me_ecs::World;
use me_platform::{GamepadAxis, GamepadId, GamepadState, action_model::InputTrigger};
use me_script::ScriptActionState;

impl CanvasNavState {
    pub(super) fn route_gamepad_rebind(&mut self, world: &mut World, pads: &[(GamepadId, GamepadState)], consumption: &mut CanvasNavConsumption) -> bool {
        let mut actions = world.get_resource_mut::<ScriptActionState>();
        let binding = actions.as_ref().is_some_and(|state| state.evaluator().rebind_owns_input());
        if binding {
            actions.as_mut().unwrap().evaluator_mut().process_gamepads(pads, |id, _| self.rebind_pads.contains(&id));
        }
        for (id, state) in pads {
            if binding || self.rebind_pads.contains(id) { consumption.hidden_gamepads.insert(*id); }
            // Owned controls resume only after a neutral sample, including pending release edges.
            if binding && !state.is_neutral() && state.connected { self.rebind_pads.insert(*id); }
        }
        self.rebind_pads.retain(|id| pads.iter().any(|(present, state)| present == id && state.connected && !state.is_neutral()));
        binding
    }
}

pub(super) fn route_gamepad_actions(world: &mut World, pads: &[(GamepadId, GamepadState)], consumption: &CanvasNavConsumption) {
    let Some(mut state) = world.get_resource_mut::<ScriptActionState>() else { return; };
    let evaluator = state.evaluator_mut();
    let listening = evaluator.rebind_owns_input();
    evaluator.process_gamepads(pads, |id, trigger| listening || consumption.hides_gamepad(id) || match trigger {
        InputTrigger::GamepadButton(button) => consumption.consumes_gamepad_button(id, button),
        InputTrigger::GamepadAxis(GamepadAxis::LeftX | GamepadAxis::LeftY, _) => consumption.consumes_left_stick(id),
        _ => false,
    });
}
