//! Filter and keyboard navigation for the Inspector Add Component popover.

use crate::{kit, menu_engine::{MenuEntry, item_ex}, state::{EditorState, OpenMenu}};
use me_app::App;
use me_ui::{UiNodeId, UiStyle, UiTree};
use winit::keyboard::KeyCode;

pub(crate) const INPUT: &str = "AddCompSearchInput";
pub(crate) const HEIGHT: f32 = 24.0;
const VISIBLE: usize = 10;

#[derive(Default)]
pub(crate) struct Search {
    query: String,
    index: Option<usize>,
}

fn active(state: &EditorState) -> bool { state.open_menu == OpenMenu::AddComponent }

pub(crate) fn text(state: &mut EditorState, text: &str) -> bool {
    if !active(state) { return false; }
    state.component_search.query.extend(text.chars().filter(|c| !c.is_control()));
    state.component_search.index = Some(0);
    state.submenu_id = None;
    state.nested_submenu_id = None;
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

pub(crate) fn entries(state: &EditorState, entries: Vec<MenuEntry>) -> Vec<MenuEntry> {
    let search = &state.component_search;
    if search.query.is_empty() && search.index.is_none() { return entries; }
    let results = matches(entries, &search.query);
    if results.is_empty() { return vec![item_ex("AddComp_NoMatches", None, "No matching components", "", false, false)]; }
    let first = (current(&results, search.index) + 1).saturating_sub(VISIBLE).min(results.len().saturating_sub(VISIBLE));
    results.into_iter().skip(first).take(VISIBLE).collect()
}

pub(crate) fn focused(state: &EditorState, app: &App) -> Option<String> {
    if !active(state) || state.component_search.index.is_none() { return None; }
    let results = matches(crate::menus::build_component_menu_tree(state, app, state.inspected_entity().is_some()), &state.component_search.query);
    results.get(current(&results, state.component_search.index)).and_then(enabled_id).map(str::to_owned)
}

pub(crate) fn key(code: Option<KeyCode>, entered: Option<&str>, ctrl: bool, alt: bool, state: &mut EditorState, app: &mut App) -> bool {
    if !active(state) { return false; }
    match code {
        Some(KeyCode::Escape) => state.close_menus(),
        Some(KeyCode::Backspace) => { state.component_search.query.pop(); state.component_search.index = Some(0); }
        Some(KeyCode::Delete | KeyCode::KeyA) if ctrl => { state.component_search.query.clear(); state.component_search.index = None; }
        Some(KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::Enter | KeyCode::NumpadEnter) => {
            let results = matches(crate::menus::build_component_menu_tree(state, app, state.inspected_entity().is_some()), &state.component_search.query);
            let enabled: Vec<_> = results.iter().enumerate().filter_map(|(index, entry)| enabled_id(entry).map(|id| (index, id))).collect();
            if enabled.is_empty() { return true; }
            let selected = current(&results, state.component_search.index);
            let position = enabled.iter().position(|(index, _)| *index == selected).unwrap_or(0);
            match code {
                Some(KeyCode::ArrowUp | KeyCode::ArrowDown) => {
                    let next = if state.component_search.index.is_none() { 0 }
                        else if code == Some(KeyCode::ArrowUp) { (position + enabled.len() - 1) % enabled.len() }
                        else { (position + 1) % enabled.len() };
                    state.component_search.index = Some(enabled[next].0);
                    state.submenu_id = None;
                    state.nested_submenu_id = None;
                }
                _ if state.component_search.index.is_some() => {
                    let id = enabled[position].1;
                    state.close_menus();
                    crate::control_actions::handle_unity_command(id, state, app, None);
                }
                _ => {}
            }
        }
        _ if !ctrl && !alt => { if let Some(entered) = entered { text(state, entered); } }
        _ => {}
    }
    true
}

pub(crate) fn input(tree: &mut UiTree, state: &EditorState, menu: UiNodeId) {
    let id = kit::search_box(tree, INPUT, &state.component_search.query, "Search components...", true, &state.ime_preedit);
    tree.set_style(id, UiStyle { width: None, flex_grow: 0.0, flex_shrink: 0.0, ..tree.get(id).unwrap().style });
    tree.add_child(menu, id);
}
