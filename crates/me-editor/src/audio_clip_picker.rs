use super::{Clip, host, importer_ui as ui};
use crate::{
    controls_ctx::find_named_rect,
    keyboard::EditorKeyInput,
    kit,
    state::{EditorState, FocusPanel, FocusedInput, OpenMenu},
    theme_ext::pk,
};
use me_app::App;
use me_base::AssetGuid;
use me_ecs::Entity;
use me_ui::{UiNodeId, UiTree};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
};
use winit::keyboard::KeyCode;

#[cfg(test)]
#[path = "audio_clip_picker/tests.rs"]
mod tests;

const SEARCH: &str = "AudioClipSearchInput";
const PREV: &str = "AudioClipPagePrevBtn";
const NEXT: &str = "AudioClipPageNextBtn";
const ASSET: &str = "AudioClip_Asset_";
const ANCHOR: &str = "AudioClipPickBtn";
const BUILTINS: [(&str, &str); 3] = [
    ("AudioClip_None", "(None)"),
    ("AudioClip_BuiltIn_chime", "chime · 523.25 Hz · 0.25 s"),
    ("AudioClip_BuiltIn_beep", "beep · 440.0 Hz · 0.15 s"),
];

#[derive(Clone)]
pub(crate) struct Entry {
    pub(crate) path: Rc<PathBuf>,
    pub(crate) guid: AssetGuid,
    label: String,
    folded: String,
}

impl Entry {
    fn new(root: &Path, path: PathBuf, guid: AssetGuid) -> Self {
        let label = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let folded = label.to_lowercase();
        Self {
            path: Rc::new(path),
            guid,
            label,
            folded,
        }
    }
}

/// The host publishes an immutable list after indexing. The UI keeps a shared
/// reference to it while filtering and paging.
#[derive(Clone, Default)]
pub(crate) struct Catalog {
    entries: Vec<Entry>,
    by_guid: HashMap<AssetGuid, Vec<Rc<PathBuf>>>,
}

impl Catalog {
    pub(crate) fn new(root: &Path, mut paths: Vec<(PathBuf, AssetGuid)>) -> Self {
        paths.sort_unstable();
        paths.dedup();
        let mut entries = Vec::with_capacity(paths.len());
        let mut by_guid = HashMap::<_, Vec<_>>::with_capacity(paths.len());
        for (path, guid) in paths {
            let entry = Entry::new(root, path, guid);
            by_guid
                .entry(guid)
                .or_default()
                .push(Rc::clone(&entry.path));
            entries.push(entry);
        }
        Self { entries, by_guid }
    }

    pub(crate) fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub(crate) fn candidates(&self, guid: AssetGuid) -> impl Iterator<Item = &Path> {
        self.by_guid
            .get(&guid)
            .into_iter()
            .flatten()
            .map(|path| path.as_path())
    }

    pub(crate) fn publish(catalog: &mut Rc<Self>, root: &Path, path: &Path, guid: AssetGuid) {
        let position = catalog
            .entries
            .binary_search_by(|entry| entry.path.as_path().cmp(path));
        if position.is_ok_and(|index| catalog.entries[index].guid == guid) {
            return;
        }
        let catalog = Rc::make_mut(catalog);
        let entry = Entry::new(root, path.to_owned(), guid);
        catalog
            .by_guid
            .entry(guid)
            .or_default()
            .push(Rc::clone(&entry.path));
        match position {
            Ok(index) => {
                let old = std::mem::replace(&mut catalog.entries[index], entry);
                if let Some(paths) = catalog.by_guid.get_mut(&old.guid) {
                    paths.retain(|path| !Rc::ptr_eq(path, &old.path));
                    if paths.is_empty() {
                        catalog.by_guid.remove(&old.guid);
                    }
                }
            }
            Err(index) => catalog.entries.insert(index, entry),
        }
    }
}

#[derive(Default)]
pub(crate) struct Picker {
    targets: Vec<Entity>,
    project: PathBuf,
    mount: PathBuf,
    fallback: Rc<Catalog>,
    view: RefCell<Option<View>>,
    generation: std::cell::Cell<u64>,
}

struct View {
    catalog: Rc<Catalog>,
    query: String,
    // None represents the whole catalog without a separate index allocation.
    matches: Option<Vec<usize>>,
    requested_page: usize,
    page: usize,
    page_size: usize,
    generation: u64,
}

impl View {
    fn new(catalog: Rc<Catalog>, query: String) -> Self {
        let matches = (!query.is_empty()).then(|| {
            catalog
                .entries
                .iter()
                .enumerate()
                .filter_map(|(index, entry)| entry.folded.contains(&query).then_some(index))
                .collect()
        });
        Self {
            catalog,
            query,
            matches,
            requested_page: 0,
            page: 0,
            page_size: 0,
            generation: 0,
        }
    }

    fn len(&self) -> usize {
        self.matches
            .as_ref()
            .map_or(self.catalog.entries.len(), Vec::len)
    }

    fn pages(&self) -> usize {
        self.len().div_ceil(self.page_size).max(1)
    }

    fn entry(&self, index: usize) -> Option<&Entry> {
        let actual = match &self.matches {
            Some(matches) => *matches.get(index)?,
            None => index,
        };
        self.catalog.entries.get(actual)
    }

    fn range(&self) -> std::ops::Range<usize> {
        let start = self.page * self.page_size;
        start..(start + self.page_size).min(self.len())
    }
}

fn catalog(state: &EditorState, app: &App) -> Rc<Catalog> {
    host(app)
        .and_then(|host| host.clip_catalog(app, &state.project_root))
        .unwrap_or_else(|| Rc::clone(&state.audio.clip_picker.fallback))
}

pub(super) fn open(state: &mut EditorState, app: &mut App) {
    let targets = if state.inspected_entities().len() > 1 {
        if state.active_inspected_entity().is_none() || !super::actions::shared_sources(state, app) {
            return;
        }
        state.inspected_entities().to_vec()
    } else {
        let Some(target) = state.inspected_entity().filter(|&entity| super::actions::source(app, entity).is_some()) else {
            return;
        };
        vec![target]
    };
    if state.open_menu == OpenMenu::AudioClipPick {
        super::input::close_popup(state);
        return;
    }
    let host = host(app);
    let shared = host.is_some_and(|host| host.clip_catalog(app, &state.project_root).is_some());
    let fallback = if let Some(host) = host
        && !shared
    {
        Rc::new(Catalog::new(
            &state.project_root,
            host.audio_assets(app, &state.project_root),
        ))
    } else {
        Rc::default()
    };
    state.audio.clip_picker = Picker {
        targets,
        project: state.project_root.clone(),
        mount: state.assets_root.clone(),
        fallback,
        generation: std::cell::Cell::new(state.audio.clip_picker.generation.get()),
        ..Picker::default()
    };
    state.focus_panel = FocusPanel::Inspector;
    state.focused_input = FocusedInput::None;
    state.audio.focus_order.get_mut().clear();
    state.audio.search.clear();
    state.audio.page = 0;
    state.open_menu = OpenMenu::AudioClipPick;
    focus_search(state);
    if shared && super::production::index_ready(app, &state.project_root) == Some(false) {
        state.request_asset_refresh(app);
    }
}

pub(super) fn close(state: &mut EditorState) {
    state.audio.clip_picker.targets.clear();
    state.audio.clip_picker.view.get_mut().take();
    state.audio.clip_picker.fallback = Rc::default();
    state.audio.keyboard = Some(ANCHOR.into());
    state.audio.focus_order.get_mut().clear();
    state.ime_preedit.clear();
}

pub(super) fn target_current(state: &EditorState) -> bool {
    let picker = &state.audio.clip_picker;
    state.open_menu == OpenMenu::AudioClipPick
        && picker.project == state.project_root
        && picker.mount == state.assets_root
        && match picker.targets.as_slice() {
            [] => false,
            [target] => state.inspected_entities().len() <= 1 && Some(*target) == state.inspected_entity(),
            targets => state.active_inspected_entity().is_some() && targets == state.inspected_entities(),
        }
}

fn query(state: &EditorState) -> String {
    state.audio.search.trim().to_lowercase()
}

fn view_current(view: &View, state: &EditorState, app: &App) -> bool {
    Rc::ptr_eq(&view.catalog, &catalog(state, app))
        && view.query == query(state)
        && view.requested_page == state.audio.page
}

pub(super) fn focus_search(state: &mut EditorState) {
    if !target_current(state) {
        return;
    }
    state.audio.search_focused = true;
    state.audio.keyboard = Some(SEARCH.into());
}

pub(super) fn page(state: &mut EditorState, app: &App, next: bool) {
    if !target_current(state) {
        return;
    }
    let view = state.audio.clip_picker.view.borrow();
    let Some(view) = view.as_ref().filter(|view| view_current(view, state, app)) else {
        return;
    };
    let page = if next {
        (view.page + 1).min(view.pages() - 1)
    } else {
        view.page.saturating_sub(1)
    };
    if page != view.page {
        state.audio.page = page;
        state.audio.keyboard = Some(
            if next && page + 1 < view.pages() || !next && page == 0 {
                NEXT
            } else {
                PREV
            }
            .into(),
        );
        state.audio.search_focused = false;
        state.ime_preedit.clear();
    }
}

pub(super) fn selected(id: &str, state: &EditorState, app: &App) -> Option<Clip> {
    if !target_current(state) {
        return None;
    }
    let (generation, index) = id.strip_prefix(ASSET)?.split_once('_')?;
    let (generation, index) = (
        generation.parse::<u64>().ok()?,
        index.parse::<usize>().ok()?,
    );
    let view = state.audio.clip_picker.view.borrow();
    let view = view.as_ref()?;
    if view.generation != generation
        || !view.range().contains(&index)
        || !view_current(view, state, app)
    {
        return None;
    }
    let entry = view.entry(index)?;
    if view.catalog.by_guid.get(&entry.guid)?.len() != 1 {
        return None;
    }
    let resolved = host(app)?.resolve(app, &state.project_root, entry.guid)?;
    (resolved.as_path() == entry.path.as_path()).then(|| Clip::Asset {
        guid: entry.guid,
        path: entry.label.clone(),
    })
}

pub(crate) fn build(
    tree: &mut UiTree,
    root: UiNodeId,
    state: &EditorState,
    app: &App,
    [win_w, win_h]: [f32; 2],
) {
    if !target_current(state) {
        return;
    }
    let Some(anchor) = find_named_rect(tree, ANCHOR) else {
        return;
    };
    let w = win_w.min(328.0);
    let entries = catalog(state, app);
    let query = query(state);
    // Keep the navigation controls visible even in shorter editor windows.
    let page_size = (((win_h - 156.0) / 28.0) as usize).clamp(1, 16);
    let picker = &state.audio.clip_picker;
    let mut cached = picker.view.borrow_mut();
    let refreshed = cached
        .as_ref()
        .is_none_or(|view| !Rc::ptr_eq(&view.catalog, &entries) || view.query != query);
    if refreshed {
        *cached = Some(View::new(entries, query));
    }
    let view = cached.as_mut().unwrap();
    let new_page = view.requested_page != state.audio.page;
    let resized = view.page_size != page_size;
    if refreshed || new_page || resized {
        view.page_size = page_size;
        view.requested_page = state.audio.page;
        view.page = state.audio.page.min(view.pages() - 1);
        view.generation = picker.generation.get().wrapping_add(1);
        picker.generation.set(view.generation);
    }
    let pages = view.pages();
    let page = view.page;
    let height = (view.range().len() + 5) as f32 * 28.0 + 16.0;
    let popup = ui::column(tree, "AudioClipPopover", w, 8.0);
    let mut style = tree.get(popup).unwrap().style.clone();
    style.absolute_pos = Some([
        anchor.x.clamp(0.0, (win_w - w).max(0.0)),
        (anchor.y + anchor.height).min((win_h - height).max(0.0)),
    ]);
    style.fill_color = pk::SIDE;
    style.border_width = 1.0;
    style.border_color = pk::INPUT_BORDER;
    style.clip_children = true;
    style.popup = true;
    tree.set_style(popup, style);
    tree.add_child(root, popup);
    state.audio.focus_order.borrow_mut().clear();
    let search = kit::search_box(
        tree,
        SEARCH,
        &state.audio.search,
        "Search Audio Clips",
        state.audio.search_focused,
        &state.ime_preedit,
    );
    let mut search_style = tree.get(search).unwrap().style.clone();
    search_style.width = Some((w - 16.0).max(1.0));
    search_style.flex_grow = 0.0;
    search_style.flex_shrink = 0.0;
    tree.set_style(search, search_style);
    tree.add_child(popup, search);
    state.audio.focus_order.borrow_mut().push(SEARCH.into());
    for (id, label) in BUILTINS {
        ui::button(
            tree,
            state,
            popup,
            id,
            (id != "AudioClip_None").then_some(me_ui::icons::lucide::MUSIC),
            label,
            w - 16.0,
            pk::TEXT,
            true,
            false,
        );
    }
    let sep = kit::hline(tree, "AudioClipPopover::separator");
    tree.add_child(popup, sep);
    for index in view.range() {
        let entry = view.entry(index).unwrap();
        let id = format!("{ASSET}{}_{index}", view.generation);
        let enabled = view
            .catalog
            .by_guid
            .get(&entry.guid)
            .is_some_and(|paths| paths.len() == 1);
        let label = (!enabled).then(|| format!("{} (duplicate GUID)", entry.label));
        ui::button(
            tree,
            state,
            popup,
            &id,
            Some(me_ui::icons::lucide::MUSIC),
            label.as_deref().unwrap_or(&entry.label),
            w - 16.0,
            pk::IC_AUDIO,
            enabled,
            false,
        );
    }
    let row = kit::row(tree, "AudioClipPaging", 24.0, 4.0, [0.0; 2]);
    ui::button(
        tree,
        state,
        row,
        PREV,
        Some(me_ui::icons::lucide::ARROW_LEFT),
        "",
        24.0,
        pk::TEXT,
        page > 0,
        false,
    );
    ui::text(
        tree,
        row,
        "AudioClipPageCount",
        &format!("{} / {pages}", page + 1),
        pk::TEXT,
        true,
    );
    ui::button(
        tree,
        state,
        row,
        NEXT,
        Some(me_ui::icons::lucide::CHEVRON_RIGHT),
        "",
        24.0,
        pk::TEXT,
        page + 1 < pages,
        false,
    );
    tree.add_child(popup, row);
}

pub(super) fn key(
    state: &mut EditorState,
    app: &mut App,
    input: EditorKeyInput<'_>,
    [ctrl, shift, alt]: [bool; 3],
) -> bool {
    if state.open_menu != OpenMenu::AudioClipPick {
        return false;
    }
    if !target_current(state) {
        super::input::close_popup(state);
        return false;
    }
    if !input.pressed || alt {
        return true;
    }
    if ctrl {
        if !input.repeat && state.audio.search_focused && input.code == Some(KeyCode::KeyV) {
            let text = crate::inspector_panel::script_console::paste_text()
                .unwrap_or_else(|| state.clipboard_text.clone());
            super::input::text_input(state, &text);
        }
        return true;
    }
    match input.code {
        Some(KeyCode::Tab | KeyCode::ArrowDown | KeyCode::ArrowUp) => {
            let order = state.audio.focus_order.borrow();
            if order.is_empty() {
                return true;
            }
            let backwards = shift || input.code == Some(KeyCode::ArrowUp);
            let pos = order
                .iter()
                .position(|id| Some(id) == state.audio.keyboard.as_ref());
            let next = pos.map_or(if backwards { order.len() - 1 } else { 0 }, |i| {
                (i + if backwards { order.len() - 1 } else { 1 }) % order.len()
            });
            let id = order[next].clone();
            drop(order);
            state.audio.search_focused = id == SEARCH;
            state.audio.keyboard = Some(id);
            if !state.audio.search_focused {
                state.ime_preedit.clear();
            }
        }
        Some(KeyCode::PageUp | KeyCode::PageDown) => {
            page(state, app, input.code == Some(KeyCode::PageDown))
        }
        Some(KeyCode::Backspace) if state.audio.search_focused => {
            state.audio.search.pop();
            state.audio.page = 0;
        }
        Some(KeyCode::Enter | KeyCode::NumpadEnter) | Some(KeyCode::Space)
            if !state.audio.search_focused =>
        {
            if !input.repeat
                && let Some(id) = state.audio.keyboard.clone()
            {
                let is_rendered = state.audio.focus_order.borrow().contains(&id);
                if is_rendered {
                    crate::control_actions::handle_unity_command(&id, state, app, None);
                }
            }
        }
        _ if state.audio.search_focused => {
            if let Some(text) = input.text {
                super::input::text_input(state, text);
            }
        }
        _ => {}
    }
    true
}
