//! Filter and keyboard navigation for Inspector component and asset pickers.

use crate::{kit, menu_engine::{MenuEntry, item_ex}, state::{EditorState, OpenMenu}};
use me_app::App;
use me_ui::{UiNodeId, UiStyle, UiTree};
use winit::keyboard::KeyCode;

pub(crate) const INPUT: &str = "AddCompSearchInput";
pub(crate) const HEIGHT: f32 = 24.0;
const VISIBLE: usize = 10;

#[derive(Default)]
pub(crate) struct Search {
    pub(crate) model_anchor: Option<&'static str>,
    query: String,
    index: Option<usize>,
    first: usize,
    assets: std::sync::OnceLock<Vec<MenuEntry>>,
}

pub(crate) fn active(menu: OpenMenu) -> bool {
    matches!(menu, OpenMenu::AddComponent | OpenMenu::MeshPick | OpenMenu::MaterialPick | OpenMenu::AnimationPick(_) | OpenMenu::TexturePick(_))
}

pub(crate) fn reset(state: &mut EditorState) {
    state.component_search = Search::default();
    state.focus_panel = crate::state::FocusPanel::Inspector;
    state.canvas_controls.focus = Some(INPUT.into());
    state.ime_preedit.clear();
}

fn changed(state: &mut EditorState) {
    state.component_search.index = None;
    state.component_search.first = 0;
    state.component_search.assets.take();
    state.submenu_id = None;
    state.nested_submenu_id = None;
}

pub(crate) fn text(state: &mut EditorState, text: &str) -> bool {
    if !active(state.open_menu) { return false; }
    state.component_search.query.extend(text.chars().filter(|c| !c.is_control()));
    changed(state);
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
    let query = query.trim().to_lowercase();
    let words = query.split_whitespace().collect::<Vec<_>>();
    let mut results = Vec::new();
    collect(entries, "", &words, &mut results);
    // Prefer a component name match; keep the Sorting Group discoverable for its Rendering 2D category.
    results.sort_by_key(|entry| match entry {
        MenuEntry::Item { label, .. } if label.to_lowercase() == query => 0,
        MenuEntry::Item { id, .. } if query.trim() == "2d" && id == crate::inspector_sorting_group::actions::ADD => 0,
        MenuEntry::Item { label, .. } if words.iter().all(|word| label.to_lowercase().contains(word)) => 1,
        _ => 2,
    });
    let mut seen = std::collections::HashSet::new();
    results.retain(|row| matches!(row, MenuEntry::Item { id, .. } if seen.insert(id.clone())));
    results
}

fn enabled_id(entry: &MenuEntry) -> Option<&str> {
    if let MenuEntry::Item { id, enabled: true, .. } = entry { Some(id) } else { None }
}

fn current(results: &[MenuEntry], index: Option<usize>) -> usize {
    index.filter(|index| *index < results.len()).or_else(|| results.iter().position(|entry| enabled_id(entry).is_some())).unwrap_or(0)
}

fn filtering(search: &Search) -> bool { search.index.is_some() || !search.query.trim().is_empty() }

pub(crate) fn entries(state: &EditorState, app: &App) -> (Vec<MenuEntry>, Option<String>) {
    let search = &state.component_search;
    if state.open_menu == OpenMenu::AddComponent && !filtering(search) {
        return (crate::menus::build_component_menu_tree(state, app, state.inspected_entity().is_some()), None);
    }
    let results = results(state, app);
    if results.is_empty() {
        let message = match state.open_menu {
            OpenMenu::AddComponent => "No matching components",
            OpenMenu::MeshPick => "No matching meshes",
            OpenMenu::MaterialPick => "No matching materials",
            OpenMenu::AnimationPick(_) => "No matching animation assets",
            _ => "No matching textures",
        };
        return (vec![item_ex("AddComp_NoMatches", None, message, "", false, false)], None);
    }
    let focus = results.get(current(&results, search.index)).and_then(enabled_id).map(str::to_owned);
    let first = visible_start(&results, search);
    (results[first..(first + VISIBLE).min(results.len())].to_vec(), focus)
}

fn results<'a>(state: &'a EditorState, app: &App) -> std::borrow::Cow<'a, [MenuEntry]> {
    use std::borrow::Cow;
    let search = &state.component_search;
    let mesh = state.inspected_entity().and_then(|e| app.world.get::<me_render::MeshRenderer>(e));
    let skin = state.inspected_entity().and_then(|e| app.world.get::<me_render::SkinnedMesh3D>(e));
    let entries = match state.open_menu {
        OpenMenu::MeshPick if skin.is_none() => {
            let shared = mesh.filter(|m| state.inspected_entities().iter().all(|&e| app.world.get::<me_render::MeshRenderer>(e).is_some_and(|other| other.mesh_id == m.mesh_id)));
            crate::menus::mesh_entries(shared, state)
        }
        OpenMenu::MeshPick | OpenMenu::TexturePick(_) | OpenMenu::MaterialPick | OpenMenu::AnimationPick(_) => {
            if state.open_menu == OpenMenu::MeshPick && let Some(reason) = state.inspected_entity().and_then(|e| crate::skinning_3d::read_only(state, e)) {
                return Cow::Owned(vec![item_ex("SkinNone", None, reason, "", false, false)]);
            }
            return Cow::Borrowed(search.assets.get_or_init(|| {
                let asset = crate::asset_db::material_inspector::preview(state);
                let maps = crate::asset_db::material_inspector::maps(state).or_else(|| state.inspected_entity().and_then(|e| app.world.get(e)));
                crate::menus::asset_entries(state, asset.as_ref().or(mesh), maps, skin, &search.query)
            }));
        }
        _ => crate::menus::build_component_menu_tree(state, app, state.inspected_entity().is_some()),
    };
    Cow::Owned(matches(entries, &search.query))
}

fn visible_start(results: &[MenuEntry], search: &Search) -> usize {
    let at = current(results, search.index);
    let first = if results.get(at).and_then(enabled_id).is_some() { search.first.clamp((at + 1).saturating_sub(VISIBLE), at) } else { search.first };
    first.min(results.len().saturating_sub(VISIBLE))
}

pub(crate) fn wheel(state: &mut EditorState, app: &App, tree: &UiTree, [x, y]: [f32; 2], delta: f32) -> bool {
    if !active(state.open_menu) || crate::controls_ctx::region_at(tree, x, y, &["ActivePopoverMenu"]).is_none() { return false; }
    if state.open_menu == OpenMenu::AddComponent && !filtering(&state.component_search) || delta == 0.0 { return true; }
    let results = results(state, app);
    let search = &state.component_search;
    let first = visible_start(&results, search).saturating_add_signed(delta.abs().ceil().copysign(-delta) as isize).min(results.len().saturating_sub(VISIBLE));
    let at = current(&results, search.index);
    let index = (first..(first + VISIBLE).min(results.len())).filter(|i| enabled_id(&results[*i]).is_some()).min_by_key(|i| i.abs_diff(at)).or(Some(first));
    state.component_search.first = first;
    state.component_search.index = index;
    true
}

#[cfg(test)]
pub(crate) fn focused(state: &EditorState, app: &App) -> Option<String> {
    active(state.open_menu).then(|| entries(state, app).1).flatten()
}

pub(crate) fn key(code: Option<KeyCode>, entered: Option<&str>, ctrl: bool, alt: bool, state: &mut EditorState, app: &mut App, renderer: Option<&mut me_render::SceneRenderer>) -> bool {
    if !active(state.open_menu) { return false; }
    match code {
        Some(KeyCode::Escape) => state.close_menus(),
        Some(KeyCode::Backspace) => { state.component_search.query.pop(); changed(state); }
        Some(KeyCode::Delete | KeyCode::KeyA) if ctrl => { state.component_search.query.clear(); changed(state); }
        Some(KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::Home | KeyCode::End | KeyCode::PageUp | KeyCode::PageDown | KeyCode::Enter | KeyCode::NumpadEnter) => {
            let results = results(state, app);
            let enabled: Vec<_> = results.iter().enumerate().filter_map(|(index, entry)| enabled_id(entry).map(|id| (index, id))).collect();
            if enabled.is_empty() { return true; }
            let selected = current(&results, state.component_search.index);
            let position = enabled.iter().position(|(index, _)| *index == selected).unwrap_or(0);
            match code {
                Some(KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::Home | KeyCode::End | KeyCode::PageUp | KeyCode::PageDown) => {
                    let next = match code {
                        Some(KeyCode::Home) => 0,
                        Some(KeyCode::End) => enabled.len() - 1,
                        Some(KeyCode::PageUp) => position.saturating_sub(VISIBLE),
                        Some(KeyCode::PageDown) => (position + VISIBLE).min(enabled.len() - 1),
                        Some(KeyCode::ArrowUp) => (position + enabled.len() - 1) % enabled.len(),
                        _ if state.open_menu == OpenMenu::AddComponent && !filtering(&state.component_search) => 0,
                        _ => (position + 1) % enabled.len(),
                    };
                    let index = enabled[next].0;
                    let first = state.component_search.first.clamp((index + 1).saturating_sub(VISIBLE), index).min(results.len().saturating_sub(VISIBLE));
                    state.component_search.index = Some(index);
                    state.component_search.first = first;
                    state.submenu_id = None;
                    state.nested_submenu_id = None;
                }
                _ if (state.open_menu != OpenMenu::AddComponent || filtering(&state.component_search)) && enabled[position].0 == selected => {
                    let id = enabled[position].1.to_owned();
                    state.close_menus();
                    crate::control_actions::handle_unity_command(&id, state, app, renderer);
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
    let hint = match state.open_menu {
        OpenMenu::MeshPick => "Search meshes...",
        OpenMenu::MaterialPick => "Search materials...",
        OpenMenu::AnimationPick(crate::state::CompKind::Animator) => "Search controllers...",
        OpenMenu::AnimationPick(_) => "Search timelines...",
        OpenMenu::TexturePick(_) => "Search textures...",
        _ => "Search components...",
    };
    let id = kit::search_box(tree, INPUT, &state.component_search.query, hint, true, &state.ime_preedit);
    tree.set_style(id, UiStyle { width: None, flex_grow: 0.0, flex_shrink: 0.0, ..tree.get(id).unwrap().style });
    tree.add_child(menu, id);
}
