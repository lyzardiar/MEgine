//! View-only Console actions shared with the debugger's paused input loop.

use super::{detail_entry, display_rows, source_label};
use crate::{
    inspector_panel::script_console,
    state::{ActiveModal, EditorState, FocusPanel, FocusedInput, OpenMenu},
};
use winit::keyboard::KeyCode;

pub(crate) fn focused(state: &EditorState) -> bool {
    state.focus_panel == FocusPanel::Console
        && state.dock.is_tab_active("console")
        && state.active_modal == ActiveModal::None
}

pub(crate) fn reconcile_dock_focus(state: &mut EditorState) {
    if state.focus_panel == FocusPanel::Console && !state.dock.is_tab_active("console") {
        let active = ["project", "hierarchy", "inspector", "game_view", "scene_view"]
            .into_iter()
            .find(|tab| state.dock.is_tab_active(tab));
        state.focus_panel = FocusPanel::Scene;
        if let Some(tab) = active {
            crate::controls_ctx::sync_focus_panel_from_tab(state, tab);
        }
    }
    if state.focus_panel != FocusPanel::Console && matches!(state.focused_input, FocusedInput::ConsoleSearch | FocusedInput::ConsolePath) {
        state.focused_input = FocusedInput::None;
        state.ime_preedit.clear();
    }
}

pub(super) fn focus_list(state: &mut EditorState) {
    state.focus_panel = FocusPanel::Console;
    if matches!(state.focused_input, FocusedInput::ConsoleSearch | FocusedInput::ConsolePath) {
        state.focused_input = FocusedInput::None;
        state.ime_preedit.clear();
    }
    if state.open_menu == OpenMenu::ConsoleContext {
        state.close_menus();
    }
}

pub(crate) fn select_row(state: &mut EditorState, row: usize) -> bool {
    let Some(index) = display_rows(state).get(row).map(|row| row.index) else { return false };
    focus_list(state);
    state.console_selected = Some(index);
    state.script_ui.console_detail_scroll = 0;
    true
}

pub(crate) fn context_menu(state: &mut EditorState, name: &str, cursor: [f32; 2]) {
    if let Some(row) = name.strip_prefix("ConsoleRow_").and_then(|s| s.parse().ok()) {
        if !select_row(state, row) {
            return;
        }
    } else {
        focus_list(state);
    }
    state.context_pos = cursor;
    state.submenu_id = None;
    state.open_menu = OpenMenu::ConsoleContext;
}

pub(crate) fn reset_scroll(state: &mut EditorState) {
    state.console_lookup = None;
    state.console_scroll = 0.0;
    state.script_ui.console_detail_scroll = 0;
}

pub(crate) fn scroll_list(state: &mut EditorState, lines: f32) {
    let max = display_rows(state).len().saturating_sub(state.console_page_rows.get()) as f32;
    state.console_scroll = (state.console_scroll.min(max) + lines * 3.0).clamp(0.0, max);
}

fn navigate(state: &mut EditorState, key: KeyCode) {
    let rows = display_rows(state);
    let Some(last) = rows.len().checked_sub(1) else { return };
    let page = state.console_page_rows.get();
    let current = rows.iter().position(|row| row.selected).unwrap_or(last);
    let next = match key {
        KeyCode::Home => 0,
        KeyCode::End => last,
        KeyCode::PageUp => current.saturating_sub(page),
        KeyCode::PageDown => (current + page).min(last),
        KeyCode::ArrowUp => current.saturating_sub(1),
        _ => (current + 1).min(last),
    };
    // List scroll is measured from the bottom. Only move it when the row leaves the page.
    let bottom = last - next;
    let max = rows.len().saturating_sub(page);
    let scroll = (state.console_scroll as usize).clamp((bottom + 1).saturating_sub(page), bottom.min(max));
    let index = rows[next].index;
    state.console_selected = Some(index);
    state.console_scroll = scroll as f32;
    state.script_ui.console_detail_scroll = 0;
}

// A filtered-out selection may still be stored. Use exactly the detail pane's record.
pub(super) fn copy_with(state: &mut EditorState, id: &str, write: impl FnOnce(&str) -> bool) {
    let Some(entry) = detail_entry(state) else {
        state.status_message = "No visible console message to copy".into();
        return;
    };
    let text = match id {
        "ConsoleCopyFullBtn" => format!("[{}] {}: {}", entry.time, entry.level, entry.message),
        "ConsoleCopyStackBtn" => {
            let Some(origin) = &entry.origin else { return };
            let entity = origin.entity_name.as_deref().unwrap_or("Module");
            let slot = origin.slot_id.map_or(String::new(), |id| format!(" · slot {id}"));
            format!(
                "[{}] {}: {}\n{entity}{slot} · {} · frame {}\n{}\n{}",
                entry.time,
                entry.level,
                entry.message,
                origin.hook,
                origin.frame,
                source_label(origin),
                origin.stack_trace
            )
        }
        _ => entry.message.clone(),
    };
    if write(&text) {
        state.clipboard_text = text;
        state.status_message = "Copied log entry to clipboard".into();
    } else {
        state.status_message = "System clipboard unavailable".into();
    }
}

pub(crate) fn view_command(state: &mut EditorState, id: &str) -> bool {
    if super::io::command(state, id) { return true; }
    match id {
        "ConsoleBody" | "ConsoleList" | "ConsoleDetailPane" | "ConsoleStackList" | "ConsoleToolbar" => {
            focus_list(state);
            return true;
        }
        "ConsoleBackBtn" => {
            super::end_lookup(state);
            focus_list(state);
            return true;
        }
        "ConsoleCollapseBtn" => state.console_collapse = !state.console_collapse,
        "ConsoleFilter_Info" => state.console_show_info = !state.console_show_info,
        "ConsoleFilter_Warn" => state.console_show_warn = !state.console_show_warn,
        "ConsoleFilter_Err" => state.console_show_err = !state.console_show_err,
        "ConsoleClearSearchBtn" => state.console_search.clear(),
        "ConsoleTimestampBtn" => {
            focus_list(state);
            state.console_show_timestamp = !state.console_show_timestamp;
            return true;
        }
        "ConsoleCopyMsgBtn" | "ConsoleCopyFullBtn" | "ConsoleCopyStackBtn" | "ConsoleDetailCopyBtn" => {
            focus_list(state);
            copy_with(state, id, script_console::copy_clipboard);
            return true;
        }
        _ => return false,
    }
    focus_list(state);
    reset_scroll(state);
    true
}

pub(crate) fn key(state: &mut EditorState, key: KeyCode, ctrl: bool, shift: bool, alt: bool, repeat: bool) -> bool {
    if !focused(state) || !matches!(state.focused_input, FocusedInput::None | FocusedInput::ConsoleSearch | FocusedInput::ConsolePath) {
        return false;
    }
    if state.focused_input == FocusedInput::ConsolePath {
        match (ctrl, alt, key) {
            (false, false, KeyCode::Enter | KeyCode::NumpadEnter) => { if !repeat { super::io::connect(&mut state.console_io); focus_list(state); } }
            (false, false, KeyCode::Escape) => { focus_list(state); }
            (false, false, KeyCode::Backspace) => { state.console_io.path.pop(); }
            (true, false, KeyCode::KeyV) => { if !repeat && let Some(text) = script_console::paste_text() { crate::keyboard::push_text(state, &text); } }
            _ => return false,
        }
        return true;
    }
    if alt { return false; }
    if ctrl && !shift && key == KeyCode::KeyC && state.focused_input == FocusedInput::None {
        if !repeat && matches!(state.open_menu, OpenMenu::None | OpenMenu::ConsoleContext | OpenMenu::Edit) {
            if state.open_menu == OpenMenu::Edit {
                state.close_menus();
            }
            view_command(state, "ConsoleCopyMsgBtn");
        }
        return true;
    }
    if state.open_menu != OpenMenu::None {
        return false;
    }
    if ctrl && !shift && key == KeyCode::KeyF {
        state.focused_input = FocusedInput::ConsoleSearch;
        return true;
    }
    if key == KeyCode::Escape && state.console_lookup.is_some() && state.focused_input != FocusedInput::ConsoleSearch {
        if !repeat { view_command(state, "ConsoleBackBtn"); }
        return true;
    }
    if key == KeyCode::Escape
        && (state.focused_input == FocusedInput::ConsoleSearch || !state.console_search.is_empty())
    {
        if !repeat {
            view_command(state, "ConsoleClearSearchBtn");
        }
        return true;
    }
    if state.focused_input == FocusedInput::ConsoleSearch {
        if key != KeyCode::KeyV || !ctrl || shift {
            return false;
        }
        if !repeat && let Some(text) = script_console::paste_text() {
            crate::keyboard::push_text(state, &text);
        }
        return true;
    }
    match key {
        KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::Home | KeyCode::End | KeyCode::PageUp | KeyCode::PageDown
            if !ctrl && !shift =>
        {
            navigate(state, key)
        }
        // Don't apply entity-editing shortcuts to the previous Hierarchy selection.
        KeyCode::Delete | KeyCode::F2 => {}
        KeyCode::KeyX | KeyCode::KeyV | KeyCode::KeyD if ctrl => {}
        _ => return false,
    }
    true
}
