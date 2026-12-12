//! Scene and project Sprite references. Only the visible cells allocate GPU thumbnail slots.
use super::*;
use crate::controls_ctx::hover_name;
use crate::inspector_2d_actions as actions;
use crate::keyboard::EditorKeyInput;
use me_render::sprite_assets::SpriteReference;
use std::cell::{Cell, RefCell};
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

pub(crate) const IMAGE_VIEW: u32 = 0x0fff_ff00;
// The timeline encodes asset indices at 0x9000_0000 and above for its floating thumbnails.
const BASE: u32 = 0x8000_0100;
pub(crate) fn slot(id: u32) -> bool { (BASE..BASE + 64).contains(&id) }

struct Choice {
    id: String,
    label: String,
    path: String,
    index: usize,
    slice: u32,
    scene: bool,
}

#[derive(Default)]
pub(crate) struct Browser {
    owner: Option<Entity>,
    choices: Vec<Choice>,
    filtered: Vec<usize>,
    visible: RefCell<Vec<usize>>,
    query: String,
    scene: bool,
    large: bool,
    cursor: Cell<usize>,
    capacity: Cell<usize>,
    columns: Cell<usize>,
}

pub(crate) fn active(state: &EditorState) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && state.sprite_browser.owner.is_some()
        && matches!(state.canvas_picker.as_deref(), Some("UiImgSpritePickBtn" | "SpriteAssetPickBtn"))
}

pub(crate) fn open(state: &mut EditorState, app: &App, owner: Entity, picker: &str) {
    let mut used = std::collections::HashSet::new();
    let mut current = None;
    let paths: std::collections::HashMap<_, _> = state.project_sprite_sources.iter().map(|(path, source)| (source.guid, path)).collect();
    for e in app.world.archetypes().iter().flat_map(|a| a.entities()).map(|entry| entry.id()) {
        let image = app.world.get::<UiImage>(e).map(|i| (i.sprite_guid, i.sprite_path.as_str(), i.sprite_slice_id));
        let sprite = app.world.get::<SpriteRenderer>(e).map(|i| (i.sprite_guid, i.sprite_path.as_str(), i.sprite_slice_id));
        for (kind, reference) in [("UiImgSpritePickBtn", image), ("SpriteAssetPickBtn", sprite)] {
            let Some((guid, hint, slice)) = reference else { continue };
            if hint.is_empty() && guid.is_none() { continue; }
            let path = guid.and_then(|guid| paths.get(&guid))
                .map_or_else(|| hint.to_owned(), |path| state.rel_path(path));
            if e == owner && kind == picker { current = Some((path.clone(), slice)); }
            used.insert((path, slice));
        }
    }
    let mut browser = Browser { owner: Some(owner), ..Default::default() };
    browser.choices.push(Choice { id: format!("CanvasPick_{picker}_none"), label: "None".into(), path: String::new(), index: usize::MAX, slice: 0, scene: true });
    for (index, slice, label) in actions::sprite_choices(state) {
        let path = state.rel_path(&state.asset_index[index].path);
        let key = if slice == 0 { index.to_string() } else { format!("{index}-{slice}") };
        let scene = used.contains(&(path.clone(), slice));
        browser.choices.push(Choice { id: format!("CanvasPick_{picker}_{key}"), label, path, index, slice, scene });
    }
    browser.filter();
    if let Some((path, slice)) = current && let Some(i) = browser.choices.iter().position(|c| c.path == path && c.slice == slice) {
        browser.cursor.set(i);
    }
    state.sprite_browser = browser;
}

impl Browser {
    fn filter(&mut self) {
        let query = self.query.to_lowercase();
        self.filtered = self.choices.iter().enumerate().filter(|(_, c)| (!self.scene || c.scene)
            && (query.is_empty() || c.label.to_lowercase().contains(&query) || c.path.to_lowercase().contains(&query)))
            .map(|(i, _)| i).collect();
        self.cursor.set(0);
    }
    fn step(&self, step: isize) {
        self.cursor.set(self.cursor.get().saturating_add_signed(step).min(self.filtered.len().saturating_sub(1)));
    }
}

pub(crate) fn reference(state: &EditorState, id: u32) -> Option<SpriteReference> {
    let b = &state.sprite_browser;
    let choice = b.choices.get(*b.visible.borrow().get((id - BASE) as usize)?)?;
    Some(SpriteReference { guid: None, path: choice.path.clone(), slice_id: choice.slice })
}

fn choose(state: &mut EditorState, app: &mut App, index: usize) {
    let b = &state.sprite_browser;
    let Some(c) = b.choices.get(index) else { return };
    let valid = state.inspected_entity() == b.owner && (index == 0 || state.asset_index.get(c.index).is_some_and(|entry| state.rel_path(&entry.path) == c.path));
    let id = c.id.clone();
    state.close_menus();
    if valid { actions::handle_command(&id, state, app); }
}

pub(crate) fn insert(state: &mut EditorState, s: &str) -> bool {
    if !active(state) { return false; }
    state.sprite_browser.query.extend(s.chars().filter(|c| !c.is_control()));
    state.sprite_browser.filter();
    true
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, input: EditorKeyInput<'_>, ctrl: bool) -> bool {
    if !active(state) { return false; }
    if !input.pressed { return true; }
    use KeyCode::*;
    let b = &mut state.sprite_browser;
    match input.code {
        Some(Escape) => state.close_menus(),
        Some(Backspace) => { b.query.pop(); b.filter(); }
        Some(KeyV) if ctrl => { if let Some(s) = crate::inspector_panel::script_console::paste_text() { insert(state, &s); } }
        Some(ArrowLeft) => b.step(-1),
        Some(ArrowRight) => b.step(1),
        Some(ArrowUp) => b.step(-(b.columns.get() as isize)),
        Some(ArrowDown) => b.step(b.columns.get() as isize),
        Some(PageUp) => b.step(-(b.capacity.get() as isize)),
        Some(PageDown) => b.step(b.capacity.get() as isize),
        Some(Enter | NumpadEnter) => if let Some(&i) = b.filtered.get(b.cursor.get()) { choose(state, app, i); },
        _ if !ctrl => if let Some(s) = input.text { insert(state, s); },
        _ => {}
    }
    true
}

pub(crate) fn wheel(state: &EditorState, lines: f32) -> bool {
    if !active(state) { return false; }
    let b = &state.sprite_browser;
    if lines != 0.0 { b.step(-lines.signum() as isize * b.capacity.get() as isize); }
    true
}

pub(crate) fn pointer(tree: &UiTree, [x,y]: [f32; 2], button: MouseButton, event: ElementState, state: &mut EditorState, app: &mut App) -> bool {
    if !active(state) { return false; }
    if !event.is_pressed() { return true; }
    let id = hover_name(tree, x, y);
    let b = &mut state.sprite_browser;
    if button != MouseButton::Left || crate::controls_ctx::region_at(tree, x, y, &["SpriteBrowser"]).is_none() {
        state.close_menus();
        return true;
    }
    match id.as_str() {
        "SpriteBrowserClose" => state.close_menus(),
        "SpriteBrowserAssets" | "SpriteBrowserScene" => { b.scene = id == "SpriteBrowserScene"; b.filter(); }
        "SpriteBrowserClear" => { b.query.clear(); b.filter(); }
        "SpriteBrowserZoom" => b.large = !b.large,
        "CanvasPickerPrevious" => b.step(-(b.capacity.get() as isize)),
        "CanvasPickerNext" => b.step(b.capacity.get() as isize),
        _ => if let Some(index) = b.choices.iter().position(|c| c.id == id) { choose(state, app, index); },
    }
    true
}

pub(crate) fn attach(tree: &mut UiTree, root: UiNodeId, state: &EditorState, win: [f32; 2]) {
    let b = &state.sprite_browser;
    let w = (win[0] - 16.0).clamp(184.0, 450.0);
    let cols = ((w - 16.0) / if b.large { 103.0 } else { 84.0 }).floor().max(1.0) as usize;
    let cell = ((w - 16.0) / cols as f32).floor();
    let size = if b.large { 84.0 } else { 62.0 };
    let row_h = size + 26.0;
    let rows = ((win[1] - 175.0) / row_h).floor().clamp(1.0, 3.0) as usize;
    let cap = rows * cols;
    let page = b.cursor.get() / cap;
    b.capacity.set(cap);
    b.columns.set(cols);
    let h = row_h * rows as f32 + 144.0;
    let anchor = crate::workspace::find_rect(tree, state.canvas_picker.as_deref().unwrap_or("")).unwrap_or_default();
    let left = crate::workspace::find_rect(tree, "InspectorBody").map_or(anchor.x, |body| body.x);
    let pos = [(left - w - 8.0).clamp(8.0, (win[0] - w - 8.0).max(8.0)), (anchor.y - 80.0).clamp(8.0, (win[1] - h - 8.0).max(8.0))];
    let pop = tree.spawn("SpriteBrowser", WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), popup: true,
        absolute_pos: Some(pos), fill_color: pk::POPOVER, border_color: pk::INPUT_BORDER, border_width: 1.0,
        corner_radius: 4.0, shadow_blur: 16.0, padding: 8.0, gap: 4.0, ..Default::default() });
    tree.add_child(root, pop);
    let title = kit::row(tree, "SpriteBrowser::header", 22.0, 4.0, [0.0; 2]);
    let text = kit::text_grow(tree, "SpriteBrowser::title", "Select Sprite", 12.5, pk::HI, FontKind::SansSemibold);
    let close = kit::icon_btn(tree, state, "SpriteBrowserClose", ic::X, 22.0, 13.0, false, pk::TEXT);
    tree.add_child(title, text);
    if page > 0 || b.filtered.first() != Some(&0) {
        let clear = kit::text_btn(tree, state, &b.choices[0].id, Some(ic::CIRCLE_X), "None", false, 22.0, true, false, pk::TEXT);
        tree.add_child(title, clear);
    }
    tree.add_child(title, close);
    tree.add_child(pop, title);
    let search = kit::row(tree, "SpriteBrowserSearch", 25.0, 4.0, [5.0, 1.0]);
    tree.set_style(search, UiStyle { corner_radius: 3.0, border_color: pk::IC_CANVAS, border_width: 1.0, fill_color: pk::TITLE, ..tree.get(search).unwrap().style });
    let icon = kit::icon(tree, "SpriteBrowserSearch::icon", ic::SEARCH, 13.0, pk::MUTED);
    let input = tree.spawn("SpriteBrowserSearch::input", WidgetKind::TextInput { value: b.query.clone(), placeholder: "Search sprites".into(),
        focused: true, ime_preedit: state.ime_preedit.clone() }, UiStyle { width: Some(0.0), flex_grow: 1.0, height: Some(22.0),
        text_color: pk::HI, text_align: TextAlign::Left, clip_children: true, ..Default::default() });
    tree.add_child(search, icon);
    tree.add_child(search, input);
    if !b.query.is_empty() {
        let clear = kit::icon_btn(tree, state, "SpriteBrowserClear", ic::X, 20.0, 12.0, false, pk::TEXT);
        tree.add_child(search, clear);
    }
    tree.add_child(pop, search);
    let tabs = kit::row(tree, "SpriteBrowser::tabs", 24.0, 2.0, [0.0; 2]);
    for (id, label, on) in [("SpriteBrowserAssets", "Assets", !b.scene), ("SpriteBrowserScene", "Scene", b.scene)] {
        let button = kit::text_btn(tree, state, id, None, label, false, 23.0, false, on, pk::TEXT);
        tree.add_child(tabs, button);
    }
    let count = kit::text_grow(tree, "SpriteBrowser::count", &format!("  {}", b.filtered.len()), 11.0, pk::MUTED, FontKind::Sans);
    tree.add_child(tabs, count);
    for (name, icon) in [("SpriteBrowserZoom", ic::LAYOUT_GRID), ("CanvasPickerPrevious", ic::ARROW_LEFT), ("CanvasPickerNext", ic::ARROW_RIGHT)] {
        let btn = kit::icon_btn(tree, state, name, icon, 22.0, 13.0, name == "SpriteBrowserZoom" && b.large, pk::TEXT);
        tree.add_child(tabs, btn);
    }
    tree.add_child(pop, tabs);
    let grid = tree.spawn("SpriteGrid", WidgetKind::Panel, UiStyle { height: Some(rows as f32 * row_h), fill_color: pk::SIDE, corner_radius: 1.0, ..Default::default() });
    tree.add_child(pop, grid);
    let mut visible = b.visible.borrow_mut();
    visible.clear();
    let mut detail = b.filtered.get(b.cursor.get()).map(|&i| &b.choices[i]);
    for (i, &idx) in b.filtered.iter().skip(page * cap).take(cap).enumerate() {
        let c = &b.choices[idx];
        let hovered = state.hovered == c.id;
        if hovered { detail = Some(c); }
        let selected = page * cap + i == b.cursor.get();
        let fill = if selected { crate::theme_ext::hex(0x345779) } else if hovered { pk::PRESSED } else { pk::SIDE };
        let tile = tree.spawn(&c.id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
            absolute_pos: Some([(i % cols) as f32 * cell, (i / cols) as f32 * row_h]), width: Some(cell - 1.0), height: Some(row_h - 1.0),
            align_items: Some(Align::Center), justify: Some(Align::Center), gap: 2.0, fill_color: fill, corner_radius: 3.0, ..Default::default()
        });
        tree.get_mut(tile).unwrap().accessible_label = Some(c.label.clone());
        let thumb = if idx == 0 {
            tree.spawn("None::icon", WidgetKind::Icon { glyph: ic::CIRCLE_X, size: 24.0 }, UiStyle {
                width: Some(size), height: Some(size), text_color: pk::MUTED, ..Default::default()
            })
        } else {
            let view_id = BASE + visible.len() as u32;
            visible.push(idx);
            tree.spawn(format!("{}::thumbnail", c.id), WidgetKind::ViewportSlot { view_id, title: c.label.clone() }, UiStyle {
                width: Some(size), height: Some(size), hit_test_transparent: true, ..Default::default()
            })
        };
        tree.add_child(tile, thumb);
        let file = c.label.split(" / ").next().unwrap_or(&c.label);
        let label = if c.slice == 0 { file.rsplit_once('.').map_or(file, |(stem, _)| stem) }
            else { c.label.rsplit_once(" / ").map_or(c.label.as_str(), |(_, slice)| slice) };
        let caption = tree.spawn(format!("{}::label", c.id), WidgetKind::Label { text: label.into(), font_size: 11.0 },
            UiStyle { width: Some(cell - 6.0), height: Some(17.0), ellipsis: true, text_align: TextAlign::Center, text_color: pk::HI, ..Default::default() });
        tree.add_child(tile, caption);
        tree.add_child(grid, tile);
    }
    let label = detail.map_or("No matching sprites", |c| c.label.as_str());
    let line = format!("{} / {}    {}", page + 1, b.filtered.len().div_ceil(cap).max(1), detail.map_or("", |c| c.path.as_str()));
    for (id, text, color) in [("name", label, pk::HI), ("path", line.as_str(), pk::TEXT)] {
        let node = tree.spawn(format!("SpriteBrowser::{id}"), WidgetKind::Label { text: text.into(), font_size: 11.5 },
            UiStyle { height: Some(17.0), ellipsis: true, text_color: color, ..Default::default() });
        tree.add_child(pop, node);
    }
}
