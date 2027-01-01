//! Typed runtime UI component snapshot and deferred write commands for scripts.

#[cfg(not(target_arch = "wasm32"))]
use crate::host_api::{array, finite_vector};
#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{Array, Ctx, Exception, FromJs, IntoJs, Value};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsValue;

/// Extended UI component properties captured alongside the per-callback snapshot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptUiSnapshot {
    pub size_delta: Option<[f32; 2]>,
    pub anchor_min: Option<[f32; 2]>,
    pub anchor_max: Option<[f32; 2]>,
    pub pivot: Option<[f32; 2]>,
    pub text_font_size: Option<f32>,
    pub text_rich_text: Option<bool>,
    pub text_character_spacing: Option<f32>,
    pub image_flip_x: Option<bool>,
    pub image_flip_y: Option<bool>,
    pub image_corner_radius: Option<f32>,
    pub image_raycast_target: Option<bool>,
    pub slider_min: Option<f32>,
    pub slider_max: Option<f32>,
    pub slider_interactable: Option<bool>,
    pub toggle_interactable: Option<bool>,
    pub dropdown_interactable: Option<bool>,
    pub input_text: Option<String>,
    pub input_read_only: Option<bool>,
    pub input_interactable: Option<bool>,
    pub progress_value: Option<f32>,
    pub progress_normalized: Option<f32>,
    pub progress_min: Option<f32>,
    pub progress_max: Option<f32>,
}

/// Deferred UI component mutation executed during callback commit.
#[derive(Clone, Debug, PartialEq)]
pub enum ScriptUiCommand {
    RectSizeDelta([f32; 2]),
    RectAnchorMin([f32; 2]),
    RectAnchorMax([f32; 2]),
    RectPivot([f32; 2]),
    TextFontSize(f32),
    TextRichText(bool),
    TextCharacterSpacing(f32),
    ImageFlipX(bool),
    ImageFlipY(bool),
    ImageCornerRadius(f32),
    ImageRaycastTarget(bool),
    SliderInteractable(bool),
    ToggleInteractable(bool),
    DropdownInteractable(bool),
    InputFieldText(String),
    InputFieldReadOnly(bool),
    InputFieldInteractable(bool),
    ProgressBarValue(f32),
    ProgressBarMinValue(f32),
    ProgressBarMaxValue(f32),
}

pub(crate) fn is_write(op: &str) -> bool {
    matches!(
        op,
        "setRectSizeDelta"
            | "setRectAnchorMin"
            | "setRectAnchorMax"
            | "setRectPivot"
            | "setTextFontSize"
            | "setTextRichText"
            | "setTextCharacterSpacing"
            | "setImageFlipX"
            | "setImageFlipY"
            | "setImageCornerRadius"
            | "setImageRaycastTarget"
            | "setSliderInteractable"
            | "setToggleInteractable"
            | "setDropdownInteractable"
            | "setInputFieldText"
            | "setInputFieldReadOnly"
            | "setInputFieldInteractable"
            | "setProgressBarValue"
            | "setProgressBarMinValue"
            | "setProgressBarMaxValue"
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn read_js<'js>(
    ctx: &Ctx<'js>,
    op: &str,
    ui: Option<&ScriptUiSnapshot>,
) -> Option<rquickjs::Result<Value<'js>>> {
    fn opt_val<'js>(ctx: &Ctx<'js>, value: Option<impl IntoJs<'js>>) -> rquickjs::Result<Value<'js>> {
        value.map_or_else(|| Ok(Value::new_null(ctx.clone())), |v| v.into_js(ctx))
    }
    fn opt_vec2<'js>(ctx: &Ctx<'js>, value: Option<[f32; 2]>) -> rquickjs::Result<Value<'js>> {
        value.map_or_else(|| Ok(Value::new_null(ctx.clone())), |v| array(ctx, v).map(Array::into_value))
    }
    Some(match op {
        "getRectSizeDelta" => opt_vec2(ctx, ui.and_then(|s| s.size_delta)),
        "getRectAnchorMin" => opt_vec2(ctx, ui.and_then(|s| s.anchor_min)),
        "getRectAnchorMax" => opt_vec2(ctx, ui.and_then(|s| s.anchor_max)),
        "getRectPivot" => opt_vec2(ctx, ui.and_then(|s| s.pivot)),
        "getTextFontSize" => opt_val(ctx, ui.and_then(|s| s.text_font_size)),
        "getTextRichText" => opt_val(ctx, ui.and_then(|s| s.text_rich_text)),
        "getTextCharacterSpacing" => opt_val(ctx, ui.and_then(|s| s.text_character_spacing)),
        "getImageFlipX" => opt_val(ctx, ui.and_then(|s| s.image_flip_x)),
        "getImageFlipY" => opt_val(ctx, ui.and_then(|s| s.image_flip_y)),
        "getImageCornerRadius" => opt_val(ctx, ui.and_then(|s| s.image_corner_radius)),
        "getImageRaycastTarget" => opt_val(ctx, ui.and_then(|s| s.image_raycast_target)),
        "getSliderMinValue" => opt_val(ctx, ui.and_then(|s| s.slider_min)),
        "getSliderMaxValue" => opt_val(ctx, ui.and_then(|s| s.slider_max)),
        "getSliderInteractable" => opt_val(ctx, ui.and_then(|s| s.slider_interactable)),
        "getToggleInteractable" => opt_val(ctx, ui.and_then(|s| s.toggle_interactable)),
        "getDropdownInteractable" => opt_val(ctx, ui.and_then(|s| s.dropdown_interactable)),
        "getInputFieldText" => opt_val(ctx, ui.and_then(|s| s.input_text.as_deref())),
        "getInputFieldReadOnly" => opt_val(ctx, ui.and_then(|s| s.input_read_only)),
        "getInputFieldInteractable" => opt_val(ctx, ui.and_then(|s| s.input_interactable)),
        "getProgressBarValue" => opt_val(ctx, ui.and_then(|s| s.progress_value)),
        "getProgressBarNormalizedValue" => opt_val(ctx, ui.and_then(|s| s.progress_normalized)),
        "getProgressBarMinValue" => opt_val(ctx, ui.and_then(|s| s.progress_min)),
        "getProgressBarMaxValue" => opt_val(ctx, ui.and_then(|s| s.progress_max)),
        _ => return None,
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse_write_js<'js>(
    ctx: &Ctx<'js>,
    op: &str,
    value: Value<'js>,
) -> rquickjs::Result<ScriptUiCommand> {
    use ScriptUiCommand::*;
    let boolean = |v: &Value<'js>| v.as_bool().ok_or_else(|| Exception::throw_type(ctx, "expected a boolean"));
    let finite_f32 = |v: &Value<'js>| {
        let n = v.as_number().ok_or_else(|| Exception::throw_type(ctx, "expected a number"))? as f32;
        if !n.is_finite() { return Err(Exception::throw_range(ctx, "expected a finite number")); }
        Ok(n)
    };
    Ok(match op {
        "setRectSizeDelta" => RectSizeDelta(finite_vector::<2>(ctx, value, "non-finite sizeDelta")?),
        "setRectAnchorMin" => RectAnchorMin(finite_vector::<2>(ctx, value, "non-finite anchorMin")?),
        "setRectAnchorMax" => RectAnchorMax(finite_vector::<2>(ctx, value, "non-finite anchorMax")?),
        "setRectPivot" => RectPivot(finite_vector::<2>(ctx, value, "non-finite pivot")?),
        "setTextFontSize" => TextFontSize(finite_f32(&value)?.clamp(1.0, 512.0)),
        "setTextRichText" => TextRichText(boolean(&value)?),
        "setTextCharacterSpacing" => TextCharacterSpacing(finite_f32(&value)?),
        "setImageFlipX" => ImageFlipX(boolean(&value)?),
        "setImageFlipY" => ImageFlipY(boolean(&value)?),
        "setImageCornerRadius" => ImageCornerRadius(finite_f32(&value)?.max(0.0)),
        "setImageRaycastTarget" => ImageRaycastTarget(boolean(&value)?),
        "setSliderInteractable" => SliderInteractable(boolean(&value)?),
        "setToggleInteractable" => ToggleInteractable(boolean(&value)?),
        "setDropdownInteractable" => DropdownInteractable(boolean(&value)?),
        "setInputFieldText" => {
            let text = String::from_js(ctx, value)?;
            if text.len() > crate::host_api::MAX_TEXT_BYTES {
                return Err(Exception::throw_range(ctx, "text exceeds 16 KiB"));
            }
            InputFieldText(text)
        }
        "setInputFieldReadOnly" => InputFieldReadOnly(boolean(&value)?),
        "setInputFieldInteractable" => InputFieldInteractable(boolean(&value)?),
        "setProgressBarValue" => ProgressBarValue(finite_f32(&value)?),
        "setProgressBarMinValue" => ProgressBarMinValue(finite_f32(&value)?),
        "setProgressBarMaxValue" => ProgressBarMaxValue(finite_f32(&value)?),
        _ => return Err(Exception::throw_type(ctx, "unknown UI operation")),
    })
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn read_web(
    op: &str,
    ui: Option<&ScriptUiSnapshot>,
) -> Option<crate::web_value::JsResult<JsValue>> {
    use crate::web_value::array;
    fn opt_val(value: Option<impl Into<JsValue>>) -> JsValue {
        value.map_or(JsValue::NULL, Into::into)
    }
    fn opt_vec2(value: Option<[f32; 2]>) -> JsValue {
        value.map_or(JsValue::NULL, array)
    }
    Some(Ok(match op {
        "getRectSizeDelta" => opt_vec2(ui.and_then(|s| s.size_delta)),
        "getRectAnchorMin" => opt_vec2(ui.and_then(|s| s.anchor_min)),
        "getRectAnchorMax" => opt_vec2(ui.and_then(|s| s.anchor_max)),
        "getRectPivot" => opt_vec2(ui.and_then(|s| s.pivot)),
        "getTextFontSize" => opt_val(ui.and_then(|s| s.text_font_size)),
        "getTextRichText" => opt_val(ui.and_then(|s| s.text_rich_text)),
        "getTextCharacterSpacing" => opt_val(ui.and_then(|s| s.text_character_spacing)),
        "getImageFlipX" => opt_val(ui.and_then(|s| s.image_flip_x)),
        "getImageFlipY" => opt_val(ui.and_then(|s| s.image_flip_y)),
        "getImageCornerRadius" => opt_val(ui.and_then(|s| s.image_corner_radius)),
        "getImageRaycastTarget" => opt_val(ui.and_then(|s| s.image_raycast_target)),
        "getSliderMinValue" => opt_val(ui.and_then(|s| s.slider_min)),
        "getSliderMaxValue" => opt_val(ui.and_then(|s| s.slider_max)),
        "getSliderInteractable" => opt_val(ui.and_then(|s| s.slider_interactable)),
        "getToggleInteractable" => opt_val(ui.and_then(|s| s.toggle_interactable)),
        "getDropdownInteractable" => opt_val(ui.and_then(|s| s.dropdown_interactable)),
        "getInputFieldText" => opt_val(ui.and_then(|s| s.input_text.as_deref())),
        "getInputFieldReadOnly" => opt_val(ui.and_then(|s| s.input_read_only)),
        "getInputFieldInteractable" => opt_val(ui.and_then(|s| s.input_interactable)),
        "getProgressBarValue" => opt_val(ui.and_then(|s| s.progress_value)),
        "getProgressBarNormalizedValue" => opt_val(ui.and_then(|s| s.progress_normalized)),
        "getProgressBarMinValue" => opt_val(ui.and_then(|s| s.progress_min)),
        "getProgressBarMaxValue" => opt_val(ui.and_then(|s| s.progress_max)),
        _ => return None,
    }))
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn parse_write_web(op: &str, value: &JsValue) -> crate::web_value::JsResult<ScriptUiCommand> {
    use crate::web_value::{boolean, range_error, scalar, string, type_error, vector};
    use ScriptUiCommand::*;
    Ok(match op {
        "setRectSizeDelta" => RectSizeDelta(vector(value)?),
        "setRectAnchorMin" => RectAnchorMin(vector(value)?),
        "setRectAnchorMax" => RectAnchorMax(vector(value)?),
        "setRectPivot" => RectPivot(vector(value)?),
        "setTextFontSize" => TextFontSize(scalar(value)?.clamp(1.0, 512.0)),
        "setTextRichText" => TextRichText(boolean(value)?),
        "setTextCharacterSpacing" => TextCharacterSpacing(scalar(value)?),
        "setImageFlipX" => ImageFlipX(boolean(value)?),
        "setImageFlipY" => ImageFlipY(boolean(value)?),
        "setImageCornerRadius" => ImageCornerRadius(scalar(value)?.max(0.0)),
        "setImageRaycastTarget" => ImageRaycastTarget(boolean(value)?),
        "setSliderInteractable" => SliderInteractable(boolean(value)?),
        "setToggleInteractable" => ToggleInteractable(boolean(value)?),
        "setDropdownInteractable" => DropdownInteractable(boolean(value)?),
        "setInputFieldText" => {
            let text = string(value)?;
            if text.len() > crate::host_api::MAX_TEXT_BYTES {
                return Err(range_error("text exceeds 16 KiB"));
            }
            InputFieldText(text)
        }
        "setInputFieldReadOnly" => InputFieldReadOnly(boolean(value)?),
        "setInputFieldInteractable" => InputFieldInteractable(boolean(value)?),
        "setProgressBarValue" => ProgressBarValue(scalar(value)?),
        "setProgressBarMinValue" => ProgressBarMinValue(scalar(value)?),
        "setProgressBarMaxValue" => ProgressBarMaxValue(scalar(value)?),
        _ => return Err(type_error("unknown UI operation")),
    })
}
