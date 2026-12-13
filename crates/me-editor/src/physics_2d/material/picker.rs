//! Searchable Project object picker with stable asset identities.
use super::*;
use crate::keyboard::EditorKeyInput;
use crate::state::{FocusPanel, FocusedInput, OpenMenu};
use crate::{kit, theme_ext::pk};
use me_ui::{FontKind, UiStyle, WidgetKind};
use winit::keyboard::{KeyCode, ModifiersState};

const PANEL: &str = "P2MatPickerPopup";
const SEARCH: &str = "P2MatPickerSearch";
const CREATE: &str = "P2MatPickerCreateBtn";
const NONE: &str = "P2MatPick_None";
const PAGE: usize = 5;

struct Choice {
    guid: Option<AssetGuid>,
    label: String,
    detail: String,
    search: String,
}

pub(in crate::physics_2d) struct Picker {
    owner: Entity,
    tilemap: bool,
    query: String,
    replace: bool,
    choices: Vec<Choice>,
    matches: Vec<usize>,
    focus: usize, // zero is the fixed inline option; other indices address filtered rows.
}

impl Picker {
    fn filter(&mut self) {
        let query = self.query.trim().to_lowercase();
        self.matches = self.choices.iter().enumerate().filter(|(_, c)| c.search.contains(&query)).map(|(i, _)| i).collect();
        self.focus = if query.is_empty() { 0 } else { self.matches.iter().position(|&i| self.choices[i].guid.is_some()).map_or(0, |i| i + 1) };
    }

    fn choice(&self, n: usize) -> Option<&Choice> {
        self.matches.get(n.checked_sub(1)?).map(|&i| &self.choices[i])
    }
}

pub(super) fn open(state: &mut EditorState, owner: Entity, tilemap: bool, current: Option<AssetGuid>) {
    state.close_menus();
    super::super::cancel_draft(state);
    let mut choices = Vec::new();
    let snapshot = crate::physics_material_2d::index(state);
    if let Ok(index) = snapshot.as_ref() {
        let valid: std::collections::BTreeSet<_> = index.entries().map(|(_, path)| path).collect();
        for (guid, path) in index.entries() {
            let Ok((_, _, asset)) = index.resolve(Some(guid), path) else { continue };
            let name = if asset.name.is_empty() { Path::new(path).file_name().and_then(|s| s.to_str())
                .unwrap_or(path).trim_end_matches(".pmat2d.ron") } else { &asset.name };
            let d = asset.data();
            choices.push(Choice { guid: Some(guid), label: name.into(),
                detail: format!("{path} · μ {} {:?} · e {} {:?}", d.friction, d.friction_combine, d.restitution, d.restitution_combine),
                search: format!("{name} {path}").to_lowercase() });
        }
        for entry in state.asset_index.iter().filter(|entry| !entry.is_dir && is_material_path(&entry.path)) {
            let path = state.rel_path(&entry.path);
            if !valid.contains(path.as_str()) {
                choices.push(Choice { guid: None, label: entry.name.clone(), detail: format!("Invalid · {path}"), search: path.to_lowercase() });
            }
        }
    }
    drop(snapshot);
    choices.sort_by(|a, b| a.search.cmp(&b.search));
    let mut picker = Picker { owner, tilemap, choices, query: String::new(), matches: vec![], replace: false, focus: 0 };
    picker.filter();
    if let Some(guid) = current { picker.focus = picker.choices.iter().position(|c| c.guid == Some(guid)).map_or(0, |i| i + 1); }
    state.physics_ui.material_picker = Some(picker);
    state.canvas_picker = Some(anchor(tilemap).into());
    state.focus_panel = FocusPanel::Inspector;
    state.focused_input = FocusedInput::PhysicsMaterialSearch;
    state.open_menu = OpenMenu::CanvasPicker;
}

pub(crate) fn is_open(state: &EditorState) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && state.physics_ui.material_picker.as_ref()
        .is_some_and(|p| state.canvas_picker.as_deref() == Some(anchor(p.tilemap)))
}

pub(super) fn is_open_for(state: &EditorState, entity: Entity, tilemap: bool) -> bool {
    is_open(state) && state.physics_ui.material_picker.as_ref().is_some_and(|p| p.owner == entity && p.tilemap == tilemap)
}

pub(crate) fn text(state: &mut EditorState, value: &str) {
    if !is_open(state) { return; }
    let p = state.physics_ui.material_picker.as_mut().unwrap();
    if std::mem::take(&mut p.replace) { p.query.clear(); }
    p.query.extend(value.chars().filter(|ch| !ch.is_control()));
    p.filter();
}

fn select(state: &mut EditorState, app: &mut App, guid: Option<AssetGuid>) {
    let Some(p) = state.physics_ui.material_picker.as_ref() else { return; };
    let (owner, tilemap) = (p.owner, p.tilemap);
    state.close_menus();
    state.physics_ui.keyboard_target = Some(anchor(tilemap).into());
    if let Some(guid) = guid { assign(state, app, owner, tilemap, Some(guid), ""); }
    else { commit(state, app, owner, tilemap, None, String::new()); }
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, input: EditorKeyInput<'_>, mods: ModifiersState) -> bool {
    if !is_open(state) { return false; }
    let p = state.physics_ui.material_picker.as_ref().unwrap();
    if !editable(state, app, p.owner, p.tilemap) { state.close_menus(); return true; }
    if !input.pressed || !state.ime_preedit.is_empty() { return true; }
    let modified = mods.control_key() || mods.super_key();
    let p = state.physics_ui.material_picker.as_mut().unwrap();
    match input.code {
        Some(KeyCode::Escape) => state.close_menus(),
        Some(KeyCode::KeyA) if modified => p.replace = true,
        Some(KeyCode::Backspace | KeyCode::Delete) => {
            if std::mem::take(&mut p.replace) || modified { p.query.clear(); }
            else if input.code == Some(KeyCode::Backspace) { p.query.pop(); }
            p.filter();
        }
        Some(KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::Tab) => {
            let backwards = input.code == Some(KeyCode::ArrowUp) || input.code == Some(KeyCode::Tab) && mods.shift_key();
            let n = p.matches.len() + 1;
            for _ in 0..n {
                p.focus = if backwards { (p.focus + n - 1) % n } else { (p.focus + 1) % n };
                if p.focus == 0 || p.choice(p.focus).is_some_and(|c| c.guid.is_some()) { break; }
            }
        }
        Some(KeyCode::Enter | KeyCode::NumpadEnter) => {
            let guid = p.choice(p.focus).and_then(|c| c.guid);
            // An empty search result cannot accidentally clear an existing assignment.
            if guid.is_some() || p.focus == 0 && p.query.trim().is_empty() { select(state, app, guid); }
        }
        _ if !modified && !mods.alt_key() => { if let Some(value) = input.text { text(state, value); } }
        _ => {}
    }
    true
}

pub(super) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !is_open(state) { return false; }
    let p = state.physics_ui.material_picker.as_ref().unwrap();
    let (entity, tilemap) = (p.owner, p.tilemap);
    if !editable(state, app, entity, tilemap) { state.close_menus(); return true; }
    match id {
        PANEL | SEARCH => state.focused_input = FocusedInput::PhysicsMaterialSearch,
        CREATE => {
            state.close_menus();
            match crate::asset_db::creation::physics_material_2d::create(state, app) {
                Ok(path) => { drop_asset(state, app, anchor(tilemap), &path); }
                Err(e) => state.status_message = e,
            }
        }
        NONE => select(state, app, None),
        "P2MatPickPrev" | "P2MatPickNext" => {
            let p = state.physics_ui.material_picker.as_mut().unwrap();
            let page = p.focus.saturating_sub(1) / PAGE;
            let last = p.matches.len().saturating_sub(1) / PAGE;
            let next = if id == "P2MatPickPrev" { page.saturating_sub(1) } else { (page + 1).min(last) };
            p.focus = (next * PAGE + 1).min(p.matches.len());
        }
        _ if id == anchor(tilemap) => state.close_menus(),
        _ => {
            let Some(suffix) = id.strip_prefix("P2MatPick_") else { return false };
            if let Ok(guid) = suffix.parse() && p.matches.iter().any(|&i| p.choices[i].guid == Some(guid)) {
                select(state, app, Some(guid));
            }
        }
    }
    true
}

pub(crate) fn click(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !is_open(state) { return false; }
    if command(id, state, app) { return true; }
    state.close_menus();
    false
}

pub(crate) fn attach(tree: &mut UiTree, root: UiNodeId, state: &EditorState, window: [f32; 2]) {
    let Some(p) = state.physics_ui.material_picker.as_ref() else { return; };
    let Some(rect) = crate::workspace::find_rect(tree, anchor(p.tilemap)) else { return; };
    let width = window[0].min(280.0);
    let page = p.focus.saturating_sub(1) / PAGE;
    let rows = p.matches.len().saturating_sub(page * PAGE).min(PAGE);
    let paged = p.matches.len() > PAGE;
    let height = (69.0 + rows.max(1) as f32 * 40.0 + if paged { 27.0 } else { 0.0 }).min(window[1]);
    let panel = super::super::popup::popup_panel(tree, PANEL, rect, window, width, height);
    tree.get_mut(panel).unwrap().style.clip_children = true;
    tree.add_child(root, panel);
    let top = kit::row(tree, "P2MatPickerTop", 24.0, 4.0, [0.0; 2]);
    tree.add_child(panel, top);
    let input = tree.spawn(SEARCH, WidgetKind::TextInput { value: p.query.clone(), placeholder: "Search Physics Material 2D…".into(),
        ime_preedit: state.ime_preedit.clone(), focused: true }, UiStyle { width: Some(0.0), flex_grow: 1.0, height: Some(24.0),
        clip_children: true, text_color: pk::HI, fill_color: pk::INPUT, font_size: 12.0, padding: 3.0, ..Default::default() });
    tree.add_child(top, input);
    view::button(tree, state, top, CREATE, "+ New", false);
    let none = kit::text_btn(tree, state, NONE, None, "None (Inline Surface)", false, 24.0, true, p.focus == 0, pk::TEXT);
    tree.add_child(panel, none);
    for (offset, &i) in p.matches.iter().skip(page * PAGE).take(PAGE).enumerate() {
        let c = &p.choices[i];
        let id = c.guid.map_or_else(|| format!("{PANEL}::invalid{i}"), |g| format!("P2MatPick_{g}"));
        let selected = p.focus == page * PAGE + offset + 1;
        let color = if c.guid.is_none() { pk::ERR } else { pk::TEXT };
        let kind = if c.guid.is_some() { WidgetKind::Button { label: String::new(), hovered: false, pressed: false } } else { WidgetKind::Panel };
        let item = tree.spawn(&id, kind, UiStyle { height: Some(37.0), padding: 3.0, clip_children: true,
            fill_color: if selected { pk::INPUT } else { pk::POPOVER }, border_width: f32::from(selected as u8),
            border_color: pk::PINK, ..Default::default() });
        tree.get_mut(item).unwrap().accessible_label = Some(format!("{} · {}", c.label, c.detail));
        for (suffix, label, size) in [("name", &c.label, 12.0), ("detail", &c.detail, 10.5)] {
            let compact = super::super::joints::fit_label(label, width - 24.0);
            let text = kit::text(tree, format!("{id}::{suffix}"), &compact, size, color, FontKind::Sans, None);
            tree.add_child(item, text);
        }
        tree.add_child(panel, item);
    }
    if rows == 0 { crate::inspector_2d::label(tree, panel, "P2MatPickerPopup::empty", "No matching materials", pk::MUTED); }
    if paged {
        let row = kit::row(tree, "P2MatPickPages", 24.0, 4.0, [0.0; 2]);
        tree.add_child(panel, row);
        view::button(tree, state, row, "P2MatPickPrev", "Previous", true);
        view::button(tree, state, row, "P2MatPickNext", "Next", true);
    }
}
