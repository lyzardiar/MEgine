//! Authored script slot edits and reversible Inspector previews.

use super::{script_assets as assets, script_ui::{Draft, DraftTarget, FieldTarget, ListElement, ListView, Picker, Popup, Preview}};
use crate::state::{ColorTarget, EditorState, FocusPanel, FocusedInput, OpenMenu};
use me_app::App;
use me_base::AssetGuid;
use me_ecs::{Entity, LocalTransform};
use me_scene::{SceneOp, TransactionBatch};
use me_script::{ScriptComponentType, ScriptComponents, ScriptEntityRef, ScriptFieldEntry, ScriptFieldSchema, ScriptFieldType, ScriptFieldValue as Value, ScriptSchema, ScriptSlot};
use std::time::Instant;

#[path = "inspector_script_shared.rs"]
pub(crate) mod shared;
#[path = "inspector_script_actions/field_metadata.rs"]
mod field_metadata;
pub(super) use field_metadata::{accepts_range, begin_slider, dropdown_key, range_hint};
#[cfg(test)]
pub(super) use field_metadata::set_slider_ratio;

impl FieldTarget {
    pub(crate) fn parse(entity: Entity, id: &str, prefix: &str) -> Option<Self> {
        let (slot, name) = id.strip_prefix(prefix)?.split_once('_')?;
        let (slot, element) = if let Some((slot, suffix)) = slot.split_once('~') {
            let (revision, index) = suffix.split_once('~')?;
            (slot, Some(ListElement { revision: revision.parse().ok()?, index: index.parse().ok()? }))
        } else { (slot, None) };
        Some(Self { entity, slot: slot.parse().ok()?, name: name.to_owned(), axis: None, element })
    }

    pub(super) fn suffix(&self) -> String {
        match self.element {
            Some(element) => format!("{}~{}~{}_{}", self.slot, element.revision, element.index, self.name),
            None => format!("{}_{}", self.slot, self.name),
        }
    }

    pub(crate) fn id(&self) -> String {
        let mut id = format!("ScriptField_{}", self.suffix());
        if let Some(axis) = self.axis { id.push_str(["_X", "_Y", "_Z"][axis]); }
        id
    }
}

pub(crate) const SCENE_SCRIPT_READ_ONLY: &str = "Script slots are read-only on objects outside the scene document.";

pub(crate) fn scene_owner(app: &App, entity: Entity) -> bool {
    // Match the authored entity filter used by scene capture.
    app.world.get::<LocalTransform>(entity).is_some()
        && app.world.get::<me_scene::TransientSceneEntity>(entity).is_none()
}

pub(crate) fn require_scene_owner(state: &mut EditorState, app: &App, entity: Entity) -> bool {
    if scene_owner(app, entity) { return true; }
    state.status_message = SCENE_SCRIPT_READ_ONLY.into();
    false
}

pub(crate) const PRIORITY_RANGE: &str = "Enter an integer from -2147483648 to 2147483647.";

impl DraftTarget {
    pub(crate) fn id(&self) -> String {
        match self {
            Self::Field(field) => field.id(),
            Self::SharedField(field) => field.id(),
            Self::ExecutionPriority(_, slot) => format!("ScriptExecutionPriority_{slot}"),
        }
    }
}

fn slots(app: &App, entity: Entity) -> ScriptComponents { app.world.get::<ScriptComponents>(entity).cloned().unwrap_or_default() }

pub(crate) fn slot(app: &App, entity: Entity, id: u32) -> Option<&ScriptSlot> {
    app.world.get::<ScriptComponents>(entity)?.slots.iter().find(|slot| slot.slot_id == id)
}

pub(crate) fn saved<'a>(slot: &'a ScriptSlot, name: &str) -> Option<&'a Value> {
    slot.fields.iter().find(|field| field.name == name).map(|field| &field.value)
}

pub(crate) fn schema(state: &EditorState, slot: &ScriptSlot) -> Option<ScriptSchema> {
    state.script_ui.schema(&state.project_root, slot.script_guid, &slot.script_path, None).result.ok()
}

fn declared_value<'a>(state: &EditorState, app: &'a App, target: &FieldTarget) -> Option<(&'a ScriptSlot, ScriptFieldSchema, Value)> {
    let slot = slot(app, target.entity, target.slot)?;
    let declared = schema(state, slot)?.fields.into_iter().find(|field| field.name == target.name)?;
    let value = saved(slot, &target.name).filter(|value| ScriptFieldType::of(value) == declared.field_type).unwrap_or(&declared.default).clone();
    Some((slot, declared, value))
}

pub(super) fn list_revision(state: &EditorState, entity: Entity, slot: &ScriptSlot, name: &str, value: &Value) -> u64 {
    let mut views = state.script_ui.list_views.borrow_mut();
    let key = (entity, slot.slot_id, name.to_owned());
    if let Some(view) = views.get(&key).filter(|view| list_view_matches(view, slot, value)) { return view.revision; }
    let revision = state.script_ui.list_revision.get().checked_add(1).expect("Inspector list revisions exhausted");
    state.script_ui.list_revision.set(revision);
    views.insert(key, ListView { revision, script_guid: slot.script_guid, script_path: slot.script_path.clone(), value: value.clone() });
    revision
}

fn list_view_matches(view: &ListView, slot: &ScriptSlot, value: &Value) -> bool {
    view.script_guid == slot.script_guid && view.script_path == slot.script_path && &view.value == value
}

fn list_target_matches(state: &EditorState, target: &FieldTarget, element: ListElement, slot: &ScriptSlot, value: &Value) -> bool {
    let views = state.script_ui.list_views.borrow();
    views.get(&(target.entity, target.slot, target.name.clone()))
        .is_some_and(|view| view.revision == element.revision && list_view_matches(view, slot, value))
}

pub(super) fn field(state: &EditorState, app: &App, target: &FieldTarget) -> Option<(ScriptFieldSchema, Value)> {
    let (slot, declared, mut value) = declared_value(state, app, target)?;
    if let Some(element) = target.element {
        if !list_target_matches(state, target, element, slot, &value) { return None; }
        value = value.list_get(element.index)?;
    }
    Some((declared, value))
}

pub(super) fn list_editable(state: &EditorState, app: &App, entity: Entity) -> bool {
    scene_owner(app, entity) && !state.locked_entities.contains(&entity.to_bits())
}

fn has_play_type_drift(state: &EditorState, target: &FieldTarget, slot: &ScriptSlot, declared: &ScriptFieldSchema) -> bool {
    state.is_playing && saved(slot, &target.name).is_some_and(|value| ScriptFieldType::of(value) != declared.field_type)
}

fn commit(state: &mut EditorState, app: &mut App, entity: Entity, before: ScriptComponents, after: ScriptComponents, label: &str) {
    if before == after || !require_scene_owner(state, app, entity) { return; }
    if state.is_playing {
        app.world.entity_mut(entity).insert(after);
        me_script::sync_play_session(&mut app.world);
        super::script_ui::consume_diagnostics(state, app);
    } else {
        state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![SceneOp::SetScripts { entity_bits: entity.to_bits(), before, after }] });
    }
}

pub(crate) fn add_slot(state: &mut EditorState, app: &mut App, entity: Entity, slot: ScriptSlot) {
    if state.is_playing || !require_scene_owner(state, app, entity) { return; }
    let before = slots(app, entity);
    let mut after = before.clone();
    if let Some(id) = after.add_slot(slot) {
        commit(state, app, entity, before, after, "add_script_slot");
        state.script_ui.reveal.set(Some((entity, id)));
    } else { state.log("WARN", "Script slot IDs exhausted"); }
}

fn edit_slot(state: &mut EditorState, app: &mut App, entity: Entity, id: u32, label: &str, change: impl FnOnce(&mut Vec<ScriptSlot>, usize)) {
    let before = slots(app, entity);
    let Some(index) = before.slots.iter().position(|slot| slot.slot_id == id) else { return };
    let mut after = before.clone();
    change(&mut after.slots, index);
    commit(state, app, entity, before, after, label);
}

pub(crate) fn swap_script(state: &mut EditorState, app: &mut App, entity: Entity, id: u32, guid: Option<AssetGuid>, path: String) {
    if state.is_playing { return; }
    edit_slot(state, app, entity, id, "set_script_asset", |slots, index| {
        slots[index].script_guid = guid;
        slots[index].script_path = path;
    });
}

pub(crate) fn move_slot(state: &mut EditorState, app: &mut App, entity: Entity, id: u32, delta: isize) {
    if state.is_playing { return; }
    edit_slot(state, app, entity, id, "move_script_slot", |slots, index| {
        if let Some(other) = index.checked_add_signed(delta).filter(|other| *other < slots.len()) { slots.swap(index, other); }
    });
}

fn write_value(slot: &mut ScriptSlot, name: &str, value: Option<Value>) {
    if let Some(value) = value {
        if let Some(entry) = slot.fields.iter_mut().find(|field| field.name == name) { entry.value = value; }
        else { slot.fields.push(ScriptFieldEntry { name: name.to_owned(), value }); }
    } else { slot.fields.retain(|field| field.name != name); }
}

pub(crate) fn set_field(state: &mut EditorState, app: &mut App, target: &FieldTarget, value: Option<Value>, label: &str) {
    let Some((slot, declared, mut current)) = declared_value(state, app, target) else { return };
    if has_play_type_drift(state, target, slot, &declared) { return; }
    let value = if let Some(element) = target.element {
        if !list_editable(state, app, target.entity) || !list_target_matches(state, target, element, slot, &current) { return; }
        let Some(item) = value else { return };
        if !current.list_set(element.index, item) { return; }
        Some(current)
    } else { value };
    write_field(state, app, target, &declared, value, label);
}

fn write_field(state: &mut EditorState, app: &mut App, target: &FieldTarget, declared: &ScriptFieldSchema, mut value: Option<Value>, label: &str) {
    if !field_metadata::can_write(state, target, declared, value.as_ref()) { return; }
    if let Some(schema) = &declared.data_schema {
        if state.is_playing || state.locked_entities.contains(&target.entity.to_bits()) { return; }
        if let Some(value) = &mut value && !super::script_data::accept(state, schema, value) { return; }
    }
    if value.as_ref().is_some_and(|value| ScriptFieldType::of(value) != declared.field_type) { return; }
    if value.is_some() && slot(app, target.entity, target.slot).and_then(|slot| saved(slot, &target.name)) == value.as_ref() { return; }
    if let (Some(component), Some(value)) = (declared.component_type, &value) && !require_component_reference(state, app, component, value) { return; }
    let value = value.filter(|value| *value != declared.default);
    edit_slot(state, app, target.entity, target.slot, label, |slots, index| write_value(&mut slots[index], &target.name, value));
}

#[derive(Clone, Copy)]
enum ListEdit { Add, Remove, Duplicate, Up, Down }

fn edit_list(state: &mut EditorState, app: &mut App, target: &FieldTarget, edit: ListEdit) {
    let Some(element) = target.element else { return };
    let Some((slot, declared, mut list)) = declared_value(state, app, target) else { return };
    if !list_editable(state, app, target.entity) || has_play_type_drift(state, target, slot, &declared)
        || !list_target_matches(state, target, element, slot, &list) { return; }
    let Some(len) = list.list_len() else { return };
    let index = element.index;
    let (changed, label) = match edit {
        ListEdit::Add if index == len && len < me_script::MAX_SCRIPT_LIST_LEN => {
            let Some(element_type) = declared.field_type.element_type() else { return; };
            (list.list_push(element_type.empty_value()), "add_script_list_item")
        }
        ListEdit::Duplicate if index < len && len < me_script::MAX_SCRIPT_LIST_LEN => {
            let Some(clone) = list.list_get(index) else { return; };
            let pushed = list.list_push(clone);
            if pushed {
                for pos in (index + 2..=len).rev() {
                    list.list_swap(pos, pos - 1);
                }
            }
            (pushed, "duplicate_script_list_item")
        }
        ListEdit::Remove => (list.list_remove(index), "remove_script_list_item"),
        ListEdit::Up if index < len && index > 0 => (list.list_swap(index, index - 1), "move_script_list_item"),
        ListEdit::Down if index < len && index + 1 < len => (list.list_swap(index, index + 1), "move_script_list_item"),
        _ => return,
    };
    if changed { write_field(state, app, target, &declared, Some(list), label); }
}

fn eval_number_expr(input: &str, current: f32) -> Option<f32> {
    let trimmed = input.trim();
    if let Ok(v) = trimmed.parse::<f32>() {
        return v.is_finite().then_some(v);
    }
    let ctx = crate::inspector_pro::expr::EvalContext { current, index: 0, count: 1, seed: 0 };
    crate::inspector_pro::expr::eval_expr(trimmed, ctx)
}

fn parse_text(current: Value, axis: Option<usize>, input: &str, clamp_i32: bool) -> Option<(Value, bool)> {
    let number = |cur: f32| eval_number_expr(input, cur);
    let value = match current {
        Value::I32(cur) => {
            let evaluated = input.trim().parse::<f64>().ok().filter(|v| v.is_finite())
                .or_else(|| {
                    let ctx = crate::inspector_pro::expr::EvalContext { current: cur as f32, index: 0, count: 1, seed: 0 };
                    crate::inspector_pro::expr::eval_expr(input.trim(), ctx).map(f64::from)
                })?.trunc();
            let clamped = evaluated.clamp(i32::MIN as f64, i32::MAX as f64);
            return (clamp_i32 || clamped == evaluated).then_some((Value::I32(clamped as i32), clamped != evaluated));
        }
        Value::F32(cur) => Value::F32(number(cur)?),
        Value::Vec2(mut value) => { let slot = value.get_mut(axis?)?; *slot = number(*slot)?; Value::Vec2(value) }
        Value::Vec3(mut value) => { let slot = value.get_mut(axis?)?; *slot = number(*slot)?; Value::Vec3(value) }
        Value::Str(_) if input.len() <= 16_384 => Value::Str(input.to_owned()),
        _ => return None,
    };
    Some((value, false))
}

pub(crate) fn input_text(state: &mut EditorState, text: &str) {
    let Some(draft) = state.script_ui.draft.as_mut() else { return };
    let bytes = if draft.replace { 0 } else { draft.text.len() };
    if bytes + text.len() > 16_384 {
        state.script_ui.flash = Some((draft.target.id(), Instant::now()));
        state.status_message = "Max 16384 UTF-8 bytes".into();
        return;
    }
    if std::mem::take(&mut draft.replace) { draft.text.clear(); }
    draft.text.push_str(text);
}

pub(crate) fn commit_draft(state: &mut EditorState, app: &mut App) {
    finish_draft(state, app, false);
}

pub(super) fn finish_draft(state: &mut EditorState, app: &mut App, accept_shared: bool) {
    let Some(draft) = state.script_ui.draft.take() else { return };
    state.focused_input = FocusedInput::None;
    state.ime_preedit.clear();
    let target = match draft.target {
        DraftTarget::Field(target) => target,
        DraftTarget::SharedField(target) => {
            if accept_shared && !draft.replace { shared::commit_text(state, app, &target, &draft.text); }
            return;
        }
        DraftTarget::ExecutionPriority(entity, id) => {
            if state.is_playing || slot(app, entity, id).is_none() { return; }
            if let Ok(value) = draft.text.trim().parse::<i32>() {
                edit_slot(state, app, entity, id, "set_script_execution_priority", |slots, index| slots[index].execution_priority = value);
            } else {
                state.script_ui.priority_error = Some((entity, id));
                state.status_message = PRIORITY_RANGE.into();
            }
            return;
        }
    };
    if let Some((declared, current)) = field(state, app, &target) {
        if declared.inspector.read_only { return; }
        let clamp_i32 = declared.inspector.min.is_none() && declared.inspector.max.is_none();
        if let Some((value, clamped)) = parse_text(current, target.axis, &draft.text, clamp_i32) {
            set_field(state, app, &target, Some(value), "set_script_field");
            if clamped { state.status_message = "Clamped to i32 range".into(); }
        } else {
            state.script_ui.flash = Some((target.id(), Instant::now()));
            state.status_message = "Invalid script field value".into();
        }
    }
}

pub(crate) fn begin_execution_priority(state: &mut EditorState, app: &App, entity: Entity, id: u32) {
    if state.is_playing || !require_scene_owner(state, app, entity) { return; }
    let Some(slot) = slot(app, entity, id) else { return; };
    state.script_ui.priority_error = None;
    begin_text_draft(state, DraftTarget::ExecutionPriority(entity, id), slot.execution_priority.to_string());
}

pub(crate) fn begin_draft(state: &mut EditorState, target: FieldTarget, value: &Value) {
    let text = match value {
        Value::I32(value) => value.to_string(),
        Value::F32(value) => value.to_string(),
        Value::Vec2(value) => value[target.axis.unwrap_or(0)].to_string(),
        Value::Vec3(value) => value[target.axis.unwrap_or(0)].to_string(),
        Value::Str(value) => value.clone(),
        _ => return,
    };
    begin_text_draft(state, DraftTarget::Field(target), text);
}

fn begin_text_draft(state: &mut EditorState, target: DraftTarget, text: String) {
    state.focused_input = FocusedInput::InspectorScript;
    state.ime_preedit.clear();
    state.script_ui.draft = Some(Draft { target, text, replace: true });
}

fn target_for_control(state: &EditorState, app: &App, entity: Entity, id: &str) -> Option<(FieldTarget, ScriptFieldSchema, Value)> {
    let mut target = FieldTarget::parse(entity, id, "ScriptField_")?;
    if let Some((declared, value)) = field(state, app, &target) && !matches!(value, Value::Vec2(_) | Value::Vec3(_)) { return Some((target, declared, value)); }
    let (name, axis) = target.name.rsplit_once('_')?;
    let axis = ["X", "Y", "Z"].iter().position(|label| *label == axis)?;
    target.name = name.to_owned();
    target.axis = Some(axis);
    let (declared, value) = field(state, app, &target)?;
    match value {
        Value::Vec2(_) if axis < 2 => Some((target, declared, value)),
        Value::Vec3(_) => Some((target, declared, value)),
        _ => None,
    }
}

pub(crate) fn begin_scrub(state: &mut EditorState, app: &App, id: &str, x: f32) -> bool {
    let Some(entity) = state.inspected_entity().filter(|&entity| scene_owner(app, entity)) else { return false };
    let Some((target, declared, initial)) = target_for_control(state, app, entity, id) else { return false };
    let Some(slot) = slot(app, entity, target.slot) else { return false; };
    if declared.inspector.read_only || has_play_type_drift(state, &target, slot, &declared) || target.element.is_some() && !list_editable(state, app, entity) { return false; }
    if !matches!(initial, Value::I32(_) | Value::F32(_) | Value::Vec2(_) | Value::Vec3(_)) { return false; }
    focus(state, id);
    state.script_ui.preview = Some(Preview { target, before: slots(app, entity), initial, start_x: Some(x), slider_rect: None, pending: None });
    true
}

fn preview_value(state: &mut EditorState, app: &mut App, value: Value) {
    let Some(preview) = &state.script_ui.preview else { return };
    if !scene_owner(app, preview.target.entity) { return; }
    let Some((declared, current)) = field(state, app, &preview.target) else { return };
    if declared.inspector.read_only || ScriptFieldType::of(&current) != ScriptFieldType::of(&value) { return; }
    if value != preview.initial && !declared.inspector.accepts(&value) { return; }
    if preview.target.element.is_some() {
        if list_editable(state, app, preview.target.entity) {
            state.script_ui.preview.as_mut().unwrap().pending = Some(value);
        }
        return;
    }
    let mut after = preview.before.clone();
    let Some(slot) = after.slots.iter_mut().find(|slot| slot.slot_id == preview.target.slot) else { return };
    if value != preview.initial { write_value(slot, &preview.target.name, Some(value)); }
    if app.world.get::<ScriptComponents>(preview.target.entity) != Some(&after) {
        app.world.entity_mut(preview.target.entity).insert(after);
        if state.is_playing { me_script::sync_play_session(&mut app.world); super::script_ui::consume_diagnostics(state, app); }
    }
}

#[cfg(test)]
pub(crate) fn move_scrub(state: &mut EditorState, app: &mut App, x: f32) -> bool {
    move_scrub_with_mods(state, app, x, false, false, false)
}

pub(crate) fn move_scrub_with_mods(state: &mut EditorState, app: &mut App, x: f32, shift: bool, alt: bool, ctrl: bool) -> bool {
    if field_metadata::move_slider(state, app, x) { return true; }
    let Some(preview) = &state.script_ui.preview else { return false };
    let Some(start) = preview.start_x else { return false };
    let delta = x - start;
    if !delta.is_finite() { return true; }
    if delta.abs() < 3.0 {
        preview_value(state, app, preview.initial.clone());
        return true;
    }
    let scale = if shift { 0.1 } else if alt { 10.0 } else { 1.0 };
    let delta_f32 = delta * 0.02 * scale;
    let snap_f = |v: f32| if ctrl { (v * 4.0).round() * 0.25 } else { v };
    let value = match preview.initial {
        Value::I32(value) => {
            let step = (delta * scale / 4.0).round() as i32;
            let raw = value.saturating_add(step);
            Value::I32(if ctrl { ((raw as f32 / 5.0).round() * 5.0) as i32 } else { raw })
        }
        Value::F32(value) => Value::F32(snap_f(value + delta_f32)),
        Value::Vec2(mut value) => { let a = preview.target.axis.unwrap(); value[a] = snap_f(value[a] + delta_f32); Value::Vec2(value) }
        Value::Vec3(mut value) => { let a = preview.target.axis.unwrap(); value[a] = snap_f(value[a] + delta_f32); Value::Vec3(value) }
        _ => return false,
    };
    preview_value(state, app, value);
    true
}

pub(crate) fn finish_preview(state: &mut EditorState, app: &mut App, cancel: bool) -> bool {
    let Some(preview) = state.script_ui.preview.take() else { return false };
    let entity = preview.target.entity;
    if app.world.get_entity(entity).is_err() { return true; }
    let cancel = cancel || !scene_owner(app, entity) || field(state, app, &preview.target).is_none_or(|(declared, value)| {
        declared.inspector.read_only || ScriptFieldType::of(&value) != ScriptFieldType::of(&preview.initial)
            || value != preview.initial && !declared.inspector.accepts(&value)
    });
    if preview.target.element.is_some() {
        if !cancel && list_editable(state, app, entity) && field(state, app, &preview.target).is_some() {
            if let Some(value) = preview.pending.filter(|value| *value != preview.initial) {
                set_field(state, app, &preview.target, Some(value), "set_script_field");
            } else if preview.start_x.is_some() && preview.slider_rect.is_none() {
                begin_draft(state, preview.target, &preview.initial);
            }
        }
        return true;
    }
    let after = slots(app, entity);
    if after != preview.before {
        if !state.is_playing || cancel { app.world.entity_mut(entity).insert(preview.before.clone()); }
        if state.is_playing {
            if cancel { me_script::sync_play_session(&mut app.world); }
        } else if !cancel {
            commit(state, app, entity, preview.before, after, "set_script_field");
        }
    } else if !cancel && preview.start_x.is_some() && preview.slider_rect.is_none() {
        begin_draft(state, preview.target, &preview.initial);
    }
    true
}

pub(crate) fn finish_scrub(state: &mut EditorState, app: &mut App) -> bool {
    state.script_ui.preview.as_ref().is_some_and(|preview| preview.start_x.is_some()) && finish_preview(state, app, false)
}

pub(crate) fn color(state: &EditorState, app: &App) -> [f32; 4] {
    let Some(preview) = state.script_ui.preview.as_ref() else { return [1.0; 4] };
    match field(state, app, &preview.target) {
        Some((_, Value::Color(color))) => if let Some(Value::Color(pending)) = &preview.pending { *pending } else { color },
        _ => [1.0; 4],
    }
}

pub(crate) fn is_hdr_color_field(state: &EditorState, app: &App, slot_id: u32, field_name: &str) -> bool {
    if let Some(preview) = state.script_ui.preview.as_ref()
        && preview.target.slot == slot_id
        && preview.target.name == field_name
    {
        return field(state, app, &preview.target).is_some_and(|(declared, _)| declared.inspector.hdr);
    }
    let Some(entity) = state.inspected_entity() else { return false };
    let target = FieldTarget { entity, slot: slot_id, name: field_name.to_owned(), axis: None, element: None };
    field(state, app, &target).is_some_and(|(declared, _)| declared.inspector.hdr)
}

pub(crate) fn apply_color(state: &mut EditorState, app: &mut App, color: [f32; 4]) {
    let is_hdr = state.script_ui.preview.as_ref()
        .and_then(|preview| field(state, app, &preview.target))
        .is_some_and(|(declared, _)| declared.inspector.hdr);
    let rgb_max = if is_hdr { 64.0 } else { 1.0 };
    if color.iter().all(|channel| channel.is_finite()) {
        preview_value(state, app, Value::Color([
            color[0].clamp(0.0, rgb_max),
            color[1].clamp(0.0, rgb_max),
            color[2].clamp(0.0, rgb_max),
            color[3].clamp(0.0, 1.0),
        ]));
    }
}

pub(crate) fn begin_color(state: &mut EditorState, app: &App, target: FieldTarget, color: [f32; 4]) {
    state.color_target = Some(ColorTarget::ScriptField { slot_id: target.slot, field_name: target.name.clone() });
    state.open_menu = OpenMenu::ColorPicker;
    state.script_ui.preview = Some(Preview { before: slots(app, target.entity), target, initial: Value::Color(color), start_x: None, slider_rect: None, pending: None });
}

pub(crate) fn open_picker(state: &mut EditorState, app: &App, picker: Picker, anchor: &str, entity: Entity, slot: u32, field: Option<FieldTarget>) {
    if !require_scene_owner(state, app, entity) { return; }
    let mut data = None;
    if let Some(target) = &field {
        let Some((declared, value)) = self::field(state, app, target) else { return };
        if declared.inspector.read_only { return; }
        if picker == Picker::Asset {
            if !matches!(value, Value::AssetRef { .. }) || (state.is_playing && declared.data_schema.is_some()) { return; }
            data = declared.data_schema.map(|schema| super::script_data::choices(state, schema));
        }
    } else if picker == Picker::Asset { return; }
    state.close_menus();
    state.open_menu = if picker == Picker::Entity { OpenMenu::ScriptEntityPick } else { OpenMenu::ScriptAssetPick };
    state.script_ui.popup = Some(Popup { picker, data, modules: None, anchor: anchor.into(), entity, slot, field, shared_field: None, query: String::new(), scroll: 0, selected: 0, keyboard_entity: Default::default() });
    state.focused_input = FocusedInput::ScriptMenuSearch;
}

pub(crate) fn prepare_play(state: &mut EditorState, app: &mut App) {
    if let Some(scroll) = state.script_ui.reveal_scroll.take() { state.insp_scroll = scroll; }
    state.script_ui.reveal.set(None); state.script_ui.open_dropdown = None;
    if finish_preview(state, app, false) && matches!(state.color_target, Some(ColorTarget::ScriptField { .. })) { state.color_target = None; }
    crate::keyboard::finish_text_focus(state, app);
    state.close_menus();
}

pub(crate) fn focus(state: &mut EditorState, id: &str) {
    state.focus_panel = FocusPanel::Inspector;
    state.script_ui.keyboard = Some(id.to_owned());
}

fn reference_entity(app: &App, reference: ScriptEntityRef) -> Option<Entity> {
    match reference {
        ScriptEntityRef::Bound { .. } => reference.target(&app.world).filter(|&entity| scene_owner(app, entity)),
        ScriptEntityRef::Entity(id) => {
            #[allow(deprecated)]
            let mut matches = app.world.iter_entities().map(|row| row.id())
                .filter(|&entity| scene_owner(app, entity) && me_scene::record_id(&app.world, entity) == id);
            let entity = matches.next()?;
            matches.next().is_none().then_some(entity)
        }
        _ => None,
    }
}

pub(crate) fn entity_ref(app: &App, reference: ScriptEntityRef) -> Option<Entity> { reference_entity(app, reference) }

pub(super) fn has_component(app: &App, entity: Entity, component: ScriptComponentType) -> bool {
    me_scene::has_script_component(&app.world, entity, component)
}

pub(super) fn require_component_reference(state: &mut EditorState, app: &App, component: ScriptComponentType, value: &Value) -> bool {
    let kind = component.as_str();
    state.status_message = match value {
        Value::EntityRef(ScriptEntityRef::Unassigned) => return true,
        Value::EntityRef(reference) => match reference_entity(app, *reference) {
            Some(entity) if has_component(app, entity, component) => return true,
            Some(entity) => format!("Missing Component ({kind}) on {}", entity_name(app, entity)),
            None => format!("Missing Entity for {kind} reference"),
        },
        _ => format!("Expected a {kind} reference"),
    };
    false
}

pub(crate) fn slot_action(state: &mut EditorState, app: &mut App, entity: Entity, id: u32, action: &str) {
    let Some(slot) = slot(app, entity, id).cloned() else { return };
    match action {
        "Enable" => edit_slot(state, app, entity, id, "enable_script_slot", |slots, i| slots[i].enabled = !slots[i].enabled),
        "MoveUp" => move_slot(state, app, entity, id, -1),
        "MoveDown" => move_slot(state, app, entity, id, 1),
        "Copy" => state.script_ui.copied = Some(slot),
        "PasteNew" => if let Some(mut copied) = state.script_ui.copied.clone() {
            let mut fields = std::mem::take(&mut copied.fields);
            if !super::script_data::prepare_paste(state, app, &copied, &mut fields) { return; }
            copied.fields = fields;
            add_slot(state, app, entity, copied);
        }
        "PasteValues" if !state.is_playing => if let Some(mut copied) = state.script_ui.copied.clone() {
            if let Some(schema) = schema(state, &slot) {
                copied.fields.retain(|field| !schema.fields.iter().any(|declared| declared.name == field.name && declared.inspector.read_only));
            }
            if !super::script_data::prepare_paste(state, app, &slot, &mut copied.fields) { return; }
            edit_slot(state, app, entity, id, "paste_script_values", |slots, i| {
                for field in copied.fields { write_value(&mut slots[i], &field.name, Some(field.value)); }
            });
        },
        "Remove" if !state.is_playing => edit_slot(state, app, entity, id, "remove_script_slot", |slots, i| { slots.remove(i); }),
        "Reset" if !state.is_playing => if let Some(schema) = schema(state, &slot) {
            edit_slot(state, app, entity, id, "reset_script_fields", |slots, i| {
                slots[i].fields.retain(|field| !schema.fields.iter().any(|declared| declared.name == field.name && !declared.inspector.read_only && declared.field_type == ScriptFieldType::of(&field.value)));
            });
        },
        "Locate" | "Open" => if let Some(path) = assets::slot_path(state, &slot) {
            if action == "Locate" { assets::locate(state, &path); }
            else if super::script::creator_source::act(state, &path, false) { return; }
            else if path.to_ascii_lowercase().ends_with(".ts") { crate::script_debug_ui::open_source(state, &me_script::SourceLocation { script_path: path, line: 1, col: 1 }); }
            else { assets::open_external(state, &path); }
        },
        "Reload" => { state.script_ui.invalidate_assets(); let _ = schema(state, &slot); }
        _ => {}
    }
}

pub(crate) fn prune(state: &mut EditorState, app: &mut App, entity: Entity, id: u32, name: Option<&str>) {
    if state.is_playing { return; }
    let Some(schema) = slot(app, entity, id).and_then(|slot| schema(state, slot)) else { return };
    let mut removed = 0;
    edit_slot(state, app, entity, id, "prune_script_fields", |slots, i| {
        let len = slots[i].fields.len();
        slots[i].fields.retain(|field| name.is_some_and(|name| name != field.name) || schema.fields.iter().any(|declared| declared.name == field.name));
        removed = len - slots[i].fields.len();
    });
    if removed > 0 && let Some(entry) = state.console_logs.back_mut().filter(|entry| entry.level == "INFO" && entry.message.starts_with("Applied `prune_script_fields`")) {
        entry.message = format!("Pruned {removed} orphaned field(s) on {}#{id}", entity_name(app, entity));
        state.status_message.clone_from(&entry.message);
    }
}

pub(crate) fn entity_name(app: &App, entity: Entity) -> String {
    app.world.get::<me_scene::SceneName>(entity).map_or_else(|| format!("Entity#{}", entity.index()), |name| name.0.clone())
}

pub(crate) fn trigger_field(state: &mut EditorState, app: &mut App, entity: Entity, id: &str) -> bool {
    if field_metadata::trigger_drawer(state, app, entity, id) { return true; }
    if let Some(target) = FieldTarget::parse(entity, id, "ScriptListFold_") {
        let key = (entity, target.slot, format!("__list__{}", target.name));
        if !state.script_ui.folded_groups.remove(&key) {
            state.script_ui.folded_groups.insert(key);
        }
        state.inspector_pro.bump_fold();
        return true;
    }
    for (prefix, edit) in [("ScriptListAdd_", ListEdit::Add), ("ScriptListDup_", ListEdit::Duplicate), ("ScriptListRemove_", ListEdit::Remove), ("ScriptListUp_", ListEdit::Up), ("ScriptListDown_", ListEdit::Down)] {
        if let Some(target) = FieldTarget::parse(entity, id, prefix) {
            edit_list(state, app, &target, edit);
            return true;
        }
    }
    for (prefix, picker) in [("ScriptField_Asset_", Picker::Asset), ("ScriptField_Entity_", Picker::Entity)] {
        if let Some(target) = FieldTarget::parse(entity, id, prefix) {
            if field(state, app, &target).is_some() { open_picker(state, app, picker, id, entity, target.slot, Some(target)); }
            return true;
        }
    }
    for (prefix, action) in [("ScriptFieldReset_", "reset"), ("ScriptListReset_", "list_reset"), ("ScriptListClear_", "list_clear"), ("ScriptFieldAdopt_", "adopt"), ("ScriptFieldPing_", "locate"), ("ScriptInc_", "+"), ("ScriptDec_", "-")] {
        let Some(target) = FieldTarget::parse(entity, id, prefix) else { continue };
        let Some((declared, value)) = field(state, app, &target) else { return true };
        match (action, value) {
            ("reset", _) => set_field(state, app, &target, None, "reset_script_field"),
            ("list_reset", _) if target.element.is_none() && declared.field_type.element_type().is_some() && list_editable(state, app, entity) => set_field(state, app, &target, None, "reset_script_field"),
            ("list_clear", _) if target.element.is_none() && declared.field_type.element_type().is_some() && list_editable(state, app, entity) => set_field(state, app, &target, Some(declared.field_type.empty_value()), "clear_script_list"),
            ("adopt", _) if !state.is_playing => set_field(state, app, &target, None, "adopt_script_field"),
            ("locate", Value::EntityRef(reference)) => if let Some(entity) = reference_entity(app, reference) { super::script_console::reveal_entity(state, app, entity, None); },
            ("locate", Value::AssetRef { guid, path }) => if let Some(path) = super::script_data::resolve(state, declared.data_schema.as_deref(), guid, &path) { assets::locate(state, &state.rel_path(&path)); },
            ("+" | "-", Value::I32(value)) => set_field(state, app, &target, Some(Value::I32(value.saturating_add(if action == "+" { 1 } else { -1 }))), "set_script_field"),
            _ => {}
        }
        return true;
    }
    let Some((target, declared, value)) = target_for_control(state, app, entity, id) else { return false };
    if declared.inspector.read_only || !require_scene_owner(state, app, entity) { return true; }
    if target.element.is_some() && !list_editable(state, app, entity) { return true; }
    match value {
        Value::Bool(value) => set_field(state, app, &target, Some(Value::Bool(!value)), "set_script_field"),
        Value::Color(value) => begin_color(state, app, target, value),
        value => begin_draft(state, target, &value),
    }
    true
}

#[cfg(test)]
mod wave2c_tests {
    use super::*;

    #[test]
    fn script_numeric_parse_evaluates_math_expressions() {
        assert_eq!(parse_text(Value::F32(10.0), None, "10+5*2", false), Some((Value::F32(20.0), false)));
        assert_eq!(parse_text(Value::I32(10), None, "10+5*2", true), Some((Value::I32(20), false)));
        assert_eq!(parse_text(Value::F32(10.0), None, "+=5", false), Some((Value::F32(15.0), false)));
        assert_eq!(parse_text(Value::Vec2([1.0, 4.0]), Some(1), "sqrt(16)*2", false), Some((Value::Vec2([1.0, 8.0]), false)));
        assert_eq!(parse_text(Value::F32(1.0), None, "1/0", false), None);
    }

    #[test]
    fn script_list_fold_bumps_fold_and_cache_revisions() {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        let entity = app.world.spawn(LocalTransform::IDENTITY).id();
        let fold_before = state.inspector_pro.fold_revision;
        let cache_before = state.inspector_pro.cache_revision;
        assert!(trigger_field(&mut state, &mut app, entity, "ScriptListFold_1_items"));
        assert!(state.inspector_pro.fold_revision > fold_before);
        assert!(state.inspector_pro.cache_revision > cache_before);
    }

    #[test]
    fn script_hdr_color_keeps_alpha_unit_and_allows_rgb_above_one() {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../tmp/docs-artifacts/hdr-script-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(root.join("assets")).unwrap();
        let root = root.canonicalize().unwrap();
        std::fs::write(root.join("assets/Glow.mjs"), r#"export default { fields: {
            tint: { type: 'color', default: [1.0, 0.5, 0.25, 1.0], inspector: { hdr: true } }
        } };"#).unwrap();
        let mut app = crate::build_editor_app(true);
        let entity = app.world.spawn((
            LocalTransform::IDENTITY,
            me_scene::SceneName("GlowObj".into()),
            ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: "assets/Glow.mjs".into(), ..Default::default() }], 2),
        )).id();
        let mut state = EditorState::for_project(root.clone(), root.join("assets"));
        state.select_entity(Some(entity), &app);
        let target = FieldTarget { entity, slot: 1, name: "tint".into(), axis: None, element: None };
        begin_color(&mut state, &app, target, [1.0, 0.5, 0.25, 1.0]);
        assert!(crate::color_picker::hdr::is_hdr_target_in(&state, &app));
        apply_color(&mut state, &mut app, [4.0, 2.0, 0.5, 3.5]);
        assert_eq!(color(&state, &app), [4.0, 2.0, 0.5, 1.0]);
        crate::inspector_actions::apply_inspector_slider("Slider_ColorA", 0.75, &mut state, &mut app);
        assert_eq!(color(&state, &app), [4.0, 2.0, 0.5, 0.75]);
        let _ = std::fs::remove_dir_all(&root);
    }
}
