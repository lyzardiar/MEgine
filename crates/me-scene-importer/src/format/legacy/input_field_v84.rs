//! Frozen input-field payloads through MSCENE92.
use crate::{CanvasEntityBinding, InputContentType, InputFieldEditStyle, InputLineType, InputTextBinding, SerializedUiInputField};
use rkyv::{Archive, Deserialize};

// Legacy readers disambiguate older Prefab layouts by round-tripping the payload.
#[derive(Archive, Deserialize, rkyv::Serialize)]
#[cfg_attr(test, derive(Default, serde::Deserialize), serde(default))]
pub(super) struct InputFieldV84 {
    pub interactable: bool,
    pub text: String,
    pub character_limit: u32,
    pub line_type: InputLineType,
    pub content_type: InputContentType,
    pub read_only: bool,
    pub text_entity: CanvasEntityBinding,
    pub placeholder_entity: CanvasEntityBinding,
    pub normal_color: [f32; 4],
    pub focused_color: [f32; 4],
    pub disabled_color: [f32; 4],
    pub on_value_changed: InputTextBinding,
    pub on_submit: InputTextBinding,
}

impl From<InputFieldV84> for SerializedUiInputField {
    fn from(input: InputFieldV84) -> Self {
        Self {
            interactable: input.interactable,
            text: input.text,
            character_limit: input.character_limit,
            line_type: input.line_type,
            content_type: input.content_type,
            read_only: input.read_only,
            text_entity: input.text_entity,
            placeholder_entity: input.placeholder_entity,
            normal_color: input.normal_color,
            focused_color: input.focused_color,
            disabled_color: input.disabled_color,
            on_value_changed: input.on_value_changed,
            on_submit: input.on_submit,
            edit_style: None,
            on_end_edit: InputTextBinding::None,
        }
    }
}

#[cfg(test)]
impl From<SerializedUiInputField> for InputFieldV84 {
    fn from(input: SerializedUiInputField) -> Self {
        Self {
            interactable: input.interactable,
            text: input.text,
            character_limit: input.character_limit,
            line_type: input.line_type,
            content_type: input.content_type,
            read_only: input.read_only,
            text_entity: input.text_entity,
            placeholder_entity: input.placeholder_entity,
            normal_color: input.normal_color,
            focused_color: input.focused_color,
            disabled_color: input.disabled_color,
            on_value_changed: input.on_value_changed,
            on_submit: input.on_submit,
        }
    }
}

/// Inline style from MSCENE85 through MSCENE92, before configurable width.
#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(rkyv::Serialize))]
pub(super) struct EditStyleV92 {
    caret_color: [f32; 4],
    selection_color: [f32; 4],
    caret_blink_interval_ms: u32,
}

impl From<EditStyleV92> for InputFieldEditStyle {
    fn from(style: EditStyleV92) -> Self {
        Self {
            caret_color: style.caret_color,
            selection_color: style.selection_color,
            caret_blink_interval_ms: style.caret_blink_interval_ms,
            ..Self::default()
        }
    }
}

#[cfg(test)]
impl From<InputFieldEditStyle> for EditStyleV92 {
    fn from(style: InputFieldEditStyle) -> Self {
        Self {
            caret_color: style.caret_color,
            selection_color: style.selection_color,
            caret_blink_interval_ms: style.caret_blink_interval_ms,
        }
    }
}

/// MSCENE85 and MSCENE86 added caret styling before End Edit was available.
#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(rkyv::Serialize))]
pub(super) struct InputFieldV86 {
    pub interactable: bool,
    pub text: String,
    pub character_limit: u32,
    pub line_type: InputLineType,
    pub content_type: InputContentType,
    pub read_only: bool,
    pub text_entity: CanvasEntityBinding,
    pub placeholder_entity: CanvasEntityBinding,
    pub normal_color: [f32; 4],
    pub focused_color: [f32; 4],
    pub disabled_color: [f32; 4],
    pub on_value_changed: InputTextBinding,
    pub on_submit: InputTextBinding,
    pub edit_style: Option<EditStyleV92>,
}

impl From<InputFieldV86> for SerializedUiInputField {
    fn from(input: InputFieldV86) -> Self {
        let InputFieldV86 { interactable, text, character_limit, line_type, content_type, read_only, text_entity, placeholder_entity,
            normal_color, focused_color, disabled_color, on_value_changed, on_submit, edit_style } = input;
        Self { interactable, text, character_limit, line_type, content_type, read_only, text_entity, placeholder_entity,
            normal_color, focused_color, disabled_color, on_value_changed, on_submit, edit_style: edit_style.map(Into::into), on_end_edit: InputTextBinding::None }
    }
}

#[cfg(test)]
impl From<SerializedUiInputField> for InputFieldV86 {
    fn from(input: SerializedUiInputField) -> Self {
        let SerializedUiInputField { interactable, text, character_limit, line_type, content_type, read_only, text_entity, placeholder_entity,
            normal_color, focused_color, disabled_color, on_value_changed, on_submit, edit_style, .. } = input;
        Self { interactable, text, character_limit, line_type, content_type, read_only, text_entity, placeholder_entity,
            normal_color, focused_color, disabled_color, on_value_changed, on_submit, edit_style: edit_style.map(Into::into) }
    }
}

/// MSCENE87 through MSCENE92 inserted End Edit immediately before the style.
#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(rkyv::Serialize))]
pub(super) struct InputFieldV92 {
    interactable: bool,
    text: String,
    character_limit: u32,
    line_type: InputLineType,
    content_type: InputContentType,
    read_only: bool,
    text_entity: CanvasEntityBinding,
    placeholder_entity: CanvasEntityBinding,
    normal_color: [f32; 4],
    focused_color: [f32; 4],
    disabled_color: [f32; 4],
    on_value_changed: InputTextBinding,
    on_submit: InputTextBinding,
    on_end_edit: InputTextBinding,
    edit_style: Option<EditStyleV92>,
}

impl From<InputFieldV92> for SerializedUiInputField {
    fn from(input: InputFieldV92) -> Self {
        let InputFieldV92 { interactable, text, character_limit, line_type, content_type, read_only, text_entity, placeholder_entity,
            normal_color, focused_color, disabled_color, on_value_changed, on_submit, on_end_edit, edit_style } = input;
        Self { interactable, text, character_limit, line_type, content_type, read_only, text_entity, placeholder_entity,
            normal_color, focused_color, disabled_color, on_value_changed, on_submit, on_end_edit, edit_style: edit_style.map(Into::into) }
    }
}

#[cfg(test)]
impl From<SerializedUiInputField> for InputFieldV92 {
    fn from(input: SerializedUiInputField) -> Self {
        let SerializedUiInputField { interactable, text, character_limit, line_type, content_type, read_only, text_entity, placeholder_entity,
            normal_color, focused_color, disabled_color, on_value_changed, on_submit, on_end_edit, edit_style } = input;
        Self { interactable, text, character_limit, line_type, content_type, read_only, text_entity, placeholder_entity,
            normal_color, focused_color, disabled_color, on_value_changed, on_submit, on_end_edit, edit_style: edit_style.map(Into::into) }
    }
}
