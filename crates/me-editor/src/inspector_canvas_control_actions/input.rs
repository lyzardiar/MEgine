//! Shared Input Field enum choices, event parameters and explicit text repairs.
use super::*;
use crate::inspector_actions::{fields::edit_selection, multi_components::Value};
use crate::state::CompKind;

pub(super) fn choice(input: &UiInputField, id: &str) -> Option<usize> {
    let binding = match id {
        "Drop_FieldLineType" => return LINES.iter().position(|&v| v == input.line_type),
        "Drop_FieldContentType" => return TYPES.iter().position(|&v| v == input.content_type),
        "List_InputOnValueChanged" => &input.on_value_changed,
        "List_InputOnSubmit" => &input.on_submit,
        "List_InputOnEndEdit" => &input.on_end_edit,
        _ => return None,
    };
    Some(match binding { InputTextBinding::None => 0, InputTextBinding::SyncText { .. } => 1, InputTextBinding::ScriptCallback { .. } => 2 })
}

pub(super) fn pick(input: &mut UiInputField, id: &str, index: usize) {
    if choice(input, id) == Some(index) { return; }
    match id {
        "Drop_FieldLineType" => input.line_type = LINES[index],
        "Drop_FieldContentType" => {
            input.content_type = TYPES[index];
            if matches!(input.content_type, InputContentType::IntegerNumber | InputContentType::DecimalNumber) {
                let options = UiInputField { character_limit: 0, ..input.clone() };
                input.text = normalized_text(&options, &input.text);
            }
        }
        "List_InputOnValueChanged" | "List_InputOnSubmit" | "List_InputOnEndEdit" => {
            let binding = match id { "List_InputOnSubmit" => &mut input.on_submit, "List_InputOnEndEdit" => &mut input.on_end_edit, _ => &mut input.on_value_changed };
            *binding = match index {
                1 => InputTextBinding::SyncText { target_name: String::new(), prefix: String::new() },
                2 => InputTextBinding::ScriptCallback { fn_name: String::new() },
                _ => InputTextBinding::None,
            };
        }
        _ => {}
    }
}

pub(super) fn repair(state: &mut EditorState, app: &mut App, id: &str) -> bool {
    if !matches!(id, "Btn_InputApplyLimit" | "Btn_InputReplaceNewlines") { return false; }
    if state.canvas_fields_folded.contains(Control::Input.fold_id()) { return true; }
    edit_selection(state, app, CompKind::CanvasControl(Control::Input), |v| if let Value::Input(input) = v {
        if id == "Btn_InputApplyLimit" {
            if input.character_limit > 0 && let Some((end, _)) = input.text.char_indices().nth(input.character_limit as usize) { input.text.truncate(end); }
        } else if input.line_type == InputLineType::SingleLine && input.text.contains(['\n', '\r']) {
            input.text = input.text.replace("\r\n", " ").replace(['\n', '\r'], " ");
        }
    });
    true
}

pub(super) fn event_field<'i, 's>(input: &'i UiInputField, id: &'s str) -> Option<(&'i InputTextBinding, &'s str)> {
    let (event, part) = id.strip_prefix("Input_InputEvent")?.split_once('_')?;
    let binding = match event { "Submit" => &input.on_submit, "Changed" => &input.on_value_changed, _ => return None };
    match (binding, part) {
        (InputTextBinding::SyncText { .. }, "Target" | "Prefix") | (InputTextBinding::ScriptCallback { .. }, "Function") => Some((binding, part)),
        _ => None,
    }
}
