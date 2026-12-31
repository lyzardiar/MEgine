//! The Scene toolbar and Editor settings share one per-project grid increment.
use super::{ActiveModal, EditorState, FocusPanel, FocusedInput, OpenMenu, SettingsCategory, layout_file};
use crate::{keyboard::EditorKeyInput, kit, theme_ext::pk};
use me_ui::{FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use serde::{Deserialize, Serialize};
use std::{io, path::Path};
use winit::keyboard::{KeyCode, ModifiersState};

#[cfg(test)]
mod tests;

const FILE: &str = "Library/EditorLayouts/scene-snap.ron";
pub(crate) const EDIT: &str = "SnapStepEditBtn";
pub(crate) const EDIT_SETTINGS: &str = "SettingsSnapStepEdit";
pub(crate) const EDIT_ROTATION: &str = "SettingsSnapRotationEdit";
pub(crate) const TOGGLE_VERTICES: &str = "SnapVerticesToggle";
const FIELD: &str = "SnapStepInput";
const APPLY: &str = "SnapStepApply";
const CANCEL: &str = "SnapStepCancel";
const RANGE: &str = "0.05–1000 m";

#[derive(Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Settings {
    pub move_step: f32,
    pub rotation_step: f32,
    pub vertices: bool,
}

impl Default for Settings {
    fn default() -> Self { Self { move_step: 0.5, rotation_step: 15.0, vertices: false } }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step { Move, Rotation }

impl Step {
    fn range(self) -> &'static str { match self { Self::Move => RANGE, Self::Rotation => "0.1–180°" } }
    fn caption(self) -> &'static str { match self { Self::Move => "Step (m)", Self::Rotation => "Step (°)" } }
    fn valid(self, value: f32) -> bool {
        let range = match self { Self::Move => 0.05..=1000.0, Self::Rotation => 0.1..=180.0 };
        range.contains(&value) && (value * 1000.0).round() / 1000.0 == value
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Surface {
    Toolbar,
    Settings,
}

impl Surface {
    fn active(self, state: &EditorState) -> bool {
        match self {
            Self::Toolbar => state.active_modal == ActiveModal::None && state.focus_panel == FocusPanel::Scene,
            Self::Settings => state.active_modal == ActiveModal::ProjectSettings && state.settings_category == SettingsCategory::Editor,
        }
    }
}

pub(crate) struct Draft {
    surface: Surface,
    step: Step,
    value: String,
    replace: bool,
    overflow: bool,
}

pub(super) fn load(root: &Path) -> Settings {
    let defaults = Settings::default();
    let mut settings = layout_file::read(root, FILE, 256).ok()
        .and_then(|text| ron::from_str::<Settings>(&text).ok()).unwrap_or_default();
    if !Step::Move.valid(settings.move_step) { settings.move_step = defaults.move_step; }
    if !Step::Rotation.valid(settings.rotation_step) { settings.rotation_step = defaults.rotation_step; }
    settings
}

fn save(state: &mut EditorState) {
    let settings = Settings { move_step: state.snap_increment, rotation_step: state.snap_rotation_degrees, vertices: state.snap_vertices };
    let written = ron::to_string(&settings).map_err(io::Error::other).and_then(|text| layout_file::write(&state.project_root, FILE, &text));
    if let Err(error) = written { state.log("WARN", format!("Could not save Scene snap settings ({error})")); }
}

pub(crate) fn toggle_vertices(state: &mut EditorState) {
    state.snap_vertices = !state.snap_vertices;
    save(state);
}

pub(crate) fn set(state: &mut EditorState, step: f32, enable: bool) {
    if !Step::Move.valid(step) { return; }
    cancel(state);
    state.snap_increment = step;
    state.snap_enabled |= enable;
    save(state);
}

pub(crate) fn cycle(state: &mut EditorState) {
    let step = if state.snap_increment == 0.25 { 0.5 } else if state.snap_increment == 0.5 { 1.0 } else { 0.25 };
    set(state, step, false);
    state.log("INFO", format!("Grid snap step -> {step}"));
}

pub(crate) fn begin(state: &mut EditorState) {
    if state.active_modal != ActiveModal::None || state.focused_input != FocusedInput::None || state.game_captured() { return; }
    state.focus_panel = FocusPanel::Scene;
    begin_on(state, Surface::Toolbar, Step::Move);
}

pub(crate) fn begin_settings(state: &mut EditorState) {
    begin_on(state, Surface::Settings, Step::Move);
}

pub(crate) fn begin_rotation(state: &mut EditorState) {
    begin_on(state, Surface::Settings, Step::Rotation);
}

fn begin_on(state: &mut EditorState, surface: Surface, step: Step) {
    if !surface.active(state) || state.focused_input != FocusedInput::None || state.game_captured() { return; }
    state.close_menus();
    let value = match step { Step::Move => state.snap_increment, Step::Rotation => state.snap_rotation_degrees };
    state.snap_draft = Some(Draft { surface, step, value: value.to_string(), replace: true, overflow: false });
}

pub(crate) fn toolbar_draft(state: &EditorState) -> bool {
    Surface::Toolbar.active(state) && state.snap_draft.as_ref().is_some_and(|draft| draft.surface == Surface::Toolbar)
}

pub(crate) fn cancel(state: &mut EditorState) {
    if state.snap_draft.take().is_some() { state.ime_preedit.clear(); }
}

fn editing(state: &mut EditorState) -> bool {
    let Some(draft) = &state.snap_draft else { return false; };
    if draft.surface.active(state) && state.focused_input == FocusedInput::None
        && state.open_menu == OpenMenu::None && !state.game_captured()
    { return true; }
    cancel(state);
    false
}

impl Draft {
    fn parse(&self) -> Option<f32> {
        if self.overflow || !self.value.bytes().all(|c| c.is_ascii_digit() || c == b'.')
            || self.value.split_once('.').is_some_and(|(_, fraction)| fraction.len() > 3) { return None; }
        self.value.parse().ok().filter(|&value| self.step.valid(value))
    }
}

fn commit(state: &mut EditorState) {
    let Some(draft) = state.snap_draft.as_mut() else { return; };
    match (draft.step, draft.parse()) {
        (Step::Move, Some(value)) => set(state, value, true),
        (Step::Rotation, Some(value)) => {
            cancel(state);
            state.snap_rotation_degrees = value;
            state.snap_enabled = true;
            save(state);
        }
        (step, None) => {
            draft.replace = true;
            state.status_message = format!("Enter a step of {} with up to three decimal places.", step.range());
        }
    }
}

pub(crate) fn press(state: &mut EditorState, name: &str, left: bool) -> bool {
    if !editing(state) { return false; }
    match name {
        FIELD if left => { if let Some(draft) = state.snap_draft.as_mut() { draft.replace = true; } }
        APPLY if left => commit(state),
        CANCEL if left => cancel(state),
        _ => { cancel(state); return false; }
    }
    true
}

pub(crate) fn text(state: &mut EditorState, text: &str) -> bool {
    if !editing(state) { return false; }
    let draft = state.snap_draft.as_mut().unwrap();
    if text.is_empty() || text.chars().any(char::is_control) { return true; }
    if draft.replace {
        draft.value.clear();
        draft.replace = false;
        draft.overflow = false;
    }
    if draft.value.len().saturating_add(text.len()) > 10 {
        draft.overflow = true;
        draft.replace = true;
    } else {
        draft.value.push_str(text);
    }
    true
}

pub(crate) fn key(state: &mut EditorState, event: EditorKeyInput<'_>, modifiers: ModifiersState) -> bool {
    if !editing(state) || !event.pressed { return false; }
    let shortcut = modifiers.control_key() || modifiers.super_key();
    match event.code {
        Some(KeyCode::Escape | KeyCode::Tab) => cancel(state),
        Some(KeyCode::Enter | KeyCode::NumpadEnter) => {
            if !event.repeat && state.ime_preedit.is_empty() { commit(state); }
        }
        Some(KeyCode::KeyA) if shortcut => state.snap_draft.as_mut().unwrap().replace = true,
        Some(KeyCode::Backspace | KeyCode::Delete) => {
            let draft = state.snap_draft.as_mut().unwrap();
            if draft.replace || event.code == Some(KeyCode::Delete) { draft.value.clear(); } else { draft.value.pop(); }
            draft.replace = false;
            draft.overflow = false;
        }
        _ if !shortcut && !modifiers.alt_key() => {
            if let Some(input) = event.text { text(state, input); }
        }
        _ => {}
    }
    true
}

pub(crate) fn draw_settings(tree: &mut UiTree, parent: UiNodeId, state: &EditorState) {
    for (step, id, title, value) in [
        (Step::Move, EDIT_SETTINGS, "Move Step", format!("{} m", state.snap_increment)),
        (Step::Rotation, EDIT_ROTATION, "Rotate Step", format!("{}°", state.snap_rotation_degrees)),
    ] {
        draw_settings_row(tree, parent, state, step, id, title, &value);
    }
}

fn draw_settings_row(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, step: Step, id: &str, title: &str, value: &str) {
    let row_name = if step == Step::Move { "SettingsSnapStep" } else { "SettingsSnapRotation" };
    let row = kit::row(tree, row_name, 26.0, 6.0, [0.0; 2]);
    tree.add_child(parent, row);
    if state.snap_draft.as_ref().is_some_and(|draft| draft.surface == Surface::Settings && draft.step == step) {
        draw(tree, state, row);
    } else {
        let label = kit::text(tree, &format!("{row_name}::label"), title, 12.0, pk::TEXT, FontKind::Sans, Some(76.0));
        let edit = kit::text_btn(tree, state, id, Some(ic::PENCIL), value, false, 24.0, true, false, pk::TEXT);
        tree.get_mut(edit).unwrap().accessible_label = Some(format!("Edit {title}. Current step {value}."));
        tree.add_child(row, label);
        tree.add_child(row, edit);
    }
}

pub(crate) fn draw(tree: &mut UiTree, state: &EditorState, bar: UiNodeId) {
    let Some(draft) = &state.snap_draft else { return; };
    let ok = draft.parse().is_some();
    let color = if ok { pk::PINK } else { pk::ERR };
    let caption = kit::text(tree, "SnapStepRange", if ok { draft.step.caption() } else { draft.step.range() }, 11.0, if ok { pk::TEXT } else { color }, FontKind::SansSemibold, Some(77.0));
    tree.add_child(bar, caption);
    let input = tree.spawn(FIELD, WidgetKind::TextInput {
        value: draft.value.clone(), placeholder: if draft.step == Step::Move { "0.5".into() } else { "15".into() }, focused: true, ime_preedit: state.ime_preedit.clone(),
    }, UiStyle { flex_grow: 1.0, width: Some(0.0), height: Some(24.0), padding: 4.0, border_width: 1.0,
        corner_radius: 3.0, border_color: color, fill_color: pk::INPUT, text_color: pk::HI,
        text_align: TextAlign::Left, font_size: 12.0, clip_children: true, ..Default::default() });
    tree.get_mut(input).unwrap().accessible_label = Some(format!("Snap step, {}, up to three decimals. Enter enables snap, Escape cancels.", draft.step.range()));
    tree.add_child(bar, input);
    for (id, glyph, title) in [(APPLY, ic::CHECK, "Apply step and enable grid snap"), (CANCEL, ic::X, "Cancel grid step edit")] {
        let button = kit::icon_btn(tree, state, id, glyph, 24.0, 14.0, false, if id == APPLY && !ok { pk::DIM } else { pk::TEXT });
        tree.get_mut(button).unwrap().accessible_label = Some(title.into());
        tree.add_child(bar, button);
    }
}
