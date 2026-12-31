//! Shared script field controls for the Inspector selection.

use super::{App, DraftTarget, EditorState, FontKind, ROW_PAD, ScriptEntityRef, ScriptFieldType, UiNodeId, UiTree, Value, actions, column, focus, ic, input_box, kit, picker, pk, property, script_ui, wrapped};

pub(in crate::inspector_panel) fn build_shared(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32) {
    let Some(selection) = actions::shared::inspect(state, app) else { return; };
    let body = column(tree, "SharedScriptComponents", 4.0, ROW_PAD);
    tree.add_child(parent, body);
    if selection.unmatched {
        wrapped(tree, body, "SharedScriptUnmatched", "Only matching script slots and fields are shown.", pk::MUTED, width - 2.0 * ROW_PAD);
    }
    for group in selection.groups {
        let section = column(tree, &format!("SharedScript_{}", group.module), 2.0, 0.0);
        tree.add_child(body, section);
        wrapped(tree, section, "SharedScriptLabel", &group.module, pk::HI, width - 2.0 * ROW_PAD);
        for field in group.fields {
            let id = field.target.id();
            let label = actions::shared::label(&field);
            let row = property(tree, section, &id, &label, field.kind.as_str(), width < 280.0, false, 24.0);
            if field.kind == ScriptFieldType::Bool {
                let value = field.value.map(|value| matches!(value, Value::Bool(true)));
                let checkbox = crate::insp_widgets::checkbox_value(tree, &id, value, field.editable);
                tree.get_mut(checkbox).unwrap().accessible_label = Some(format!("{label}: {}", value.map_or("Mixed", |value| if value { "On" } else { "Off" })));
                tree.add_child(row, checkbox);
                focus(tree, state, checkbox, field.editable);
            } else {
                let value = match &field.value {
                    Some(Value::EntityRef(reference)) => actions::entity_ref(app, *reference).map_or_else(
                        || if *reference == ScriptEntityRef::Unassigned { "None".into() } else { "Missing Entity".into() },
                        |entity| actions::entity_name(app, entity)),
                    Some(Value::AssetRef { path, .. }) if path.is_empty() => "None".into(),
                    Some(value) => actions::shared::display_value(value),
                    None if field.kind.element_type().is_some() => "Mixed lengths".into(),
                    None => "Mixed".into(),
                };
                if let Some(kind) = actions::shared::reference_picker(field.kind) {
                    let icon = if kind == script_ui::Picker::Entity { ic::CROSSHAIR } else { ic::FILE };
                    picker(tree, state, row, &id, &value, false, field.editable, Some(icon));
                } else if field.editable {
                    input_box(tree, state, row, DraftTarget::SharedField(field.target), &value, None, field.kind == ScriptFieldType::String, true);
                } else {
                    let label = kit::text_grow(tree, &id, &format!("{value} · Read-only"), 11.0, pk::MUTED, FontKind::Sans);
                    tree.add_child(row, label);
                }
            }
            if let Some(hint) = actions::range_hint(&field.declared) {
                wrapped(tree, section, &format!("{id}::range"), &hint, pk::MUTED, width - 2.0 * ROW_PAD);
            }
        }
    }
}
