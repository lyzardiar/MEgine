//! Shared authored fields for the Inspector selection.

use super::{DraftTarget, ScriptComponents, ScriptFieldSchema, ScriptFieldType, ScriptSchema, ScriptSlot, Value, begin_text_draft, saved};
use crate::state::{EditorState, FocusedInput, OpenMenu};
use super::super::script_ui::{Picker, Popup};
use me_app::App;
use me_ecs::Entity;
use me_scene::{SceneOp, TransactionBatch};
use std::{hash::{DefaultHasher, Hash, Hasher}, sync::Arc};

#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct Target {
    slots: Arc<[(Entity, u32)]>,
    module: Arc<str>,
    schema_hash: [u8; 32],
    name: Arc<str>,
    axis: Option<usize>,
    element: Option<(usize, Arc<[u64]>)>,
}

impl Target {
    pub(crate) fn id(&self) -> String {
        let mut key = DefaultHasher::new();
        self.hash(&mut key);
        let axis = self.axis.map_or("value", |axis| ["X", "Y", "Z", "W"][axis]);
        let index = self.element.as_ref().map_or_else(String::new, |(index, _)| format!("item{index}_"));
        format!("ScriptShared_{}_{}_{}_{index}{:016x}", self.slots[0].1, axis, self.name, key.finish())
    }
}

pub(crate) struct Field {
    pub target: Target,
    pub declared: Arc<ScriptFieldSchema>,
    pub kind: ScriptFieldType,
    pub value: Option<Value>,
    pub editable: bool,
}

pub(crate) struct Group {
    pub module: String,
    pub fields: Vec<Field>,
}

pub(crate) struct Selection {
    pub groups: Vec<Group>,
    pub unmatched: bool,
}

pub(crate) fn inspect(state: &EditorState, app: &App) -> Option<Selection> {
    let entities = state.inspected_entities();
    if entities.len() < 2 { return None; }
    let scripts: Vec<_> = entities.iter().map(|&entity| app.world.get::<ScriptComponents>(entity)).collect();
    if scripts.iter().all(|scripts| scripts.is_none_or(|scripts| scripts.slots.is_empty())) { return None; }
    state.script_ui.list_views.borrow_mut().retain(|(entity, slot_id, _), _| {
        entities.contains(entity) && super::slot(app, *entity, *slot_id).is_some()
    });
    let editable = entities.iter().all(|&entity| super::scene_owner(app, entity)
        && crate::inspector_actions::components::edit_lock(state, entity).is_empty());
    let schemas: Vec<Vec<(&ScriptSlot, ScriptSchema)>> = scripts.iter().map(|scripts| scripts.into_iter().flat_map(|scripts| &scripts.slots)
        .filter_map(|slot| state.script_ui.read_schema(&state.project_root, slot.script_guid, &slot.script_path, None, false)
            .result.ok().map(|schema| (slot, schema))).collect()).collect();
    let mut selection = Selection { groups: Vec::new(), unmatched: false };
    for (_, candidate) in &schemas[0] {
        let matches: Option<Vec<_>> = schemas.iter().map(|schemas| {
            let mut matches = schemas.iter().filter(|(_, schema)| schema.module_specifier == candidate.module_specifier);
            let (slot, schema) = matches.next()?;
            (matches.next().is_none() && schema.content_blake3 == candidate.content_blake3).then_some(*slot)
        }).collect();
        let Some(matches) = matches else { continue; };
        let slots: Arc<[_]> = entities.iter().zip(&matches).map(|(&entity, slot)| (entity, slot.slot_id)).collect();
        let module: Arc<str> = candidate.module_specifier.as_str().into();
        let mut fields = Vec::new();
        for declared in &candidate.fields {
            let values: Option<Vec<_>> = matches.iter().map(|slot| {
                let value = saved(slot, &declared.name).unwrap_or(&declared.default);
                (ScriptFieldType::of(value) == declared.field_type).then_some(value)
            }).collect();
            let Some(values) = values else { selection.unmatched = true; continue; };
            let target = Target { slots: slots.clone(), module: module.clone(), schema_hash: candidate.content_blake3, name: declared.name.as_str().into(), axis: None, element: None };
            let declared = Arc::new(declared.clone());
            let editable = editable && !declared.inspector.read_only;
            if let Some(kind) = declared.field_type.element_type() {
                let len = values[0].list_len().unwrap_or_default();
                let same_len = values.iter().all(|value| value.list_len() == Some(len));
                if same_len && (1..=me_script::MAX_SCRIPT_LIST_LEN).contains(&len) {
                    let revisions: Arc<[u64]> = slots.iter().zip(&matches).zip(&values)
                        .map(|((&(entity, _), slot), value)| super::list_revision(state, entity, slot, &declared.name, value)).collect();
                    for index in 0..len {
                        let items: Vec<_> = values.iter().map(|value| value.list_get(index).expect("common list index")).collect();
                        let target = Target { element: Some((index, revisions.clone())), ..target.clone() };
                        push_controls(&mut fields, target, &declared, kind, &items.iter().collect::<Vec<_>>(), editable);
                    }
                } else {
                    fields.push(Field { target, declared: declared.clone(), kind: declared.field_type, value: same_len.then(|| values[0].clone()), editable: false });
                }
            } else {
                push_controls(&mut fields, target, &declared, declared.field_type, &values, editable);
            }
        }
        selection.groups.push(Group { module: candidate.module_specifier.clone(), fields });
    }
    selection.unmatched |= scripts.iter().any(|scripts| scripts.map_or(0, |scripts| scripts.slots.len()) != selection.groups.len());
    Some(selection)
}

fn push_controls(fields: &mut Vec<Field>, target: Target, declared: &Arc<ScriptFieldSchema>, kind: ScriptFieldType, values: &[&Value], editable: bool) {
    let axes: &[usize] = match kind { ScriptFieldType::Vec2 => &[0, 1], ScriptFieldType::Vec3 => &[0, 1, 2], ScriptFieldType::Color => &[0, 1, 2, 3], _ => &[] };
    if axes.is_empty() {
        let value = values.iter().all(|value| *value == values[0]).then(|| values[0].clone());
        fields.push(Field { target, declared: declared.clone(), kind, value, editable });
        return;
    }
    for &axis in axes {
        let first = control_value(values[0], Some(axis));
        let value = values.iter().all(|value| control_value(value, Some(axis)) == first).then_some(first);
        let target = Target { axis: Some(axis), ..target.clone() };
        fields.push(Field { target, declared: declared.clone(), kind, value, editable });
    }
}

fn control_value(value: &Value, axis: Option<usize>) -> Value {
    match (value, axis) {
        (Value::Vec2(value), Some(axis)) => Value::F32(value[axis]),
        (Value::Vec3(value), Some(axis)) => Value::F32(value[axis]),
        (Value::Color(value), Some(axis)) => Value::F32(value[axis]),
        _ => value.clone(),
    }
}

fn editable_field(state: &EditorState, app: &App, matches: impl Fn(&Target) -> bool) -> Option<Field> {
    inspect(state, app)?.groups.into_iter().flat_map(|group| group.fields).find(|field| field.editable && matches(&field.target))
}

pub(crate) fn editable_target(state: &EditorState, app: &App, target: &Target) -> Option<Field> {
    editable_field(state, app, |current| current == target)
}

pub(crate) fn activate(state: &mut EditorState, app: &mut App, id: &str) {
    let Some(field) = editable_field(state, app, |target| target.id() == id) else { return; };
    if let Some(picker) = reference_picker(field.kind) {
        let data = field.declared.data_schema.clone().map(|schema| super::super::script_data::choices(state, schema));
        let (entity, slot) = field.target.slots[0];
        state.close_menus();
        state.open_menu = if picker == Picker::Entity { OpenMenu::ScriptEntityPick } else { OpenMenu::ScriptAssetPick };
        state.script_ui.popup = Some(Popup { picker, data, modules: None, anchor: id.into(), entity, slot, field: None, shared_field: Some(field.target),
            query: String::new(), scroll: 0, selected: 0, keyboard_entity: Default::default() });
        state.focused_input = FocusedInput::ScriptMenuSearch;
    } else if field.kind == ScriptFieldType::Bool {
        let value = !matches!(field.value, Some(Value::Bool(true)));
        commit(state, app, field, Value::Bool(value));
    } else {
        let text = field.value.as_ref().map_or_else(String::new, display_value);
        begin_text_draft(state, DraftTarget::SharedField(field.target), text);
    }
}

pub(crate) fn display_value(value: &Value) -> String {
    match value {
        Value::F32(value) => value.to_string(),
        Value::I32(value) => value.to_string(),
        Value::Str(value) => value.clone(),
        _ => super::super::script::describe(value),
    }
}

pub(crate) fn reference_picker(kind: ScriptFieldType) -> Option<Picker> {
    match kind { ScriptFieldType::Entity => Some(Picker::Entity), ScriptFieldType::Asset => Some(Picker::Asset), _ => None }
}

pub(crate) fn label(field: &Field) -> String {
    let mut label = field.declared.inspector_label().to_owned();
    if let Some((index, _)) = &field.target.element { label.push_str(&format!(" [{index}]")); }
    if let Some(axis) = field.target.axis {
        let axes = if field.kind == ScriptFieldType::Color { ["R", "G", "B", "A"] } else { ["X", "Y", "Z", ""] };
        label.push_str(&format!(" · {}", axes[axis]));
    }
    label
}

pub(super) fn commit_text(state: &mut EditorState, app: &mut App, target: &Target, text: &str) {
    let Some(field) = editable_target(state, app, target) else { return; };
    let value = if field.kind == ScriptFieldType::I32 {
        text.trim().parse().ok().map(Value::I32)
    } else {
        let current = control_value(&field.kind.empty_value(), target.axis);
        super::parse_text(current, None, text, false).map(|(value, _)| value)
    };
    let value = value.filter(|value| field.kind != ScriptFieldType::Color
        || matches!(value, Value::F32(value) if (0.0..=1.0).contains(value)));
    if let Some(value) = value { commit(state, app, field, value); }
    else {
        state.script_ui.flash = Some((target.id(), std::time::Instant::now()));
        state.status_message = "Invalid script field value".into();
    }
}

pub(crate) fn commit(state: &mut EditorState, app: &mut App, field: Field, mut value: Value) {
    let expected = if field.target.axis.is_some() { ScriptFieldType::F32 } else { field.kind };
    if ScriptFieldType::of(&value) != expected { return; }
    if let Some(schema) = field.declared.data_schema.as_deref() && !super::super::script_data::accept(state, schema, &mut value) { return; }
    if let Some(component) = field.declared.component_type && !super::require_component_reference(state, app, component, &value) { return; }
    if !super::accepts_range(state, &field.declared, &value) {
        state.script_ui.flash = Some((field.target.id(), std::time::Instant::now()));
        return;
    }
    let mut ops = Vec::new();
    for &(entity, slot_id) in field.target.slots.iter() {
        let before = super::slots(app, entity);
        let mut after = before.clone();
        let Some(slot) = after.slots.iter_mut().find(|slot| slot.slot_id == slot_id) else { return; };
        let current = saved(slot, &field.target.name).unwrap_or(&field.declared.default);
        let item = if let Some((index, _)) = &field.target.element {
            let Some(item) = current.list_get(*index) else { return; };
            item
        } else { current.clone() };
        let next_item = match (item, field.target.axis, &value) {
            (Value::Vec2(mut axes), Some(axis), Value::F32(value)) => { axes[axis] = *value; Value::Vec2(axes) }
            (Value::Vec3(mut axes), Some(axis), Value::F32(value)) => { axes[axis] = *value; Value::Vec3(axes) }
            (Value::Color(mut axes), Some(axis), Value::F32(value)) => { axes[axis] = *value; Value::Color(axes) }
            _ => value.clone(),
        };
        let next = if let Some((index, _)) = &field.target.element {
            let mut list = current.clone();
            if !list.list_set(*index, next_item) { return; }
            list
        } else { next_item };
        if next == *current { continue; }
        super::write_value(slot, &field.target.name, (next != field.declared.default).then_some(next));
        ops.push(SceneOp::SetScripts { entity_bits: entity.to_bits(), before, after });
    }
    if !ops.is_empty() { state.commit_tx(app, TransactionBatch { label: "set_shared_script_field".into(), ops }); }
}
