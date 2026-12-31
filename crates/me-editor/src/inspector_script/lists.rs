//! Ordered script field controls for the Inspector.

use super::{actions, build_value, button, column, property, value_height, wrapped, App, EditorState, FieldTarget, FontKind, ScriptFieldSchema, ScriptSlot, UiNodeId, UiTree, Value, ic, kit, pk};
use super::script_ui::ListElement;
use me_script::MAX_SCRIPT_LIST_LEN;

pub(super) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32, slot: &ScriptSlot, field: &ScriptFieldSchema, target: &FieldTarget, list: &Value, len: usize, changed: bool, editable: bool) {
    let key = target.suffix();
    let enabled = editable && actions::list_editable(state, app, target.entity);
    let group = column(tree, &format!("ScriptList_{key}"), 4.0, 0.0);
    tree.add_child(parent, group);
    let header = property(tree, group, &format!("ScriptProperty_{key}"), field.inspector_label(), field.field_type.as_str(), width < 260.0, changed, 24.0);
    let count = if len == 1 { "1 item".into() } else { format!("{len} items") };
    let label = kit::text_grow(tree, format!("ScriptListCount_{key}"), &count, 11.0, pk::MUTED, FontKind::Sans);
    tree.add_child(header, label);
    if len > MAX_SCRIPT_LIST_LEN {
        list_button(tree, state, header, &format!("ScriptListReset_{key}"), "Reset array", ic::ROTATE_CCW, enabled);
        wrapped(tree, group, &format!("ScriptListOverflow_{key}"), &format!("Array exceeds {MAX_SCRIPT_LIST_LEN} items. Reset array to edit."), pk::WARN, width - 16.0);
        return;
    }
    let revision = actions::list_revision(state, target.entity, slot, &target.name, list);
    let new_item = FieldTarget { element: Some(ListElement { revision, index: len }), ..target.clone() };
    button(tree, state, header, &format!("ScriptListAdd_{}", new_item.suffix()), "Add", Some(ic::PLUS), Some(48.0), enabled && len < MAX_SCRIPT_LIST_LEN);
    list_button(tree, state, header, &format!("ScriptListReset_{key}"), "Reset array", ic::ROTATE_CCW, enabled && changed);

    for index in 0..len {
        let Some(value) = list.list_get(index) else { continue };
        let item = FieldTarget { element: Some(ListElement { revision, index }), ..target.clone() };
        let pending = state.script_ui.preview.as_ref().filter(|preview| {
            preview.target.entity == item.entity && preview.target.slot == item.slot && preview.target.name == item.name && preview.target.element == item.element
        }).and_then(|preview| preview.pending.as_ref());
        let value = pending.unwrap_or(&value);
        let suffix = item.suffix();
        let split = width < 340.0;
        let narrow = width < 260.0;
        let height = value_height(value, narrow);
        let row_height = if split { 24.0 } else { height };
        let row = kit::row(tree, format!("ScriptListRow_{suffix}"), row_height, 4.0, [5.0, 0.0]);
        tree.add_child(group, row);
        let index_label = format!("[{index}]");
        let index_id = format!("ScriptListIndex_{suffix}");
        let label = if split { kit::text_grow(tree, index_id, &index_label, 11.0, pk::MUTED, FontKind::Mono) }
            else { kit::text(tree, index_id, &index_label, 11.0, pk::MUTED, FontKind::Mono, Some(36.0)) };
        tree.add_child(row, label);
        if !split { build_value(tree, app, state, row, width - 116.0, narrow, field, item.clone(), value, enabled); }
        list_button(tree, state, row, &format!("ScriptListUp_{suffix}"), "Move item up", ic::CHEVRON_UP, enabled && index > 0);
        list_button(tree, state, row, &format!("ScriptListDown_{suffix}"), "Move item down", ic::CHEVRON_DOWN, enabled && index + 1 < len);
        list_button(tree, state, row, &format!("ScriptListRemove_{suffix}"), "Remove item", ic::TRASH_2, enabled);
        if split {
            let inputs = kit::row(tree, format!("ScriptListInput_{suffix}"), height, 4.0, [5.0, 0.0]);
            tree.add_child(group, inputs);
            build_value(tree, app, state, inputs, width, narrow, field, item, value, enabled);
        }
    }
}

fn list_button(tree: &mut UiTree, state: &EditorState, row: UiNodeId, id: &str, label: &str, icon: char, enabled: bool) {
    button(tree, state, row, id, "", Some(icon), Some(22.0), enabled);
    if let Some(node) = tree.get(row).and_then(|row| row.children.last()).copied() {
        tree.get_mut(node).unwrap().accessible_label = Some(label.into());
    }
}
