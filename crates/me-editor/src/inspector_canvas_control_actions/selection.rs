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
    let mut ops = Vec::new();
    let mut layout = None;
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
                let jump = (v.normalized_position != old.normalized_position).then_some(true);
                (Edit::ScrollRect(Some(v)), jump)
            }
            Value::Input(v) if control == Control::Input => {
                if app.world.get::<UiInputField>(e) == Some(&*v) { continue; }
                (Edit::InputField(Some(*v)), None)
            }
            _ => return false,
        };
        ops.extend(edit_ops(app, e, edit, movement, &mut layout));
    }
    commit(state, app, &format!("{verb} {}", control.title()), ops)
}

fn check_kind(id: &str) -> Option<Control> {
    match id {
        "Chk_RectMaskEnabled" => Some(Control::Mask),
        "Chk_ScrollEnabled" => Some(Control::Scroll),
        "Chk_InputHeaderInteractable" | "Chk_InputInteractable" => Some(Control::Input),
        _ => None,
    }
}

pub(crate) fn checked(state: &EditorState, app: &App, id: &str) -> Option<bool> {
    common(state, app, |a, e| Some(match id {
        "Chk_RectMaskEnabled" => a.world.get::<RectMask2D>(e)?.enabled,
        "Chk_ScrollEnabled" => a.world.get::<ScrollRect>(e)?.enabled,
        "Chk_InputHeaderInteractable" | "Chk_InputInteractable" => a.world.get::<UiInputField>(e)?.interactable,
        _ => return None,
    })).flatten()
}

pub(super) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(kind) = check_kind(id) {
        let next = checked(state, app, id) != Some(true);
        edit_selection(state, app, CompKind::CanvasControl(kind), |v| match v {
            Value::Mask(m) => m.enabled = next,
            Value::Scroll(s) => s.enabled = next,
            Value::Input(i) => i.interactable = next,
            _ => {}
        });
        return true;
    }
    if id == "Btn_MaskPadReset" {
        edit_selection(state, app, CompKind::CanvasControl(Control::Mask), |v| if let Value::Mask(m) = v { m.padding = [0.0; 4]; });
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
    None
}

pub(crate) fn stored(state: &EditorState, app: &App, id: &str) -> String {
    common(state, app, |a, e| value(&a.world, e, id)).flatten().unwrap_or_else(|| MIXED.into())
}

pub(super) fn field_ops(state: &EditorState, app: &mut App, id: &str, draft: impl Fn(&World, Entity) -> Option<String>) -> Option<TransactionBatch> {
    let kind = field_kind(id)?;
    if !editable(state, &app.world, kind) || state.canvas_fields_folded.contains(kind.fold_id()) { return None; }
    let mut layout = None;
    let mut ops = Vec::new();
    for &e in state.inspected_entities() {
        let text = draft(&app.world, e)?;
        if !valid_draft(id, &text) { return None; }
        if let Some((_, edit, movement)) = field_change(&app.world, e, id, &text) {
            ops.extend(edit_ops(app, e, edit, movement, &mut layout));
        }
    }
    (!ops.is_empty()).then(|| TransactionBatch { label: format!("Edit {}", kind.title()), ops })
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
