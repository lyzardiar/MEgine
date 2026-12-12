//! Frozen input-field payload from MSCENE84 and earlier readers.
use crate::{CanvasEntityBinding, InputContentType, InputLineType, InputTextBinding, SerializedUiInputField};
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
    pub edit_style: Option<crate::InputFieldEditStyle>,
}

impl From<InputFieldV86> for SerializedUiInputField {
    fn from(input: InputFieldV86) -> Self {
        let InputFieldV86 { interactable, text, character_limit, line_type, content_type, read_only, text_entity, placeholder_entity,
            normal_color, focused_color, disabled_color, on_value_changed, on_submit, edit_style } = input;
        Self { interactable, text, character_limit, line_type, content_type, read_only, text_entity, placeholder_entity,
            normal_color, focused_color, disabled_color, on_value_changed, on_submit, edit_style, on_end_edit: InputTextBinding::None }
    }
}

#[cfg(test)]
impl From<SerializedUiInputField> for InputFieldV86 {
    fn from(input: SerializedUiInputField) -> Self {
        let SerializedUiInputField { interactable, text, character_limit, line_type, content_type, read_only, text_entity, placeholder_entity,
            normal_color, focused_color, disabled_color, on_value_changed, on_submit, edit_style, .. } = input;
        Self { interactable, text, character_limit, line_type, content_type, read_only, text_entity, placeholder_entity,
            normal_color, focused_color, disabled_color, on_value_changed, on_submit, edit_style }
    }
}
