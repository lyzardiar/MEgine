use js_sys::{Array, Function, Object, Reflect};
use me_platform::{GamepadButton, GamepadId, GamepadState};
use std::collections::{BTreeMap, HashSet};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Gamepad, GamepadButton as BrowserButton, GamepadMappingType};

#[derive(Default)]
pub(super) struct BrowserGamepads {
    states: BTreeMap<GamepadId, GamepadState>,
    awaiting_neutral: HashSet<GamepadId>,
    resume: bool,
}

impl BrowserGamepads {
    pub(super) fn poll(&mut self) -> Vec<(GamepadId, GamepadState)> {
        self.states.retain(|_, state| state.connected);
        let mut seen = HashSet::new();
        for pad in connected_pads() {
            let id = GamepadId(pad.index());
            seen.insert(id);
            let state = self.states.entry(id).or_default();
            let buttons = pad.buttons();
            let button = |index| buttons.get(index).dyn_into::<BrowserButton>().ok();
            use GamepadButton::*;
            let pressed = [(0, South), (1, East), (2, West), (3, North), (4, LeftShoulder), (5, RightShoulder), (8, Select), (9, Start),
                (12, DPadUp), (13, DPadDown), (14, DPadLeft), (15, DPadRight)].into_iter()
                .filter_map(|(index, control)| button(index).is_some_and(|value| value.pressed()).then_some(control)).collect();
            let axes = pad.axes();
            let axis = |index| axes.get(index).as_f64().unwrap_or(0.0) as f32;
            let trigger = |index| button(index).map_or(0.0, |value| value.value() as f32);
            state.begin_frame();
            state.update_with_axes(pressed, [axis(0), -axis(1)].into(), [axis(2), -axis(3)].into(), [trigger(6), trigger(7)]);
            state.can_vibrate = actuator(&pad).is_some_and(|device| method(&device, "playEffect").is_some());
            if self.resume && !state.is_neutral() { self.awaiting_neutral.insert(id); }
        }
        self.resume = false;
        for (id, state) in &mut self.states {
            if !seen.contains(id) { state.begin_frame(); state.disconnect(); }
        }
        let out = self.states.iter().filter(|(id, _)| !self.awaiting_neutral.contains(id)).map(|(&id, &state)| (id, state)).collect();
        self.awaiting_neutral.retain(|id| self.states.get(id).is_some_and(|state| state.connected && !state.is_neutral()));
        out
    }

    pub(super) fn stop(&mut self) {
        for pad in connected_pads() {
            if let Some(device) = actuator(&pad) && let Some(reset) = method(&device, "reset") {
                settle(reset.call0(&device));
            }
        }
        self.states.clear();
        self.awaiting_neutral.clear();
        self.resume = true;
    }
}

fn connected_pads() -> impl Iterator<Item = Gamepad> {
    let pads = web_sys::window().and_then(|window| window.navigator().get_gamepads().ok()).unwrap_or_default();
    pads.iter().filter_map(|value| value.dyn_into::<Gamepad>().ok())
        .filter(|pad| pad.connected() && pad.mapping() == GamepadMappingType::Standard).collect::<Vec<_>>().into_iter()
}

fn actuator(pad: &Gamepad) -> Option<JsValue> {
    let device = Reflect::get(pad, &"vibrationActuator".into()).ok()?;
    if device.is_null() || device.is_undefined() { return None; }
    if let Ok(effects) = Reflect::get(&device, &"effects".into())
        && Array::is_array(&effects) && !Array::from(&effects).iter().any(|effect| effect.as_string().as_deref() == Some("dual-rumble")) { return None; }
    Some(device)
}

fn method(device: &JsValue, name: &str) -> Option<Function> {
    Reflect::get(device, &name.into()).ok()?.dyn_into().ok()
}

fn settle(result: Result<JsValue, JsValue>) {
    if let Ok(value) = result && let Ok(promise) = value.dyn_into::<js_sys::Promise>() {
        wasm_bindgen_futures::spawn_local(async move { let _ = wasm_bindgen_futures::JsFuture::from(promise).await; });
    }
}

#[cfg(feature = "script")]
pub(super) fn vibrate(command: me_script::GamepadVibration) {
    let Some(pad) = connected_pads().find(|pad| pad.index() == command.id.0) else { return; };
    let Some(device) = actuator(&pad) else { return; };
    if command.duration_ms == 0 || command.low == 0.0 && command.high == 0.0 {
        if let Some(reset) = method(&device, "reset") { settle(reset.call0(&device)); }
        return;
    }
    let Some(play) = method(&device, "playEffect") else { return; };
    let options = Object::new();
    for (name, value) in [("duration", f64::from(command.duration_ms)), ("strongMagnitude", f64::from(command.low)), ("weakMagnitude", f64::from(command.high))] {
        if Reflect::set(&options, &name.into(), &value.into()).is_err() { return; }
    }
    settle(play.call2(&device, &"dual-rumble".into(), &options));
}
