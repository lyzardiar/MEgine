//! Typed runtime commands shared by script callbacks and host adapters.

use crate::host_api::{array, entity_object, finite_vector, parse_target};
use me_ecs::{Component, Entity, Resource, bevy_ecs};
use me_platform::{GamepadButton, GamepadId, GamepadState, KeyCode};
use rquickjs::{Ctx, Exception, FromJs, Object, Value};

#[derive(Clone, Copy, Default)]
pub struct ScriptBodyMotion2D {
    pub velocity: [f32; 2],
    pub grounded: bool,
}

pub enum ScriptRuntimeCommand {
    BodyVelocity2D([f32; 2]),
    BodyFrozen2D(bool),
    AllowOneWayPassThrough2D { platform: Option<Entity>, duration_sec: f32 },
    ClearOneWayPassThrough2D,
    AnimatorFloat(String, f32),
    AnimatorBool(String, bool),
    AnimationPaused(bool),
    LightIntensity2D(f32),
    LightOuterRadius2D(f32),
    LightShadows2D(bool),
    ButtonInteractable(bool),
    TextColor([f32; 4]),
    GridColumns(u32),
    GridSpacing([f32; 2]),
    CanvasInputEnabled(bool),
    CanvasModal(Option<Entity>),
    CanvasFocus(Option<Entity>),
    ConsumeCanvasInput,
}

/// Opt-in script navigation policy, attached to a live canvas for the Play session.
#[derive(Component, Default)]
pub struct ScriptCanvasState {
    pub input_enabled: bool,
    pub logical_size: Option<[f32; 2]>,
    pub modal: Option<Entity>,
    pub focus_request: Option<Option<Entity>>,
}

#[derive(Resource, Default)]
pub struct ScriptCanvasInputClaim(pub(crate) bool);

#[derive(Clone, Default)]
pub struct ScriptInputSample {
    pub keys_down: Vec<KeyCode>,
    pub keys_pressed: Vec<KeyCode>,
    pub gamepads: Vec<(GamepadId, GamepadState)>,
}

/// Post-Canvas game input. Edges survive render-only frames and are consumed once by a fixed step.
#[derive(Resource, Default)]
pub struct ScriptGameInput(ScriptInputSample);

impl ScriptGameInput {
    pub fn submit(&mut self, mut next: ScriptInputSample) {
        for &key in &self.0.keys_pressed {
            if !next.keys_pressed.contains(&key) { next.keys_pressed.push(key); }
        }
        for (id, state) in &mut next.gamepads {
            if let Some((_, previous)) = self.0.gamepads.iter().find(|(old_id, _)| old_id == id) {
                for button in PAD_BUTTONS.into_iter().filter(|&button| previous.just_pressed.contains(button)) {
                    state.just_pressed.insert(button);
                }
            }
        }
        self.0 = next;
    }

    pub(crate) fn sample(&self) -> &ScriptInputSample { &self.0 }

    pub fn consume_edges(&mut self) {
        self.0.keys_pressed.clear();
        for (_, state) in &mut self.0.gamepads { state.begin_frame(); }
    }
}

const PAD_BUTTONS: [GamepadButton; 12] = {
    use GamepadButton::*;
    [South, East, West, North, DPadUp, DPadDown, DPadLeft, DPadRight, LeftShoulder, RightShoulder, Start, Select]
};

impl ScriptInputSample {
    pub(crate) fn to_js<'js>(&self, ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
        let input = Object::new(ctx.clone())?;
        let keys = |values: &[KeyCode]| {
            let mut names: Vec<_> = values.iter().map(|key| format!("{key:?}")).collect();
            names.sort_unstable();
            names
        };
        input.set("keysDown", keys(&self.keys_down))?;
        input.set("keysPressed", keys(&self.keys_pressed))?;
        let mut pads = self.gamepads.iter().filter(|(_, state)| state.connected).collect::<Vec<_>>();
        pads.sort_unstable_by_key(|(id, _)| *id);
        let gamepads = rquickjs::Array::new(ctx.clone())?;
        for (index, (id, state)) in pads.into_iter().enumerate() {
            let pad = Object::new(ctx.clone())?;
            pad.set("id", f64::from(id.0))?;
            pad.set("buttonsDown", PAD_BUTTONS.into_iter().filter(|&button| state.pressed.contains(button)).map(|button| format!("{button:?}")).collect::<Vec<_>>())?;
            pad.set("buttonsPressed", PAD_BUTTONS.into_iter().filter(|&button| state.just_pressed.contains(button)).map(|button| format!("{button:?}")).collect::<Vec<_>>())?;
            pad.set("leftStick", array(ctx, state.left_stick.to_array())?)?;
            gamepads.set(index, pad)?;
        }
        input.set("gamepads", gamepads)?;
        Ok(input)
    }
}

pub(crate) fn optional_entity<'js>(ctx: &Ctx<'js>, entity: Option<Entity>) -> rquickjs::Result<Value<'js>> {
    entity.map_or_else(|| Ok(Value::new_null(ctx.clone())), |entity| entity_object(ctx, entity).map(Object::into_value))
}

pub(crate) fn parse_runtime_write<'js>(ctx: &Ctx<'js>, op: &str, value: Value<'js>) -> rquickjs::Result<ScriptRuntimeCommand> {
    use ScriptRuntimeCommand::*;
    let boolean = |v: &Value| v.as_bool().ok_or_else(|| Exception::throw_type(ctx, "expected a boolean"));
    let number = |v: &Value, min: f32, max: f32| {
        let n = v.as_number().ok_or_else(|| Exception::throw_type(ctx, "expected a number"))? as f32;
        if !(min..=max).contains(&n) { return Err(Exception::throw_range(ctx, "runtime number out of range")); }
        Ok(n)
    };
    Ok(match op {
        "setBodyVelocity2D" => BodyVelocity2D(finite_vector(ctx, value, "non-finite body velocity")?),
        "setBodyFrozen2D" => BodyFrozen2D(boolean(&value)?),
        "setAnimatorFloat" | "setAnimatorBool" => {
            let parameter = Object::from_js(ctx, value)?;
            let name: String = parameter.get("name")?;
            if name.is_empty() || name.len() > 256 { return Err(Exception::throw_range(ctx, "invalid animator parameter name")); }
            let value = parameter.get("value")?;
            if op == "setAnimatorFloat" { AnimatorFloat(name, number(&value, -f32::MAX, f32::MAX)?) }
            else { AnimatorBool(name, boolean(&value)?) }
        }
        "setAnimationPaused" => AnimationPaused(boolean(&value)?),
        "setLightIntensity2D" => LightIntensity2D(number(&value, 0.0, 64.0)?),
        "setLightOuterRadius2D" => LightOuterRadius2D(number(&value, 0.0, 1024.0)?),
        "setLightShadows2D" => LightShadows2D(boolean(&value)?),
        "setButtonInteractable" => ButtonInteractable(boolean(&value)?),
        "setTextColor" => TextColor(finite_vector::<4>(ctx, value, "non-finite text color")?.map(|component| component.clamp(0.0, 1.0))),
        "setGridColumns" => GridColumns(u32::from_js(ctx, value)?),
        "setGridSpacing" => GridSpacing(finite_vector::<2>(ctx, value, "non-finite grid spacing")?),
        "setCanvasInputEnabled" => CanvasInputEnabled(boolean(&value)?),
        "setCanvasModal" => CanvasModal(parse_target(ctx, value, None)?),
        "setCanvasFocus" => CanvasFocus(parse_target(ctx, value, None)?),
        "consumeCanvasInput" => ConsumeCanvasInput,
        _ => return Err(Exception::throw_type(ctx, "unknown script host operation")),
    })
}
