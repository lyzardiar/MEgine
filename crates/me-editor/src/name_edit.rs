//! Shared single-line editing for Hierarchy, Inspector and Project names.
use crate::{inspector_panel::script_console, keyboard::EditorKeyInput, kit, state::{EditorState, FocusedInput, OpenMenu}};
use me_app::App;
use me_ecs::Entity;
use me_ui::{UiNodeId, UiStyle, UiTree, WidgetKind, text_edit::{TextEdit, TextEditOptions, TextMove}};
use std::{cell::Cell, collections::VecDeque};
use unicode_segmentation::UnicodeSegmentation;
use winit::{event::MouseButton, keyboard::{KeyCode, ModifiersState}};

pub(crate) const HIERARCHY: &str = "HierRenameInput";
pub(crate) const INSPECTOR: &str = "InspEntityName";
pub(crate) const PROJECT: &str = "ProjRenameInput";
const HISTORY_LIMIT: usize = 64;

type Snapshot = (String, TextEdit);

#[derive(Default)]
pub(crate) struct NameEdit {
    cursor: TextEdit,
    original: Option<String>,
    pub(crate) inspector_target: Option<Entity>,
    preedit_cursor: Option<(usize, usize)>,
    scroll: Cell<f32>,
    dragging: bool,
    undo: VecDeque<Snapshot>,
    redo: VecDeque<Snapshot>,
}

pub(crate) fn id(focus: FocusedInput) -> Option<&'static str> {
    match focus {
        FocusedInput::HierarchyRename => Some(HIERARCHY),
        FocusedInput::InspectorName => Some(INSPECTOR),
        FocusedInput::ProjectRename => Some(PROJECT),
        _ => None,
    }
}

fn value(state: &EditorState) -> &str {
    match state.focused_input {
        FocusedInput::HierarchyRename => &state.rename_draft,
        FocusedInput::InspectorName => &state.insp_name_draft,
        FocusedInput::ProjectRename => &state.asset_rename_draft,
        _ => unreachable!("name editor is inactive"),
    }
}

fn parts(state: &mut EditorState) -> (&mut NameEdit, &mut String) {
    let value = match state.focused_input {
        FocusedInput::HierarchyRename => &mut state.rename_draft,
        FocusedInput::InspectorName => &mut state.insp_name_draft,
        FocusedInput::ProjectRename => &mut state.asset_rename_draft,
        _ => unreachable!("name editor is inactive"),
    };
    (&mut state.name_edit, value)
}

pub(crate) fn begin(state: &mut EditorState, focus: FocusedInput) {
    state.focused_input = focus;
    state.ime_preedit.clear();
    let original = value(state).to_owned();
    let mut cursor = TextEdit::default();
    cursor.select_all(&original);
    state.name_edit = NameEdit { cursor, original: Some(original), ..Default::default() };
}

pub(crate) fn unchanged(state: &EditorState) -> bool {
    state.name_edit.original.as_deref() == Some(value(state))
}

pub(crate) fn clear(state: &mut EditorState) {
    state.name_edit = NameEdit::default();
    state.ime_preedit.clear();
}

pub(crate) fn cancel(state: &mut EditorState) {
    if let Some(original) = state.name_edit.original.take() { *parts(state).1 = original; }
    state.rename_entity = None;
    state.rename_asset_path = None;
    state.rename_asset_source = None;
    state.focused_input = FocusedInput::None;
    clear(state);
}

fn edit(state: &mut EditorState, change: impl FnOnce(&mut TextEdit, &mut String) -> bool) {
    let (editor, text) = parts(state);
    let before = (text.clone(), editor.cursor.clone());
    if change(&mut editor.cursor, text) {
        if editor.undo.len() == HISTORY_LIMIT { editor.undo.pop_front(); }
        editor.undo.push_back(before);
        editor.redo.clear();
    }
}

fn history(state: &mut EditorState, redo: bool) {
    let (editor, text) = parts(state);
    let (source, destination) = if redo { (&mut editor.redo, &mut editor.undo) } else { (&mut editor.undo, &mut editor.redo) };
    if let Some((next, cursor)) = source.pop_back() {
        destination.push_back((std::mem::replace(text, next), std::mem::replace(&mut editor.cursor, cursor)));
    }
}

// TextEdit stores scalar offsets. Keep both selection ends on grapheme boundaries.
fn scalar_boundaries(text: &str) -> bool {
    text.is_ascii() && !text.as_bytes().contains(&b'\r')
}

fn grapheme_ends(text: &str) -> impl Iterator<Item = (usize, usize)> + '_ {
    text.graphemes(true).scan((0, 0), |(scalar, byte), grapheme| {
        *scalar += grapheme.chars().count();
        *byte += grapheme.len();
        Some((*scalar, *byte))
    })
}

fn adjacent_boundary(text: &str, caret: usize, backward: bool) -> usize {
    let mut ends = grapheme_ends(text).map(|(scalar, _)| scalar);
    if backward { ends.take_while(|&end| end < caret).last().unwrap_or(0) }
    else { ends.find(|&end| end > caret).unwrap_or(caret) }
}

fn after_boundary(text: &str, caret: usize) -> usize {
    if caret == 0 || scalar_boundaries(text) { return caret; }
    grapheme_ends(text).find(|&(end, _)| end >= caret).map_or(caret, |(end, _)| end)
}

fn move_caret(cursor: &mut TextEdit, text: &str, direction: TextMove, extend: bool) {
    let selection = cursor.selection();
    if scalar_boundaries(text) || !extend && !selection.is_empty() || matches!(direction, TextMove::Home | TextMove::End) {
        cursor.move_caret(text, direction, extend);
        if direction == TextMove::End && after_boundary(text, cursor.caret()) != cursor.caret() {
            cursor.move_to(text, adjacent_boundary(text, cursor.caret(), true), extend);
        }
        return;
    }
    cursor.move_to(text, adjacent_boundary(text, cursor.caret(), direction == TextMove::Left), extend);
}

fn delete(cursor: &mut TextEdit, text: &mut String, backward: bool, options: TextEditOptions) -> bool {
    if scalar_boundaries(text) { return cursor.delete(text, backward, options); }
    if cursor.selection().is_empty() {
        let next = adjacent_boundary(text, cursor.caret(), backward);
        if next == cursor.caret() { return false; }
        cursor.move_to(text, next, true);
    }
    let changed = cursor.delete(text, backward, options);
    if changed { cursor.move_to(text, after_boundary(text, cursor.caret()), false); }
    changed
}

pub(crate) fn insert(state: &mut EditorState, input: &str) -> bool {
    if id(state.focused_input).is_none() { return false; }
    state.name_edit.preedit_cursor = None;
    let clean: String = input.chars().filter(|c| !c.is_control()).collect();
    if !clean.is_empty() {
        edit(state, |cursor, text| {
            let range = cursor.selection();
            let mut chars = text.char_indices();
            let start = chars.nth(range.start).map_or(text.len(), |(byte, _)| byte);
            let end = if range.is_empty() { start } else { chars.nth(range.len() - 1).map_or(text.len(), |(byte, _)| byte) };
            let changed = text[start..end] != clean;
            if changed { text.replace_range(start..end, &clean); }
            cursor.move_to(text, after_boundary(text, range.start + clean.chars().count()), false);
            changed
        });
    }
    true
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, input: EditorKeyInput<'_>, mods: ModifiersState) {
    use KeyCode::*;
    if !input.pressed { return; }
    if input.code == Some(Escape) && !input.repeat {
        if state.ime_preedit.is_empty() { cancel(state); }
        else { state.ime_preedit.clear(); state.name_edit.preedit_cursor = None; }
        return;
    }
    if !state.ime_preedit.is_empty() { return; }
    let command = mods.super_key() || mods.control_key() && !mods.alt_key();
    let shift = mods.shift_key();
    let options = TextEditOptions::default();
    match input.code {
        Some(Enter | NumpadEnter | Tab) if !command && !mods.alt_key() && !input.repeat => crate::keyboard::finish_text_focus(state, app),
        Some(KeyA) if command => {
            let (editor, text) = parts(state);
            editor.cursor.select_all(text);
        }
        Some(KeyC | KeyX) if command && !input.repeat => {
            if let Some(copy) = state.name_edit.cursor.copy_selection(value(state), options).map(str::to_owned) {
                if script_console::copy_clipboard(&copy) {
                    if input.code == Some(KeyX) { edit(state, |cursor, text| delete(cursor, text, true, options)); }
                } else { state.status_message = "Could not copy to clipboard.".into(); }
            }
        }
        Some(KeyV) if command && !input.repeat => {
            if let Some(text) = paste() { insert(state, &text); }
            else { state.status_message = "Clipboard text unavailable.".into(); }
        }
        Some(KeyZ | KeyY) if command && !input.repeat => history(state, shift || input.code == Some(KeyY)),
        Some(Backspace | Delete) => edit(state, |cursor, text| delete(cursor, text, input.code == Some(Backspace), options)),
        Some(key @ (ArrowLeft | ArrowRight | Home | End)) => {
            let direction = match key { ArrowLeft => TextMove::Left, ArrowRight => TextMove::Right, Home => TextMove::Home, _ => TextMove::End };
            let (editor, text) = parts(state);
            move_caret(&mut editor.cursor, text, direction, shift);
        }
        _ if !command => {
            if let Some(text) = input.text { insert(state, text); }
        }
        _ => {}
    }
}

fn paste() -> Option<String> {
    #[cfg(test)]
    if let Some(text) = crate::inspector_2d::text_edit::TEST_PASTE.get() { return Some(text.into()); }
    script_console::read_clipboard(16_385)
}

pub(crate) fn preedit_cursor(state: &mut EditorState, cursor: Option<(usize, usize)>) {
    if id(state.focused_input).is_some() { state.name_edit.preedit_cursor = cursor; }
}

pub(crate) fn field(tree: &mut UiTree, state: &EditorState, id: &str, placeholder: &str, width: f32, style: UiStyle) -> UiNodeId {
    let text = value(state);
    let mut cursor = if state.name_edit.original.is_some() { state.name_edit.cursor.clone() } else { TextEdit::new(text.chars().count()) };
    cursor.set_preedit(&state.ime_preedit, state.name_edit.preedit_cursor, TextEditOptions::default());
    let display = cursor.display(text, Default::default(), true);
    let button = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        direction: me_ui::FlexDir::Row, align_items: Some(me_ui::Align::Center), clip_children: true, ..style
    });
    tree.get_mut(button).unwrap().accessible_label = Some(format!("{placeholder}, {text}"));
    let line = kit::editable_line(tree, id, placeholder, &display, width.max(8.0), &state.name_edit.scroll, true);
    tree.add_child(button, line);
    button
}

fn grapheme_offset(text: &str, x: f32) -> usize {
    let index = kit::text_offset(text, x);
    if scalar_boundaries(text) || index == 0 { return index; }
    let mut start = (0, 0);
    for end in grapheme_ends(text) {
        if end.0 == index { return index; }
        if end.0 > index {
            // Match the editable line's measured prefix widths at the two cluster edges.
            let width = |byte| kit::measure(&text[..byte], 12.5, me_ui::FontKind::Sans);
            return if x < (width(start.1) + width(end.1)) * 0.5 { start.0 } else { end.0 };
        }
        start = end;
    }
    index
}

fn place(state: &mut EditorState, local_x: f32, extend: bool) {
    let (editor, text) = parts(state);
    let index = grapheme_offset(text, local_x + editor.scroll.get());
    editor.cursor.move_to(text, index, extend);
}

pub(crate) fn pointer(state: &mut EditorState, app: &mut App, tree: &UiTree, point: [f32; 2], button: MouseButton, pressed: bool, shift: bool) -> bool {
    let Some(id) = id(state.focused_input) else { return false; };
    if button != MouseButton::Left {
        if pressed && matches!(button, MouseButton::Right | MouseButton::Middle) { crate::keyboard::finish_text_focus(state, app); }
        return false;
    }
    if !pressed { return std::mem::take(&mut state.name_edit.dragging); }
    if state.open_menu == OpenMenu::None && crate::controls_ctx::hover_name(tree, point[0], point[1]) == id
        && let Some(rect) = crate::controls_ctx::find_named_rect(tree, &format!("{id}::input")) {
        if state.ime_preedit.is_empty() {
            place(state, point[0] - rect.x, shift);
            state.name_edit.dragging = true;
        }
        return true;
    }
    crate::keyboard::finish_text_focus(state, app);
    false
}

pub(crate) fn motion(state: &mut EditorState, tree: Option<&UiTree>, point: [f32; 2]) -> bool {
    if !state.name_edit.dragging { return false; }
    if let (Some(tree), Some(id)) = (tree, id(state.focused_input))
        && let Some(rect) = crate::controls_ctx::find_named_rect(tree, &format!("{id}::input")) {
        place(state, point[0] - rect.x, true);
    }
    true
}

#[cfg(test)]
mod tests;
