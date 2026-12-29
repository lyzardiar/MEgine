//! Project scene picker and recent editable scenes. Entries use stable project paths.
use super::{EditorState, is_scene_document};
use crate::{keyboard::EditorKeyInput, kit, scene_leave, state::ActiveModal, theme_ext::pk};
use me_app::App;
use me_project::{open_plain_file, pin_plain_directory};
use me_render::SceneRenderer;
use me_ui::{FontKind, UiNodeId, UiTree};
use std::{fs::File, io::{self, Read}, path::{Path, PathBuf}};
use winit::keyboard::{KeyCode, ModifiersState};

const FILE: &str = "RecentScenes.ron";
const MAX_RECENT: usize = 12;
const PAGE: usize = 4;

#[derive(Default)]
pub(crate) struct History {
    pub(crate) paths: Vec<PathBuf>,
    persistent: bool,
}

fn is_legacy_scene(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("mscene"))
}

fn checked_file(state: &EditorState, path: &Path) -> io::Result<File> {
    if !(is_scene_document(path) || is_legacy_scene(path)) || !path.starts_with(&state.assets_root)
        || path.file_name().is_none_or(|s| s.to_str().is_none_or(|s| s.starts_with('.') || s.contains(['/', '\\', ':'])))
    { return Err(io::Error::other("Invalid project scene")); }
    let _pins = crate::asset_db::creation::pin_folder(state, path.parent().ok_or_else(|| io::Error::other("Missing parent"))?)?;
    open_plain_file(path, false, false)
}

// Headless verification and export jobs never change interactive history.
pub(crate) fn enable_history(state: &mut EditorState) {
    let read = || -> io::Result<Vec<PathBuf>> {
        let library = state.project_root.join("Library");
        let _root = pin_plain_directory(&state.project_root)?;
        let _library = pin_plain_directory(&library)?;
        let mut input = open_plain_file(&library.join(FILE), false, false)?;
        if input.metadata()?.len() > 256 * 1024 { return Err(io::Error::other("Recent scene list is too large")); }
        let mut text = String::new();
        input.read_to_string(&mut text)?;
        ron::from_str(&text).map_err(io::Error::other)
    };
    let entries = match read() {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(error) => {
            state.log("WARN", format!("Recent scenes unavailable: {error}"));
            return;
        }
    };
    let mut history = History { persistent: true, ..Default::default() };
    for entry in entries.into_iter().take(MAX_RECENT) {
        let Ok(relative) = me_project::relative_path(&entry) else { continue; };
        let path = state.project_root.join(relative);
        if is_scene_document(&path) && checked_file(state, &path).is_ok() && !history.paths.contains(&path) { history.paths.push(path); }
    }
    state.scene_document.recent_scenes = history;
}

fn persist(state: &mut EditorState) {
    if !state.scene_document.recent_scenes.persistent { return; }
    let entries = state.scene_document.recent_scenes.paths.iter().map(|path| state.rel_path(path)).collect::<Vec<_>>();
    if let Err(error) = crate::project_panel::favorites::save_setting(&state.project_root, FILE, &entries) {
        state.log("WARN", format!("Could not save recent scenes: {error}"));
    }
}

pub(super) fn remember(state: &mut EditorState) {
    let Some(path) = state.active_scene_path.clone() else { return; };
    if state.external_projects.routed() || !is_scene_document(&path) || checked_file(state, &path).is_err() { return; }
    let history = &mut state.scene_document.recent_scenes.paths;
    if history.first() == Some(&path) { return; }
    history.retain(|entry| *entry != path);
    history.insert(0, path);
    history.truncate(MAX_RECENT);
    persist(state);
}

pub(crate) fn remap(state: &mut EditorState, from: &Path, to: &Path) {
    let mut changed = false;
    let mut seen = std::collections::HashSet::new();
    state.scene_document.recent_scenes.paths.retain_mut(|path| {
        if let Ok(tail) = path.strip_prefix(from) {
            *path = if tail.as_os_str().is_empty() { to.to_owned() } else { to.join(tail) };
            changed = true;
        }
        seen.insert(path.clone())
    });
    if changed { persist(state); }
}

fn allowed(state: &EditorState) -> bool {
    !state.external_projects.routed() && state.code.debugger.paused.is_none()
        && !crate::inspector_panel::prefab::apply::writing(state)
        && (state.assets_root == state.project_root || state.assets_root == state.project_root.join("assets"))
}

pub(crate) fn available(state: &EditorState) -> bool {
    state.active_modal == ActiveModal::None && allowed(state)
}

fn read_scene(state: &EditorState, path: &Path) -> Result<Vec<u8>, String> {
    checked_file(state, path).and_then(|mut file| {
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(bytes)
    }).map_err(|err| format!("Open {} failed: {err}", path.display()))
}

pub(crate) fn validate_before_stop(state: &mut EditorState, path: &Path, renderer_available: bool) -> Result<(), String> {
    if !allowed(state) { return Err("Project scene open is unavailable".into()); }
    let bytes = read_scene(state, path)?;
    if !is_legacy_scene(path) { return state.validate_document(path, &bytes); }
    crate::asset_import::prepare_mscene(&state.project_root, path, Some(&bytes))?;
    if !renderer_available { return Err("legacy scene requires a renderer".into()); }
    Ok(())
}

pub(crate) fn load(state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>, path: &Path) {
    if !allowed(state) { return; }
    // The target may have been deleted or exchanged for a link during a leave prompt.
    // Parse exactly the bytes from this handle, without reopening by name.
    let result = read_scene(state, path).and_then(|bytes| {
        if is_legacy_scene(path) {
            state.load_legacy_scene(path, Some(&bytes), app, renderer)
        } else {
            state.restore_document(app, path.to_owned(), bytes)?;
            state.sync_opened_scene_document(path, app, renderer);
            Ok(())
        }
    });
    if let Err(error) = result { state.log("ERR", error); }
}

#[derive(Default)]
pub(crate) struct Picker {
    recent: bool,
    entries: Vec<(PathBuf, String)>,
    filtered: Vec<usize>,
    query: String,
    selected: usize,
    replace: bool,
    error: Option<&'static str>,
}

impl Picker {
    fn collect(&mut self, state: &EditorState) {
        let mut paths = if self.recent {
            state.scene_document.recent_scenes.paths.clone()
        } else {
            let mut all: Vec<_> = state.asset_index.iter()
                .filter(|entry| !entry.is_dir && (is_scene_document(&entry.path) || is_legacy_scene(&entry.path)))
                .map(|entry| entry.path.clone()).collect();
            all.sort();
            all
        };
        paths.retain(|path| checked_file(state, path).is_ok());
        self.entries = paths.into_iter().map(|path| {
            let mut label = state.rel_path(&path);
            if is_legacy_scene(&path) { label.push_str(" [Imported]"); }
            (path, label)
        }).collect();
        self.filter();
    }

    fn filter(&mut self) {
        let query = self.query.trim().replace('\\', "/").to_lowercase();
        self.filtered = self.entries.iter().enumerate().filter(|(_, (_, label))| label.to_lowercase().contains(&query))
            .map(|(index, _)| index).collect();
        self.selected = 0;
        self.error = None;
    }

    fn step(&mut self, delta: isize) {
        self.selected = self.selected.saturating_add_signed(delta).min(self.filtered.len().saturating_sub(1));
    }

    fn page(&self) -> usize { self.selected / PAGE * PAGE }
}

pub(crate) fn show(state: &mut EditorState, app: &mut App, recent: bool) {
    if !available(state) { return; }
    crate::scene_leave::finish_scene_text(state, app);
    crate::scene_leave::close_transient_menus(state);
    state.input_actions.suspend_capture();
    state.release_game_input();
    state.flush_game_pointer(app);
    state.ime_preedit.clear();
    let mut picker = Picker { recent, ..Default::default() };
    picker.collect(state);
    state.scene_document.scene_open = Some(picker);
    state.active_modal = ActiveModal::SceneOpen;
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>) {
    let Some(mut picker) = state.scene_document.scene_open.take() else { return; };
    match id {
        "SceneOpenCancel" | "CloseModalBtn" | "ModalBackdrop" => {
            state.active_modal = ActiveModal::None;
            state.ime_preedit.clear();
            return;
        }
        "SceneOpenAll" | "SceneOpenRecent" | "SceneOpenRefresh" => {
            if id == "SceneOpenRefresh" { state.refresh_assets(); }
            else { picker.recent = id == "SceneOpenRecent"; }
            picker.collect(state);
        }
        "SceneOpenPrev" => picker.step(-(PAGE as isize)),
        "SceneOpenNext" => picker.step(PAGE as isize),
        _ if state.ime_preedit.is_empty() && allowed(state) => {
            let row = if id == "SceneOpenConfirm" { Some(picker.selected) } else {
                id.strip_prefix("SceneOpenRow").and_then(|s| s.parse::<usize>().ok())
                    .filter(|index| *index < PAGE).map(|index| picker.page() + index)
            };
            if let Some(&index) = row.and_then(|row| picker.filtered.get(row)) {
                let path = &picker.entries[index].0;
                if checked_file(state, path).is_ok() {
                    state.active_modal = ActiveModal::None;
                    scene_leave::request(scene_leave::Action::OpenProjectScene(path.clone()), state, app, renderer);
                    return;
                }
                picker.collect(state);
                picker.error = Some("Scene no longer available. Choose another scene.");
            }
        }
        _ => {}
    }
    state.scene_document.scene_open = Some(picker);
}

pub(crate) fn insert(state: &mut EditorState, text: &str) {
    let Some(picker) = &mut state.scene_document.scene_open else { return; };
    if text.is_empty() || text.chars().any(char::is_control) { return; }
    if std::mem::take(&mut picker.replace) { picker.query.clear(); }
    let remaining = 1024usize.saturating_sub(picker.query.chars().count());
    picker.query.extend(text.chars().take(remaining));
    picker.filter();
}

pub(crate) fn key(input: EditorKeyInput<'_>, mods: ModifiersState, state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>) {
    if !input.pressed { return; }
    if !state.ime_preedit.is_empty() {
        if input.code == Some(KeyCode::Escape) { state.ime_preedit.clear(); }
        return;
    }
    let Some(picker) = &mut state.scene_document.scene_open else { return; };
    let ctrl = mods.control_key() || mods.super_key();
    match input.code {
        Some(KeyCode::Escape) => command("SceneOpenCancel", state, app, renderer),
        Some(KeyCode::Enter | KeyCode::NumpadEnter) if !input.repeat && !ctrl => command("SceneOpenConfirm", state, app, renderer),
        Some(KeyCode::ArrowUp) => picker.step(-1),
        Some(KeyCode::ArrowDown) => picker.step(1),
        Some(KeyCode::PageUp) => picker.step(-(PAGE as isize)),
        Some(KeyCode::PageDown) => picker.step(PAGE as isize),
        Some(KeyCode::KeyA) if ctrl => picker.replace = true,
        Some(KeyCode::KeyV) if ctrl && !input.repeat => {
            if let Some(text) = crate::inspector_panel::script_console::paste_text() { insert(state, &text); }
        }
        Some(KeyCode::Backspace | KeyCode::Delete) => {
            if std::mem::take(&mut picker.replace) || ctrl { picker.query.clear(); }
            else if input.code == Some(KeyCode::Backspace) { picker.query.pop(); }
            picker.filter();
        }
        _ if !ctrl && !mods.alt_key() => if let Some(text) = input.text { insert(state, text); },
        _ => {}
    }
}

pub(crate) fn build(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32) {
    let Some(picker) = &state.scene_document.scene_open else { return; };
    let row = |tree: &mut UiTree, name: &str, h| {
        let row = kit::row(tree, name, h, 5.0, [12.0, 12.0]);
        tree.add_child(parent, row);
        row
    };
    let button = |tree: &mut UiTree, row, id: &str, label: &str, active| {
        let button = kit::text_btn(tree, state, id, None, label, false, 24.0, true, active, pk::HI);
        tree.add_child(row, button);
        button
    };
    let header = row(tree, "SceneOpenTabs", 32.0);
    button(tree, header, "SceneOpenAll", "All Scenes", !picker.recent);
    button(tree, header, "SceneOpenRecent", "Recent", picker.recent);
    button(tree, header, "SceneOpenRefresh", "Refresh", false);
    let search = row(tree, "SceneOpenFilter", 30.0);
    let field = kit::search_box(tree, "SceneOpenSearch", &picker.query, "Search scene name or path", true, &state.ime_preedit);
    if picker.replace { tree.get_mut(field).unwrap().style.fill_color = pk::SEL; }
    tree.add_child(search, field);
    let mut entries = picker.filtered.iter().skip(picker.page());
    for index in 0..PAGE {
        let line = row(tree, &format!("SceneOpenLine{index}"), 26.0);
        if let Some(&entry) = entries.next() {
            let active = picker.page() + index == picker.selected;
            let choice = button(tree, line, &format!("SceneOpenRow{index}"), &picker.entries[entry].1, active);
            tree.get_mut(choice).unwrap().style.width = Some(width - 24.0);
        } else if index == 0 {
            let label = kit::text_grow(tree, "SceneOpenNoResults", "No matching scenes", 12.0, pk::MUTED, FontKind::Sans);
            tree.add_child(line, label);
        }
    }
    let status = row(tree, "SceneOpenStatus", 21.0);
    let count = format!("{} / {}", (picker.selected + 1).min(picker.filtered.len()), picker.filtered.len());
    let text = kit::text_grow(tree, "SceneOpenCount", picker.error.map_or(count.as_str(), |message| message), 12.0, if picker.error.is_some() { pk::ERR } else { pk::TEXT }, FontKind::Sans);
    tree.add_child(status, text);
    let actions = row(tree, "SceneOpenButtons", 32.0);
    if picker.page() > 0 { button(tree, actions, "SceneOpenPrev", "Prev", false); }
    if picker.page() + PAGE < picker.filtered.len() { button(tree, actions, "SceneOpenNext", "Next", false); }
    if !picker.filtered.is_empty() { button(tree, actions, "SceneOpenConfirm", "Open", true); }
    button(tree, actions, "SceneOpenCancel", "Cancel", false);
}
