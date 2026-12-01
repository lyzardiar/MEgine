use me_base::AssetGuid;
use me_ecs::Entity;
#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{Array, Ctx, Exception, FromJs, Value};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

pub const MAX_UI_CALLBACK_DEPTH: u8 = 4;
pub const MAX_SCRIPT_DROPDOWN_OPTIONS: usize = 1024;

/// A requested write before scene-level normalization. The scene host owns component mutation.
#[derive(Debug, PartialEq)]
pub enum CanvasControlCommand {
    SetSliderValue(f32),
    SetToggleOn(bool),
    SetDropdownValue(i32),
    SetDropdownOptions(Vec<ScriptDropdownOption>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptDropdownOption {
    pub text: String,
    pub interactable: bool,
    pub sprite_guid: Option<AssetGuid>,
    pub sprite_path: String,
    pub sprite_slice_id: u32,
}

/// The committed value and display text snapshot supplied to either kind of callback.
#[derive(Clone, Debug, PartialEq)]
pub enum CanvasControlValue {
    Slider(f32),
    Toggle(bool),
    Dropdown { index: i32, option_text: String },
}

/// One effective change produced by a scene-host write, in scene dispatch order.
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasValueChange {
    pub entity: Entity,
    pub value: CanvasControlValue,
}

/// A notification for both the declared binding and component slots. Pass the same event
/// to both phases so child notifications inherit the cascade depth and warning state.
#[derive(Clone, Debug)]
pub struct CanvasValueEvent {
    change: CanvasValueChange,
    dispatch: CanvasDispatch,
}

impl CanvasValueEvent {
    /// Start a new cascade for a committed change originating outside the script host.
    pub fn new(entity: Entity, value: CanvasControlValue) -> Self {
        Self::with_dispatch(CanvasValueChange { entity, value }, CanvasDispatch { depth: 1, ..Default::default() })
    }

    pub fn entity(&self) -> Entity { self.change.entity }
    pub fn value(&self) -> &CanvasControlValue { &self.change.value }
    pub fn depth(&self) -> u8 { self.dispatch.depth }

    pub(crate) fn dispatch(&self) -> CanvasDispatch { self.dispatch.clone() }

    pub(crate) fn with_dispatch(mut change: CanvasValueChange, dispatch: CanvasDispatch) -> Self {
        if let CanvasControlValue::Dropdown { index: -1, option_text } = &mut change.value { option_text.clear(); }
        Self { change, dispatch }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct CanvasDispatch {
    pub depth: u8,
    pub warned: Arc<AtomicBool>,
}

impl CanvasDispatch {
    pub fn first_overflow(&self) -> bool { !self.warned.swap(true, Ordering::Relaxed) }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse_canvas_write<'js>(ctx: &Ctx<'js>, op: &str, value: Value<'js>, notify: Option<Value<'js>>) -> rquickjs::Result<(CanvasControlCommand, bool)> {
    use CanvasControlCommand::*;
    let command = match op {
        "setSliderValue" => SetSliderValue(finite(ctx, &value)?.clamp(f64::from(f32::MIN), f64::from(f32::MAX)) as f32),
        "setToggleOn" => SetToggleOn(boolean(ctx, &value, "toggle value must be a boolean")?),
        "setDropdownValue" => SetDropdownValue(finite(ctx, &value)?.trunc() as i32),
        "setDropdownOptions" => return Ok((SetDropdownOptions(parse_options(ctx, value)?), false)),
        _ => unreachable!("canvas write operation is selected by the host"),
    };
    let notify = match notify.filter(|value| !value.is_undefined()) {
        Some(value) => boolean(ctx, &value, "notify must be a boolean")?,
        None => false,
    };
    Ok((command, notify))
}

#[cfg(not(target_arch = "wasm32"))]
fn finite(ctx: &Ctx<'_>, value: &Value<'_>) -> rquickjs::Result<f64> {
    let number = value.as_number().ok_or_else(|| Exception::throw_type(ctx, "control value must be a number"))?;
    if number.is_finite() { return Ok(number); }
    Err(Exception::throw_range(ctx, "control value must be finite"))
}

#[cfg(not(target_arch = "wasm32"))]
fn boolean(ctx: &Ctx<'_>, value: &Value<'_>, message: &str) -> rquickjs::Result<bool> {
    value.as_bool().ok_or_else(|| Exception::throw_type(ctx, message))
}

#[cfg(not(target_arch = "wasm32"))]
fn string<'js>(ctx: &Ctx<'js>, value: Value<'js>, message: &str) -> rquickjs::Result<String> {
    if !value.is_string() { return Err(Exception::throw_type(ctx, message)); }
    String::from_js(ctx, value)
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_options<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<Vec<ScriptDropdownOption>> {
    let array = value.into_array().ok_or_else(|| Exception::throw_type(ctx, "dropdown options must be an array"))?;
    let count = array.len();
    if count > MAX_SCRIPT_DROPDOWN_OPTIONS { return Err(Exception::throw_range(ctx, "dropdown options exceed 1024 items")); }
    (0..count).map(|index| parse_option(ctx, &array, index)).collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_option<'js>(ctx: &Ctx<'js>, array: &Array<'js>, index: usize) -> rquickjs::Result<ScriptDropdownOption> {
    let value: Value = array.get(index)?;
    if value.is_string() {
        return Ok(ScriptDropdownOption { text: String::from_js(ctx, value)?, interactable: true, sprite_guid: None, sprite_path: String::new(), sprite_slice_id: 0 });
    }
    let option = value.into_object().filter(|option| !option.is_array() && !option.is_function())
        .ok_or_else(|| Exception::throw_type(ctx, "dropdown option must be a string or object"))?;
    let text = string(ctx, option.get("text")?, "dropdown option text must be a string")?;
    let interactable: Value = option.get("interactable")?;
    let interactable = interactable.is_undefined() || boolean(ctx, &interactable, "dropdown option interactable must be a boolean")?;
    let guid: Value = option.get("spriteGuid")?;
    let sprite_guid = if guid.is_undefined() || guid.is_null() { None } else {
        let guid = string(ctx, guid, "dropdown option spriteGuid must be a string or null")?;
        Some(guid.parse().map_err(|_| Exception::throw_type(ctx, "dropdown option spriteGuid is invalid"))?)
    };
    let path: Value = option.get("spritePath")?;
    let sprite_path = if path.is_undefined() { String::new() } else { string(ctx, path, "dropdown option spritePath must be a string")? };
    let slice: Value = option.get("spriteSliceId")?;
    let sprite_slice_id = if slice.is_undefined() { 0 } else {
        let slice = finite(ctx, &slice)?;
        if !(0.0..=f64::from(u32::MAX)).contains(&slice) || slice.fract() != 0.0 {
            return Err(Exception::throw_range(ctx, "dropdown option spriteSliceId must be a u32"));
        }
        slice as u32
    };
    Ok(ScriptDropdownOption { text, interactable, sprite_guid, sprite_path, sprite_slice_id })
}
