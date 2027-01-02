//! Filter and keyboard navigation for Inspector component and asset pickers.

use crate::{kit, menu_engine::{MenuEntry, item_ex}, state::{EditorState, OpenMenu}};
use me_app::App;
use me_ui::{UiNodeId, UiStyle, UiTree, WidgetKind, text_edit::TextEdit};
use winit::keyboard::KeyCode;

pub(crate) const INPUT: &str = "AddCompSearchInput";
pub(crate) const HEIGHT: f32 = 24.0;
const VISIBLE: usize = 10;

#[derive(Default)]
pub(crate) struct Search {
    session: u64,
    asset_revision: u64,
    targets: Option<Box<[me_ecs::Entity]>>,
    pub(crate) model_anchor: Option<&'static str>,
    edit: TextEdit,
    scroll_x: std::cell::Cell<f32>,
    pub(crate) preedit_cursor: Option<(usize, usize)>,
    query: String,
    index: Option<usize>,
    navigating: bool,
    first: usize,
    last_visible: std::cell::Cell<(usize, usize, usize)>,
    displayed: std::cell::RefCell<Option<Option<String>>>,
    assets: std::sync::OnceLock<Vec<MenuEntry>>,
}

pub(crate) fn active(menu: OpenMenu) -> bool {
    matches!(menu, OpenMenu::AddComponent | OpenMenu::MeshPick | OpenMenu::MaterialPick | OpenMenu::AnimationPick(_) | OpenMenu::TexturePick(_))
}

pub(crate) fn popup_marker(state: &EditorState) -> Option<String> {
    if state.open_menu == OpenMenu::MeshPick {
        return Some(format!("ComponentTarget::MeshPick::{}::{}", state.component_search.session, state.asset_index_revision));
    }
    matches!(state.open_menu, OpenMenu::Component | OpenMenu::AddComponent)
        .then(|| format!("ComponentTarget::{:?}::{:?}", state.open_menu, crate::inspector_actions::multi_components::targets(state)))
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
    let targets = crate::inspector_actions::multi_components::targets(state);
    // The placeholder menu shown with no selection omits most commands.
    // Still recognize them here so queued events never fall back to a pinned Inspector.
    find(&crate::menus::build_component_menu_tree(state, app, true), id)
        .map(|enabled| enabled && !targets.is_empty())
}

pub(crate) fn reset(state: &mut EditorState) {
    static NEXT_SESSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let session = NEXT_SESSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    state.component_search = Search { session, asset_revision: state.asset_index_revision, targets: Some(state.inspected_entities().into()), ..Default::default() };
    state.ime_preedit.clear();
    state.focus_panel = crate::state::FocusPanel::Inspector;
    state.canvas_controls.focus = Some(INPUT.into());
}

pub(crate) fn add_component_current(state: &EditorState) -> bool {
    state.open_menu == OpenMenu::AddComponent && state.component_search.targets.as_deref() == Some(state.inspected_entities())
}

pub(crate) fn shared_mesh_current(state: &EditorState) -> bool {
    state.open_menu == OpenMenu::MeshPick && state.component_search.targets.is_some() && !stale_targets(state)
}

pub(crate) fn stale_targets(state: &EditorState) -> bool {
    let search = &state.component_search;
    matches!(state.open_menu, OpenMenu::AddComponent | OpenMenu::MeshPick) && search.targets.as_deref().is_some_and(|targets| {
        targets != state.inspected_entities() || state.open_menu == OpenMenu::MeshPick && (state.active_inspected_entity().is_none() || search.asset_revision != state.asset_index_revision)
    })
}

fn edited(state: &mut EditorState) {
    state.component_search.displayed.get_mut().take();
    state.component_search.assets.take();
    state.component_search.navigating = false;
    state.component_search.first = 0;
    state.component_search.last_visible.set((0, 0, 0));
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

pub(crate) fn filtering(search: &Search) -> bool { search.index.is_some() || !search.query.trim().is_empty() }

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
    if stale_targets(state) { return (vec![item_ex("AddComp_Unavailable", None, "Inspector target changed", "", false, false)], None); }
    if state.open_menu == OpenMenu::AddComponent && !filtering(search) {
        search.last_visible.set((0, 0, 0));
        let enabled = state.inspected_entity().is_some() || state.inspected_entities().len() > 1;
        let mut tree = crate::menus::build_component_menu_tree(state, app, enabled);
        prepend_recent_group(state, &mut tree);
        return (tree, None);
    }
    let results = results(state, app);
    if results.is_empty() {
        search.last_visible.set((0, 0, 0));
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
    let end = (first + VISIBLE).min(results.len());
    search.last_visible.set((first, end, results.len()));
    (results[first..end].to_vec(), focus)
}

fn results<'a>(state: &'a EditorState, app: &App) -> std::borrow::Cow<'a, [MenuEntry]> {
    use std::borrow::Cow;
    if stale_targets(state) { return Cow::Owned(Vec::new()); }
    let search = &state.component_search;
    let mesh = state.inspected_entity().and_then(|e| app.world.get::<me_render::MeshRenderer>(e));
    let skin = state.inspected_entity().and_then(|e| app.world.get::<me_render::SkinnedMesh3D>(e));
    let entries = match state.open_menu {
        OpenMenu::MeshPick if skin.is_none() => {
            use crate::skinning_3d::static_mesh;
            if let Some(reason) = state.inspected_entities().iter().find_map(|&e| static_mesh::validate(state, app, e).err()) {
                return Cow::Owned(vec![item_ex("MeshReadOnly", None, reason, "", false, false)]);
            }
            return Cow::Borrowed(search.assets.get_or_init(|| {
                let rows = static_mesh::picker_entries(state, app);
                if search.query.is_empty() { rows } else { matches(rows, &search.query) }
            }));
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
        _ => crate::menus::build_component_menu_tree(state, app, state.inspected_entity().is_some() || state.inspected_entities().len() > 1),
    };
    Cow::Owned(matches(entries, &search.query))
}

fn visible_start(results: &[MenuEntry], search: &Search) -> usize {
    let at = current(results, search.index);
    let first = if results.get(at).and_then(enabled_id).is_some() { search.first.clamp((at + 1).saturating_sub(VISIBLE), at) } else { search.first };
    first.min(results.len().saturating_sub(VISIBLE))
}

pub(crate) fn scroll_thumb(state: &EditorState) -> Option<(usize, usize, usize)> {
    let (first, end, total) = state.component_search.last_visible.get();
    (total > VISIBLE && end > first).then_some((first, end - first, total))
}

pub(crate) fn wheel_no_app(state: &mut EditorState, delta: f32) {
    if !active(state.open_menu) || !delta.is_finite() || delta == 0.0 { return; }
    if state.open_menu == OpenMenu::AddComponent && !filtering(&state.component_search) {
        let max_scroll = state.menu_navigation.main_scroll_max.get();
        if max_scroll > 0.0 {
            state.inspector_pro.main_menu_scroll =
                (state.inspector_pro.main_menu_scroll - delta * 36.0).clamp(0.0, max_scroll);
        }
        return;
    }
    let total = state.component_search.last_visible.get().2;
    if total <= VISIBLE { return; }
    let step = delta.abs().ceil().copysign(-delta) as isize;
    let max_first = total.saturating_sub(VISIBLE);
    let first = state.component_search.first.saturating_add_signed(step).min(max_first);
    state.component_search.first = first;
    state.component_search.navigating = true;
    state.component_search.index = Some(first);
    state.component_search.displayed.get_mut().take();
}

pub(crate) fn wheel(state: &mut EditorState, app: &App, tree: &UiTree, [x, y]: [f32; 2], delta: f32) -> bool {
    if !active(state.open_menu) || crate::controls_ctx::region_at(tree, x, y, &["ActivePopoverMenu"]).is_none() { return false; }
    if !delta.is_finite() || delta == 0.0 { return true; }
    if state.open_menu == OpenMenu::AddComponent && !filtering(&state.component_search) {
        let max_scroll = state.menu_navigation.main_scroll_max.get();
        if max_scroll > 0.0 {
            state.inspector_pro.main_menu_scroll =
                (state.inspector_pro.main_menu_scroll - delta * 36.0).clamp(0.0, max_scroll);
        }
        return true;
    }
    let results = results(state, app);
    let search = &state.component_search;
    let first = visible_start(&results, search).saturating_add_signed(delta.abs().ceil().copysign(-delta) as isize).min(results.len().saturating_sub(VISIBLE));
    let at = current(&results, search.index);
    let index = (first..(first + VISIBLE).min(results.len())).filter(|i| enabled_id(&results[*i]).is_some()).min_by_key(|i| i.abs_diff(at)).or(Some(first));
    if search.index != index { state.component_search.displayed.get_mut().take(); }
    state.component_search.navigating = true;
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
        if id.starts_with("AddComp_") || id.starts_with("Add2D_") || id.starts_with("P2Add") {
            state.inspector_pro.record_recent(&state.project_root, id);
        }
        crate::control_actions::handle_unity_command(id, state, app, renderer);
        if active(state.open_menu) { state.close_menus(); }
    }
}

fn prepend_recent_group(state: &EditorState, tree: &mut Vec<MenuEntry>) {
    if state.inspector_pro.recent_components.is_empty() {
        return;
    }
    let find_item = |target_id: &str| -> Option<MenuEntry> {
        fn walk(list: &[MenuEntry], id: &str) -> Option<MenuEntry> {
            for entry in list {
                match entry {
                    MenuEntry::Item { id: eid, .. } if eid == id => return Some(entry.clone()),
                    MenuEntry::Submenu { children, .. } => {
                        if let Some(found) = walk(children, id) { return Some(found); }
                    }
                    _ => {}
                }
            }
            None
        }
        walk(tree, target_id)
    };
    let items: Vec<MenuEntry> = state
        .inspector_pro
        .recent_components
        .iter()
        .filter_map(|id| find_item(id))
        .collect();
    if !items.is_empty() {
        tree.insert(0, MenuEntry::Separator);
        tree.insert(0, crate::menu_engine::submenu("add-recent", Some(me_ui::icons::lucide::HISTORY), "Recent", items));
    }
}

pub(crate) fn key(code: Option<KeyCode>, entered: Option<&str>, ctrl: bool, alt: bool, shift: bool, state: &mut EditorState, app: &mut App, renderer: Option<&mut me_render::SceneRenderer>) -> bool {
    if !active(state.open_menu) { return false; }
    if state.open_menu == OpenMenu::AddComponent
        && !filtering(&state.component_search)
        && state.submenu_id.is_some()
        && let Some(nav_code @ (KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Home | KeyCode::End | KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Escape)) = code
    {
        return crate::menu_engine::navigation::key(state, app, nav_code, true, false, renderer);
    }
    let list_edge = state.component_search.navigating && !ctrl && !alt && !shift && matches!(code, Some(KeyCode::Home | KeyCode::End));
    match code {
        Some(KeyCode::Escape) => state.close_menus(),
        Some(KeyCode::KeyA) if ctrl => {
            state.component_search.navigating = false;
            state.component_search.edit.select_all(&state.component_search.query);
        }
        Some(KeyCode::KeyV) if ctrl => { if let Some(value) = crate::inspector_panel::script_console::paste_text() { text(state, &value); } }
        Some(KeyCode::Backspace | KeyCode::Delete) => {
            let search = &mut state.component_search;
            if search.edit.delete(&mut search.query, code == Some(KeyCode::Backspace), Default::default()) { edited(state); }
        }
        Some(code) if !list_edge && kit::text_move_from_key(code).is_some() => {
            state.component_search.navigating = false;
            state.component_search.edit.move_caret(&state.component_search.query, kit::text_move_from_key(code).unwrap(), shift);
        }
        Some(KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::PageUp | KeyCode::PageDown | KeyCode::Home | KeyCode::End | KeyCode::Enter | KeyCode::NumpadEnter) => {
            if state.open_menu == OpenMenu::AddComponent && !filtering(&state.component_search) {
                let enabled_flag = state.inspected_entity().is_some() || state.inspected_entities().len() > 1;
                let mut tree = crate::menus::build_component_menu_tree(state, app, enabled_flag);
                prepend_recent_group(state, &mut tree);
                let rows: Vec<String> = tree.iter().filter_map(|entry| match entry {
                    MenuEntry::Item { id, enabled: true, .. } => Some(id.clone()),
                    MenuEntry::Submenu { id, enabled: true, children, .. } if !children.is_empty() => {
                        Some(format!("MenuSub_{id}"))
                    }
                    _ => None,
                }).collect();
                if rows.is_empty() { return true; }
                let current_pos = state.menu_navigation.focus.as_deref()
                    .and_then(|f| rows.iter().position(|r| r == f));
                match code {
                    Some(KeyCode::Enter | KeyCode::NumpadEnter) => {
                        if let Some(pos) = current_pos {
                            let target = rows[pos].clone();
                            if let Some(sub_id) = target.strip_prefix("MenuSub_") {
                                crate::menu_engine::navigation::open(state, 0, sub_id);
                            } else {
                                dispatch(&target, state, app, renderer);
                            }
                        }
                    }
                    _ => {
                        let last = rows.len() - 1;
                        let next_pos = match code {
                            Some(KeyCode::Home) => 0,
                            Some(KeyCode::End) => last,
                            Some(KeyCode::PageUp) => current_pos.unwrap_or(0).saturating_sub(VISIBLE),
                            Some(KeyCode::PageDown) => (current_pos.unwrap_or(0) + VISIBLE).min(last),
                            Some(KeyCode::ArrowUp) => current_pos.and_then(|i| i.checked_sub(1)).unwrap_or(last),
                            _ => current_pos.map_or(0, |i| (i + 1) % rows.len()),
                        };
                        state.menu_navigation.focus = Some(rows[next_pos].clone());
                    }
                }
                return true;
            }
            let results = results(state, app);
            let enabled: Vec<_> = results.iter().enumerate().filter_map(|(index, entry)| enabled_id(entry).map(|id| (index, id))).collect();
            if enabled.is_empty() { return true; }
            let selected = current(&results, state.component_search.index);
            let position = enabled.iter().position(|(index, _)| *index == selected).unwrap_or(0);
            match code {
                Some(KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::PageUp | KeyCode::PageDown | KeyCode::Home | KeyCode::End) => {
                    let next = match code {
                        Some(KeyCode::Home) => 0,
                        Some(KeyCode::End) => enabled.len() - 1,
                        Some(KeyCode::PageUp) => position.saturating_sub(VISIBLE),
                        Some(KeyCode::PageDown) => (position + VISIBLE).min(enabled.len() - 1),
                        Some(KeyCode::ArrowUp) if state.component_search.index.is_some() => (position + enabled.len() - 1) % enabled.len(),
                        Some(KeyCode::ArrowDown) if state.component_search.index.is_some() => (position + 1) % enabled.len(),
                        _ => 0,
                    };
                    let index = enabled[next].0;
                    let first = state.component_search.first.clamp((index + 1).saturating_sub(VISIBLE), index).min(results.len().saturating_sub(VISIBLE));
                    state.component_search.displayed.get_mut().take();
                    state.component_search.navigating = true;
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
    search.navigating = false;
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
    let (first, end, total) = search.last_visible.get();
    let badge = (filtering(search) && total > 0).then(|| {
        if total > VISIBLE {
            format!("{}-{end}/{total}", first + 1)
        } else if total == 1 {
            "1 match".into()
        } else {
            format!("{total} matches")
        }
    });
    let badge_w = badge.as_deref().map_or(0.0, |text| kit::measure(text, 10.0, me_ui::FontKind::Sans) + 10.0);
    let id = tree.spawn(INPUT, WidgetKind::Panel, UiStyle {
        direction: me_ui::FlexDir::Row, align_items: Some(me_ui::Align::Center), height: Some(HEIGHT), flex_shrink: 0.0, pad: Some([6.0, 0.0, 6.0, 0.0]),
        corner_radius: 4.0, border_width: 1.0, border_color: crate::theme_ext::pk::PINK,
        fill_color: crate::theme_ext::pk::INPUT, ..Default::default()
    });
    let line = kit::editable_line(tree, INPUT, hint, &display, (width - 20.0 - badge_w).max(1.0), &search.scroll_x, true);
    tree.add_child(id, line);
    if let Some(badge_text) = badge {
        let count_lbl = kit::text(
            tree,
            "AddCompSearchCount",
            &badge_text,
            10.0,
            crate::theme_ext::pk::MUTED,
            me_ui::FontKind::Sans,
            None,
        );
        tree.add_child(id, count_lbl);
    }
    tree.add_child(menu, id);
}

#[cfg(test)]
#[path = "component_search/command_tests.rs"]
mod command_tests;
