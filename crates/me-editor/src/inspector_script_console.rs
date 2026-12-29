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
    let module = slot_module(state, app, entity, slot);
    let hint = super::script_actions::slot(app, entity, slot).map(|slot| slot.script_path.as_str()).filter(|path| !path.is_empty());
    let instance_path = module.as_deref().or(hint);
    let identity = me_scene::scene_record_id(&app.world, entity).unwrap_or_else(|| entity.to_bits());
    let matches = |origin: &me_script::ScriptLogOrigin| module.as_deref() == Some(origin.script_path.as_str());
    let latest = |predicate: &dyn Fn(&me_script::ScriptLogOrigin) -> bool| {
        state.console_logs.iter().rposition(|entry| entry.origin.as_ref().is_some_and(predicate))
    };
    let exact = latest(&|origin| instance_path == Some(origin.script_path.as_str()) && origin.entity() == Some(entity)
        && origin.entity_stable_id.is_none_or(|stable| stable == identity) && origin.slot_id == Some(slot));
    let (index, label) = if let Some(index) = exact {
        (Some(index), "Latest message for this script slot")
    } else if let Some(index) = latest(&|origin| matches(origin) && origin.entity_bits.is_none()
        && origin.entity_stable_id.is_none() && origin.entity_name.is_none() && origin.slot_id.is_none()) {
        (Some(index), "Module diagnostic for this script")
    } else {
        (None, "No retained messages for this script slot")
    };
    crate::console_panel::locate(state, index, label);
}

// A mapped stack frame can point to an imported helper. Match the emitting
// module, while source navigation below continues to use the mapped location.
fn slot_module(state: &EditorState, app: &App, entity: Entity, id: u32) -> Option<String> {
    let slot = super::script_actions::slot(app, entity, id)?;
    if slot.script_guid.is_some() { return assets::slot_path(state, slot); }
    (!slot.script_path.is_empty()).then(|| slot.script_path.clone())
}

fn live_entity(app: &App, entry: &ConsoleEntry) -> Option<Entity> {
    let origin = entry.origin.as_ref()?;
    let entity = origin.entity()?;
    let stable = me_scene::scene_record_id(&app.world, entity).unwrap_or_else(|| entity.to_bits());
    (app.world.get_entity(entity).is_ok() && origin.entity_stable_id.is_none_or(|expected| expected == stable)).then_some(entity)
}

pub(crate) fn can_select(app: &App, entry: &ConsoleEntry) -> bool { live_entity(app, entry).is_some() }

pub(crate) fn activate_origin(state: &mut EditorState, app: &mut App, entry: &ConsoleEntry) {
    if state.code.debugger.paused.is_some() { return; }
    let Some(origin) = &entry.origin else { return };
    if let Some(entity) = live_entity(app, entry) {
        let slot = origin.slot_id.filter(|id| slot_module(state, app, entity, *id).as_deref() == Some(origin.script_path.as_str()));
        reveal_entity(state, app, entity, slot);
        if origin.slot_id.is_some() && slot.is_none() {
            state.script_ui.reveal.set(None);
            state.status_message = "Selected the source entity. Its original script slot is unavailable.".into();
        }
    } else {
        // A despawned entity, even one whose name or slot was reused, cannot
        // be selected. Its captured source file can still be revealed.
        if let Some(path) = locatable_script(state, origin) {
            assets::locate(state, path);
        } else {
            state.status_message = "The source entity and script file are unavailable.".into();
        }
    }
}

pub(crate) fn source_path(origin: &me_script::ScriptLogOrigin) -> &str {
    origin.source_location.as_ref().map_or(&origin.script_path, |source| &source.script_path)
}

pub(crate) fn locatable_script<'a>(state: &EditorState, origin: &'a me_script::ScriptLogOrigin) -> Option<&'a str> {
    let mapped = source_path(origin);
    let module = origin.script_path.as_str();
    std::iter::once(mapped).chain((mapped != module).then_some(module))
        .find(|path| assets::safe_asset(state, path).is_some()
            && crate::script_debug_ui::source_file(state, path).is_some())
}

pub(crate) fn command(state: &mut EditorState, app: &mut App, id: &str, double: bool) -> bool {
    if let Some(index) = id.strip_prefix("ConsoleRow_").and_then(|index| index.parse::<usize>().ok()) {
        if !crate::console_panel::select_row(state, index) { return true; }
        if double && let Some(entry) = state.console_selected.and_then(|record| state.console_logs.get(record)).cloned() { activate_origin(state, app, &entry); }
        return true;
    }
    if !matches!(id, "ConsoleSelectOriginBtn" | "ConsoleLocateScriptBtn") { return false; }
    if state.code.debugger.paused.is_some() { return true; }
    let entry = crate::console_panel::detail_entry(state).cloned();
    let Some(entry) = entry else { return true };
    let Some(origin) = &entry.origin else { return true };
    match id {
        "ConsoleSelectOriginBtn" => if live_entity(app, &entry).is_some() { activate_origin(state, app, &entry); },
        "ConsoleLocateScriptBtn" => if let Some(path) = locatable_script(state, origin) { assets::locate(state, path); },
        _ => {}
    }
    true
}

#[cfg(windows)]
pub(crate) fn paste_text() -> Option<String> { read_clipboard(16_385) }

#[cfg(windows)]
pub(crate) fn read_clipboard(limit: usize) -> Option<String> {
    use windows_sys::Win32::System::{DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard}, Memory::{GlobalLock, GlobalSize, GlobalUnlock}};
    // Clipboard handles stay owned by the OS. Copy the contents before unlocking and closing.
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 { return None; }
        let handle = GetClipboardData(13); // CF_UNICODETEXT
        let text = if handle.is_null() {
            None
        } else {
            let count = (GlobalSize(handle) / size_of::<u16>()).min(limit + 1);
            let pointer = GlobalLock(handle).cast::<u16>();
            if pointer.is_null() { None }
            else {
                let units = std::slice::from_raw_parts(pointer, count);
                let end = units.iter().position(|unit| *unit == 0).unwrap_or(count);
                let text = (end <= limit).then(|| String::from_utf16_lossy(&units[..end]));
                GlobalUnlock(handle);
                text
            }
        };
        CloseClipboard();
        text
    }
}

#[cfg(not(windows))]
pub(crate) fn paste_text() -> Option<String> { None }

#[cfg(not(windows))]
pub(crate) fn read_clipboard(limit: usize) -> Option<String> {
    use std::io::Read;
    let command = if cfg!(target_os = "macos") { "pbpaste" } else { "wl-paste" };
    let mut cmd = std::process::Command::new(command);
    if command == "wl-paste" { cmd.arg("--no-newline"); }
    let mut child = cmd.stdout(std::process::Stdio::piped()).spawn().ok()?;
    let mut text = String::new();
    let result = child.stdout.take()?.take(limit as u64 + 1).read_to_string(&mut text);
    (child.wait().ok()?.success() && result.is_ok() && text.len() <= limit).then_some(text)
}

#[cfg(test)]
std::thread_local! {
    pub(crate) static TEST_CLIPBOARD_WRITE: std::cell::Cell<Option<fn(&str) -> bool>> =
        const { std::cell::Cell::new(None) };
}

pub(crate) fn copy_clipboard(text: &str) -> bool {
    #[cfg(test)]
    if let Some(write) = TEST_CLIPBOARD_WRITE.get() {
        return write(text);
    }
    copy_system_clipboard(text)
}

#[cfg(windows)]
fn copy_system_clipboard(text: &str) -> bool {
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
fn copy_system_clipboard(text: &str) -> bool {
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
