//! All targets and their linked children are edited in a single transaction.
use super::*;
use crate::inspector_actions::{components::{self, Value}, fields::edit_selection, header::common, transforms::MIXED};
use crate::state::CompKind;

pub(crate) fn editable(state: &EditorState, world: &World, control: Control) -> bool {
    !state.inspected_entities().is_empty() && state.inspected_entities().iter().all(|&e|
        components::editable(state, e, CompKind::CanvasControl(control)) && control.present(world, e))
}

pub(crate) fn replace(state: &mut EditorState, app: &mut App, control: Control, values: Vec<(Entity, Value)>, verb: &str) -> bool {
    if !editable(state, &app.world, control) { return false; }
    let mut edits = ControlEdits::default();
    for (e, value) in values {
        if !state.inspected_entities().contains(&e) { return false; }
        let (edit, movement) = match value {
            Value::Mask(v) if control == Control::Mask => {
                if app.world.get::<RectMask2D>(e) == Some(&v) { continue; }
                (Edit::RectMask2D(Some(v)), None)
            }
            Value::Scroll(v) if control == Control::Scroll => {
                let Some(old) = app.world.get::<ScrollRect>(e) else { return false; };
                if old == &v { continue; }
                let movement = if v.normalized_position != old.normalized_position { Some(ScrollMove::Jump) }
                    else if v.movement_type != old.movement_type && v.movement_type == ScrollMovementType::Clamped { Some(ScrollMove::Clamp) }
                    else { None };
                (Edit::ScrollRect(Some(v)), movement)
            }
            Value::Input(v) if control == Control::Input => {
                if app.world.get::<UiInputField>(e) == Some(&*v) { continue; }
                (Edit::InputField(Some(*v)), None)
            }
            _ => return false,
        };
        if edits.push(state, app, e, edit, movement).is_none() { return false; }
    }
    commit(state, app, &format!("{verb} {}", control.title()), edits.ops)
}

fn check_kind(id: &str) -> Option<Control> {
    match id {
        "Chk_RectMaskEnabled" => Some(Control::Mask),
        "Chk_ScrollEnabled" | "Chk_ScrollHorizontal" | "Chk_ScrollVertical" => Some(Control::Scroll),
        "Chk_InputHeaderInteractable" | "Chk_InputInteractable" => Some(Control::Input),
        _ => None,
    }
}

pub(crate) fn checked(state: &EditorState, app: &App, id: &str) -> Option<bool> {
    common(state, app, |a, e| Some(match id {
        "Chk_RectMaskEnabled" => a.world.get::<RectMask2D>(e)?.enabled,
        "Chk_ScrollEnabled" => a.world.get::<ScrollRect>(e)?.enabled,
        "Chk_ScrollHorizontal" => a.world.get::<ScrollRect>(e)?.horizontal,
        "Chk_ScrollVertical" => a.world.get::<ScrollRect>(e)?.vertical,
        "Chk_InputHeaderInteractable" | "Chk_InputInteractable" => a.world.get::<UiInputField>(e)?.interactable,
        _ => return None,
    })).flatten()
}

pub(crate) fn choice(state: &EditorState, app: &App, id: &str) -> Option<usize> {
    common(state, app, |a, e| {
        if id == "Drop_ScrollMovementType" { return Some(usize::from(a.world.get::<ScrollRect>(e)?.movement_type == ScrollMovementType::Unrestricted)); }
        let input = a.world.get::<UiInputField>(e)?;
        let binding = match id {
            "Drop_FieldLineType" => return LINES.iter().position(|&v| v == input.line_type),
            "Drop_FieldContentType" => return TYPES.iter().position(|&v| v == input.content_type),
            "List_InputOnValueChanged" => &input.on_value_changed,
            "List_InputOnSubmit" => &input.on_submit,
            _ => return None,
        };
        Some(match binding { InputTextBinding::None => 0, InputTextBinding::SyncText { .. } => 1, InputTextBinding::ScriptCallback { .. } => 2 })
    }).flatten()
}

pub(super) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(kind) = check_kind(id) {
        let next = checked(state, app, id) != Some(true);
        edit_selection(state, app, CompKind::CanvasControl(kind), |v| match v {
            Value::Mask(m) => m.enabled = next,
            Value::Scroll(s) => match id {
                "Chk_ScrollHorizontal" => s.horizontal = next,
                "Chk_ScrollVertical" => s.vertical = next,
                _ => s.enabled = next,
            },
            Value::Input(i) => i.interactable = next,
            _ => {}
        });
        return true;
    }
    if id == "Btn_MaskPadReset" {
        edit_selection(state, app, CompKind::CanvasControl(Control::Mask), |v| if let Value::Mask(m) = v { m.padding = [0.0; 4]; });
        return true;
    }
    if id == "Drop_ScrollMovementType" {
        if editable(state, &app.world, Control::Scroll) && !state.canvas_fields_folded.contains(Control::Scroll.fold_id()) { command::open_picker(state, id); }
        return true;
    }
    if let Some(value) = id.strip_prefix("CanvasControlPick_Drop_ScrollMovementType_") {
        if matches!(value, "0" | "1") && !state.canvas_fields_folded.contains(Control::Scroll.fold_id()) {
            edit_selection(state, app, CompKind::CanvasControl(Control::Scroll), |v| if let Value::Scroll(s) = v {
                s.movement_type = if value == "0" { ScrollMovementType::Clamped } else { ScrollMovementType::Unrestricted };
            });
        }
        return true;
    }
    if matches!(id, "Btn_ScrollJumpTop" | "Btn_ScrollJumpCenter" | "Btn_ScrollJumpBottom") {
        let target = match id { "Btn_ScrollJumpTop" => "1", "Btn_ScrollJumpCenter" => "0.5", _ => "0" };
        if let Some(batch) = field_ops(state, app, NORM[1], |_, _| Some(target.into())) { commit(state, app, &batch.label, batch.ops); }
        return true;
    }
    if let Some(kind) = field_kind(id) {
        if editable(state, &app.world, kind) && let Some(e) = state.inspected_entity() { start_field(state, app, e, id); }
        return true;
    }
    // Per-owner binding and repair commands must never fall through to the last selection.
    CHECKS.contains(&id) || is_field(id) || SLOTS.iter().any(|s| [s.1, s.2, s.3].contains(&id))
        || ENUMS.iter().any(|s| s.0 == id) || id.starts_with("CanvasControlPick_")
        || id.starts_with("Btn_Scroll") || id.starts_with("Btn_Input")
}

pub(crate) fn field_kind(id: &str) -> Option<Control> {
    if PADDING.contains(&id) || SOFTNESS.contains(&id) { return Some(Control::Mask); }
    if NORM.contains(&id) || matches!(id, "Input_ScrollSensitivity" | "Input_ScrollDragThreshold") { return Some(Control::Scroll); }
    None
}

pub(crate) fn stored(state: &EditorState, app: &App, id: &str) -> String {
    common(state, app, |a, e| value(&a.world, e, id)).flatten().unwrap_or_else(|| MIXED.into())
}

pub(super) fn field_ops(state: &EditorState, app: &mut App, id: &str, draft: impl Fn(&World, Entity) -> Option<String>) -> Option<TransactionBatch> {
    let kind = field_kind(id)?;
    if !editable(state, &app.world, kind) || state.canvas_fields_folded.contains(kind.fold_id()) { return None; }
    let mut edits = ControlEdits::default();
    for &e in state.inspected_entities() {
        let text = draft(&app.world, e)?;
        if !valid_draft(id, &text) { return None; }
        if let Some((_, edit, movement)) = field_change(&app.world, e, id, &text) {
            edits.push(state, app, e, edit, movement)?;
        }
    }
    (!edits.ops.is_empty()).then(|| TransactionBatch { label: format!("Edit {}", kind.title()), ops: edits.ops })
}

pub(crate) fn finish(state: &mut EditorState, app: &mut App, id: &str, replace: bool) -> bool {
    if state.inspected_entities().len() < 2 || field_kind(id).is_none() { return false; }
    state.ime_preedit.clear();
    if replace && (state.numeric_draft == MIXED || state.numeric_draft == stored(state, app, id)) { return true; }
    if !valid_draft(id, &state.numeric_draft) {
        state.numeric_field = Some(id.into());
        state.focused_input = FocusedInput::InspectorCanvas;
        return true;
    }
    if let Some(batch) = field_ops(state, app, id, |_, _| Some(state.numeric_draft.clone())) {
        commit(state, app, &batch.label, batch.ops);
    }
    true
}
