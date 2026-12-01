//! Fill Amount text cursor, keyboard stepping, and focus loss.

use super::*;
use crate::state::FocusedInput;
use winit::keyboard::KeyCode;

pub(crate) fn draft_active(state: &EditorState) -> bool {
    state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(AMOUNT)
}

pub(crate) fn draft_value(text: &str) -> Option<f32> {
    text.trim().parse::<f32>().ok().filter(|value| value.is_finite()).map(normalize_fill_amount)
}

pub(crate) fn begin_draft(state: &mut EditorState, app: &App, entity: Entity) {
    if draft_active(state) { return; }
    let Some(image) = filled(state, app, entity) else { return; };
    state.focus_panel = FocusPanel::Inspector;
    state.focused_input = FocusedInput::InspectorCanvas;
    state.numeric_field = Some(AMOUNT.to_owned());
    state.numeric_draft = image.fill.amount.to_string();
    state.canvas_replace_draft = true;
    state.canvas_controls.image_fill.cursor = state.numeric_draft.len();
    state.canvas_controls.image_fill.show_error = false;
}

pub(crate) fn draft_cursor(state: &EditorState) -> usize {
    state.numeric_draft.floor_char_boundary(state.canvas_controls.image_fill.cursor.min(state.numeric_draft.len()))
}

pub(crate) fn insert_text(state: &mut EditorState, text: &str) -> bool {
    if !draft_active(state) { return false; }
    if std::mem::take(&mut state.canvas_replace_draft) { state.numeric_draft.clear(); }
    let at = draft_cursor(state);
    state.numeric_draft.insert_str(at, text);
    state.canvas_controls.image_fill.cursor = at + text.len();
    state.canvas_controls.image_fill.show_error = false;
    true
}

fn clear_draft(state: &mut EditorState) {
    state.focused_input = FocusedInput::None;
    state.numeric_field = None;
    state.canvas_replace_draft = false;
    state.ime_preedit.clear();
    state.canvas_controls.image_fill.show_error = false;
    state.canvas_controls.focus = Some(AMOUNT.to_owned());
}

pub(crate) fn finish_draft(state: &mut EditorState, app: &mut App, explicit: bool) -> bool {
    if !draft_active(state) { return false; }
    if let Some(value) = draft_value(&state.numeric_draft) {
        if let Some(entity) = state.inspected_entity() { set_amount(state, app, entity, value); }
    } else if explicit {
        state.canvas_controls.image_fill.show_error = true;
        return true;
    }
    clear_draft(state);
    true
}

pub(crate) fn key(code: KeyCode, ctrl: bool, shift: bool, alt: bool, state: &mut EditorState, app: &mut App) -> bool {
    if draft_active(state) {
        match code {
            KeyCode::Enter | KeyCode::NumpadEnter if !ctrl && !alt => return finish_draft(state, app, true),
            KeyCode::Escape => { clear_draft(state); return true; }
            KeyCode::Tab if !ctrl && !alt => return crate::inspector_2d_actions::tab_field(state, app, shift),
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
                if let Some(index) = current && let Some(entity) = state.inspected_entity() {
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
    let Some(id) = state.canvas_controls.focus.clone().filter(|id| is_control(id)) else { return false; };
    let Some(entity) = state.inspected_entity() else { return false; };
    if id == SLIDER {
        if drag_active(state) && matches!(code, KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Home | KeyCode::End) { return true; }
        let step = if shift { 0.10 } else { 0.01 };
        let Some(image) = filled(state, app, entity) else { return false; };
        let amount = match code {
            KeyCode::ArrowLeft => image.fill.amount - step,
            KeyCode::ArrowRight => image.fill.amount + step,
            KeyCode::Home => 0.0,
            KeyCode::End => 1.0,
            KeyCode::Delete | KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => return true,
            _ => return false,
        };
        set_amount(state, app, entity, normalize_fill_amount(amount));
        return true;
    }
    matches!(code, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space)
        && crate::control_actions::handle_unity_command(&id, state, app, None)
}
