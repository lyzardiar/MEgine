//! Scene and project Sprite / material texture references. Only visible cells use thumbnail slots.
use super::*;
mod identity;
mod textures;
pub(crate) use textures::open_texture;
use me_render::SceneRenderer;
use identity::Identity;
use std::path::PathBuf;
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
    identity: Option<Identity>,
}

#[derive(Default)]
pub(crate) struct Browser {
    owner: Option<Entity>,
    targets: Vec<Entity>,
    texture: Option<textures::Target>,
    project: PathBuf,
    mount: PathBuf,
    header: String,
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
    if let Some(texture) = &state.sprite_browser.texture {
        return state.open_menu == texture.menu() && state.sprite_browser.owner.is_some();
    }
    state.open_menu == OpenMenu::CanvasPicker && state.sprite_browser.owner.is_some()
        && matches!(state.canvas_picker.as_deref(), Some("UiImgSpritePickBtn" | "SpriteAssetPickBtn"))
}

fn browser(state: &EditorState, owner: Entity) -> Browser {
    use std::sync::atomic::{AtomicU64, Ordering};
    static OPENINGS: AtomicU64 = AtomicU64::new(0);
    Browser { owner: Some(owner), targets: state.inspected_entities().to_vec(), project: state.project_root.clone(), mount: state.assets_root.clone(),
        header: format!("SpriteBrowser::header::{}", OPENINGS.fetch_add(1, Ordering::Relaxed)), zoom: 1, ..Default::default() }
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
    let mut browser = browser(state, owner);
    browser.choices.push(Choice { id: format!("CanvasPick_{picker}_none"), label: "None".into(), search: "none".into(), path: String::new(), index: usize::MAX, slice: 0, scene: true, identity: None });
    actions::visit_sprite_choices(state, |index, region, label| {
        let slice = region.map_or(0, |s| s.id);
        let identity = Identity::new(state.asset_refresh.sprite_guid(index), region);
        let path = state.rel_path(&state.asset_index[index].path);
        let key = if slice == 0 { index.to_string() } else { format!("{index}-{slice}") };
        let scene = used.contains(&(path.clone(), slice));
        browser.choices.push(Choice { id: format!("CanvasPick_{picker}_{key}"), search: format!("{label}\n{path}").to_lowercase(), label, path, index, slice, scene, identity: Some(identity) });
    });
    browser.filter();
    if let Some((path, slice)) = current && let Some(i) = browser.choices.iter().position(|c| c.path == path && c.slice == slice) {
        browser.cursor.set(i);
    }
    state.sprite_browser = browser;
}

impl Browser {
    fn filter(&mut self) {
        self.visible.get_mut().clear();
        let query = self.query.to_lowercase();
        // Material slots share the path search used by the multi-object texture picker.
        let words = query.split_whitespace();
        self.filtered = self.choices.iter().enumerate().filter(|(_, c)| (!self.scene || c.scene)
            && if self.texture.is_some() { words.clone().all(|word| c.search.contains(word)) } else { c.search.contains(&query) })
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
    Some(SpriteReference { guid: choice.identity.as_ref()?.guid, path: choice.path.clone(), slice_id: choice.slice })
}

fn choose(state: &mut EditorState, app: &mut App, index: usize, renderer: Option<&mut SceneRenderer>) {
    let b = &state.sprite_browser;
    let Some(c) = b.choices.get(index) else { return };
    let Some(owner) = b.owner else { return };
    if let Some(target) = b.texture.clone() {
        return target.apply(state, app, owner, index, renderer);
    }
    let picker = match state.canvas_picker.as_deref() {
        Some("SpriteAssetPickBtn") => "SpriteAssetPickBtn",
        Some("UiImgSpritePickBtn") => "UiImgSpritePickBtn",
        _ => return,
    };
    if state.active_inspected_entity() != Some(owner) || state.inspected_entities() != b.targets || state.project_root != b.project || state.assets_root != b.mount
        || actions::object_locked(state, &app.world, owner) {
        state.close_menus();
        return;
    }
    let reference = match &c.identity {
        None => Some((None, String::new(), 0)),
        Some(identity) => identity.resolve(state, c).map(|guid| (Some(guid), c.path.clone(), c.slice)),
    };
    state.close_menus();
    if let Some(reference) = reference {
        actions::edit_asset_reference(state, app, owner, picker, reference);
    } else {
        state.log("WARN", "Sprite changed or is unavailable. Refresh Project and reopen Select Sprite.");
    }
}

pub(crate) fn command(state: &mut EditorState, app: &mut App, picker: &str, value: &str) {
    if !active(state) || state.canvas_picker.as_deref() != Some(picker) { return; }
    let id = format!("CanvasPick_{picker}_{value}");
    if let Some(index) = state.sprite_browser.choices.iter().position(|c| c.id == id) { choose(state, app, index, None); }
}

pub(crate) fn texture_command(state: &mut EditorState, app: &mut App, name: &str, renderer: Option<&mut SceneRenderer>) -> bool {
    let b = &state.sprite_browser;
    if !active(state) || b.texture.is_none() || !name.starts_with("PickAlbTex_") && !name.starts_with("PickNormTex_") { return false; }
    if let Some(i) = b.choices.iter().position(|c| c.id == name) && (i == 0 || b.filtered.contains(&i)) {
        choose(state, app, i, renderer);
    }
    true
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

pub(crate) fn key(state: &mut EditorState, app: &mut App, input: EditorKeyInput<'_>, mods: ModifiersState, renderer: Option<&mut SceneRenderer>) -> bool {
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
        Some(Enter | NumpadEnter) => if let Some(&i) = b.filtered.get(b.cursor.get()) { choose(state, app, i, renderer); },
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

pub(crate) fn pointer(tree: &UiTree, [x,y]: [f32; 2], button: MouseButton, event: ElementState, state: &mut EditorState, app: &mut App, renderer: Option<&mut SceneRenderer>) -> bool {
    if !active(state) {
        // A just-closed popup can still be in the last published tree. Its numeric commands
        // must not escape to the generic Inspector route and affect a different selection.
        return event.is_pressed() && crate::controls_ctx::region_at(tree, x, y, &["SpriteBrowser"]).is_some();
    }
    if !event.is_pressed() { return true; }
    let id = hover_name(tree, x, y);
    let b = &mut state.sprite_browser;
    if button != MouseButton::Left || crate::controls_ctx::region_at(tree, x, y, &["SpriteBrowser"]).is_none() {
        state.close_menus();
        return true;
    }
    // Widget command names stay stable for automation. Ignore a hit from
    // the previously published UI tree after a different browser was opened.
    if crate::workspace::find_rect(tree, &b.header).is_none() { return true; }
    match id.as_str() {
        "SpriteBrowserClose" => state.close_menus(),
        "SpriteBrowserAssets" | "SpriteBrowserScene" => { b.scene = id == "SpriteBrowserScene"; b.filter(); }
        "SpriteBrowserSearch" => {
            b.grid_focus = false;
            if let Some(r) = crate::workspace::find_rect(tree, "SpriteBrowserSearch::input") {
                let dx = x - r.x + b.scroll_x.get();
                b.edit.move_to(&b.query, kit::text_offset(&b.query, dx), false);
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
            if let Some(index) = index { choose(state, app, index, renderer); }
        }
    }
    true
}

fn search_input(tree: &mut UiTree, state: &EditorState, width: f32) -> UiNodeId {
    let b = &state.sprite_browser;
    let mut edit = b.edit.clone();
    if !b.grid_focus { edit.set_preedit(&state.ime_preedit, b.preedit_cursor, Default::default()); }
    let display = edit.display(&b.query, Default::default(), true);
    let prompt = if b.texture.is_some() { "Search textures" } else { "Search sprites" };
    kit::editable_line(tree, "SpriteBrowserSearch", prompt, &display, width, &b.scroll_x, !b.grid_focus)
}

pub(crate) fn attach(tree: &mut UiTree, root: UiNodeId, state: &EditorState, win: [f32; 2]) {
    let b = &state.sprite_browser;
    let w = (win[0] - 16.0).clamp(184.0, 450.0);
    let texture = b.texture.is_some();
    let compact = win[1] < 222.0;
    let fixed = if compact { 123.0 } else { 144.0 };
    let size = [42.0f32, 62.0, 84.0, 112.0][b.zoom as usize].min((win[1] - fixed - 42.0).max(22.0)).min(w - 24.0);
    let cols = ((w - 16.0) / (size + 20.0)).floor().max(1.0) as usize;
    let cell = ((w - 16.0) / cols as f32).floor();
    let row_h = size + 26.0;
    let rows = ((win[1] - 175.0) / row_h).floor().clamp(1.0, 3.0) as usize;
    let cap = rows * cols;
    let page = b.cursor.get() / cap;
    b.capacity.set(cap);
    b.columns.set(cols);
    let h = row_h * rows as f32 + fixed;
    let anchor_id = b.texture.as_ref().map(|t| t.anchor()).or(state.canvas_picker.as_deref()).unwrap_or("");
    let anchor = crate::workspace::find_rect(tree, anchor_id).unwrap_or_default();
    let left = crate::workspace::find_rect(tree, "InspectorBody").map_or(anchor.x, |body| body.x);
    let pos = [(left - w - 8.0).clamp(8.0, (win[0] - w - 8.0).max(8.0)), (anchor.y - 80.0).clamp(8.0, (win[1] - h - 8.0).max(8.0))];
    let pop = tree.spawn("SpriteBrowser", WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), popup: true,
        absolute_pos: Some(pos), fill_color: pk::POPOVER, border_color: pk::INPUT_BORDER, border_width: 1.0,
        corner_radius: 4.0, shadow_blur: 16.0, padding: 8.0, gap: 4.0, ..Default::default() });
    tree.add_child(root, pop);
    let title = kit::row(tree, &b.header, 22.0, 4.0, [0.0; 2]);
    let caption = match &b.texture {
        Some(t) if t.normal => "Select Normal Map",
        Some(_) => "Select Texture",
        None => "Select Sprite",
    };
    let text = kit::text_grow(tree, "SpriteBrowser::title", caption, 12.5, pk::HI, FontKind::SansSemibold);
    let close = kit::icon_btn(tree, state, "SpriteBrowserClose", ic::X, 22.0, 13.0, false, pk::TEXT);
    tree.add_child(title, text);
    if page > 0 || b.filtered.first() != Some(&0) {
        let clear = if w < 230.0 { kit::icon_btn(tree, state, &b.choices[0].id, ic::CIRCLE_X, 22.0, 13.0, false, pk::TEXT) }
            else { kit::text_btn(tree, state, &b.choices[0].id, Some(ic::CIRCLE_X), "None", false, 22.0, true, false, pk::TEXT) };
        tree.get_mut(clear).unwrap().accessible_label = Some("Clear reference".into());
        tree.add_child(title, clear);
    }
    tree.add_child(title, close);
    tree.add_child(pop, title);
    let search = kit::row(tree, "SpriteBrowserSearch", 25.0, 4.0, [5.0, 1.0]);
    tree.set_style(search, UiStyle { corner_radius: 3.0, border_color: if b.grid_focus { pk::INPUT_BORDER } else { pk::PINK }, border_width: 1.0, fill_color: pk::TITLE, ..tree.get(search).unwrap().style });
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
        let button = if w < 272.0 {
            kit::icon_btn(tree, state, id, if id == "SpriteBrowserScene" { ic::BOX } else { ic::FOLDER }, 22.0, 13.0, on, pk::TEXT)
        } else { kit::text_btn(tree, state, id, None, label, false, 23.0, false, on, pk::TEXT) };
        let description = if id != "SpriteBrowserScene" { "Assets" } else if texture {
            "Scene: textures referenced in this material slot on mesh renderers"
        } else { "Scene: direct sprite references on UI, renderers, masks, shapes and particles" };
        tree.get_mut(button).unwrap().accessible_label = Some(description.into());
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
        let fill = if selected { pk::SEL } else if hovered { pk::PRESSED } else { pk::SIDE };
        let tile = tree.spawn(&c.id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
            absolute_pos: Some([(i % cols) as f32 * cell, (i / cols) as f32 * row_h]), width: Some(cell - 1.0), height: Some(row_h - 1.0),
            border_color: pk::PINK, border_width: if selected && b.grid_focus { 1.0 } else { 0.0 },
            align_items: Some(Align::Center), justify: Some(Align::Center), gap: 2.0, fill_color: fill, corner_radius: 3.0, ..Default::default()
        });
        tree.get_mut(tile).unwrap().accessible_label = Some(if texture && idx != 0 { c.path.clone() } else { c.label.clone() });
        let thumb = if idx == 0 {
            tree.spawn("None::icon", WidgetKind::Icon { glyph: ic::CIRCLE_X, size: 24.0 }, UiStyle {
                width: Some(size), height: Some(size), text_color: pk::MUTED, ..Default::default()
            })
        } else {
            let (view_id, title) = if texture {
                (crate::project_panel::thumbnails::picker_id(visible.len()), b.project.join(&c.path).to_string_lossy().into_owned())
            } else { (BASE + visible.len() as u32, c.label.clone()) };
            visible.push(idx);
            tree.spawn(format!("{}::thumbnail", c.id), WidgetKind::ViewportSlot { view_id, title }, UiStyle {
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
    let no_match = if texture { "No matching textures" } else { "No matching sprites" };
    if sprite_count == 0 {
        let message = match (b.query.is_empty(), b.scene, texture) {
            (false, _, _) => no_match,
            (_, true, true) => "No referenced project textures",
            (_, true, false) => "No referenced project sprites",
            (_, _, true) => "No project textures",
            _ => "No project sprites",
        };
        let top = if b.filtered.first() == Some(&0) && cols == 1 { row_h - 20.0 } else { 2.0 };
        let left = if b.filtered.first() == Some(&0) && cols > 1 { cell } else { 0.0 };
        let empty = tree.spawn("SpriteBrowser::empty", WidgetKind::Label { text: message.into(), font_size: 11.5 },
            UiStyle { absolute_pos: Some([left, top]), width: Some(w - 20.0 - left), height: Some(20.0), text_color: pk::MUTED, ..Default::default() });
        tree.add_child(grid, empty);
    }
    let label = detail.map_or(no_match, |c| c.label.as_str());
    let scope = match (texture, b.scene) {
        (true, true) => "Scene textures",
        (true, false) => "Project textures",
        (false, true) => "Direct scene sprite references",
        (false, false) => "Project sprites",
    };
    let line = format!("{scope}   {} / {}    {}", page + 1, b.filtered.len().div_ceil(cap).max(1), detail.map_or("", |c| c.path.as_str()));
    for (id, text, color) in [("name", label, pk::HI), ("path", line.as_str(), pk::TEXT)] {
        if compact && id == "name" { continue; }
        let node = tree.spawn(format!("SpriteBrowser::{id}"), WidgetKind::Label { text: text.into(), font_size: 11.5 },
            UiStyle { height: Some(17.0), ellipsis: true, text_color: color, ..Default::default() });
        tree.add_child(pop, node);
    }
}
