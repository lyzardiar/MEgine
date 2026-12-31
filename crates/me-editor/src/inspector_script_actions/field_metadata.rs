//! Validation and feedback for declared field metadata.

use super::{EditorState, FieldTarget, Instant, ScriptFieldSchema, ScriptFieldType, Value};

pub(in crate::inspector_panel) fn range_hint(declared: &ScriptFieldSchema) -> Option<String> {
    let format = |bound: f64| if declared.field_type == ScriptFieldType::F32 { (bound as f32).to_string() } else { bound.to_string() };
    match (declared.inspector.min.map(format), declared.inspector.max.map(format)) {
        (Some(min), Some(max)) => Some(format!("Range: {min} to {max}")),
        (Some(min), None) => Some(format!("Minimum: {min}")),
        (None, Some(max)) => Some(format!("Maximum: {max}")),
        (None, None) => None,
    }
}

pub(in crate::inspector_panel) fn accepts_range(state: &mut EditorState, declared: &ScriptFieldSchema, value: &Value) -> bool {
    if declared.inspector.accepts(value) { return true; }
    if let Some(hint) = range_hint(declared) { state.status_message = format!("{} · {hint}", declared.inspector_label()); }
    false
}

pub(super) fn can_write(state: &mut EditorState, target: &FieldTarget, declared: &ScriptFieldSchema, value: Option<&Value>) -> bool {
    if declared.inspector.read_only { return false; }
    if let Some(value) = value && !accepts_range(state, declared, value) {
        state.script_ui.flash = Some((target.id(), Instant::now()));
        return false;
    }
    true
}
