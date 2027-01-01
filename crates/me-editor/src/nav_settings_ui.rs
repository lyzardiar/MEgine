//! Project Settings → Navigation: author `ProjectSettings/NavigationSettings.ron` agent types.

use crate::canvas_binding_ui::wrapped_label;
use crate::state::{EditorState, FocusedInput, SettingsCategory};
use crate::theme_ext::pk;
use crate::{insp_widgets, kit};
use me_base::nav_types::MAX_NAV_AGENT_TYPE_NAME_CHARS;
use me_project::nav_settings::{
    DEFAULT_NAV_AGENT_TYPE_ID, MAX_NAV_AGENT_TYPES, NAVIGATION_SETTINGS_PATH, NavBakeSettings3D,
    NavMeshAgentType, ProjectNavigationSettings, load_navigation_settings, save_navigation_settings,
};
use me_ui::icons::lucide as ic;
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::path::{Path, PathBuf};

const FIELD_NAME: &str = "NavSet_Field_Name";
const FIELD_RADIUS: &str = "NavSet_Field_AgentRadius";
const FIELD_HEIGHT: &str = "NavSet_Field_AgentHeight";
const FIELD_SLOPE: &str = "NavSet_Field_MaxSlope";
const FIELD_STEP: &str = "NavSet_Field_StepHeight";
const FIELDS: [&str; 5] = [FIELD_NAME, FIELD_RADIUS, FIELD_HEIGHT, FIELD_SLOPE, FIELD_STEP];

#[derive(Clone, Copy)]
pub(crate) enum NumField { Radius, Height, Slope, Step }

impl NumField {
    fn from_field_id(id: &str) -> Option<Self> {
        match id { FIELD_RADIUS => Some(Self::Radius), FIELD_HEIGHT => Some(Self::Height), FIELD_SLOPE => Some(Self::Slope), FIELD_STEP => Some(Self::Step), _ => None }
    }
    fn from_key(key: &str) -> Option<Self> {
        match key { "AgentRadius" => Some(Self::Radius), "AgentHeight" => Some(Self::Height), "MaxSlope" => Some(Self::Slope), "StepHeight" => Some(Self::Step), _ => None }
    }
    fn meta(self) -> (&'static str, &'static str, &'static str, f32) {
        match self {
            Self::Radius => (FIELD_RADIUS, "AgentRadius", "Agent Radius (m)", 0.05),
            Self::Height => (FIELD_HEIGHT, "AgentHeight", "Agent Height (m)", 0.1),
            Self::Slope => (FIELD_SLOPE, "MaxSlope", "Max Slope (°)", 1.0),
            Self::Step => (FIELD_STEP, "StepHeight", "Step Height (m)", 0.05),
        }
    }
    fn get(self, s: &NavBakeSettings3D) -> f32 {
        match self { Self::Radius => s.agent_radius, Self::Height => s.agent_height, Self::Slope => s.max_slope_deg, Self::Step => s.max_step_height }
    }
    fn set(self, s: &mut NavBakeSettings3D, value: f32) -> Result<(), String> {
        if !value.is_finite() { return Err("Enter a finite number".into()); }
        match self {
            Self::Radius if (0.05..=5.0).contains(&value) => s.agent_radius = value,
            Self::Radius => return Err("Agent Radius must be between 0.05 and 5.0 m".into()),
            Self::Height if (0.2..=10.0).contains(&value) => {
                s.agent_height = value;
                if s.max_step_height >= value { s.max_step_height = (value - 1e-4).max(0.0); }
            }
            Self::Height => return Err("Agent Height must be between 0.2 and 10.0 m".into()),
            Self::Slope if value > 0.0 && value <= 85.0 => s.max_slope_deg = value,
            Self::Slope => return Err("Max Slope must be in (0°, 85°]".into()),
            Self::Step => {
                let max = (s.agent_height - 1e-4).max(0.0);
                if !(0.0..=max).contains(&value) { return Err(format!("Step Height must be between 0 and {max:.4} m")); }
                s.max_step_height = value;
            }
        }
        Ok(())
    }
    fn clamp(self, s: &NavBakeSettings3D, value: f32) -> f32 {
        let clamped = match self {
            Self::Radius => value.clamp(0.05, 5.0),
            Self::Height => value.clamp(0.2, 10.0),
            Self::Slope => value.clamp(1.0, 85.0),
            Self::Step => value.clamp(0.0, (s.agent_height - 0.01).max(0.0)),
        };
        (clamped * 10000.0).round() / 10000.0
    }
}

/// Cached editor draft for `ProjectSettings/NavigationSettings.ron`.
pub(crate) struct Draft {
    root: Option<PathBuf>,
    loaded: bool,
    pub(crate) settings: ProjectNavigationSettings,
    pub(crate) selected_id: u32,
    pub(crate) dirty: bool,
    pub(crate) status: Option<(String, bool)>,
}

impl Default for Draft {
    fn default() -> Self {
        Self { root: None, loaded: false, settings: ProjectNavigationSettings::default(), selected_id: DEFAULT_NAV_AGENT_TYPE_ID, dirty: false, status: None }
    }
}

impl Draft {
    pub(crate) fn ensure_loaded(&mut self, root: &Path) {
        if self.loaded && self.root.as_deref() == Some(root) { return; }
        self.load_from_disk(root, false);
    }
    pub(crate) fn reload(&mut self, root: &Path) { self.load_from_disk(root, true); }

    fn load_from_disk(&mut self, root: &Path, report_revert: bool) {
        self.root = Some(root.to_owned());
        self.loaded = true;
        self.dirty = false;
        match load_navigation_settings(root) {
            Ok(settings) => {
                self.settings = settings;
                self.status = report_revert.then(|| ("Reverted to saved settings".into(), false));
            }
            Err(err) => {
                self.settings = ProjectNavigationSettings::default();
                self.status = Some((format!("Failed to load {NAVIGATION_SETTINGS_PATH}: {err}"), true));
            }
        }
        if self.settings.agent_type(self.selected_id).is_none() { self.selected_id = DEFAULT_NAV_AGENT_TYPE_ID; }
    }

    pub(crate) fn add_agent_type(&mut self) -> Result<u32, String> {
        let mut n = self.settings.next_id();
        let name = loop {
            let candidate = format!("Agent {n}");
            let lowered = candidate.to_lowercase();
            if !self.settings.agent_types.iter().any(|t| t.name.trim().to_lowercase() == lowered) { break candidate; }
            n = n.saturating_add(1);
        };
        let id = self.settings.add_agent_type(name, NavBakeSettings3D::default()).map_err(|e| e.to_string())?;
        self.selected_id = id;
        self.dirty = true;
        self.status = None;
        Ok(id)
    }

    pub(crate) fn remove_selected(&mut self) -> Result<(), String> {
        if self.selected_id == DEFAULT_NAV_AGENT_TYPE_ID {
            let err = "Default Humanoid (#0) cannot be removed".to_owned();
            self.status = Some((err.clone(), true));
            return Err(err);
        }
        if let Err(err) = self.settings.remove_agent_type(self.selected_id).map_err(|e| e.to_string()) {
            self.status = Some((err.clone(), true));
            return Err(err);
        }
        self.selected_id = DEFAULT_NAV_AGENT_TYPE_ID;
        self.dirty = true;
        self.status = None;
        Ok(())
    }

    pub(crate) fn selected(&self) -> Option<&NavMeshAgentType> { self.settings.agent_type(self.selected_id) }
    pub(crate) fn selected_mut(&mut self) -> Option<&mut NavMeshAgentType> {
        let id = self.selected_id;
        self.settings.agent_types.iter_mut().find(|entry| entry.id == id)
    }

    pub(crate) fn rename_selected(&mut self, raw: &str) -> Result<(), String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() { return Err("Agent type name must not be empty".into()); }
        if trimmed.chars().count() > MAX_NAV_AGENT_TYPE_NAME_CHARS {
            return Err(format!("Agent type name must be at most {MAX_NAV_AGENT_TYPE_NAME_CHARS} characters"));
        }
        let id = self.selected_id;
        let lowered = trimmed.to_lowercase();
        if self.settings.agent_types.iter().any(|t| t.id != id && t.name.trim().to_lowercase() == lowered) {
            return Err(format!("Agent type name \"{trimmed}\" is already in use"));
        }
        let entry = self.selected_mut().ok_or("No agent type selected")?;
        if entry.name != trimmed { entry.name = trimmed.to_owned(); self.dirty = true; }
        self.status = None;
        Ok(())
    }

    pub(crate) fn set_selected_field(&mut self, field: NumField, value: f32) -> Result<(), String> {
        let entry = self.selected_mut().ok_or("No agent type selected")?;
        let mut next = entry.settings;
        field.set(&mut next, value)?;
        if next != entry.settings { entry.settings = next; self.dirty = true; }
        self.status = None;
        Ok(())
    }

    pub(crate) fn save(&mut self, root: &Path) -> Result<(), String> {
        save_navigation_settings(root, &self.settings).map_err(|e| e.to_string())?;
        self.root = Some(root.to_owned());
        self.loaded = true;
        self.dirty = false;
        self.status = Some((format!("Saved {NAVIGATION_SETTINGS_PATH}"), false));
        Ok(())
    }
}

pub(crate) fn agent_type_label(state: &EditorState, id: u32) -> String {
    let mut draft = state.nav.settings.borrow_mut();
    draft.ensure_loaded(&state.project_root);
    draft.settings.agent_type(id).map_or_else(|| format!("Type #{id}"), |entry| format!("{} (#{})", entry.name, entry.id))
}

pub(crate) fn next_agent_type_id(state: &mut EditorState, current: u32) -> u32 {
    let draft = state.nav.settings.get_mut();
    draft.ensure_loaded(&state.project_root);
    let types = &draft.settings.agent_types;
    if types.is_empty() { return DEFAULT_NAV_AGENT_TYPE_ID; }
    types.iter().position(|t| t.id == current).map_or(types[0].id, |idx| types[(idx + 1) % types.len()].id)
}

pub(crate) fn is_field(id: &str) -> bool { FIELDS.contains(&id) }

pub(crate) fn next_field(id: &str, shift: bool) -> Option<&'static str> {
    let idx = FIELDS.iter().position(|f| *f == id)?;
    Some(FIELDS[if shift { (idx + FIELDS.len() - 1) % FIELDS.len() } else { (idx + 1) % FIELDS.len() }])
}

pub(crate) fn begin_field(state: &mut EditorState, id: &str) -> bool {
    let draft = state.nav.settings.get_mut();
    draft.ensure_loaded(&state.project_root);
    let Some(entry) = draft.selected() else { return false; };
    let text = if id == FIELD_NAME { entry.name.clone() }
        else if let Some(field) = NumField::from_field_id(id) { format!("{:.4}", field.get(&entry.settings)) }
        else { return false; };
    crate::name_edit::clear(state);
    state.nav.field_owner = None;
    state.focused_input = FocusedInput::InspectorCanvas;
    state.numeric_field = Some(id.to_owned());
    state.numeric_draft = text;
    state.canvas_replace_draft = true;
    true
}

pub(crate) fn finish_field(state: &mut EditorState, field_id: &str, raw: &str) -> bool {
    let draft = state.nav.settings.get_mut();
    draft.ensure_loaded(&state.project_root);
    let result = if field_id == FIELD_NAME { draft.rename_selected(raw) }
        else if let Some(field) = NumField::from_field_id(field_id) {
            raw.trim().parse::<f32>().ok().filter(|v| v.is_finite())
                .ok_or_else(|| "Enter a finite number".into())
                .and_then(|value| draft.set_selected_field(field, value))
        } else { return false; };
    if let Err(err) = result { draft.status = Some((err, true)); return false; }
    true
}

fn clear_field_focus(state: &mut EditorState) {
    state.numeric_field = None;
    state.numeric_draft.clear();
    state.focused_input = FocusedInput::None;
    state.canvas_replace_draft = false;
    crate::name_edit::clear(state);
}

fn commit_active_field(state: &mut EditorState) -> bool {
    if state.focused_input != FocusedInput::InspectorCanvas { return true; }
    let Some(id) = state.numeric_field.clone().filter(|id| is_field(id)) else { return true; };
    let raw = state.numeric_draft.clone();
    clear_field_focus(state);
    finish_field(state, &id, &raw)
}

pub(crate) fn command(id: &str, state: &mut EditorState) -> bool {
    if id == "SettingsCat_Navigation" {
        state.settings_category = SettingsCategory::Navigation;
        state.nav.settings.get_mut().ensure_loaded(&state.project_root);
        return true;
    }
    if !id.starts_with("NavSet_") { return false; }
    if state.is_playing { return true; }
    state.nav.settings.get_mut().ensure_loaded(&state.project_root);
    match id {
        "NavSet_AddBtn" => {
            if state.numeric_field.as_deref().is_some_and(is_field) { clear_field_focus(state); }
            let draft = state.nav.settings.get_mut();
            if let Err(err) = draft.add_agent_type() { draft.status = Some((err, true)); }
        }
        "NavSet_RemoveBtn" => {
            if state.numeric_field.as_deref().is_some_and(is_field) { clear_field_focus(state); }
            let _ = state.nav.settings.get_mut().remove_selected();
        }
        "NavSet_SaveBtn" => {
            if !commit_active_field(state) { return true; }
            let root = state.project_root.clone();
            let draft = state.nav.settings.get_mut();
            if let Err(err) = draft.save(&root) { draft.status = Some((format!("Save failed: {err}"), true)); }
        }
        "NavSet_RevertBtn" => {
            if state.numeric_field.as_deref().is_some_and(is_field) { clear_field_focus(state); }
            let root = state.project_root.clone();
            state.nav.settings.get_mut().reload(&root);
        }
        _ if id.starts_with("NavSet_Select_") => {
            if let Ok(target) = id["NavSet_Select_".len()..].parse::<u32>()
                && state.nav.settings.get_mut().settings.agent_type(target).is_some()
            {
                if state.numeric_field.as_deref().is_some_and(is_field) { clear_field_focus(state); }
                let draft = state.nav.settings.get_mut();
                draft.selected_id = target;
                draft.status = None;
            }
        }
        _ if id.starts_with("NavSet_Step_") => {
            if let Some((key, dir)) = id["NavSet_Step_".len()..].rsplit_once('_')
                && let Some(field) = NumField::from_key(key)
            {
                let step = field.meta().3;
                let delta = if dir == "Inc" { step } else if dir == "Dec" { -step } else { return true; };
                let draft = state.nav.settings.get_mut();
                if let Some(entry) = draft.selected() {
                    let next = field.clamp(&entry.settings, field.get(&entry.settings) + delta);
                    if let Err(err) = draft.set_selected_field(field, next) { draft.status = Some((err, true)); }
                }
            }
        }
        _ if is_field(id) => { let _ = begin_field(state, id); }
        _ => return false,
    }
    true
}

fn gate(tree: &mut UiTree, node: UiNodeId, enabled: bool) {
    if !enabled {
        let n = tree.get_mut(node).unwrap();
        n.kind = WidgetKind::Panel;
        n.style.hit_test_transparent = true;
    }
}

pub(crate) fn build(tree: &mut UiTree, pane: UiNodeId, state: &EditorState, width: f32) {
    state.nav.settings.borrow_mut().ensure_loaded(&state.project_root);
    let draft = state.nav.settings.borrow();
    let editable = !state.is_playing;
    let hdr = kit::text(tree, "NavSet::hdr", "Navigation · Agent Types", 13.0, pk::HI, FontKind::SansSemibold, None);
    tree.add_child(pane, hdr);
    if state.is_playing {
        wrapped_label(tree, pane, "NavSet::play", "Read-only while playing", pk::WARN, width);
    } else if let Some((msg, is_err)) = &draft.status {
        wrapped_label(tree, pane, "NavSet::status", msg, if *is_err { pk::ERR } else { pk::OK }, width);
    } else if draft.dirty {
        wrapped_label(tree, pane, "NavSet::dirty", "Unsaved changes", pk::WARN, width);
    }
    let narrow = width < 320.0;
    let body = tree.spawn("NavSet::body", WidgetKind::Panel, UiStyle {
        direction: if narrow { FlexDir::Column } else { FlexDir::Row }, width: Some(width), gap: 10.0, flex_grow: 1.0, flex_shrink: 1.0, ..Default::default()
    });
    let list_w = if narrow { width } else { (width * 0.42).clamp(155.0, 220.0) };
    let detail_w = if narrow { width } else { (width - list_w - 10.0).max(160.0) };
    let list_col = tree.spawn("NavSet::list", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(list_w), gap: 4.0, pad: Some([6.0; 4]),
        corner_radius: 5.0, border_width: 1.0, border_color: pk::LINE, fill_color: pk::TITLE, flex_shrink: 0.0, ..Default::default()
    });
    for entry in &draft.settings.agent_types {
        let active = entry.id == draft.selected_id;
        let b = kit::text_btn(tree, state, &format!("NavSet_Select_{}", entry.id), None, &format!("{} (#{})", entry.name, entry.id), false, 24.0, true, active, if active { pk::PINK } else { pk::TEXT });
        tree.get_mut(b).unwrap().style.width = Some(list_w - 14.0);
        tree.add_child(list_col, b);
    }
    let can_add = editable && draft.settings.agent_types.len() < MAX_NAV_AGENT_TYPES;
    let can_remove = editable && draft.selected_id != DEFAULT_NAV_AGENT_TYPE_ID;
    let add_btn = kit::text_btn(tree, state, "NavSet_AddBtn", None, "Add Agent Type", true, 24.0, can_add, false, if can_add { pk::HI } else { pk::DIM });
    let rm_btn = kit::text_btn(tree, state, "NavSet_RemoveBtn", Some(ic::TRASH_2), "Remove", true, 24.0, can_remove, false, if can_remove { pk::TEXT } else { pk::DIM });
    for (b, ok) in [(add_btn, can_add), (rm_btn, can_remove)] {
        tree.get_mut(b).unwrap().style.width = Some(list_w - 14.0);
        gate(tree, b, ok);
        tree.add_child(list_col, b);
    }
    tree.add_child(body, list_col);
    let detail = tree.spawn("NavSet::detail", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(detail_w), gap: 6.0, flex_shrink: 0.0, ..Default::default()
    });
    if let Some(entry) = draft.selected() {
        let title = kit::text(tree, "NavSet::selTitle", &format!("Agent Type #{}", entry.id), 12.0, pk::HI, FontKind::SansSemibold, None);
        tree.add_child(detail, title);
        build_field_row(tree, state, detail, FIELD_NAME, "Name", &entry.name, detail_w, editable, None);
        for field in [NumField::Radius, NumField::Height, NumField::Slope, NumField::Step] {
            let (fid, _, label, _) = field.meta();
            build_field_row(tree, state, detail, fid, label, &format!("{:.4}", field.get(&entry.settings)), detail_w, editable, Some(field));
        }
    }
    tree.add_child(body, detail);
    tree.add_child(pane, body);
    let foot = kit::row(tree, "NavSet::foot", 28.0, 6.0, [0.0; 2]);
    let sp = kit::spacer(tree, "NavSet::footSp");
    let revert = kit::text_btn(tree, state, "NavSet_RevertBtn", Some(ic::REFRESH_CW), "Revert", false, 26.0, editable, false, if editable { pk::TEXT } else { pk::DIM });
    let save = kit::text_btn(tree, state, "NavSet_SaveBtn", Some(ic::SAVE), "Save", false, 26.0, editable, draft.dirty, if editable { pk::PINK } else { pk::DIM });
    gate(tree, revert, editable);
    gate(tree, save, editable);
    tree.add_child(foot, sp);
    tree.add_child(foot, revert);
    tree.add_child(foot, save);
    tree.add_child(pane, foot);
}

#[allow(clippy::too_many_arguments)]
fn build_field_row(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, label: &str, value: &str, width: f32, editable: bool, step_field: Option<NumField>) {
    let row = kit::row(tree, format!("{id}::row"), 24.0, 4.0, [0.0; 2]);
    let lbl = kit::text(tree, format!("{id}::lbl"), label, 11.5, pk::TEXT, FontKind::Sans, Some((width * 0.42).clamp(84.0, 128.0)));
    tree.add_child(row, lbl);
    let input = insp_widgets::field_box(tree, id, editable && state.hovered == id);
    let focused = editable && state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(id);
    let mut style = tree.get(input).unwrap().style;
    style.height = Some(22.0);
    style.flex_grow = 1.0;
    style.clip_children = true;
    if focused { style.border_color = pk::PINK; }
    tree.set_style(input, style);
    let content = if focused { insp_widgets::number_display::line(tree, id, "draft", "", crate::name_edit::display(state), 20.0, 12.0) }
        else { kit::text_grow(tree, format!("{id}::val"), value, 11.5, if editable { pk::HI } else { pk::MUTED }, FontKind::Sans) };
    tree.add_child(input, content);
    gate(tree, input, editable);
    tree.add_child(row, input);
    if let Some(field) = step_field {
        let key = field.meta().1;
        for (suffix, glyph) in [("Dec", "-"), ("Inc", "+")] {
            let b = kit::text_btn(tree, state, &format!("NavSet_Step_{key}_{suffix}"), None, glyph, true, 22.0, editable, false, if editable { pk::TEXT } else { pk::DIM });
            tree.get_mut(b).unwrap().style.width = Some(22.0);
            gate(tree, b, editable);
            tree.add_child(row, b);
        }
    }
    tree.add_child(parent, row);
}

#[cfg(test)]
#[path = "nav_settings_ui/tests.rs"]
mod tests;
