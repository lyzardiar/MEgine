//! Ordered script field controls for the Inspector.

use super::{actions, build_value, button, column, drawers, property, wrapped, App, EditorState, FieldTarget, FontKind, ScriptFieldSchema, ScriptSlot, UiNodeId, UiTree, Value, ic, kit, pk};
use super::script_ui::ListElement;
use me_script::MAX_SCRIPT_LIST_LEN;

pub(super) fn fold_key(entity: me_ecs::Entity, slot: u32, name: &str) -> (me_ecs::Entity, u32, String) {
    (entity, slot, format!("__list__{name}"))
}

pub(super) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32, slot: &ScriptSlot, field: &ScriptFieldSchema, target: &FieldTarget, list: &Value, len: usize, changed: bool, editable: bool) {
    let key = target.suffix();
    let enabled = editable && actions::list_editable(state, app, target.entity);
    let open = !state.script_ui.folded_groups.contains(&fold_key(target.entity, target.slot, &target.name));
    let group = column(tree, &format!("ScriptList_{key}"), 4.0, 0.0);
    tree.add_child(parent, group);
    let header = property(tree, group, &format!("ScriptProperty_{key}"), field.inspector_label(), field.field_type.as_str(), width < 260.0, changed, 24.0);
    if let Some(help) = &field.inspector.tooltip { tree.set_tooltip(header, help.clone()); }
    list_button(tree, state, header, &format!("ScriptListFold_{key}"), if open { "Collapse array" } else { "Expand array" }, if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, true);
    let count = format!("[{len}]");
    let label = kit::text_grow(tree, format!("ScriptListCount_{key}"), &count, 11.0, pk::MUTED, FontKind::Mono);
    tree.add_child(header, label);
    if len > MAX_SCRIPT_LIST_LEN {
        list_button(tree, state, header, &format!("ScriptListReset_{key}"), "Reset array", ic::ROTATE_CCW, enabled);
        wrapped(tree, group, &format!("ScriptListOverflow_{key}"), &format!("Array exceeds {MAX_SCRIPT_LIST_LEN} items. Reset array to edit."), pk::WARN, width - 16.0);
        return;
    }
    let revision = actions::list_revision(state, target.entity, slot, &target.name, list);
    let new_item = FieldTarget { element: Some(ListElement { revision, index: len }), ..target.clone() };
    button(tree, state, header, &format!("ScriptListAdd_{}", new_item.suffix()), "Add", Some(ic::PLUS), Some(48.0), enabled && len < MAX_SCRIPT_LIST_LEN);
    if len > 0 {
        list_button(tree, state, header, &format!("ScriptListClear_{key}"), "Clear all items", ic::X, enabled);
    }
    list_button(tree, state, header, &format!("ScriptListReset_{key}"), "Reset array", ic::ROTATE_CCW, enabled && changed);
    if !open { return; }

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
        let height = drawers::value_height(state, &item, field, value, enabled, narrow);
        let row_height = if split { 24.0 } else { height };
        let row = kit::row(tree, format!("ScriptListRow_{suffix}"), row_height, 4.0, [5.0, 0.0]);
        tree.add_child(group, row);
        let index_label = format!("[{index}]");
        let index_id = format!("ScriptListIndex_{suffix}");
        let label = if split { kit::text_grow(tree, index_id, &index_label, 11.0, pk::MUTED, FontKind::Mono) }
            else { kit::text(tree, index_id, &index_label, 11.0, pk::MUTED, FontKind::Mono, Some(36.0)) };
        tree.add_child(row, label);
        if !split { build_value(tree, app, state, row, width - 142.0, narrow, field, item.clone(), value, enabled); }
        list_button(tree, state, row, &format!("ScriptListDup_{suffix}"), "Duplicate item", ic::COPY, enabled && len < MAX_SCRIPT_LIST_LEN);
        list_button(tree, state, row, &format!("ScriptListUp_{suffix}"), "Move item up", ic::CHEVRON_UP, enabled && index > 0);
        list_button(tree, state, row, &format!("ScriptListDown_{suffix}"), "Move item down", ic::CHEVRON_DOWN, enabled && index + 1 < len);
        list_button(tree, state, row, &format!("ScriptListRemove_{suffix}"), "Remove item", ic::TRASH_2, enabled);
        if split {
            let inputs = kit::row(tree, format!("ScriptListInput_{suffix}"), height, 4.0, [5.0, 0.0]);
            tree.add_child(group, inputs);
            build_value(tree, app, state, inputs, width, narrow, field, item.clone(), value, enabled);
        }
        drawers::after_property(tree, state, group, width, narrow, field, &item, value, enabled);
    }
}

fn list_button(tree: &mut UiTree, state: &EditorState, row: UiNodeId, id: &str, label: &str, icon: char, enabled: bool) {
    button(tree, state, row, id, "", Some(icon), Some(22.0), enabled);
    if let Some(node) = tree.get(row).and_then(|row| row.children.last()).copied() {
        tree.get_mut(node).unwrap().accessible_label = Some(label.into());
        tree.set_tooltip(node, label);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_script::{ScriptComponents, ScriptFieldEntry};
    use std::{path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../../tmp/docs-artifacts/w2c-lists-{}-{stamp}", std::process::id()));
            std::fs::create_dir_all(root.join("assets")).unwrap();
            Self(root.canonicalize().unwrap())
        }
    }
    impl Drop for TempDir { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

    fn build_tree(app: &App, state: &EditorState, entity: me_ecs::Entity) -> UiTree {
        let mut tree = UiTree::new();
        let root = tree.spawn("InspectorContent", me_ui::WidgetKind::Panel, me_ui::UiStyle { width: Some(420.0), height: Some(1200.0), ..Default::default() });
        tree.set_root(root);
        super::super::build(&mut tree, app, state, root, entity, 420.0);
        tree.compute_layout(420.0, 1200.0);
        tree
    }

    #[test]
    fn array_foldout_duplicate_clear_and_element_slider_drawer() {
        let dir = TempDir::new();
        std::fs::write(dir.0.join("assets/Arr.mjs"), r#"export default { fields: {
            weights: { type: 'f32[]', default: [0.25, 0.75], inspector: { slider: true, min: 0, max: 1 } }
        } };"#).unwrap();
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::for_project(dir.0.clone(), dir.0.join("assets"));
        let entity = app.world.spawn((
            me_ecs::LocalTransform::IDENTITY,
            me_scene::SceneName("ArrOwner".into()),
            ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: "assets/Arr.mjs".into(), fields: Vec::<ScriptFieldEntry>::new(), ..Default::default() }], 2),
        )).id();
        state.selected = Some(entity);

        let tree = build_tree(&app, &state, entity);
        assert!(tree.iter().any(|(_, n)| n.name.starts_with("ScriptSlider_") && n.name.ends_with("_weights")));
        assert!(tree.iter().any(|(_, n)| n.name == "ScriptListCount_1_weights" && matches!(&n.kind, me_ui::WidgetKind::Label { text, .. } if text == "[2]")));

        let dup_id = tree.iter().find(|(_, n)| n.name.starts_with("ScriptListDup_") && n.name.contains("~0_weights")).unwrap().1.name.clone();
        assert!(actions::trigger_field(&mut state, &mut app, entity, &dup_id));
        assert_eq!(actions::saved(actions::slot(&app, entity, 1).unwrap(), "weights"), Some(&Value::F32List(vec![0.25, 0.25, 0.75])));

        assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptListFold_1_weights"));
        let folded = build_tree(&app, &state, entity);
        assert!(!folded.iter().any(|(_, n)| n.name.starts_with("ScriptListRow_")));
        assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptListFold_1_weights"));

        assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptListClear_1_weights"));
        assert_eq!(actions::saved(actions::slot(&app, entity, 1).unwrap(), "weights"), Some(&Value::F32List(Vec::new())));
    }
}
