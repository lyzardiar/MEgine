use crate::{external_project_ui::Shortcut, keyboard::EditorKeyInput, kit, state::{ActiveModal, EditorState, FocusPanel, OpenMenu}, theme_ext::pk};
use me_app::App;
use me_ecs::{Entity, LocalTransform, Or, With, Without, tilemap::Tilemap};
use me_render::SceneRenderer;
use me_scene::{SceneName, TransientSceneEntity};
use me_ui::{FontKind, UiNodeId, UiTree};
use std::path::PathBuf;
use winit::keyboard::{KeyCode, ModifiersState};

const PAGE: usize = 7;
const LIMIT: usize = 70;

#[derive(Clone)]
enum Target { Command(&'static str), Object(Entity), Asset(PathBuf) }

impl Target {
    fn source(&self) -> &'static str {
        match self { Self::Command(_) => "Command", Self::Object(_) => "Scene", Self::Asset(_) => "Asset" }
    }
}

struct Entry {
    title: String,
    detail: String,
    searchable: String,
    target: Target,
}

impl Entry {
    fn new(title: String, detail: String, target: Target) -> Self {
        let searchable = format!("{} {title} {detail}", target.source()).to_lowercase();
        Self { title, detail, searchable, target }
    }
}

#[derive(Default)]
pub(crate) struct Search {
    entries: Vec<Entry>,
    filtered: Vec<usize>,
    query: String,
    selected: usize,
    total: usize,
    replace: bool,
    stale: bool,
}

impl Search {
    fn filter(&mut self) {
        let query = self.query.to_lowercase();
        let (source, words) = match query.trim().split_once(':') {
            Some(("cmd" | "command", words)) => (Some("Command"), words),
            Some(("scene", words)) => (Some("Scene"), words),
            Some(("asset", words)) => (Some("Asset"), words),
            _ => (None, query.as_str()),
        };
        let words: Vec<_> = words.split_whitespace().collect();
        self.filtered.clear();
        self.total = 0;
        for (i, entry) in self.entries.iter().enumerate() {
            if source.is_some_and(|value| value != entry.target.source()) || !words.iter().all(|word| entry.searchable.contains(word)) { continue; }
            self.total += 1;
            if self.filtered.len() < LIMIT { self.filtered.push(i); }
        }
        self.selected = 0;
        self.stale = false;
    }

    fn step(&mut self, delta: isize) {
        self.selected = self.selected.saturating_add_signed(delta).min(self.filtered.len().saturating_sub(1));
    }

    fn page(&self) -> usize { self.selected / PAGE * PAGE }
}

pub(crate) fn show(state: &mut EditorState, app: &mut App) {
    if state.active_modal != ActiveModal::None || state.external_projects.routed() || state.code.debugger.paused.is_some() { return; }
    crate::scene_leave::finish_scene_text(state, app);
    crate::scene_leave::close_transient_menus(state);
    if state.open_menu != OpenMenu::None { return; }
    state.input_actions.suspend_capture();
    state.release_game_input();
    state.flush_game_pointer(app);
    state.ime_preedit.clear();

    let prefs = &state.external_projects.preferences;
    let mut search = Search::default();
    search.entries.extend(Shortcut::commands().map(|(shortcut, command, label)| Entry::new(label.into(), prefs.shortcut_label(shortcut), Target::Command(command))));
    search.entries.extend([("Open Scene…", "OpenSceneBtn"), ("Open Recent…", "OpenRecentBtn"), ("Frame Selected", "InspFocusBtn")]
        .map(|(label, command)| Entry::new(label.into(), String::new(), Target::Command(command))));
    let mut objects = app.world.query_filtered::<(Entity, Option<&SceneName>), (Or<(With<LocalTransform>, With<Tilemap>)>, Without<TransientSceneEntity>)>();
    let mut objects: Vec<_> = objects.iter(&app.world).map(|(entity, name)| (name.map_or_else(|| format!("Entity #{}", entity.index()), |name| name.0.clone()), entity)).collect();
    objects.sort_unstable_by(|(a, e1), (b, e2)| a.cmp(b).then_with(|| e1.index().cmp(&e2.index())));
    search.entries.extend(objects.into_iter().map(|(title, entity)| Entry::new(title, format!("#{}", entity.index()), Target::Object(entity))));
    search.entries.extend(state.asset_index.iter().filter(|entry| !entry.is_dir && entry.path.starts_with(&state.assets_root))
        .map(|entry| Entry::new(entry.name.clone(), state.rel_path(&entry.path), Target::Asset(entry.path.clone()))));
    search.filter();
    state.quick_search = Some(search);
    state.active_modal = ActiveModal::QuickSearch;
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>) {
    let Some(search) = &mut state.quick_search else { return; };
    match id {
        "QuickSearchCancel" | "CloseModalBtn" | "ModalBackdrop" => {
            state.quick_search = None;
            state.active_modal = ActiveModal::None;
            state.ime_preedit.clear();
            return;
        }
        "QuickSearchPrev" => { search.step(-(PAGE as isize)); return; }
        "QuickSearchNext" => { search.step(PAGE as isize); return; }
        _ => {}
    }
    if !state.ime_preedit.is_empty() { return; }
    let row = if id == "QuickSearchConfirm" { Some(search.selected) } else {
        id.strip_prefix("QuickSearchRow").and_then(|suffix| suffix.parse::<usize>().ok()).filter(|&row| row < PAGE).map(|row| search.page() + row)
    };
    let Some(target) = row.and_then(|row| search.filtered.get(row)).map(|&index| search.entries[index].target.clone()) else { return; };
    let valid = match &target {
        Target::Command(_) => true,
        Target::Object(entity) => app.world.get::<TransientSceneEntity>(*entity).is_none()
            && (app.world.get::<LocalTransform>(*entity).is_some() || app.world.get::<Tilemap>(*entity).is_some()),
        Target::Asset(path) => state.asset_index.iter().any(|entry| !entry.is_dir && entry.path == *path) && path.is_file(),
    };
    if !valid { search.stale = true; return; }
    command("QuickSearchCancel", state, app, None);
    match target {
        Target::Command(id) => { crate::control_actions::handle_unity_command(id, state, app, renderer); }
        Target::Object(entity) => {
            state.open_dock_panel("hierarchy", "Hierarchy", &["scene_view"]);
            crate::state::audio::actions::select(state, app, Some(entity), FocusPanel::Hierarchy);
        }
        Target::Asset(path) => {
            state.open_dock_panel("inspector", "Inspector", &["lighting", "copilot"]);
            state.focus_panel = FocusPanel::Inspector;
            crate::control_actions::inspect_asset(state, path);
        }
    }
}

pub(crate) fn insert(state: &mut EditorState, text: &str) {
    let Some(search) = &mut state.quick_search else { return; };
    if text.is_empty() || text.chars().any(char::is_control) { return; }
    if std::mem::take(&mut search.replace) { search.query.clear(); }
    let remaining = 512usize.saturating_sub(search.query.chars().count());
    search.query.extend(text.chars().take(remaining));
    search.filter();
}

pub(crate) fn key(input: EditorKeyInput<'_>, mods: ModifiersState, state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>) {
    if !input.pressed { return; }
    if !state.ime_preedit.is_empty() {
        if input.code == Some(KeyCode::Escape) { state.ime_preedit.clear(); }
        return;
    }
    let Some(search) = &mut state.quick_search else { return; };
    let ctrl = mods.control_key() || mods.super_key();
    match input.code {
        Some(KeyCode::Escape) => command("QuickSearchCancel", state, app, renderer),
        Some(KeyCode::Enter | KeyCode::NumpadEnter) if !input.repeat && !ctrl && !mods.alt_key() => command("QuickSearchConfirm", state, app, renderer),
        Some(KeyCode::ArrowUp) => search.step(-1),
        Some(KeyCode::ArrowDown) => search.step(1),
        Some(KeyCode::PageUp) => search.step(-(PAGE as isize)),
        Some(KeyCode::PageDown) => search.step(PAGE as isize),
        Some(KeyCode::KeyA) if ctrl => search.replace = true,
        Some(KeyCode::KeyV) if ctrl && !input.repeat => {
            if let Some(text) = crate::inspector_panel::script_console::paste_text() { insert(state, &text); }
        }
        Some(KeyCode::Backspace | KeyCode::Delete) => {
            if std::mem::take(&mut search.replace) || ctrl { search.query.clear(); }
            else if input.code == Some(KeyCode::Backspace) { search.query.pop(); }
            search.filter();
        }
        _ if !ctrl && !mods.alt_key() => if let Some(text) = input.text { insert(state, text); },
        _ => {}
    }
}

pub(crate) fn build(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32) {
    let Some(search) = &state.quick_search else { return; };
    let row = |tree: &mut UiTree, name: &str, height| {
        let row = kit::row(tree, name, height, 6.0, [12.0, 12.0]);
        tree.add_child(parent, row);
        row
    };
    let field_row = row(tree, "QuickSearchFilter", 34.0);
    let field = kit::search_box(tree, "QuickSearchInput", &search.query, "Search assets, scene objects or commands", true, &state.ime_preedit);
    let style = &mut tree.get_mut(field).unwrap().style;
    style.width = Some(width - 24.0);
    if search.replace { style.fill_color = pk::SEL; }
    tree.add_child(field_row, field);
    let mut entries = search.filtered.iter().skip(search.page());
    for index in 0..PAGE {
        let result = row(tree, &format!("QuickSearchLine{index}"), 28.0);
        if let Some(&entry) = entries.next() {
            let Entry { title, detail, target, .. } = &search.entries[entry];
            let suffix = if detail.is_empty() || detail == title { String::new() } else { format!("  ·  {detail}") };
            let choice = kit::text_btn(tree, state, &format!("QuickSearchRow{index}"), None, &format!("{}  ·  {title}{suffix}", target.source()), false, 25.0, true, search.page() + index == search.selected, pk::HI);
            tree.get_mut(choice).unwrap().style.width = Some(width - 24.0);
            tree.add_child(result, choice);
        } else if index == 0 {
            let label = kit::text_grow(tree, "QuickSearchNoResults", "No matches", 12.0, pk::MUTED, FontKind::Sans);
            tree.add_child(result, label);
        }
    }
    let footer = row(tree, "QuickSearchFooter", 32.0);
    let status = if search.stale { "Result no longer available. Search again.".into() } else if search.total > LIMIT { format!("First {LIMIT} of {} matches. Refine the search.", search.total) }
        else { format!("{} matches", search.total) };
    let label = kit::text_grow(tree, "QuickSearchCount", &status, 12.0, pk::TEXT, FontKind::Sans);
    tree.add_child(footer, label);
    for (id, title, visible) in [("QuickSearchPrev", "Previous", search.page() > 0), ("QuickSearchNext", "Next", search.page() + PAGE < search.filtered.len())] {
        if !visible { continue; }
        let button = kit::text_btn(tree, state, id, None, title, false, 24.0, true, false, pk::HI);
        tree.add_child(footer, button);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_search_filters_sources_and_limits_results() {
        let mut search = Search::default();
        search.entries.push(Entry::new("Open Assets".into(), String::new(), Target::Command("Win_Project")));
        search.entries.extend((0..LIMIT + 1).map(|index| Entry::new(format!("Map {index}"), "Assets/Maps".into(), Target::Asset(index.to_string().into()))));
        search.query = "asset: map assets".into();
        search.filter();
        assert_eq!(search.total, LIMIT + 1);
        assert_eq!(search.filtered.len(), LIMIT);
        assert_eq!(search.filtered[0], 1);
        search.step(isize::MAX);
        assert_eq!(search.selected, LIMIT - 1);
        search.query = "cmd: open".into();
        search.filter();
        assert_eq!(search.filtered, [0]);
        assert_eq!(search.selected, 0);
    }
}
