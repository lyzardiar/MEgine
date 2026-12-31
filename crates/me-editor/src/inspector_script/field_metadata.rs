//! Labels and validation hints for declared field metadata.

use super::{ROW_PAD, ScriptFieldSchema, UiNodeId, UiTree, Value, actions, pk, wrapped};

pub(super) fn hints(tree: &mut UiTree, parent: UiNodeId, width: f32, id: u32, field: &ScriptFieldSchema, value: &Value) {
    let name = &field.name;
    let hint_width = (width - 2.0 * ROW_PAD).max(24.0);
    if field.inspector.read_only {
        wrapped(tree, parent, &format!("ScriptFieldReadOnly_{id}_{name}"), "Read only", pk::MUTED, hint_width);
    }
    if let Some(help) = &field.inspector.tooltip {
        wrapped(tree, parent, &format!("ScriptFieldHelp_{id}_{name}"), help, pk::MUTED, hint_width);
    }
    if let Some(range) = actions::range_hint(field) {
        wrapped(tree, parent, &format!("ScriptFieldRange_{id}_{name}"), &range, if field.inspector.accepts(value) { pk::MUTED } else { pk::WARN }, hint_width);
    }
}
