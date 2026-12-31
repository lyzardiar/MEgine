//! Project-specific bookmarks for folders and saved searches.
use crate::{menu_engine::{MenuEntry, item_ex, submenu}, state::{AssetFavorite, AssetTypeFilter, EditorState, FocusPanel, FocusedInput, OpenMenu}};
use me_app::App;
use me_project::{DirectoryFileId, cache_paths::is_reparse_or_symlink, directory_file_id, open_plain_file, pin_plain_directory};
use me_ui::icons::lucide as ic;
use serde::{Deserialize, Serialize};
use std::{fs, io::{self, Read}, path::{Component, Path, PathBuf}, sync::atomic::{AtomicU64, Ordering}};

pub(crate) const BUTTON: &str = "ProjectFavoritesBtn";
const ADD: &str = "ProjectFavoriteFolder";
pub(crate) const ADD_SELECTED: &str = "ProjectFavoriteSelectedFolder";
const SAVE_SEARCH: &str = "ProjectFavoriteSearch";
const REIMPORT_ALL: &str = "AssetReimportAllBtn";
const EDIT_LABELS: &str = "ProjEditLabels";
const OPEN: &str = "Fav_User_";
const REMOVE: &str = "ProjectFavoriteRemove_";
const FILE: &str = "ProjectFavorites.ron";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Folder {
    relative: PathBuf,
    identity: DirectoryFileId,
}

#[derive(Clone, Debug)]
struct FolderContext {
    project: PathBuf,
    path: PathBuf,
    folder: Option<Folder>,
    generation: u64,
}

impl Folder {
    fn identify(root: &Path, path: &Path) -> io::Result<Self> {
        let relative = path.strip_prefix(root).map_err(io::Error::other)?;
        Ok(Self { relative: relative.to_owned(), identity: checked_folder(root, relative)? })
    }

    fn resolve(&self, root: &Path) -> Option<PathBuf> {
        (checked_folder(root, &self.relative).ok()? == self.identity).then(|| root.join(&self.relative))
    }
}

fn checked_folder(root: &Path, relative: &Path) -> io::Result<DirectoryFileId> {
    let mut path = root.to_owned();
    let mut pins = vec![pin_plain_directory(root)?];
    for part in relative.components() {
        let Component::Normal(part) = part else { return Err(io::Error::other("Invalid bookmark path")); };
        path.push(part);
        pins.push(pin_plain_directory(&path)?);
    }
    directory_file_id(&path)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Search {
    query: String,
    favorite: Option<AssetFavorite>,
    filter: AssetTypeFilter,
}

impl Search {
    fn current(state: &EditorState) -> Self {
        Self { query: state.project_search.trim().to_owned(), favorite: state.project_favorite, filter: state.project_type_filter }
    }

    fn active(&self) -> bool { !self.query.is_empty() || self.favorite.is_some() || self.filter != AssetTypeFilter::All }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Bookmark {
    id: u64,
    folder: Folder,
    search: Option<Search>,
}

impl Bookmark {
    pub(super) fn command(&self) -> String { format!("{OPEN}{}", self.id) }

    pub(super) fn icon(&self) -> char { if self.search.is_some() { ic::SEARCH } else { ic::FOLDER } }

    pub(super) fn label(&self, root: &Path) -> String {
        let folder = self.folder.relative.file_name().or_else(|| root.file_name()).map_or_else(|| "Assets".into(), |name| name.to_string_lossy());
        let Some(search) = &self.search else { return folder.into_owned(); };
        if !search.query.is_empty() { return format!("{} · {folder}", search.query); }
        if search.filter != AssetTypeFilter::All { return format!("{} · {folder}", search.filter.label()); }
        format!("{} · {folder}", search.favorite.map_or("Search", favorite_label))
    }

    pub(super) fn selected(&self, state: &EditorState) -> bool {
        let global = self.search.as_ref().is_some_and(|saved| saved.favorite.is_some());
        (global || state.current_dir.strip_prefix(&state.assets_root).is_ok_and(|path| path == self.folder.relative))
            && state.selected_asset.is_none()
            && self.search.as_ref().map_or_else(|| !Search::current(state).active(), |saved| *saved == Search::current(state))
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Bookmarks {
    next_id: u64,
    pub(super) entries: Vec<Bookmark>,
    #[serde(skip)]
    load_failed: bool,
    #[serde(skip)]
    folder_context: Option<FolderContext>,
}

impl Bookmarks {
    pub(crate) fn load(root: &Path) -> Self {
        let read = || -> Result<Self, Box<dyn std::error::Error>> {
            let library = root.join("Library");
            let _root = pin_plain_directory(root)?;
            let _library = pin_plain_directory(&library)?;
            let mut text = String::new();
            open_plain_file(&library.join(FILE), false, false)?.read_to_string(&mut text)?;
            let saved: Self = ron::from_str(&text)?;
            let mut ids = std::collections::HashSet::new();
            if saved.entries.iter().any(|entry| entry.id >= saved.next_id || !ids.insert(entry.id)) {
                return Err(io::Error::other("Invalid bookmark identities").into());
            }
            Ok(saved)
        };
        match read() {
            Ok(saved) => saved,
            Err(error) if error.downcast_ref::<io::Error>().is_some_and(|error| error.kind() == io::ErrorKind::NotFound) => Self::default(),
            Err(_) => Self { load_failed: true, ..Default::default() },
        }
    }

    fn save(&self, root: &Path) -> Result<(), Box<dyn std::error::Error>> {
        if self.load_failed { return Err(io::Error::other("Project favorites could not be read").into()); }
        save_setting(root, FILE, self)
    }
}

pub(crate) fn save_setting(root: &Path, file: &str, value: &impl Serialize) -> Result<(), Box<dyn std::error::Error>> {
    if file != FILE && file != "RecentScenes.ron" { return Err(io::Error::other("Invalid settings file").into()); }
    let library = root.join("Library");
    let _root = pin_plain_directory(root)?;
    match fs::create_dir(&library) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error.into()),
    }
    let _library = pin_plain_directory(&library)?;
    let path = library.join(file);
    match fs::symlink_metadata(&path) {
        Ok(meta) if !meta.is_file() || is_reparse_or_symlink(&meta) => return Err(io::Error::other("Invalid project settings file").into()),
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    me_project::atomic_ron(&path, value, true)?;
    Ok(())
}

fn favorite_label(favorite: AssetFavorite) -> &'static str {
    match favorite {
        AssetFavorite::AllModels => "All Models", AssetFavorite::AllTextures => "All Textures",
        AssetFavorite::AllScenes => "All Scenes", AssetFavorite::AllMaterials => "All Materials",
        AssetFavorite::AllFonts => "All Fonts", AssetFavorite::AllScripts => "All Scripts", AssetFavorite::AllAudio => "All Audio",
    }
}

fn save_new(state: &mut EditorState, path: &Path, search: Option<Search>) -> Result<(), Box<dyn std::error::Error>> {
    let folder = Folder::identify(&state.assets_root, path)?;
    save_bookmark(state, folder, search).map(|_| ())
}

fn save_bookmark(state: &mut EditorState, folder: Folder, search: Option<Search>) -> Result<bool, Box<dyn std::error::Error>> {
    let mut saved = state.project_bookmarks.clone();
    if saved.entries.iter().any(|entry| entry.folder == folder && entry.search == search) { return Ok(false); }
    let id = saved.next_id;
    saved.next_id = id.checked_add(1).ok_or_else(|| io::Error::other("Too many project favorites"))?;
    saved.entries.push(Bookmark { id, folder, search });
    saved.save(&state.project_root)?;
    state.project_bookmarks = saved;
    Ok(true)
}

pub(crate) fn remap_folder(state: &mut EditorState, from: &Path, to: &Path) {
    let Ok(from) = from.strip_prefix(&state.assets_root) else { return; };
    let Ok(to) = to.strip_prefix(&state.assets_root) else { return; };
    let mut moved = false;
    for entry in &mut state.project_bookmarks.entries {
        if let Ok(tail) = entry.folder.relative.strip_prefix(from) {
            entry.folder.relative = to.join(tail);
            moved = true;
        }
    }
    if moved && let Err(error) = state.project_bookmarks.save(&state.project_root) {
        state.log("WARN", format!("Could not save moved Project favorites: {error}"));
    }
}

fn labels_entry(state: &EditorState) -> MenuEntry {
    let enabled = !state.is_playing && !state.is_paused && !state.asset_refresh.running() && state.project_sprite_slice == 0
        && state.selected_asset.as_ref().is_some_and(|path| path.is_file()) && !super::selection::has_foreign_target(state);
    item_ex(EDIT_LABELS, Some(ic::TAG), "Edit Asset Labels…", "l:ui", enabled, false)
}

pub(crate) fn entries(state: &EditorState) -> Vec<MenuEntry> {
    let mut items = vec![
        item_ex(ADD, Some(ic::FOLDER), "Favorite Current Folder", "", true, false),
        item_ex(SAVE_SEARCH, Some(ic::SEARCH), "Save Current Search", "", Search::current(state).active(), false),
        labels_entry(state),
        item_ex(REIMPORT_ALL, Some(ic::ROTATE_CW), "Reimport All", "", state.can_reimport_all(), false),
    ];
    if !state.project_bookmarks.entries.is_empty() {
        items.push(MenuEntry::Separator);
        let mut remove = Vec::new();
        for entry in &state.project_bookmarks.entries {
            let label = entry.label(&state.assets_root);
            items.push(item_ex(entry.command(), Some(entry.icon()), label.clone(), "", true, entry.selected(state)));
            remove.push(item_ex(format!("{REMOVE}{}", entry.id), Some(ic::TRASH_2), label, "", true, false));
        }
        items.push(submenu("ProjectFavoriteRemove", None, "Remove Favorite", remove));
    }
    items
}

pub(super) fn prepare_context(state: &mut EditorState) {
    // Distinguish queued pointer input from a prior popup without changing the command ID.
    static NEXT: AtomicU64 = AtomicU64::new(1);
    state.project_bookmarks.folder_context = state.selected_asset.as_ref()
        .filter(|path| !super::selection::has_foreign_target(state)
            && path.starts_with(&state.assets_root) && path.is_dir())
        .map(|path| FolderContext {
            project: state.project_root.clone(),
            path: path.clone(),
            folder: Folder::identify(&state.assets_root, path).ok(),
            generation: NEXT.fetch_add(1, Ordering::Relaxed),
        });
}

pub(crate) fn context_entry(state: &EditorState) -> Option<MenuEntry> {
    if state.open_menu != OpenMenu::ProjectContext { return None; }
    if super::selection::is_multi(state) { return Some(super::batch::menu(state)); }
    if state.selected_asset.as_ref().is_some_and(|path| path.is_file()) { return Some(labels_entry(state)); }
    let available = state.project_bookmarks.folder_context.as_ref()?.folder.is_some();
    let reason = if available { "" } else { "Folder identity unavailable" };
    Some(item_ex(ADD_SELECTED, Some(ic::STAR), "Favorite Folder", reason, available, false))
}

pub(crate) fn context_marker(state: &EditorState) -> Option<String> {
    if state.open_menu != OpenMenu::ProjectContext { return None; }
    let generation = state.project_bookmarks.folder_context.as_ref()?.generation;
    Some(format!("ProjectFavoriteContext::{generation}"))
}

pub(crate) fn pointer_context_current(tree: &me_ui::UiTree, state: &mut EditorState) -> bool {
    if context_marker(state).is_some_and(|marker| tree.iter().any(|(_, node)| node.name == marker)) {
        return true;
    }
    state.status_message = "Favorite folder selection changed. Open the Project menu again.".into();
    false
}

fn save_selected(state: &mut EditorState) -> Result<(), Box<dyn std::error::Error>> {
    let context = state.project_bookmarks.folder_context.as_ref().filter(|target|
        state.open_menu == OpenMenu::ProjectContext
        && state.project_root == target.project
        && state.selected_asset.as_ref() == Some(&target.path)
        && !super::selection::has_foreign_target(state)
    );
    let Some(folder) = context.and_then(|target| {
        let folder = target.folder.as_ref()?;
        (folder.resolve(&state.assets_root).as_ref() == Some(&target.path)).then(|| folder.clone())
    }) else {
        return Err(io::Error::other("Favorite folder unavailable or changed. Open the Project menu again.").into());
    };
    state.status_message = if save_bookmark(state, folder, None)? {
        "Folder added to Project favorites."
    } else {
        "Folder is already in Project favorites."
    }.into();
    Ok(())
}

pub(crate) fn open_menu(state: &mut EditorState, app: &mut App) {
    crate::keyboard::finish_text_focus(state, app);
    state.close_menus();
    state.focus_panel = FocusPanel::Project;
    state.open_menu = OpenMenu::ProjectFavorites;
}

pub(crate) fn is_activation(id: &str) -> bool { id.starts_with(OPEN) }

pub(crate) fn activate(id: &str, state: &mut EditorState, _app: &mut App) {
    let Some(id) = id.strip_prefix(OPEN).and_then(|id| id.parse::<u64>().ok()) else { return; };
    let Some(entry) = state.project_bookmarks.entries.iter().find(|entry| entry.id == id).cloned() else { return; };
    let Some(path) = entry.folder.resolve(&state.assets_root) else {
        state.log("WARN", format!("Favorite folder unavailable: {}", entry.folder.relative.display()));
        return;
    };
    state.open_folder(path);
    state.selected_asset = None;
    state.project_sprite_slice = 0;
    state.project_keyboard_cursor = None;
    state.focused_input = FocusedInput::None;
    state.focus_panel = FocusPanel::Project;
    state.project_search.clear();
    state.project_type_filter = AssetTypeFilter::All;
    if let Some(search) = entry.search {
        state.project_search = search.query;
        state.project_favorite = search.favorite;
        state.project_type_filter = search.filter;
    }
    state.reset_project_scroll();
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if super::batch::command(id, state, app) { return true; }
    if matches!(id, REIMPORT_ALL | EDIT_LABELS | "ProjApplyLabels") {
        crate::keyboard::finish_text_focus(state, app);
        state.close_menus();
        state.focus_panel = FocusPanel::Project;
        if id == REIMPORT_ALL { state.request_reimport_all(app); }
        if id == EDIT_LABELS && let Err(error) = crate::asset_db::labels::begin(state) {
            state.log("WARN", format!("Cannot edit asset labels: {error}"));
        }
        return true;
    }
    if is_activation(id) {
        crate::control_actions::route_dynamic_click(id, false, state, app, None);
        return true;
    }
    let result = match id {
        ADD => save_new(state, &state.current_dir.clone(), None),
        ADD_SELECTED => save_selected(state),
        SAVE_SEARCH => {
            let search = Search::current(state);
            if !search.active() { return true; }
            let folder = if search.favorite.is_some() { state.assets_root.clone() } else { state.current_dir.clone() };
            save_new(state, &folder, Some(search))
        }
        _ => {
            let Some(id) = id.strip_prefix(REMOVE).and_then(|id| id.parse::<u64>().ok()) else { return false; };
            let mut saved = state.project_bookmarks.clone();
            let previous = saved.entries.len();
            saved.entries.retain(|entry| entry.id != id);
            if saved.entries.len() == previous { return true; }
            let result = saved.save(&state.project_root);
            if result.is_ok() { state.project_bookmarks = saved; }
            result
        }
    };
    if let Err(error) = result {
        if id == ADD_SELECTED { state.status_message = error.to_string(); }
        state.log("WARN", format!("Could not update Project favorites: {error}"));
    }
    true
}

#[cfg(test)]
mod tests;
