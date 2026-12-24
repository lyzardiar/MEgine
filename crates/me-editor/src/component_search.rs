//! Filter and keyboard navigation for Inspector component and asset pickers.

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
    pub(crate) model_anchor: Option<&'static str>,
    edit: TextEdit,
    scroll_x: std::cell::Cell<f32>,
    pub(crate) preedit_cursor: Option<(usize, usize)>,
    query: String,
    index: Option<usize>,
    first: usize,
    displayed: std::cell::RefCell<Option<Option<String>>>,
    assets: std::sync::OnceLock<Vec<MenuEntry>>,
}

pub(crate) fn active(menu: OpenMenu) -> bool {
    matches!(menu, OpenMenu::AddComponent | OpenMenu::MeshPick | OpenMenu::MaterialPick | OpenMenu::AnimationPick(_) | OpenMenu::TexturePick(_))
}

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
    state.component_search.assets.take();
    state.component_search.first = 0;
    state.component_search.index = (!state.component_search.query.is_empty()).then_some(0);
    state.submenu_id = None;
    state.menu_navigation.reset();
}

pub(crate) fn text(state: &mut EditorState, text: &str) -> bool {
    if !active(state.open_menu) { return false; }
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

pub(crate) fn activate(id: &str, state: &mut EditorState, app: &mut App, renderer: Option<&mut me_render::SceneRenderer>) {
    let results = results(state, app);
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
        if active(state.open_menu) { state.close_menus(); }
    }
}

pub(crate) fn key(code: Option<KeyCode>, entered: Option<&str>, ctrl: bool, alt: bool, shift: bool, state: &mut EditorState, app: &mut App, renderer: Option<&mut me_render::SceneRenderer>) -> bool {
    if !active(state.open_menu) { return false; }
    match code {
        Some(KeyCode::Escape) => state.close_menus(),
        Some(KeyCode::KeyA) if ctrl => state.component_search.edit.select_all(&state.component_search.query),
        Some(KeyCode::KeyV) if ctrl => { if let Some(value) = crate::inspector_panel::script_console::paste_text() { text(state, &value); } }
        Some(KeyCode::Backspace | KeyCode::Delete) => {
            let search = &mut state.component_search;
            if search.edit.delete(&mut search.query, code == Some(KeyCode::Backspace), Default::default()) { edited(state); }
        }
        Some(code @ (KeyCode::Home | KeyCode::End | KeyCode::ArrowLeft | KeyCode::ArrowRight)) => {
            let direction = match code { KeyCode::ArrowLeft => TextMove::Left, KeyCode::ArrowRight => TextMove::Right,
                KeyCode::Home => TextMove::Home, _ => TextMove::End };
            state.component_search.edit.move_caret(&state.component_search.query, direction, shift);
        }
        Some(KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::PageUp | KeyCode::PageDown | KeyCode::Enter | KeyCode::NumpadEnter) => {
            let results = results(state, app);
            let enabled: Vec<_> = results.iter().enumerate().filter_map(|(index, entry)| enabled_id(entry).map(|id| (index, id))).collect();
            if enabled.is_empty() { return true; }
            let selected = current(&results, state.component_search.index);
            let position = enabled.iter().position(|(index, _)| *index == selected).unwrap_or(0);
            match code {
                Some(KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::PageUp | KeyCode::PageDown) => {
                    let next = match code {
                        Some(KeyCode::PageUp) => position.saturating_sub(VISIBLE),
                        Some(KeyCode::PageDown) => (position + VISIBLE).min(enabled.len() - 1),
                        Some(KeyCode::ArrowUp) if state.component_search.index.is_some() => (position + enabled.len() - 1) % enabled.len(),
                        Some(KeyCode::ArrowDown) if state.component_search.index.is_some() => (position + 1) % enabled.len(),
                        _ => 0,
                    };
                    let index = enabled[next].0;
                    let first = state.component_search.first.clamp((index + 1).saturating_sub(VISIBLE), index).min(results.len().saturating_sub(VISIBLE));
                    state.component_search.displayed.get_mut().take();
                    state.component_search.index = Some(index);
                    state.component_search.first = first;
                    state.submenu_id = None;
                    state.menu_navigation.reset();
                }
                _ if state.open_menu != OpenMenu::AddComponent
                    || state.component_search.index.is_some() && filtering(&state.component_search) => {
                    // A row can become disabled between painting and pressing Enter.
                    // Only fall back to a fresh search when the user edited or navigated since paint.
                    let displayed = state.component_search.displayed.borrow_mut().take();
                    let target = match &displayed { Some(id) => id.as_deref(), None => Some(enabled[position].1) }
                        .filter(|id| enabled.iter().any(|(_, candidate)| candidate == id))
                        .map(str::to_owned);
                    drop(enabled);
                    drop(results);
                    if let Some(id) = target {
                        dispatch(&id, state, app, renderer);
                    } else {
                        state.component_search.displayed.replace(displayed);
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
    let hint = match state.open_menu {
        OpenMenu::MeshPick => "Search meshes...",
        OpenMenu::MaterialPick => "Search materials...",
        OpenMenu::AnimationPick(crate::state::CompKind::Animator) => "Search controllers...",
        OpenMenu::AnimationPick(_) => "Search timelines...",
        OpenMenu::TexturePick(_) => "Search textures...",
        _ => "Search components...",
    };
    let search = &state.component_search;
    let mut edit = search.edit.clone();
    edit.set_preedit(&state.ime_preedit, search.preedit_cursor, Default::default());
    let display = edit.display(&search.query, Default::default(), true);
    let id = tree.spawn(INPUT, WidgetKind::Panel, UiStyle {
        direction: me_ui::FlexDir::Row, height: Some(HEIGHT), flex_shrink: 0.0, pad: Some([6.0, 0.0, 6.0, 0.0]),
        corner_radius: 4.0, border_width: 1.0, border_color: crate::theme_ext::pk::PINK,
        fill_color: crate::theme_ext::pk::INPUT, ..Default::default()
    });
    let line = kit::editable_line(tree, INPUT, hint, &display, (width - 20.0).max(1.0), &search.scroll_x, true);
    tree.add_child(id, line);
    tree.add_child(menu, id);
}

#[cfg(test)]
#[path = "component_search/command_tests.rs"]
mod command_tests;
