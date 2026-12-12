//! Scene and project Sprite references. Only the visible cells allocate GPU thumbnail slots.
use super::*;
use crate::controls_ctx::hover_name;
use crate::inspector_2d_actions as actions;
use crate::keyboard::EditorKeyInput;
use me_render::sprite_assets::SpriteReference;
use me_ui::text_edit::{TextEdit, TextMove};
use std::cell::{Cell, RefCell};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

pub(crate) const IMAGE_VIEW: u32 = 0x0fff_ff00;
// The timeline encodes asset indices at 0x9000_0000 and above for its floating thumbnails.
const BASE: u32 = 0x8000_0100;
pub(crate) fn slot(id: u32) -> bool { (BASE..BASE + 64).contains(&id) }

struct Choice {
    id: String,
    label: String,
    search: String,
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
    zoom: u8,
    edit: TextEdit,
    grid_focus: bool,
    scroll_x: Cell<f32>,
    pub(crate) preedit_cursor: Option<(usize, usize)>,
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
    let resolve = |guid: Option<me_base::AssetGuid>, hint: &str, slice| {
        let path = match guid.filter(|g| !g.is_zero()) {
            Some(guid) => {
                let index = state.sprite_picker_guid_indices.get(&guid).copied().flatten()?;
                state.rel_path(&state.asset_index.get(index)?.path)
            }
            None if !hint.is_empty() => state.rel_path(std::path::Path::new(hint)).trim_start_matches("./").to_owned(),
            None => return None,
        };
        Some((path, slice))
    };
    let current = match picker {
        "UiImgSpritePickBtn" => app.world.get::<UiImage>(owner).and_then(|i| resolve(i.sprite_guid, &i.sprite_path, i.sprite_slice_id)),
        _ => app.world.get::<SpriteRenderer>(owner).and_then(|i| resolve(i.sprite_guid, &i.sprite_path, i.sprite_slice_id)),
    };
    for entity in app.world.archetypes().iter().flat_map(|a| a.entities()).map(|entry| entry.id()) {
        if app.world.get::<me_scene::TransientSceneEntity>(entity).is_some() { continue; }
        crate::asset_db::scene_refs::visit_sprites(app, entity, |_, guid, path, slice| {
            if let Some(reference) = resolve(guid, path, slice) { used.insert(reference); }
        });
    }
    let mut browser = Browser { owner: Some(owner), zoom: 1, ..Default::default() };
    browser.choices.push(Choice { id: format!("CanvasPick_{picker}_none"), label: "None".into(), search: "none".into(), path: String::new(), index: usize::MAX, slice: 0, scene: true });
    for (index, slice, label) in actions::sprite_choices(state) {
        let path = state.rel_path(&state.asset_index[index].path);
        let key = if slice == 0 { index.to_string() } else { format!("{index}-{slice}") };
        let scene = used.contains(&(path.clone(), slice));
        browser.choices.push(Choice { id: format!("CanvasPick_{picker}_{key}"), search: format!("{label}\n{path}").to_lowercase(), label, path, index, slice, scene });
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
            && (query.is_empty() || c.search.contains(&query)))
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

pub(crate) fn search_owner(state: &EditorState) -> Option<Entity> {
    let b = &state.sprite_browser;
    if active(state) && !b.grid_focus { b.owner } else { None }
}

pub(crate) fn insert(state: &mut EditorState, s: &str) -> bool {
    if !active(state) { return false; }
    let b = &mut state.sprite_browser;
    b.grid_focus = false;
    if b.edit.insert(&mut b.query, s, Default::default()) { b.filter(); }
    true
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, input: EditorKeyInput<'_>, mods: ModifiersState) -> bool {
    if !active(state) { return false; }
    if !input.pressed { return true; }
    if !state.ime_preedit.is_empty() {
        if input.code == Some(KeyCode::Escape) { state.ime_preedit.clear(); }
        return true;
    }
    use KeyCode::*;
    let ctrl = mods.control_key() || mods.super_key();
    let b = &mut state.sprite_browser;
    match input.code {
        Some(Escape) => state.close_menus(),
        Some(Tab) => b.grid_focus = !b.grid_focus,
        Some(KeyA) if ctrl => { b.grid_focus = false; b.edit.select_all(&b.query); }
        Some(KeyV) if ctrl => { if let Some(s) = crate::inspector_panel::script_console::paste_text() { insert(state, &s); } }
        Some(Backspace | Delete) if !b.grid_focus => {
            if b.edit.delete(&mut b.query, input.code == Some(Backspace), Default::default()) { b.filter(); }
        }
        Some(code @ (ArrowLeft | ArrowRight | Home | End)) if !b.grid_focus => {
            let direction = match code { ArrowLeft => TextMove::Left, ArrowRight => TextMove::Right, Home => TextMove::Home, _ => TextMove::End };
            b.edit.move_caret(&b.query, direction, mods.shift_key());
        }
        Some(ArrowLeft) => b.step(-1),
        Some(ArrowRight) => b.step(1),
        Some(Home) => b.cursor.set(0),
        Some(End) => b.cursor.set(b.filtered.len().saturating_sub(1)),
        Some(code @ (ArrowUp | ArrowDown | PageUp | PageDown)) => {
            b.grid_focus = true;
            let step = if matches!(code, PageUp | PageDown) { b.capacity.get() } else { b.columns.get() } as isize;
            b.step(if matches!(code, ArrowUp | PageUp) { -step } else { step });
        }
        Some(Enter | NumpadEnter) => if let Some(&i) = b.filtered.get(b.cursor.get()) { choose(state, app, i); },
        _ if !ctrl && !mods.alt_key() => if let Some(s) = input.text { insert(state, s); },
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
        "SpriteBrowserSearch" => {
            b.grid_focus = false;
            if let Some(r) = crate::workspace::find_rect(tree, "SpriteBrowserSearch::input") {
                let dx = x - r.x + b.scroll_x.get();
                let len = b.query.chars().count();
                let mut low = 0;
                let mut high = len;
                while low < high {
                    let mid = (low + high) / 2;
                    if dx < (prefix_width(&b.query, mid) + prefix_width(&b.query, mid + 1)) * 0.5 { high = mid; }
                    else { low = mid + 1; }
                }
                b.edit.move_to(&b.query, low, false);
            }
        }
        "SpriteGrid" => b.grid_focus = true,
        "SpriteBrowserClear" => { b.query.clear(); b.edit = TextEdit::default(); b.grid_focus = false; b.filter(); }
        "SpriteBrowserZoom" => b.zoom = (b.zoom + 1).min(3),
        "SpriteBrowserZoomOut" => b.zoom = b.zoom.saturating_sub(1),
        "CanvasPickerPrevious" => b.step(-(b.capacity.get() as isize)),
        "CanvasPickerNext" => b.step(b.capacity.get() as isize),
        _ => {
            let index = if b.choices[0].id == id { Some(0) } else {
                b.visible.borrow().iter().copied().find(|&i| b.choices[i].id == id)
            };
            if let Some(index) = index { choose(state, app, index); }
        }
    }
    true
}

const SEARCH_SIZE: f32 = 12.5;

fn prefix_width(text: &str, index: usize) -> f32 {
    let end = text.char_indices().nth(index).map_or(text.len(), |(offset, _)| offset);
    kit::measure(&text[..end], SEARCH_SIZE, FontKind::Sans)
}

fn search_input(tree: &mut UiTree, state: &EditorState, width: f32) -> UiNodeId {
    let b = &state.sprite_browser;
    let mut edit = b.edit.clone();
    if !b.grid_focus { edit.set_preedit(&state.ime_preedit, b.preedit_cursor, Default::default()); }
    let display = edit.display(&b.query, Default::default(), true);
    let caret = prefix_width(&display.text, display.caret);
    let scroll = b.scroll_x.get().min(caret).max(caret - width + 4.0).max(0.0);
    b.scroll_x.set(scroll);
    let field = tree.spawn("SpriteBrowserSearch::input", WidgetKind::Panel, UiStyle {
        width: Some(0.0), flex_grow: 1.0, height: Some(22.0), clip_children: true, ..Default::default()
    });
    let span = |tree: &mut UiTree, name: &str, x: f32, y, width, height, color| {
        let mark = tree.spawn(format!("SpriteBrowserSearch::{name}"), WidgetKind::Panel, UiStyle {
            absolute_pos: Some([x - scroll, y]), width: Some(width), height: Some(height),
            fill_color: color, hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(field, mark);
    };
    if !b.grid_focus && !display.selection.is_empty() {
        let start = prefix_width(&display.text, display.selection.start);
        span(tree, "selection", start, 2.0, prefix_width(&display.text, display.selection.end) - start, 18.0, crate::theme_ext::hex(0x345779));
    }
    let text_width = kit::measure(&display.text, SEARCH_SIZE, FontKind::Sans).max(width) + 2.0;
    let text = tree.spawn("SpriteBrowserSearch::value", WidgetKind::TextInput {
        value: display.text.clone(), placeholder: "Search sprites".into(), focused: false, ime_preedit: String::new()
    }, UiStyle {
        absolute_pos: Some([-scroll, 0.0]), width: Some(text_width), height: Some(22.0),
        font: FontKind::Sans, font_size: SEARCH_SIZE, text_color: pk::HI, text_align: TextAlign::Left, ..Default::default()
    });
    tree.get_mut(text).unwrap().accessible_label = Some("Search sprites".into());
    tree.add_child(field, text);
    if !b.grid_focus {
        if !display.preedit.is_empty() {
            let start = prefix_width(&display.text, display.preedit.start);
            span(tree, "preedit", start, 19.0, prefix_width(&display.text, display.preedit.end) - start, 1.0, pk::IC_CANVAS);
        }
        span(tree, "caret", caret, 3.0, 1.0, 16.0, pk::HI);
    }
    field
}

pub(crate) fn attach(tree: &mut UiTree, root: UiNodeId, state: &EditorState, win: [f32; 2]) {
    let b = &state.sprite_browser;
    let w = (win[0] - 16.0).clamp(184.0, 450.0);
    let size = [42.0, 62.0, 84.0, 112.0][b.zoom as usize];
    let cols = ((w - 16.0) / (size + 20.0)).floor().max(1.0) as usize;
    let cell = ((w - 16.0) / cols as f32).floor();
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
    tree.set_style(search, UiStyle { corner_radius: 3.0, border_color: if b.grid_focus { pk::INPUT_BORDER } else { pk::IC_CANVAS }, border_width: 1.0, fill_color: pk::TITLE, ..tree.get(search).unwrap().style });
    let icon = kit::icon(tree, "SpriteBrowserSearch::icon", ic::SEARCH, 13.0, pk::MUTED);
    let input = search_input(tree, state, w - if b.query.is_empty() { 50.0 } else { 74.0 });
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
        if id == "SpriteBrowserScene" {
            tree.get_mut(button).unwrap().accessible_label = Some("Scene: direct sprite references on UI, renderers, masks, shapes and particles".into());
        }
        tree.add_child(tabs, button);
    }
    let sprite_count = b.filtered.len() - usize::from(b.filtered.first() == Some(&0));
    let count = kit::text_grow(tree, "SpriteBrowser::count", &format!("  {sprite_count}"), 11.0, pk::MUTED, FontKind::Sans);
    tree.add_child(tabs, count);
    for (name, icon, label) in [("SpriteBrowserZoomOut", ic::MINUS, "Smaller thumbnails"), ("SpriteBrowserZoom", ic::PLUS, "Larger thumbnails"), ("CanvasPickerPrevious", ic::ARROW_LEFT, "Previous page"), ("CanvasPickerNext", ic::ARROW_RIGHT, "Next page")] {
        let btn = kit::icon_btn(tree, state, name, icon, 22.0, 13.0, false, pk::TEXT);
        tree.get_mut(btn).unwrap().accessible_label = Some(label.into());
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
        let fill = if selected && b.grid_focus { crate::theme_ext::hex(0x416f9e) } else if selected { crate::theme_ext::hex(0x345779) } else if hovered { pk::PRESSED } else { pk::SIDE };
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
    if sprite_count == 0 {
        let message = if !b.query.is_empty() { "No matching sprites" } else if b.scene { "No referenced project sprites" } else { "No project sprites" };
        let top = if b.filtered.first() == Some(&0) && cols == 1 { row_h - 20.0 } else { 2.0 };
        let left = if b.filtered.first() == Some(&0) && cols > 1 { cell } else { 0.0 };
        let empty = tree.spawn("SpriteBrowser::empty", WidgetKind::Label { text: message.into(), font_size: 11.5 },
            UiStyle { absolute_pos: Some([left, top]), width: Some(w - 20.0 - left), height: Some(20.0), text_color: pk::MUTED, ..Default::default() });
        tree.add_child(grid, empty);
    }
    let label = detail.map_or("No matching sprites", |c| c.label.as_str());
    let scope = if b.scene { "Direct scene sprite references" } else { "Project sprites" };
    let line = format!("{scope}   {} / {}    {}", page + 1, b.filtered.len().div_ceil(cap).max(1), detail.map_or("", |c| c.path.as_str()));
    for (id, text, color) in [("name", label, pk::HI), ("path", line.as_str(), pk::TEXT)] {
        let node = tree.spawn(format!("SpriteBrowser::{id}"), WidgetKind::Label { text: text.into(), font_size: 11.5 },
            UiStyle { height: Some(17.0), ellipsis: true, text_color: color, ..Default::default() });
        tree.add_child(pop, node);
    }
}
