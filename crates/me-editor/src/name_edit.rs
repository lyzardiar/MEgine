//! Shared single-line editing for names and Inspector number drafts.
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
    number_field: Option<String>,
    search_tab: String,
    search_draft: String,
    pub(crate) inspector_target: Option<Entity>,
    preedit_cursor: Option<(usize, usize)>,
    scroll: Cell<f32>,
    dragging: Option<String>,
    undo: VecDeque<Snapshot>,
    redo: VecDeque<Snapshot>,
}

pub(crate) fn search_box_id(tab_id: &str) -> String {
    if tab_id.is_empty() || tab_id == "inspector" {
        "InspSearchBox".into()
    } else {
        format!("InspSearchBox_{tab_id}")
    }
}

pub(crate) fn id(focus: FocusedInput) -> Option<&'static str> {
    match focus {
        FocusedInput::HierarchyRename => Some(HIERARCHY),
        FocusedInput::InspectorName => Some(INSPECTOR),
        FocusedInput::InspectorSearch => Some("InspSearchBox"),
        FocusedInput::ProjectRename => Some(PROJECT),
        _ => None,
    }
}

fn value(state: &EditorState) -> &str {
    match state.focused_input {
        FocusedInput::HierarchyRename => &state.rename_draft,
        FocusedInput::InspectorName => &state.insp_name_draft,
        FocusedInput::InspectorSearch => &state.name_edit.search_draft,
        FocusedInput::InspectorNumber | FocusedInput::InspectorCanvas => &state.numeric_draft,
        FocusedInput::ProjectRename => &state.asset_rename_draft,
        _ => unreachable!("name editor is inactive"),
    }
}

fn active_search_tab(state: &EditorState) -> String {
    if state.inspector_pro.active_tab.is_empty() {
        "inspector".into()
    } else {
        state.inspector_pro.active_tab.clone()
    }
}

pub(crate) fn begin_search(state: &mut EditorState, tab_id: &str) {
    let tab = if tab_id.is_empty() { "inspector" } else { tab_id };
    state.inspector_pro.active_tab = tab.to_owned();
    state.focused_input = FocusedInput::InspectorSearch;
    state.ime_preedit.clear();
    let current = state.inspector_pro.search_query_for(tab);
    let mut cursor = TextEdit::default();
    cursor.select_all(&current);
    state.name_edit = NameEdit {
        cursor,
        original: Some(current.clone()),
        search_tab: tab.to_owned(),
        search_draft: current,
        ..Default::default()
    };
}

fn prepare_search(state: &mut EditorState) {
    let tab = active_search_tab(state);
    let current = state.inspector_pro.search_query_for(&tab);
    if state.name_edit.search_tab != tab || state.name_edit.search_draft != current {
        let mut cursor = TextEdit::new(current.chars().count());
        if state.name_edit.search_tab == tab {
            let max = current.chars().count();
            let caret = state.name_edit.cursor.caret().min(max);
            cursor.move_to(&current, caret, false);
        }
        state.name_edit.cursor = cursor;
        state.name_edit.search_tab = tab;
        state.name_edit.search_draft = current;
        state.name_edit.undo.clear();
        state.name_edit.redo.clear();
    }
}

fn sync_search_back(state: &mut EditorState) {
    if state.focused_input != FocusedInput::InspectorSearch {
        return;
    }
    let tab = active_search_tab(state);
    let next = state.name_edit.search_draft.clone();
    if next.is_empty() {
        state.inspector_pro.clear_search_match_count_for(&tab);
    }
    state.inspector_pro.set_search_query_for(&tab, next);
}

fn with_text_mut<R>(state: &mut EditorState, f: impl FnOnce(&mut TextEdit, &mut String) -> R) -> R {
    match state.focused_input {
        FocusedInput::HierarchyRename => f(&mut state.name_edit.cursor, &mut state.rename_draft),
        FocusedInput::InspectorName => f(&mut state.name_edit.cursor, &mut state.insp_name_draft),
        FocusedInput::InspectorSearch => f(&mut state.name_edit.cursor, &mut state.name_edit.search_draft),
        FocusedInput::InspectorNumber | FocusedInput::InspectorCanvas => f(&mut state.name_edit.cursor, &mut state.numeric_draft),
        FocusedInput::ProjectRename => f(&mut state.name_edit.cursor, &mut state.asset_rename_draft),
        _ => unreachable!("name editor is inactive"),
    }
}

fn with_history_mut<R>(
    state: &mut EditorState,
    f: impl FnOnce(&mut TextEdit, &mut VecDeque<Snapshot>, &mut VecDeque<Snapshot>, &mut String) -> R,
) -> R {
    let e = &mut state.name_edit;
    match state.focused_input {
        FocusedInput::HierarchyRename => f(&mut e.cursor, &mut e.undo, &mut e.redo, &mut state.rename_draft),
        FocusedInput::InspectorName => f(&mut e.cursor, &mut e.undo, &mut e.redo, &mut state.insp_name_draft),
        FocusedInput::InspectorSearch => f(&mut e.cursor, &mut e.undo, &mut e.redo, &mut e.search_draft),
        FocusedInput::InspectorNumber | FocusedInput::InspectorCanvas => f(&mut e.cursor, &mut e.undo, &mut e.redo, &mut state.numeric_draft),
        FocusedInput::ProjectRename => f(&mut e.cursor, &mut e.undo, &mut e.redo, &mut state.asset_rename_draft),
        _ => unreachable!("name editor is inactive"),
    }
}

pub(crate) fn begin(state: &mut EditorState, focus: FocusedInput) {
    state.focused_input = focus;
    state.ime_preedit.clear();
    let original = value(state).to_owned();
    let mut cursor = TextEdit::default();
    cursor.select_all(&original);
    state.name_edit = NameEdit { cursor, original: Some(original), ..Default::default() };
}

fn editing_number(state: &EditorState) -> bool {
    state.focused_input == FocusedInput::InspectorNumber
        || state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref().is_some_and(crate::nav_actions::is_field)
}

fn number_cursor(state: &EditorState) -> TextEdit {
    let mut cursor = TextEdit::new(state.numeric_draft.chars().count());
    if state.canvas_replace_draft { cursor.select_all(&state.numeric_draft); }
    cursor
}

pub(crate) fn begin_number(state: &mut EditorState, field: &str, draft: String, select_all: bool) {
    state.numeric_field = Some(field.into());
    state.numeric_draft = draft;
    state.canvas_replace_draft = select_all;
    state.focused_input = FocusedInput::InspectorNumber;
    state.ime_preedit.clear();
    reset_number(state);
}

fn reset_number(state: &mut EditorState) {
    state.name_edit = NameEdit { cursor: number_cursor(state), number_field: state.numeric_field.clone(), ..Default::default() };
}

fn prepare_number(state: &mut EditorState) {
    // UV and light-probe controls can also enter number focus through their own handlers.
    if state.name_edit.number_field != state.numeric_field { reset_number(state); }
}

pub(crate) fn blur_number(state: &mut EditorState) {
    // Probe controls can clear focus themselves before the next field is opened.
    if state.name_edit.number_field.is_some() { state.name_edit = NameEdit::default(); }
}

fn sync_number_selection(state: &mut EditorState) {
    if editing_number(state) {
        let selection = state.name_edit.cursor.selection();
        state.canvas_replace_draft = !selection.is_empty() && selection.start == 0 && selection.end == state.numeric_draft.chars().count();
    }
}

pub(crate) fn unchanged(state: &EditorState) -> bool {
    state.name_edit.original.as_deref() == Some(value(state))
}

pub(crate) fn clear(state: &mut EditorState) {
    state.name_edit = NameEdit::default();
    state.ime_preedit.clear();
}

pub(crate) fn cancel(state: &mut EditorState) {
    if let Some(original) = state.name_edit.original.take() {
        with_text_mut(state, |_, text| *text = original);
    }
    state.rename_entity = None;
    state.rename_asset_path = None;
    state.rename_asset_source = None;
    state.focused_input = FocusedInput::None;
    clear(state);
}

fn edit(state: &mut EditorState, change: impl FnOnce(&mut TextEdit, &mut String) -> bool) {
    let changed = with_history_mut(state, |cursor, undo, redo, text| {
        let before = (text.clone(), cursor.clone());
        let changed = change(cursor, text);
        if changed {
            if undo.len() == HISTORY_LIMIT { undo.pop_front(); }
            undo.push_back(before);
            redo.clear();
        }
        changed
    });
    if changed {
        sync_search_back(state);
    }
}

fn history(state: &mut EditorState, redo_op: bool) {
    let changed = with_history_mut(state, |cursor, undo, redo, text| {
        let (source, destination) = if redo_op { (redo, undo) } else { (undo, redo) };
        if let Some((next, next_cursor)) = source.pop_back() {
            destination.push_back((std::mem::replace(text, next), std::mem::replace(cursor, next_cursor)));
            true
        } else {
            false
        }
    });
    if changed {
        sync_search_back(state);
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
    if editing_number(state) { prepare_number(state); }
    else if state.focused_input == FocusedInput::InspectorSearch { prepare_search(state); }
    else if id(state.focused_input).is_none() { return false; }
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
        sync_number_selection(state);
    }
    true
}

pub(crate) fn number_key(state: &mut EditorState, app: &mut App, input: EditorKeyInput<'_>, mods: ModifiersState) -> bool {
    use KeyCode::*;
    if !input.pressed || !editing_number(state) { return false; }
    let command = mods.super_key() || mods.control_key() && !mods.alt_key();
    let local = match input.code {
        Some(ArrowLeft | ArrowRight | Home | End | Backspace | Delete) => true,
        Some(KeyA | KeyX | KeyV | KeyZ | KeyY) => command,
        Some(KeyC) => command && !mods.shift_key(),
        _ => false,
    };
    if !local && state.ime_preedit.is_empty() { return false; }
    prepare_number(state);
    key(state, app, input, mods);
    sync_number_selection(state);
    true
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, input: EditorKeyInput<'_>, mods: ModifiersState) {
    use KeyCode::*;
    if !input.pressed { return; }
    if state.focused_input == FocusedInput::InspectorSearch {
        prepare_search(state);
    }
    if input.code == Some(Escape) && !input.repeat {
        if !state.ime_preedit.is_empty() {
            state.ime_preedit.clear();
            state.name_edit.preedit_cursor = None;
        } else if state.focused_input == FocusedInput::InspectorSearch {
            let tab = active_search_tab(state);
            if !state.name_edit.search_draft.is_empty() {
                state.name_edit.search_draft.clear();
                state.name_edit.cursor = TextEdit::default();
                state.name_edit.undo.clear();
                state.name_edit.redo.clear();
                state.inspector_pro.clear_search_match_count_for(&tab);
                state.inspector_pro.set_search_query_for(&tab, String::new());
            } else {
                state.focused_input = FocusedInput::None;
                clear(state);
            }
        } else {
            cancel(state);
        }
        return;
    }
    if !state.ime_preedit.is_empty() { return; }
    let command = mods.super_key() || mods.control_key() && !mods.alt_key();
    let shift = mods.shift_key();
    let options = TextEditOptions::default();
    match input.code {
        Some(Tab) if state.focused_input == FocusedInput::InspectorName && !command && !mods.alt_key() && !input.repeat => {
            crate::keyboard::finish_text_focus(state, app);
            crate::inspector_2d_actions::tab_field(state, app, shift);
        }
        Some(Enter | NumpadEnter | Tab) if !command && !mods.alt_key() && !input.repeat => crate::keyboard::finish_text_focus(state, app),
        Some(KeyA) if command => {
            with_text_mut(state, |cursor, text| cursor.select_all(text));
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
        Some(key) if crate::kit::text_move_from_key(key).is_some() => {
            let dir = crate::kit::text_move_from_key(key).unwrap();
            with_text_mut(state, |cursor, text| move_caret(cursor, text, dir, shift));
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
    if editing_number(state) { prepare_number(state); }
    else if state.focused_input == FocusedInput::InspectorSearch { prepare_search(state); }
    else if id(state.focused_input).is_none() { return; }
    state.name_edit.preedit_cursor = cursor;
}

pub(crate) fn display(state: &EditorState) -> me_ui::text_edit::TextEditDisplay {
    if state.focused_input == FocusedInput::InspectorSearch {
        let tab = active_search_tab(state);
        let current = state.inspector_pro.search_query_for(&tab);
        let mut cursor = if state.name_edit.search_tab == tab && state.name_edit.search_draft == current {
            state.name_edit.cursor.clone()
        } else {
            TextEdit::new(current.chars().count())
        };
        cursor.set_preedit(&state.ime_preedit, state.name_edit.preedit_cursor, TextEditOptions::default());
        return cursor.display(&current, Default::default(), true);
    }
    let text = value(state);
    let mut cursor = match state.focused_input {
        FocusedInput::InspectorNumber | FocusedInput::InspectorCanvas if state.name_edit.number_field != state.numeric_field => number_cursor(state),
        FocusedInput::InspectorNumber | FocusedInput::InspectorCanvas => state.name_edit.cursor.clone(),
        _ if state.name_edit.original.is_some() => state.name_edit.cursor.clone(),
        _ => TextEdit::new(text.chars().count()),
    };
    cursor.set_preedit(&state.ime_preedit, state.name_edit.preedit_cursor, TextEditOptions::default());
    cursor.display(text, Default::default(), true)
}

pub(crate) fn field(tree: &mut UiTree, state: &EditorState, id: &str, placeholder: &str, width: f32, style: UiStyle) -> UiNodeId {
    let display = display(state);
    let button = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        direction: me_ui::FlexDir::Row, align_items: Some(me_ui::Align::Center), clip_children: true, ..style
    });
    tree.get_mut(button).unwrap().accessible_label = Some(format!("{placeholder}, {}", display.text));
    let line = kit::editable_line(tree, id, placeholder, &display, width.max(8.0), &state.name_edit.scroll, true);
    tree.add_child(button, line);
    button
}

pub(crate) fn editable_line(tree: &mut UiTree, state: &EditorState, id: &str, placeholder: &str, width: f32) -> UiNodeId {
    let display = display(state);
    kit::editable_line(tree, id, placeholder, &display, width.max(8.0), &state.name_edit.scroll, true)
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
    // Number inputs shift `{id}::input` itself via `follow_inline_edit_caret`;
    // `kit::editable_line` keeps `{id}::input` fixed and tracks offset in `scroll`.
    let scroll = if editing_number(state) { 0.0 } else { state.name_edit.scroll.get() };
    with_text_mut(state, |cursor, text| {
        let index = grapheme_offset(text, local_x + scroll);
        cursor.move_to(text, index, extend);
    });
    sync_number_selection(state);
}

fn active_field(state: &EditorState, hit: &str) -> bool {
    if state.focused_input == FocusedInput::InspectorCanvas {
        return editing_number(state) && state.numeric_field.as_deref() == Some(hit);
    }
    if state.focused_input == FocusedInput::InspectorNumber {
        crate::insp_widgets::number_control(hit).is_some_and(|field| state.numeric_field.as_deref() == Some(field))
    } else if state.focused_input == FocusedInput::InspectorSearch {
        hit == search_box_id(&state.inspector_pro.active_tab)
    } else { id(state.focused_input) == Some(hit) }
}

fn input_x(tree: &UiTree, id: &str, x: f32) -> Option<f32> {
    use crate::controls_ctx::find_named_rect;
    if let Some(rect) = find_named_rect(tree, &format!("{id}::input")) { return Some(x - rect.x); }
    // The compact TextInput uses 12px Auto alignment with a 6px inset. kit measures at 12.5px.
    let rect = find_named_rect(tree, &format!("{id}::inp"))?;
    Some((x - rect.x - 6.0) * (12.5 / 12.0))
}

pub(crate) fn pointer(state: &mut EditorState, app: &mut App, tree: &UiTree, point: [f32; 2], button: MouseButton, pressed: bool, shift: bool) -> bool {
    let number = editing_number(state);
    if !number && id(state.focused_input).is_none() { return false; }
    if button != MouseButton::Left {
        if !number && pressed && matches!(button, MouseButton::Right | MouseButton::Middle) { crate::keyboard::finish_text_focus(state, app); }
        return false;
    }
    if !pressed { return state.name_edit.dragging.take().is_some(); }
    let hit = crate::controls_ctx::hover_name(tree, point[0], point[1]);
    if state.open_menu == OpenMenu::None && active_field(state, &hit) && let Some(x) = input_x(tree, &hit, point[0]) {
        if state.ime_preedit.is_empty() {
            if number { prepare_number(state); }
            else if state.focused_input == FocusedInput::InspectorSearch { prepare_search(state); }
            place(state, x, shift);
            state.name_edit.dragging = Some(hit);
        }
        return true;
    }
    // Other Inspector controls own their blur and scrub policies.
    if !number { crate::keyboard::finish_text_focus(state, app); }
    false
}

pub(crate) fn motion(state: &mut EditorState, tree: Option<&UiTree>, point: [f32; 2]) -> bool {
    let Some(hit) = state.name_edit.dragging.as_deref() else { return false; };
    if !active_field(state, hit) {
        state.name_edit.dragging = None;
        return false;
    }
    if state.ime_preedit.is_empty() && let Some(x) = tree.and_then(|tree| input_x(tree, hit, point[0])) {
        place(state, x, true);
    }
    true
}

#[cfg(test)]
mod tests;
