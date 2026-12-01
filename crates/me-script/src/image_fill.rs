//! Typed Canvas Image fill API for QuickJS and scene hosts.

use me_base::{ImageFillConfig, ImageFillMethod, SpriteDrawMode};
#[cfg(not(target_arch = "wasm32"))]
use me_base::normalize_fill_amount;
#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{Ctx, Exception, FromJs, IntoJs, Object, Value};

/// Read-only scene field set projected into the callback's script snapshot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptImageFillState {
    pub draw_mode: SpriteDrawMode,
    pub fill: ImageFillConfig,
}

/// One ordered write. Omitted fields are inherited from the live state at commit.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScriptImageFillPatch {
    pub draw_mode: Option<SpriteDrawMode>,
    pub method: Option<ImageFillMethod>,
    pub origin: Option<u8>,
    pub amount: Option<f32>,
    pub clockwise: Option<bool>,
}

impl ScriptImageFillPatch {
    pub fn apply(self, state: ScriptImageFillState) -> ScriptImageFillState {
        ScriptImageFillState {
            draw_mode: self.draw_mode.unwrap_or(state.draw_mode),
            fill: ImageFillConfig {
                method: self.method.unwrap_or(state.fill.method),
                origin: self.origin.unwrap_or(state.fill.origin),
                amount: self.amount.unwrap_or(state.fill.amount),
                clockwise: self.clockwise.unwrap_or(state.fill.clockwise),
            }.normalized(),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy)]
pub(crate) enum ImageFillApi { Config, Amount }

#[cfg(not(target_arch = "wasm32"))]
impl ImageFillApi {
    pub fn getter(op: &str) -> Option<Self> {
        match op { "getImageFill" => Some(Self::Config), "getImageFillAmount" => Some(Self::Amount), _ => None }
    }

    pub fn setter(op: &str) -> Option<Self> {
        match op { "setImageFill" => Some(Self::Config), "setImageFillAmount" => Some(Self::Amount), _ => None }
    }

    pub fn read<'js>(self, ctx: &Ctx<'js>, state: Option<ScriptImageFillState>) -> rquickjs::Result<Value<'js>> {
        let Some(state) = state else { return Ok(Value::new_null(ctx.clone())); };
        if matches!(self, Self::Amount) { return state.fill.amount.into_js(ctx); }
        let object = Object::new(ctx.clone())?;
        object.set("drawMode", match state.draw_mode {
            SpriteDrawMode::Simple => "Simple", SpriteDrawMode::Sliced => "Sliced", SpriteDrawMode::Tiled => "Tiled", SpriteDrawMode::Filled => "Filled",
        })?;
        object.set("method", match state.fill.method {
            ImageFillMethod::Horizontal => "Horizontal", ImageFillMethod::Vertical => "Vertical", ImageFillMethod::Radial90 => "Radial90",
            ImageFillMethod::Radial180 => "Radial180", ImageFillMethod::Radial360 => "Radial360",
        })?;
        object.set("origin", state.fill.origin)?;
        object.set("amount", state.fill.amount)?;
        object.set("clockwise", state.fill.clockwise)?;
        Ok(object.into_value())
    }

    pub fn write<'js>(self, ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<ScriptImageFillPatch> {
        if matches!(self, Self::Amount) {
            return Ok(ScriptImageFillPatch { amount: Some(amount(ctx, value)?), ..ScriptImageFillPatch::default() });
        }
        if value.is_array() || value.is_function() { return Err(Exception::throw_type(ctx, "UiImage fill patch must be an object")); }
        let object = value.into_object().ok_or_else(|| Exception::throw_type(ctx, "UiImage fill patch must be an object"))?;
        Ok(ScriptImageFillPatch {
            draw_mode: optional(&object, "drawMode", |value| draw_mode(ctx, value))?,
            method: optional(&object, "method", |value| method(ctx, value))?,
            origin: optional(&object, "origin", |value| {
                let origin = finite(ctx, value)?;
                if origin.fract() != 0.0 { return Err(Exception::throw_range(ctx, "UiImage fill origin must be an integer")); }
                Ok(origin as u8)
            })?,
            amount: optional(&object, "amount", |value| amount(ctx, value))?,
            clockwise: optional(&object, "clockwise", |value| value.as_bool().ok_or_else(|| Exception::throw_type(ctx, "UiImage fill clockwise must be a boolean")))?,
        })
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn optional<'js, T>(object: &Object<'js>, name: &str, parse: impl FnOnce(Value<'js>) -> rquickjs::Result<T>) -> rquickjs::Result<Option<T>> {
    let value: Value = object.get(name)?;
    if value.is_undefined() { Ok(None) } else { parse(value).map(Some) }
}

#[cfg(not(target_arch = "wasm32"))]
fn finite(ctx: &Ctx<'_>, value: Value<'_>) -> rquickjs::Result<f64> {
    let number = value.as_number().ok_or_else(|| Exception::throw_type(ctx, "UiImage fill value must be a number"))?;
    if !number.is_finite() { return Err(Exception::throw_range(ctx, "UiImage fill value must be finite")); }
    Ok(number)
}

#[cfg(not(target_arch = "wasm32"))]
fn amount(ctx: &Ctx<'_>, value: Value<'_>) -> rquickjs::Result<f32> {
    Ok(normalize_fill_amount(finite(ctx, value)?.clamp(0.0, 1.0) as f32))
}

#[cfg(not(target_arch = "wasm32"))]
fn draw_mode<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<SpriteDrawMode> {
    Ok(match String::from_js(ctx, value)?.as_str() {
        "Simple" => SpriteDrawMode::Simple, "Sliced" => SpriteDrawMode::Sliced, "Tiled" => SpriteDrawMode::Tiled, "Filled" => SpriteDrawMode::Filled,
        _ => return Err(Exception::throw_type(ctx, "unknown UiImage drawMode")),
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn method<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<ImageFillMethod> {
    Ok(match String::from_js(ctx, value)?.as_str() {
        "Horizontal" => ImageFillMethod::Horizontal, "Vertical" => ImageFillMethod::Vertical, "Radial90" => ImageFillMethod::Radial90,
        "Radial180" => ImageFillMethod::Radial180, "Radial360" => ImageFillMethod::Radial360,
        _ => return Err(Exception::throw_type(ctx, "unknown UiImage fill method")),
    })
}
