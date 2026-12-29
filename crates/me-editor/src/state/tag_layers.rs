//! Project Settings > Tags & Layers. Edits never rewrite a scene or remap a mask bit.
mod storage;
mod picker;
pub(crate) use picker::{append_layers, append_tags, assign, layer_label};

use super::{ActiveModal, EditorState, SettingsCategory, UNITY_LAYERS, UNITY_TAGS};
use crate::{keyboard::EditorKeyInput, kit, theme_ext::pk};
use me_ui::{FontKind, UiNodeId, UiTree};
use std::path::{Path, PathBuf};
use storage::{FIRST, LAST, Names, PATH};
use winit::keyboard::{KeyCode, ModifiersState};

pub(crate) struct Settings {
    root: PathBuf,
    names: Names,
    revision: Option<Vec<u8>>,
    invalid: Option<String>,
    feedback: Option<Result<(), String>>,
    tag_index: usize,
    layer_slot: u8,
    tag_text: String,
    layer_text: String,
    focus: Option<u8>,
    replace: bool,
}

impl Settings {
    pub(crate) fn load(root: &Path) -> Self {
        let (names, revision, invalid) = match Names::load(root) {
            Ok((names, revision)) => (names, revision, None),
            Err(e) => (Names::default(), None, Some(e)),
        };
        let layer_text = names.layer(FIRST).unwrap_or_default().to_owned();
        Self { root: root.into(), names, revision, invalid, feedback: None, tag_index: 0, layer_slot: FIRST,
            tag_text: String::new(), layer_text, focus: None, replace: false }
    }

    pub(crate) fn layer(&self, state: &EditorState, slot: u8) -> Option<&str> {
        if self.root != state.project_root { return None; }
        self.names.layer(slot)
    }

    fn select_layer(&mut self, slot: u8) {
        self.layer_slot = slot;
        self.layer_text = self.names.layer(slot).unwrap_or_default().to_owned();
    }

    fn save(&mut self, command: &str) -> Result<(), String> {
        let mut next = self.names.clone();
        match command {
            "TagManagerAdd" => next.tags.push(self.tag_text.clone()),
            "TagManagerUnlist" if self.tag_index < next.tags.len() => { next.tags.remove(self.tag_index); }
            "TagManagerSaveLayer" | "TagManagerClearLayer" => {
                next.layers.retain(|&(slot, _)| slot != self.layer_slot);
                if command == "TagManagerSaveLayer" { next.layers.push((self.layer_slot, self.layer_text.clone())); }
                next.layers.sort_by_key(|&(slot, _)| slot);
            }
            _ => return Err("Select a project entry first".into()),
        }
        if self.names == next { return Err("No changes to save".into()); }
        self.revision = Some(next.save(&self.root, self.revision.as_deref())?);
        self.names = next;
        if command == "TagManagerAdd" {
            self.tag_index = self.names.tags.len() - 1;
            self.tag_text.clear();
        } else if command == "TagManagerUnlist" {
            self.tag_index = self.tag_index.min(self.names.tags.len().saturating_sub(1));
        } else {
            self.select_layer(self.layer_slot);
        }
        self.focus = None;
        Ok(())
    }
}

pub(crate) fn active(state: &EditorState) -> bool {
    state.active_modal == ActiveModal::ProjectSettings && state.settings_category == SettingsCategory::TagsLayers
}

fn writable(state: &EditorState) -> bool {
    !state.is_playing && !state.is_paused && state.code.debugger.paused.is_none()
        && state.project_root == state.tag_layers.root && state.tag_layers.invalid.is_none()
}

pub(crate) fn open(state: &mut EditorState) {
    state.close_menus();
    state.active_modal = ActiveModal::ProjectSettings;
    state.settings_category = SettingsCategory::TagsLayers;
    state.ime_preedit.clear();
    state.tag_layers = Settings::load(&state.project_root);
}

pub(crate) fn command(state: &mut EditorState, name: &str) -> bool {
    if !name.starts_with("TagManager") { return false; }
    if !active(state) { return true; }
    if name == "TagManagerReload" { open(state); return true; }
    if !writable(state) || !state.ime_preedit.is_empty() { return true; }
    let ui = &mut state.tag_layers;
    ui.feedback = None;
    let count = ui.names.tags.len().max(1);
    match name {
        "TagManagerTag" | "TagManagerLayer" => {
            ui.focus = Some(if name == "TagManagerTag" { 0 } else { ui.layer_slot });
            ui.replace = true;
            return true;
        }
        "TagManagerPrev" => ui.tag_index = (ui.tag_index + count - 1) % count,
        "TagManagerNext" => ui.tag_index = (ui.tag_index + 1) % count,
        "TagManagerPrevLayer" => ui.select_layer(if ui.layer_slot == FIRST { LAST } else { ui.layer_slot - 1 }),
        "TagManagerNextLayer" => ui.select_layer(if ui.layer_slot == LAST { FIRST } else { ui.layer_slot + 1 }),
        "TagManagerAdd" | "TagManagerUnlist" | "TagManagerSaveLayer" | "TagManagerClearLayer" => {
            ui.feedback = Some(ui.save(name));
            return true;
        }
        _ => return true,
    }
    ui.focus = None;
    true
}

pub(crate) fn ime_owner(state: &EditorState) -> Option<u8> {
    if active(state) && writable(state) { state.tag_layers.focus } else { None }
}

fn draft(state: &mut EditorState) -> Option<&mut String> {
    let slot = ime_owner(state)?;
    let ui = &mut state.tag_layers;
    ui.feedback = None;
    let text = if slot == 0 { &mut ui.tag_text } else { &mut ui.layer_text };
    if std::mem::take(&mut ui.replace) { text.clear(); }
    Some(text)
}

pub(crate) fn insert(state: &mut EditorState, value: &str) -> bool {
    if !active(state) { return false; }
    if !value.is_empty() && let Some(text) = draft(state) {
        // Keep the first overflow character so validation never silently truncates to a valid name.
        let remaining = 33usize.saturating_sub(text.chars().count());
        text.extend(value.chars().take(remaining));
    }
    true
}

pub(crate) fn key(state: &mut EditorState, input: EditorKeyInput<'_>, mods: ModifiersState) -> bool {
    if !active(state) { return false; }
    if !input.pressed || !state.ime_preedit.is_empty() { return true; }
    let focused = ime_owner(state);
    match input.code {
        Some(KeyCode::Escape) if !input.repeat => {
            if let Some(slot) = focused {
                let ui = &mut state.tag_layers;
                if slot == 0 { ui.tag_text.clear(); } else { ui.select_layer(slot); }
                ui.focus = None;
                ui.feedback = None;
            } else { state.active_modal = ActiveModal::None; }
        }
        Some(KeyCode::KeyA) if mods.control_key() => state.tag_layers.replace = true,
        Some(KeyCode::Tab) => { command(state, if focused == Some(0) { "TagManagerLayer" } else { "TagManagerTag" }); }
        Some(KeyCode::Backspace | KeyCode::Delete) => { if let Some(text) = draft(state) { text.pop(); } }
        Some(KeyCode::Enter | KeyCode::NumpadEnter) => {
            if let Some(slot) = focused && !input.repeat {
                command(state, if slot == 0 { "TagManagerAdd" } else { "TagManagerSaveLayer" });
            }
        }
        _ if !mods.control_key() && !mods.alt_key() && !mods.super_key() => {
            if let Some(text) = input.text.filter(|value| !value.chars().any(char::is_control)) { insert(state, text); }
        }
        _ => {}
    }
    true
}

fn row(tree: &mut UiTree, pane: UiNodeId, id: &str, height: f32) -> UiNodeId {
    let row = kit::row(tree, id, height, 6.0, [0.0; 2]);
    tree.add_child(pane, row);
    row
}

fn button(tree: &mut UiTree, row: UiNodeId, state: &EditorState, id: &str, label: &str) {
    let node = kit::text_btn(tree, state, id, None, label, false, 24.0, true, false, pk::TEXT);
    tree.add_child(row, node);
}

pub(crate) fn build(tree: &mut UiTree, pane: UiNodeId, state: &EditorState) {
    let ui = &state.tag_layers;
    let top = row(tree, pane, "SetTL::hdr", 24.0);
    let title = kit::text_grow(tree, "SetTL::title", "Built-in tags & layers · Locked", 13.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(top, title);
    button(tree, top, state, "TagManagerReload", "Reload");
    let list = tree.spawn("SetTL::cols", me_ui::WidgetKind::Panel, me_ui::UiStyle {
        direction: me_ui::FlexDir::Column, gap: 0.0, flex_shrink: 0.0, ..Default::default()
    });
    tree.add_child(pane, list);
    for (i, &(slot, name)) in UNITY_LAYERS.iter().enumerate() {
        let r = row(tree, list, &format!("SetTL::pair{i}"), 17.0);
        let tag = UNITY_TAGS.get(i).copied().unwrap_or_default();
        let left = kit::text_grow(tree, format!("SetTL::t{i}"), tag, 11.0, pk::TEXT, FontKind::Mono);
        let right = kit::text_grow(tree, format!("SetTL::l{slot}"), &format!("Layer {slot} · {name}"), 11.0, pk::TEXT, FontKind::Mono);
        tree.add_child(r, left);
        tree.add_child(r, right);
    }
    let (message, color) = if let Some(error) = &ui.invalid {
        (format!("Read only · {PATH} · {error}"), pk::ERR)
    } else if !writable(state) { ("Read only · Stop Play or reload this project".into(), pk::WARN) }
    else { match &ui.feedback {
        Some(Err(error)) => (error.clone(), pk::ERR),
        Some(Ok(())) => (format!("Saved · {PATH}"), pk::OK),
        None => ("Project names · Unlisting keeps existing tags. Layer names never change mask bits.".into(), pk::MUTED),
    }};
    let status = row(tree, pane, "SetTL::status", 18.0);
    let label = kit::text_grow(tree, "SetTL::feedback", &message, 11.0, color, FontKind::Sans);
    tree.add_child(status, label);
    if !writable(state) { return; }
    let add = row(tree, pane, "SetTL::add", 25.0);
    let tag = kit::search_box(tree, "TagManagerTag", &ui.tag_text, "New tag", ui.focus == Some(0), &state.ime_preedit);
    tree.add_child(add, tag);
    button(tree, add, state, "TagManagerAdd", "Add Tag");
    if let Some(name) = ui.names.tags.get(ui.tag_index) {
        let tags = row(tree, pane, "SetTL::tags", 25.0);
        button(tree, tags, state, "TagManagerPrev", "<");
        let title = format!("Tag {}/{} · {name}", ui.tag_index + 1, ui.names.tags.len());
        let label = kit::text_grow(tree, "SetTL::currentTag", &title, 12.0, pk::TEXT, FontKind::Sans);
        tree.add_child(tags, label);
        button(tree, tags, state, "TagManagerNext", ">");
        button(tree, tags, state, "TagManagerUnlist", "Unlist Tag");
    }
    let layers = row(tree, pane, "SetTL::layers", 25.0);
    button(tree, layers, state, "TagManagerPrevLayer", "<");
    let slot = kit::text(tree, "SetTL::slot", &format!("Layer {}", ui.layer_slot), 12.0, pk::TEXT, FontKind::Sans, Some(53.0));
    tree.add_child(layers, slot);
    button(tree, layers, state, "TagManagerNextLayer", ">");
    let input = kit::search_box(tree, "TagManagerLayer", &ui.layer_text, "User layer name", ui.focus == Some(ui.layer_slot), &state.ime_preedit);
    tree.add_child(layers, input);
    button(tree, layers, state, "TagManagerSaveLayer", "Save Layer");
    if ui.names.layer(ui.layer_slot).is_some() { button(tree, layers, state, "TagManagerClearLayer", "Clear Name"); }
}
