//! Navigation and clipboard actions for structured Console entries.

use super::{script_assets as assets, script_ui};
use crate::state::{ConsoleEntry, EditorState, FocusPanel};
use me_app::App;
use me_ecs::{Entity, ParentEntity};
use me_ui::UiTree;
use std::time::Instant;

pub(crate) fn reveal_entity(state: &mut EditorState, app: &mut App, entity: Entity, slot: Option<u32>) {
    if app.world.get_entity(entity).is_err() { return; }
    state.open_dock_panel("hierarchy", "Hierarchy", &["scene_view"]);
    if slot.is_some() { state.open_dock_panel("inspector", "Inspector", &["lighting"]); }
    state.hierarchy_search.clear();
    state.fold_hierarchy = false;
    state.collapsed_nodes.remove(&crate::panels::SCENE_ROOT_KEY);
    let mut parent = app.world.get::<ParentEntity>(entity).map(|parent| parent.0);
    while let Some(ancestor) = parent {
        state.collapsed_nodes.remove(&ancestor.to_bits());
        parent = app.world.get::<ParentEntity>(ancestor).map(|parent| parent.0);
    }
    state.script_ui.reveal_hierarchy.set(Some(entity));
    state.script_ui.hierarchy_flash = Some((entity, Instant::now()));
    state.select_entity(Some(entity), app);
    if let Some(slot) = slot {
        if state.inspector_locked { state.locked_entity = Some(entity); }
        state.script_ui.folded_slots.remove(&(entity, slot));
        state.insp_scroll = 0.0;
        state.script_ui.reveal.set(Some((entity, slot)));
        state.script_ui.flash = Some((format!("Fold_Script_{slot}"), Instant::now()));
        state.focus_panel = FocusPanel::Inspector;
    } else { state.focus_panel = FocusPanel::Hierarchy; }
}

pub(crate) fn jump_to_console(state: &mut EditorState, app: &mut App, entity: Entity, slot: u32) {
    script_ui::consume_diagnostics(state, app);
    state.open_dock_panel("console", "Console", &["project", "profiler"]);
    state.focus_panel = FocusPanel::Console;
    state.console_search.clear();
    state.console_show_info = true;
    state.console_show_warn = true;
    state.console_show_err = true;
    let script = super::script_actions::slot(app, entity, slot).and_then(|slot| assets::slot_path(state, slot));
    let record = state.console_logs.iter().rposition(|entry| entry.origin.as_ref().is_some_and(|origin| origin.entity() == Some(entity) && origin.slot_id == Some(slot)))
        .or_else(|| state.console_logs.iter().rposition(|entry| entry.origin.as_ref().is_some_and(|origin| Some(origin.script_path.as_str()) == script.as_deref())));
    crate::console_panel::reveal_record(state, record);
    state.script_ui.console_detail_scroll = 0;
}

fn live_entity(app: &App, entry: &ConsoleEntry) -> Option<Entity> {
    entry.origin.as_ref()?.entity().filter(|entity| app.world.get_entity(*entity).is_ok())
}

pub(crate) fn can_select(app: &App, entry: &ConsoleEntry) -> bool { live_entity(app, entry).is_some() }

pub(crate) fn activate_origin(state: &mut EditorState, app: &mut App, entry: &ConsoleEntry) {
    let Some(origin) = &entry.origin else { return };
    if let Some(entity) = live_entity(app, entry) { reveal_entity(state, app, entity, origin.slot_id); }
    else if origin.entity_bits.is_none() { assets::locate(state, &origin.script_path); }
}

pub(crate) fn command(state: &mut EditorState, app: &mut App, id: &str, double: bool) -> bool {
    if let Some(index) = id.strip_prefix("ConsoleRow_").and_then(|index| index.parse::<usize>().ok()) {
        state.focus_panel = FocusPanel::Console;
        state.console_selected = crate::console_panel::display_record(state, index);
        state.script_ui.console_detail_scroll = 0;
        if double && let Some(entry) = state.console_selected.and_then(|record| state.console_logs.get(record)).cloned() { activate_origin(state, app, &entry); }
        return true;
    }
    if !matches!(id, "ConsoleSelectOriginBtn" | "ConsoleLocateScriptBtn" | "ConsoleCopyStackBtn") { return false; }
    let entry = crate::console_panel::detail_entry(state).cloned();
    let Some(entry) = entry else { return true };
    let Some(origin) = &entry.origin else { return true };
    match id {
        "ConsoleSelectOriginBtn" => if live_entity(app, &entry).is_some() { activate_origin(state, app, &entry); },
        "ConsoleLocateScriptBtn" => assets::locate(state, origin.source_location.as_ref().map_or(&origin.script_path, |loc| &loc.script_path)),
        "ConsoleCopyStackBtn" => {
            let location = format!("{}:{}:{}", origin.script_path, origin.line.unwrap_or(0), origin.col.unwrap_or(0));
            let text = format!("[{}] {} {}\n{} · slot {:?} · {} · frame {}\n{location}\n{}", entry.time, entry.level, entry.message, origin.entity_name.as_deref().unwrap_or("Module"), origin.slot_id, origin.hook, origin.frame, origin.stack_trace);
            state.clipboard_text = text.clone();
            if copy_clipboard(&text) { state.status_message = "Copied script stack to clipboard".into(); }
            else { state.status_message = "System clipboard unavailable".into(); }
        }
        _ => {}
    }
    true
}

#[cfg(windows)]
pub(crate) fn paste_text() -> Option<String> {
    use windows_sys::Win32::System::{DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard}, Memory::{GlobalLock, GlobalSize, GlobalUnlock}};
    // Clipboard handles stay owned by the OS. Copy the contents before unlocking and closing.
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 { return None; }
        let handle = GetClipboardData(13); // CF_UNICODETEXT
        let text = if handle.is_null() {
            None
        } else {
            let count = (GlobalSize(handle) / size_of::<u16>()).min(16_385);
            let pointer = GlobalLock(handle).cast::<u16>();
            if pointer.is_null() { None }
            else {
                let units = std::slice::from_raw_parts(pointer, count);
                let end = units.iter().position(|unit| *unit == 0).unwrap_or(count);
                let text = String::from_utf16_lossy(&units[..end]);
                GlobalUnlock(handle);
                Some(text)
            }
        };
        CloseClipboard();
        text
    }
}

#[cfg(not(windows))]
pub(crate) fn paste_text() -> Option<String> { None }

#[cfg(windows)]
pub(crate) fn copy_clipboard(text: &str) -> bool {
    use windows_sys::Win32::{
        Foundation::GlobalFree,
        System::{DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData}, Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock}},
        UI::Input::KeyboardAndMouse::GetActiveWindow,
    };
    let units = text.encode_utf16().chain([0]).collect::<Vec<_>>();
    unsafe {
        let owner = GetActiveWindow();
        if owner.is_null() || OpenClipboard(owner) == 0 { return false; }
        let memory = GlobalAlloc(GMEM_MOVEABLE, units.len() * size_of::<u16>());
        if memory.is_null() { CloseClipboard(); return false; }
        let destination = GlobalLock(memory).cast::<u16>();
        let copied = if destination.is_null() { false } else {
            std::ptr::copy_nonoverlapping(units.as_ptr(), destination, units.len());
            GlobalUnlock(memory);
            EmptyClipboard() != 0 && !SetClipboardData(13, memory).is_null()
        };
        // SetClipboardData takes ownership on success.
        if !copied { GlobalFree(memory); }
        CloseClipboard();
        copied
    }
}

#[cfg(not(windows))]
pub(crate) fn copy_clipboard(text: &str) -> bool {
    use std::{io::Write, process::{Command, Stdio}};
    #[cfg(target_os = "macos")]
    let (mut cmd, bytes) = (Command::new("pbcopy"), text.as_bytes());
    #[cfg(not(target_os = "macos"))]
    let (mut cmd, bytes) = (Command::new("wl-copy"), text.as_bytes());
    let Ok(mut child) = cmd.stdin(Stdio::piped()).spawn() else { return false };
    let written = child.stdin.take().is_some_and(|mut input| input.write_all(bytes.as_ref()).is_ok());
    child.wait().is_ok_and(|code| code.success()) && written
}

pub(crate) fn place_inspector_reveal(tree: &mut UiTree, state: &EditorState) -> bool {
    let slot = state.script_ui.reveal.get().filter(|(entity, _)| state.inspected_entity() == Some(*entity));
    let target = if let Some((_, slot)) = slot { format!("Fold_Script_{slot}") }
        else if state.script_ui.focus_reveal.get() { state.script_ui.keyboard.clone().unwrap_or_default() }
        else { return false };
    let Some((content_id, content)) = tree.iter().find(|(_, node)| node.name == "InspectorContent") else { return false };
    let Some((_, body)) = tree.iter().find(|(_, node)| node.name == "InspectorBody") else { return false };
    let Some((_, row)) = tree.iter().find(|(_, node)| node.name == target) else { return false };
    let row_y = row.computed_rect.y - content.computed_rect.y;
    let current = body.computed_rect.y - content.computed_rect.y;
    let min_scroll = row_y + row.computed_rect.height - body.computed_rect.height;
    let scroll = if slot.is_some() { row_y } else if current > row_y { row_y } else { current.max(min_scroll) };
    let scroll = scroll.clamp(0.0, (content.computed_rect.height - body.computed_rect.height + 16.0).max(0.0));
    state.script_ui.reveal.set(None);
    state.script_ui.focus_reveal.set(false);
    if (scroll - current).abs() < 0.5 { return false; }
    let style = content.style;
    tree.set_style(content_id, me_ui::UiStyle { absolute_pos: Some([0.0, -scroll]), ..style });
    state.script_ui.reveal_scroll.set(Some(scroll));
    true
}
