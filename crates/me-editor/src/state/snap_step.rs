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
const FIELD: &str = "SnapStepInput";
const APPLY: &str = "SnapStepApply";
const CANCEL: &str = "SnapStepCancel";
const RANGE: &str = "0.05–1000 m";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    move_step: f32,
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
    value: String,
    replace: bool,
    overflow: bool,
}

fn valid(step: f32) -> bool {
    // Match snap_val's lower bound and keep every accepted digit visible.
    (0.05..=1000.0).contains(&step) && (step * 1000.0).round() / 1000.0 == step
}

pub(super) fn load(root: &Path) -> f32 {
    layout_file::read(root, FILE, 256).ok()
        .and_then(|text| ron::from_str::<Settings>(&text).ok())
        .map(|settings| settings.move_step).filter(|&value| valid(value)).unwrap_or(0.5)
}

fn save(root: &Path, move_step: f32) -> io::Result<()> {
    let text = ron::to_string(&Settings { move_step }).map_err(io::Error::other)?;
    layout_file::write(root, FILE, &text)
}

pub(crate) fn set(state: &mut EditorState, step: f32, enable: bool) {
    if !valid(step) { return; }
    cancel(state);
    state.snap_increment = step;
    state.snap_enabled |= enable;
    if let Err(error) = save(&state.project_root, step) {
        state.log("WARN", format!("Grid step {step} m applies only to this session. Could not save the preference ({error})"));
    }
}

pub(crate) fn cycle(state: &mut EditorState) {
    let step = if state.snap_increment == 0.25 { 0.5 } else if state.snap_increment == 0.5 { 1.0 } else { 0.25 };
    set(state, step, false);
    state.log("INFO", format!("Grid snap step -> {step}"));
}

pub(crate) fn begin(state: &mut EditorState) {
    if state.active_modal != ActiveModal::None || state.focused_input != FocusedInput::None || state.game_captured() { return; }
    state.focus_panel = FocusPanel::Scene;
    begin_on(state, Surface::Toolbar);
}

pub(crate) fn begin_settings(state: &mut EditorState) {
    begin_on(state, Surface::Settings);
}

fn begin_on(state: &mut EditorState, surface: Surface) {
    if !surface.active(state) || state.focused_input != FocusedInput::None || state.game_captured() { return; }
    state.close_menus();
    state.snap_draft = Some(Draft { surface, value: state.snap_increment.to_string(), replace: true, overflow: false });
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
        self.value.parse().ok().filter(|&value| valid(value))
    }
}

fn commit(state: &mut EditorState) {
    if let Some(step) = state.snap_draft.as_ref().and_then(Draft::parse) {
        set(state, step, true);
    } else {
        if let Some(draft) = state.snap_draft.as_mut() { draft.replace = true; }
        state.status_message = format!("Enter a grid step of {RANGE} with up to three decimal places.");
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
    let row = kit::row(tree, "SettingsSnapStep", 26.0, 6.0, [0.0; 2]);
    tree.add_child(parent, row);
    if state.snap_draft.as_ref().is_some_and(|draft| draft.surface == Surface::Settings) {
        draw(tree, state, row);
    } else {
        let label = kit::text(tree, "SettingsSnapStep::label", "Move Step", 12.0, pk::TEXT, FontKind::Sans, Some(76.0));
        let step = format!("{} m", state.snap_increment);
        let edit = kit::text_btn(tree, state, EDIT_SETTINGS, Some(ic::PENCIL), &step, false, 24.0, true, false, pk::TEXT);
        tree.get_mut(edit).unwrap().accessible_label = Some(format!("Edit custom grid step. Current step {step}."));
        tree.add_child(row, label);
        tree.add_child(row, edit);
    }
}

pub(crate) fn draw(tree: &mut UiTree, state: &EditorState, bar: UiNodeId) {
    let Some(draft) = &state.snap_draft else { return; };
    let ok = draft.parse().is_some();
    let color = if ok { pk::PINK } else { pk::ERR };
    let caption = kit::text(tree, "SnapStepRange", if ok { "Step (m)" } else { RANGE }, 11.0, if ok { pk::TEXT } else { color }, FontKind::SansSemibold, Some(77.0));
    tree.add_child(bar, caption);
    let input = tree.spawn(FIELD, WidgetKind::TextInput {
        value: draft.value.clone(), placeholder: "0.5".into(), focused: true, ime_preedit: state.ime_preedit.clone(),
    }, UiStyle { flex_grow: 1.0, width: Some(0.0), height: Some(24.0), padding: 4.0, border_width: 1.0,
        corner_radius: 3.0, border_color: color, fill_color: pk::INPUT, text_color: pk::HI,
        text_align: TextAlign::Left, font_size: 12.0, clip_children: true, ..Default::default() });
    tree.get_mut(input).unwrap().accessible_label = Some(format!("Grid step, {RANGE}, up to three decimals. Enter enables snap, Escape cancels."));
    tree.add_child(bar, input);
    for (id, glyph, title) in [(APPLY, ic::CHECK, "Apply step and enable grid snap"), (CANCEL, ic::X, "Cancel grid step edit")] {
        let button = kit::icon_btn(tree, state, id, glyph, 24.0, 14.0, false, if id == APPLY && !ok { pk::DIM } else { pk::TEXT });
        tree.get_mut(button).unwrap().accessible_label = Some(title.into());
        tree.add_child(bar, button);
    }
}
