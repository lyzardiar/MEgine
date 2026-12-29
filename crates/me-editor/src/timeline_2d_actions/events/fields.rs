//! Inline draft validation shared by event controls and both save entry points.

use super::*;
use crate::state::FocusedInput;
use me_anim::anim2d::ClipEventError2D;

const TICK: &str = "Input_Tl2dEventTick";
pub(super) const FUNCTION: &str = "Input_Tl2dEventFunc";
const PARAM: &str = "Input_Tl2dEventParamVal";
const FIELDS: [&str; 3] = [TICK, FUNCTION, PARAM];

pub(crate) fn param_kind(value: &AnimationEventParam2D) -> &'static str {
    match value {
        AnimationEventParam2D::None => "None", AnimationEventParam2D::Int(_) => "Int", AnimationEventParam2D::Float(_) => "Float",
        AnimationEventParam2D::Bool(_) => "Bool", AnimationEventParam2D::String(_) => "String",
    }
}

pub(crate) fn param_text(value: &AnimationEventParam2D) -> String {
    match value {
        AnimationEventParam2D::None => String::new(),
        AnimationEventParam2D::Int(value) => value.to_string(),
        AnimationEventParam2D::Float(value) => value.to_string(),
        AnimationEventParam2D::Bool(value) => value.to_string(),
        AnimationEventParam2D::String(value) => value.clone(),
    }
}

pub(crate) fn has_field_focus(state: &EditorState) -> bool {
    state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref().is_some_and(|field| FIELDS.contains(&field))
}

pub(crate) fn finish_input(state: &mut EditorState) {
    if !has_field_focus(state) { return; }
    let field = state.numeric_field.take().unwrap();
    state.focused_input = FocusedInput::None;
    state.canvas_replace_draft = false;
    commit_field(state, &field);
    state.ime_preedit.clear();
}

pub(super) fn selected_draft<'a>(state: &'a EditorState, field: Option<&str>) -> Option<&'a EventDraft> {
    let guid = state.anim2d.active.as_ref()?.guid;
    let (index, _) = selected(state)?;
    state.anim2d.event_drafts.iter().find(|draft| {
        draft.guid == guid && draft.index == index && field.is_none_or(|name| draft.field == name)
    })
}

fn clear_draft(state: &mut EditorState, field: Option<&str>) -> bool {
    let Some((index, _)) = selected(state) else { return false };
    let guid = state.anim2d.active.as_ref().unwrap().guid;
    let count = state.anim2d.event_drafts.len();
    state.anim2d.event_drafts.retain(|draft| {
        draft.guid != guid || draft.index != index || field.is_some_and(|name| draft.field != name)
    });
    state.anim2d.event_drafts.len() != count
}

fn draft<'a>(state: &'a EditorState, field: &str) -> Option<&'a str> {
    if has_field_focus(state) && state.numeric_field.as_deref() == Some(field) { Some(&state.numeric_draft) }
    else { selected_draft(state, Some(field)).map(|draft| draft.text.as_str()) }
}

pub(crate) fn field_value(state: &EditorState, field: &str) -> Option<String> {
    let (_, event) = selected(state)?;
    if let Some(draft) = draft(state, field) { return Some(draft.into()); }
    Some(match field {
        TICK => event.tick.to_string(),
        FUNCTION => event.function.clone(),
        PARAM => param_text(&event.param),
        _ => return None,
    })
}

pub(crate) fn marker_error(error: ClipEventError2D, duration: u32) -> String {
    use ClipEventError2D::*;
    match error {
        TickOutOfBounds => format!("Tick must be between 0 and {duration}"),
        EmptyFunction => "Enter a function name".into(),
        FunctionTooLong => "Function names can use up to 64 ASCII bytes".into(),
        InvalidFunctionIdentifier => "Use an ASCII identifier, such as onAnimEvent".into(),
        ReservedFunction => "This function name is reserved by the script runtime".into(),
        NonFiniteFloat => "Enter a finite float".into(),
        StringParamTooLong => "String parameters can use up to 256 UTF-8 bytes".into(),
        TooManyEvents { limit } => format!("Maximum {limit} events per clip reached"),
    }
}

pub(crate) fn parse_parameter(param: &AnimationEventParam2D, text: &str) -> Result<AnimationEventParam2D, &'static str> {
    Ok(match param {
        AnimationEventParam2D::None => AnimationEventParam2D::None,
        AnimationEventParam2D::Int(_) => AnimationEventParam2D::Int(text.trim().parse().map_err(|_| "Enter a 32-bit integer")?),
        AnimationEventParam2D::Float(_) => {
            let value: f32 = text.trim().parse().map_err(|_| "Enter a finite float")?;
            AnimationEventParam2D::Float(if value == 0.0 { 0.0 } else { value })
        }
        AnimationEventParam2D::Bool(_) => AnimationEventParam2D::Bool(text.trim().parse().map_err(|_| "Enter true or false")?),
        AnimationEventParam2D::String(_) => AnimationEventParam2D::String(text.into()),
    })
}

fn candidate(event: &AnimationEventMarker2D, field: &str, text: &str, duration: u32) -> Result<AnimationEventMarker2D, String> {
    let mut marker = event.clone();
    match field {
        TICK => marker.tick = text.trim().parse().map_err(|_| marker_error(ClipEventError2D::TickOutOfBounds, duration))?,
        FUNCTION => marker.function = text.into(),
        PARAM => marker.param = parse_parameter(&event.param, text)?,
        _ => return Ok(marker),
    }
    marker.validate(duration).map_err(|error| marker_error(error, duration))?;
    Ok(marker)
}

pub(crate) fn field_error(state: &EditorState, field: &str) -> Option<String> {
    let (_, event) = selected(state)?;
    candidate(event, field, draft(state, field)?, clip(state)?.duration_ticks).err()
}

pub(crate) fn save_error(state: &EditorState) -> Option<String> {
    if let Some(error) = FIELDS.into_iter().find_map(|field| field_error(state, field)) { return Some(error); }
    let guid = state.anim2d.active.as_ref()?.guid;
    if state.anim2d.has_event_drafts(guid) {
        // A valid correction in the focused field will commit on the Save press.
        let editing = if has_field_focus(state) {
            selected(state).map(|(index, _)| index).zip(state.numeric_field.as_deref())
        } else { None };
        if state.anim2d.event_drafts.iter().any(|draft| draft.guid == guid && editing != Some((draft.index, draft.field))) {
            return Some("Use Review event to fix or cancel the pending fields before saving".into());
        }
    }
    clip(state)?.validate().err().map(|error| error.to_string())
}

pub(in crate::timeline_2d_actions) fn commit_field(state: &mut EditorState, field: &str) -> bool {
    let Some(field) = FIELDS.into_iter().find(|&known| known == field) else { return false; };
    if state.is_playing || state.anim2d.read_only { return true; }
    let Some((index, event)) = selected(state) else { return true; };
    let value = candidate(event, field, &state.numeric_draft, clip(state).unwrap().duration_ticks);
    clear_draft(state, Some(field));
    match value {
        Ok(marker) => {
            if field == TICK { move_to(state, marker.tick, false); }
            else { state.anim2d.edit(|clip| clip.events[index] = marker); }
        }
        Err(_) => {
            let guid = state.anim2d.active.as_ref().unwrap().guid;
            state.anim2d.event_drafts.push(EventDraft { guid, index, field, text: state.numeric_draft.clone() });
        }
    }
    true
}

pub(super) fn change_function(state: &mut EditorState, function: &str) {
    let Some((index, event)) = selected(state) else { return; };
    if let Ok(marker) = candidate(event, FUNCTION, function, clip(state).unwrap().duration_ticks) {
        clear_draft(state, Some(FUNCTION));
        state.anim2d.edit(|clip| clip.events[index] = marker);
    }
}

pub(super) fn change_param(state: &mut EditorState, kind: &str) {
    let Some((index, event)) = selected(state) else { return; };
    if param_kind(&event.param) == kind { return; }
    let param = match kind {
        "None" => AnimationEventParam2D::None,
        "Int" => AnimationEventParam2D::Int(0),
        "Float" => AnimationEventParam2D::Float(0.0),
        "Bool" => AnimationEventParam2D::Bool(false),
        "String" => AnimationEventParam2D::String(String::new()),
        _ => return,
    };
    clear_draft(state, Some(PARAM));
    state.anim2d.edit(|clip| clip.events[index].param = param);
}

pub(super) fn cancel(state: &mut EditorState) -> bool {
    if has_field_focus(state) {
        if let Some(field) = state.numeric_field.take() { clear_draft(state, Some(&field)); }
        state.focused_input = FocusedInput::None;
        state.numeric_draft.clear();
        state.canvas_replace_draft = false;
        true
    } else { state.focus_panel == FocusPanel::Timeline && !state.anim2d.read_only && clear_draft(state, None) }
}
