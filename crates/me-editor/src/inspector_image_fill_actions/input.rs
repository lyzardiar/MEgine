//! Image Inspector numeric drafts and keyboard routing.

use super::*;
use crate::state::FocusedInput;
use winit::keyboard::KeyCode;

pub(crate) fn draft_active(state: &EditorState) -> bool {
    active_field(state) == Some(AMOUNT)
}

fn active_field(state: &EditorState) -> Option<&'static str> {
    if state.focused_input != FocusedInput::InspectorCanvas { return None; }
    match state.numeric_field.as_deref()? {
        AMOUNT => Some(AMOUNT),
        alpha::FIELD => Some(alpha::FIELD),
        slicing::FIELD => Some(slicing::FIELD),
        _ => None,
    }
}

pub(crate) fn draft_value(text: &str) -> Option<f32> {
    text.trim().parse::<f32>().ok().filter(|value| value.is_finite()).map(normalize_fill_amount)
}

pub(crate) fn begin_draft(state: &mut EditorState, app: &App, entity: Entity) {
    begin_field(state, app, entity, AMOUNT);
}

pub(super) fn begin_field(state: &mut EditorState, app: &App, entity: Entity, field: &str) {
    if active_field(state) == Some(field) {
        if field != slicing::FIELD || slicing::draft_is_current(state, app) { return; }
        clear_draft(state, slicing::FIELD);
    }
    if state.active_inspected_entity() != Some(entity) { return; }
    let value = if field == slicing::FIELD {
        let Some(draft) = slicing::Draft::begin(state, app, entity) else { return; };
        let value = draft.before;
        state.canvas_controls.image_fill.slicing_draft = Some(draft);
        Some(value)
    } else {
        if !available(state, app, field) { return; }
        common(state, app, |a, e| {
            let image = a.world.get::<UiImage>(e).unwrap();
            if field == alpha::FIELD { image.alpha_hit_threshold.unwrap() } else { timeline::image_fill_amount(state, a, e).unwrap_or(image.fill.amount) }
        })
    };
    state.focus_panel = FocusPanel::Inspector;
    state.focused_input = FocusedInput::InspectorCanvas;
    state.numeric_field = Some(field.to_owned());
    state.numeric_draft = value.map_or_else(|| MIXED.into(), |v| v.to_string());
    state.canvas_replace_draft = true;
    state.canvas_controls.image_fill.cursor = state.numeric_draft.len();
    state.canvas_controls.image_fill.show_error = false;
    state.canvas_controls.image_fill.draft = Some(Targets::new(state, app, field));
    if field == alpha::FIELD { alpha::focus(state, app, entity, alpha::NUMBER); }
    if field == slicing::FIELD { slicing::focus(state, app, entity, slicing::NUMBER); }
}

pub(crate) fn draft_cursor(state: &EditorState) -> usize {
    state.numeric_draft.floor_char_boundary(state.canvas_controls.image_fill.cursor.min(state.numeric_draft.len()))
}

pub(crate) fn insert_text(state: &mut EditorState, text: &str) -> bool {
    if active_field(state).is_none() { return false; }
    if std::mem::take(&mut state.canvas_replace_draft) { state.numeric_draft.clear(); }
    let at = draft_cursor(state);
    state.numeric_draft.insert_str(at, text);
    state.canvas_controls.image_fill.cursor = at + text.len();
    state.canvas_controls.image_fill.show_error = false;
    true
}

fn clear_draft(state: &mut EditorState, field: &'static str) {
    state.focused_input = FocusedInput::None;
    state.numeric_field = None;
    state.canvas_replace_draft = false;
    state.ime_preedit.clear();
    state.canvas_controls.image_fill.show_error = false;
    state.canvas_controls.image_fill.threshold_owner = None;
    state.canvas_controls.image_fill.slicing_draft = None;
    state.canvas_controls.image_fill.draft = None;
    let prefab_numeric = matches!((field, state.prefab_ui.keyboard.as_deref()),
        (alpha::FIELD, Some(alpha::NUMBER)) | (slicing::FIELD, Some(slicing::NUMBER)));
    state.canvas_controls.focus = (!prefab_numeric).then(|| field.to_owned());
}

pub(crate) fn finish_draft(state: &mut EditorState, app: &mut App, explicit: bool) -> bool {
    if active_field(state) == Some(slicing::FIELD) {
        if explicit && let Some(draft) = state.canvas_controls.image_fill.slicing_draft
            && draft.current(state, app) {
            let Some(value) = slicing::parse(&state.numeric_draft) else {
                state.canvas_controls.image_fill.show_error = true;
                return true;
            };
            clear_draft(state, slicing::FIELD);
            draft.commit(state, app, value);
        } else {
            clear_draft(state, slicing::FIELD);
        }
        return true;
    }
    let Some(field) = active_field(state).map(|id| if id == AMOUNT { AMOUNT } else { alpha::FIELD }) else { return false; };
    let current = state.canvas_controls.image_fill.draft.as_ref().is_some_and(|targets| targets.current(state, app, field));
    if current && (field == AMOUNT || explicit) && !(state.canvas_replace_draft && state.numeric_draft == MIXED) {
        let value = if field == AMOUNT { draft_value(&state.numeric_draft) } else { alpha::parse(&state.numeric_draft) };
        if let Some(value) = value {
            if field == AMOUNT { change_amount(state, app, |_| value); }
            else { edit_images(state, app, "Edit UI Image Alpha Threshold", |i| i.alpha_hit_threshold = Some(value)); }
        } else if explicit {
            state.canvas_controls.image_fill.show_error = true;
            return true;
        }
    }
    clear_draft(state, field);
    true
}

pub(crate) fn key(code: KeyCode, ctrl: bool, shift: bool, alt: bool, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(field) = active_field(state) {
        if field == slicing::FIELD && ctrl && !alt && matches!(code, KeyCode::KeyZ | KeyCode::KeyY) {
            clear_draft(state, field);
            return false;
        }
        match code {
            KeyCode::Enter | KeyCode::NumpadEnter if !ctrl && !alt => return finish_draft(state, app, true),
            KeyCode::Escape => { clear_draft(state, field); return true; }
            KeyCode::Tab if !ctrl && !alt => {
                if field == slicing::FIELD {
                    finish_draft(state, app, true);
                    if active_field(state).is_some() { return true; }
                    if state.prefab_ui.keyboard.as_deref() == Some(slicing::NUMBER) { return false; }
                }
                if field == alpha::FIELD && state.prefab_ui.keyboard.as_deref() == Some(alpha::NUMBER) { return false; }
                return crate::inspector_2d_actions::tab_field(state, app, shift);
            }
            KeyCode::Backspace | KeyCode::Delete | KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Home | KeyCode::End if !ctrl && !alt => {
                let selected = std::mem::take(&mut state.canvas_replace_draft);
                let cursor = draft_cursor(state);
                let start = state.numeric_draft[..cursor].char_indices().next_back().map_or(0, |(i, _)| i);
                let end = cursor + state.numeric_draft[cursor..].chars().next().map_or(0, char::len_utf8);
                let cursor = match code {
                    KeyCode::ArrowLeft | KeyCode::Home if selected || code == KeyCode::Home => 0,
                    KeyCode::ArrowRight | KeyCode::End if selected || code == KeyCode::End => state.numeric_draft.len(),
                    KeyCode::ArrowLeft => start,
                    KeyCode::ArrowRight => end,
                    _ if selected => { state.numeric_draft.clear(); 0 }
                    KeyCode::Backspace => { state.numeric_draft.replace_range(start..cursor, ""); start }
                    _ => { state.numeric_draft.replace_range(cursor..end, ""); cursor }
                };
                state.canvas_controls.image_fill.cursor = cursor;
                state.canvas_controls.image_fill.show_error = false;
                return true;
            }
            _ => return false,
        }
    }
    if ctrl || alt || state.focus_panel != FocusPanel::Inspector { return false; }
    if state.open_menu == OpenMenu::CanvasPicker && let Some(picker) = state.canvas_picker.clone().filter(|id| is_picker(id)) {
        let count = picker_entries(state, app, &picker).map_or(0, |items| items.len());
        if count == 0 { return false; }
        let current = state.canvas_controls.image_fill.menu_index;
        let index = match code {
            KeyCode::ArrowDown => current.map_or(0, |i| (i + 1) % count),
            KeyCode::ArrowUp => current.map_or(count - 1, |i| (i + count - 1) % count),
            KeyCode::Home => 0,
            KeyCode::End => count - 1,
            KeyCode::Escape => { state.close_menus(); return true; }
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
                if let Some(index) = current && let Some(entity) = state.active_inspected_entity() {
                    state.close_menus();
                    handle(&format!("CanvasPick_{picker}_{index}"), state, app, entity);
                }
                return true;
            }
            _ => return false,
        };
        state.canvas_controls.image_fill.menu_index = Some(index);
        state.hovered = format!("CanvasPick_{picker}_{index}");
        return true;
    }
    if state.open_menu != OpenMenu::None { return false; }
    let Some(id) = state.canvas_controls.focus.clone().filter(|id| is_control(id) || id == slicing::FIELD) else { return false; };
    if state.active_inspected_entity().is_none() { return false; }
    if id == SLIDER {
        if drag_active(state) && matches!(code, KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Home | KeyCode::End) { return true; }
        let step = if shift { 0.10 } else { 0.01 };
        match code {
            KeyCode::ArrowLeft => change_amount(state, app, |v| v - step),
            KeyCode::ArrowRight => change_amount(state, app, |v| v + step),
            KeyCode::Home => change_amount(state, app, |_| 0.0),
            KeyCode::End => change_amount(state, app, |_| 1.0),
            KeyCode::Delete | KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => return true,
            _ => return false,
        }
        return true;
    }
    matches!(code, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space)
        && crate::control_actions::handle_unity_command(&id, state, app, None)
}
