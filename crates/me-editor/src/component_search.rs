//! Filter and keyboard navigation for the Inspector Add Component popover.

use crate::{kit, menu_engine::{MenuEntry, item_ex}, state::{EditorState, OpenMenu}};
use me_app::App;
use me_ui::{UiNodeId, UiStyle, UiTree, WidgetKind, text_edit::{TextEdit, TextMove}};
use winit::keyboard::KeyCode;

pub(crate) const INPUT: &str = "AddCompSearchInput";
pub(crate) const HEIGHT: f32 = 24.0;
const VISIBLE: usize = 10;

#[derive(Default)]
pub(crate) struct Search {
    owner: Option<me_ecs::Entity>,
    edit: TextEdit,
    scroll_x: std::cell::Cell<f32>,
    pub(crate) preedit_cursor: Option<(usize, usize)>,
    query: String,
    index: Option<usize>,
    displayed: std::cell::RefCell<Option<Option<String>>>,
}

fn active(state: &EditorState) -> bool { state.open_menu == OpenMenu::AddComponent }

pub(crate) fn popup_marker(state: &EditorState) -> Option<String> {
    matches!(state.open_menu, OpenMenu::Component | OpenMenu::AddComponent)
        .then(|| format!("ComponentTarget::{:?}::{:?}", state.open_menu, state.component_menu_target().map(|e| e.to_bits())))
}

pub(crate) fn disable_items(entries: &mut [MenuEntry], reason: &str) {
    for entry in entries {
        match entry {
            MenuEntry::Item { enabled, shortcut, .. } => {
                *enabled = false;
                *shortcut = reason.into();
            }
            MenuEntry::Submenu { children, .. } => disable_items(children, reason),
            MenuEntry::Separator => {}
        }
    }
}

// Re-evaluate the same entries used to draw the menu at activation time.
// For example a component may already have been attached since the last frame.
pub(crate) fn top_entry(id: &str, state: &EditorState, app: &App) -> Option<bool> {
    fn find(entries: &[MenuEntry], id: &str) -> Option<bool> {
        entries.iter().find_map(|entry| match entry {
            MenuEntry::Item { id: key, enabled, .. } if key == id => Some(*enabled),
            MenuEntry::Submenu { enabled, children, .. } => find(children, id).map(|child| *enabled && child),
            _ => None,
        })
    }
    let target = state.component_menu_target();
    // The placeholder menu shown with no selection omits most commands.
    // Still recognize them here so queued events never fall back to a pinned Inspector.
    find(&crate::menus::build_component_menu_tree(state, app, true), id)
        .map(|enabled| enabled && target.is_some())
}

pub(crate) fn reset(state: &mut EditorState) {
    state.component_search = Search { owner: state.inspected_entity(), ..Default::default() };
    state.ime_preedit.clear();
    state.focus_panel = crate::state::FocusPanel::Inspector;
    state.canvas_controls.focus = Some(INPUT.into());
}

pub(crate) fn unavailable(state: &EditorState, app: &App) -> &'static str {
    let Some(entity) = state.inspected_entity() else { return "Select a GameObject"; };
    if state.component_search.owner.is_some_and(|owner| owner != entity) { return "Inspector target changed"; }
    crate::inspector_actions::components::blocked(state, app, entity)
}

fn edited(state: &mut EditorState) {
    state.component_search.displayed.get_mut().take();
    state.component_search.index = (!state.component_search.query.is_empty()).then_some(0);
    state.submenu_id = None;
    state.menu_navigation.reset();
}

pub(crate) fn text(state: &mut EditorState, text: &str) -> bool {
    if !active(state) { return false; }
    let search = &mut state.component_search;
    if search.edit.insert(&mut search.query, text, Default::default()) { edited(state); }
    true
}

fn matches(entries: Vec<MenuEntry>, query: &str) -> Vec<MenuEntry> {
    fn collect(entries: Vec<MenuEntry>, path: &str, words: &[&str], out: &mut Vec<MenuEntry>) {
        for entry in entries {
            match entry {
                MenuEntry::Submenu { label, children, .. } => collect(children, &format!("{path} {}", label.to_lowercase()), words, out),
                MenuEntry::Item { ref id, ref label, .. } => {
                    let key = format!("{path} {} {}", label.to_lowercase(), id.to_ascii_lowercase());
                    if words.iter().all(|word| key.contains(word)) { out.push(entry); }
                }
                MenuEntry::Separator => {}
            }
        }
    }
    let query = query.to_lowercase();
    let words = query.split_whitespace().collect::<Vec<_>>();
    let mut results = Vec::new();
    collect(entries, "", &words, &mut results);
    // Prefer a component name match; keep the Sorting Group discoverable for its Rendering 2D category.
    results.sort_by_key(|entry| match entry {
        MenuEntry::Item { id, .. } if query.trim() == "2d" && id == crate::inspector_sorting_group::actions::ADD => 0,
        MenuEntry::Item { label, .. } if words.iter().all(|word| label.to_lowercase().contains(word)) => 1,
        _ => 2,
    });
    results
}

fn enabled_id(entry: &MenuEntry) -> Option<&str> {
    if let MenuEntry::Item { id, enabled: true, .. } = entry { Some(id) } else { None }
}

fn current(results: &[MenuEntry], index: Option<usize>) -> usize {
    index.filter(|index| results.get(*index).and_then(enabled_id).is_some()).or_else(|| results.iter().position(|entry| enabled_id(entry).is_some())).unwrap_or(0)
}

pub(crate) fn presentation(state: &EditorState, entries: Vec<MenuEntry>, height: f32) -> (Vec<MenuEntry>, Option<String>) {
    let search = &state.component_search;
    if search.query.is_empty() && search.index.is_none()
        || matches!(entries.as_slice(), [MenuEntry::Item { id, .. }] if id == "AddComp_Unavailable") {
        return (entries, None);
    }
    let results = matches(entries, &search.query);
    if results.is_empty() { return (vec![item_ex("AddComp_NoMatches", None, "No matching components", "", false, false)], None); }
    let index = current(&results, search.index);
    let focus = enabled_id(&results[index]).map(str::to_owned);
    let visible = (((height - HEIGHT - 20.0) / 25.0).floor() as usize).clamp(1, VISIBLE);
    let first = (index + 1).saturating_sub(visible).min(results.len().saturating_sub(visible));
    (results.into_iter().skip(first).take(visible).collect(), focus)
}

#[cfg(test)]
pub(crate) fn focused(state: &EditorState, app: &App) -> Option<String> {
    presentation(state, crate::menus::add_component_entries(state, app), f32::MAX).1
}

pub(crate) fn activate(id: &str, state: &mut EditorState, app: &mut App, renderer: Option<&mut me_render::SceneRenderer>) {
    let results = matches(crate::menus::add_component_entries(state, app), &state.component_search.query);
    if !results.iter().any(|entry| enabled_id(entry) == Some(id)) { return; }
    dispatch(id, state, app, renderer);
}

fn dispatch(id: &str, state: &mut EditorState, app: &mut App, renderer: Option<&mut me_render::SceneRenderer>) {
    if id == "ScriptAddMenu" {
        let cursor = state.context_pos;
        state.close_menus();
        crate::inspector_panel::script_input::press(state, app, id, cursor, false);
    } else {
        crate::control_actions::handle_unity_command(id, state, app, renderer);
        if active(state) { state.close_menus(); }
    }
}

pub(crate) fn key(code: Option<KeyCode>, entered: Option<&str>, ctrl: bool, alt: bool, shift: bool, state: &mut EditorState, app: &mut App, renderer: Option<&mut me_render::SceneRenderer>) -> bool {
    if !active(state) { return false; }
    let search = &mut state.component_search;
    match code {
        Some(KeyCode::Escape) => state.close_menus(),
        Some(KeyCode::KeyA) if ctrl => search.edit.select_all(&search.query),
        Some(KeyCode::KeyV) if ctrl => { if let Some(value) = crate::inspector_panel::script_console::paste_text() { text(state, &value); } }
        Some(KeyCode::Backspace | KeyCode::Delete) => {
            if search.edit.delete(&mut search.query, code == Some(KeyCode::Backspace), Default::default()) { edited(state); }
        }
        Some(code @ (KeyCode::Home | KeyCode::End | KeyCode::ArrowLeft | KeyCode::ArrowRight)) => {
            let direction = match code { KeyCode::ArrowLeft => TextMove::Left, KeyCode::ArrowRight => TextMove::Right,
                KeyCode::Home => TextMove::Home, _ => TextMove::End };
            search.edit.move_caret(&search.query, direction, shift);
        }
        Some(KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::Enter | KeyCode::NumpadEnter) => {
            let results = matches(crate::menus::add_component_entries(state, app), &state.component_search.query);
            let enabled: Vec<_> = results.iter().enumerate().filter_map(|(index, entry)| enabled_id(entry).map(|id| (index, id))).collect();
            if enabled.is_empty() { return true; }
            let selected = current(&results, state.component_search.index);
            let position = enabled.iter().position(|(index, _)| *index == selected).unwrap_or(0);
            match code {
                Some(KeyCode::ArrowUp | KeyCode::ArrowDown) => {
                    let next = if state.component_search.index.is_none() { 0 }
                        else if code == Some(KeyCode::ArrowUp) { (position + enabled.len() - 1) % enabled.len() }
                        else { (position + 1) % enabled.len() };
                    state.component_search.displayed.get_mut().take();
                    state.component_search.index = Some(enabled[next].0);
                    state.submenu_id = None;
                    state.menu_navigation.reset();
                }
                _ if state.component_search.index.is_some() => {
                    // A row can become disabled between painting and pressing Enter.
                    // Only fall back to a fresh search when the user edited or navigated since paint.
                    let displayed = state.component_search.displayed.get_mut().take();
                    let id = match &displayed { Some(id) => id.as_deref(), None => Some(enabled[position].1) };
                    if let Some(id) = id && enabled.iter().any(|(_, candidate)| *candidate == id) {
                        dispatch(id, state, app, renderer);
                    } else {
                        *state.component_search.displayed.get_mut() = displayed;
                    }
                }
                _ => {}
            }
        }
        _ if !ctrl && !alt => { if let Some(entered) = entered { text(state, entered); } }
        _ => {}
    }
    true
}

pub(crate) fn remember_focus(state: &EditorState, id: Option<&str>) {
    state.component_search.displayed.replace(Some(id.map(str::to_owned)));
}

pub(crate) fn has_query(state: &EditorState) -> bool { !state.component_search.query.is_empty() }

pub(crate) fn place_caret(tree: &UiTree, state: &mut EditorState, x: f32) {
    state.submenu_id = None;
    state.menu_navigation.reset();
    let search = &mut state.component_search;
    if let Some(r) = crate::workspace::find_rect(tree, &format!("{INPUT}::input")) {
        let offset = kit::text_offset(&search.query, x - r.x + search.scroll_x.get());
        search.edit.move_to(&search.query, offset, false);
    }
}

pub(crate) fn input(tree: &mut UiTree, state: &EditorState, menu: UiNodeId, width: f32) {
    let search = &state.component_search;
    let mut edit = search.edit.clone();
    edit.set_preedit(&state.ime_preedit, search.preedit_cursor, Default::default());
    let display = edit.display(&search.query, Default::default(), true);
    let id = tree.spawn(INPUT, WidgetKind::Panel, UiStyle {
        direction: me_ui::FlexDir::Row, height: Some(HEIGHT), flex_shrink: 0.0, pad: Some([6.0, 0.0, 6.0, 0.0]),
        corner_radius: 4.0, border_width: 1.0, border_color: crate::theme_ext::pk::PINK,
        fill_color: crate::theme_ext::pk::INPUT, ..Default::default()
    });
    let line = kit::editable_line(tree, INPUT, "Search components...", &display, (width - 20.0).max(1.0), &search.scroll_x, true);
    tree.add_child(id, line);
    tree.add_child(menu, id);
}

#[cfg(test)]
#[path = "component_search/command_tests.rs"]
mod command_tests;
