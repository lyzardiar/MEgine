//! Project Text & Fonts settings, persisted independently of scene transactions.

use crate::{font_watcher::{self as bridge, FontRef, FontStack}, inspector_font_ui::{self as font_ui, Placement, Target, widgets::*}, state::{ActiveModal, EditorState, SettingsCategory}, theme_ext::pk};
use me_app::App;
use me_ui::{FlexDir, UiNodeId, UiStyle, UiTree, WidgetKind};
use me_project::{PROJECT_FONT_SETTINGS_REL_PATH as PATH, ProjectFontSettings as Config, ProjectFontSettingsState};
use std::{cell::Cell, fs, path::{Path, PathBuf}};

const HISTORY: usize = 64;

pub(crate) fn stack(value: &Config) -> FontStack {
    FontStack { primary: value.default_font.clone(), fallback: value.fallback_fonts.clone() }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) enum Disk {
    #[default]
    Legacy,
    Saved(Config),
    Quarantined(String),
}

impl Disk {
    fn read(root: &Path) -> Self {
        match Config::load_state(root) {
            ProjectFontSettingsState::Legacy => Self::Legacy,
            ProjectFontSettingsState::Deterministic(value) | ProjectFontSettingsState::HostFallback(value) => Self::Saved(value),
            ProjectFontSettingsState::Quarantined(error) => Self::Quarantined(error.to_string()),
        }
    }

    fn write(&self, root: &Path, before: &Self) -> Result<(), String> {
        if &Self::read(root) != before { return Err("FontSettings changed on disk. Reload before editing.".into()); }
        match self {
            Self::Legacy => fs::remove_file(root.join(PATH)).map_err(|error| error.to_string()),
            Self::Saved(_) if matches!(before, Self::Quarantined(_)) => Config::overwrite_default(root).map_err(|error| error.to_string()),
            Self::Saved(value) => value.save(root).map_err(|error| error.to_string()),
            Self::Quarantined(_) => Err("Reload the configuration to re-read quarantined content".into()),
        }
    }
}

#[derive(Default)]
pub(crate) struct Settings {
    root: PathBuf,
    pub disk: Disk,
    undo: Vec<Disk>,
    redo: Vec<Disk>,
    pub scroll: f32,
    pub scroll_max: Cell<f32>,
}

impl Settings {
    pub(crate) fn reload(&mut self, root: &Path) {
        let disk = Disk::read(root);
        if self.root != root || self.disk != disk {
            self.root = root.to_owned();
            self.disk = disk;
            self.undo.clear();
            self.redo.clear();
            self.scroll = 0.0;
        }
    }

    fn apply(&mut self, next: Config, repair: bool) -> Result<bool, String> {
        if matches!(self.disk, Disk::Quarantined(_)) && !repair { return Err("FontSettings is quarantined".into()); }
        let new = Disk::Saved(next);
        if new == self.disk { return Ok(false); }
        new.write(&self.root, &self.disk)?;
        let previous = std::mem::replace(&mut self.disk, new);
        if matches!(previous, Disk::Quarantined(_)) { self.undo.clear(); }
        else { push(&mut self.undo, previous); }
        self.redo.clear();
        Ok(true)
    }

    fn history(&mut self, undo: bool) -> Result<bool, String> {
        let (source, target) = if undo { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        let Some(next) = source.last() else { return Ok(false) };
        next.write(&self.root, &self.disk)?;
        push(target, std::mem::replace(&mut self.disk, source.pop().expect("history is nonempty")));
        Ok(true)
    }

    fn draft(&self) -> Config { if let Disk::Saved(value) = &self.disk { value.clone() } else { Config::default() } }
}

fn push(history: &mut Vec<Disk>, entry: Disk) {
    if history.len() == HISTORY { history.remove(0); }
    history.push(entry);
}

pub(crate) fn active(state: &EditorState) -> bool {
    state.active_modal == ActiveModal::ProjectSettings && state.settings_category == SettingsCategory::TextFonts
}

pub(crate) fn open(state: &mut EditorState) {
    state.close_menus();
    state.active_modal = ActiveModal::ProjectSettings;
    state.settings_category = SettingsCategory::TextFonts;
    state.font_settings.reload(&state.project_root);
    state.font_ui.focus = None;
}

pub(crate) fn build(tree: &mut UiTree, pane: UiNodeId, app: &App, state: &EditorState, width: f32) {
    let settings = &state.font_settings;
    let content = tree.spawn("FontSettingsContent", WidgetKind::Panel, UiStyle { absolute_pos: Some([18.0, 14.0 - settings.scroll]),
        width: Some(width), direction: FlexDir::Column, gap: 5.0, ..Default::default() });
    tree.add_child(pane, content);
    font_title(tree, content, "ProjFontHeader", "Text & Fonts");
    let draft = settings.draft();
    let writable = !state.is_playing && !matches!(settings.disk, Disk::Quarantined(_));
    let (name, color) = match &settings.disk {
        Disk::Legacy => ("Legacy Compat (Unsaved)", pk::INFO),
        Disk::Saved(value) if value.allow_system_fallback => ("Host Fallback · Saved", pk::WARN),
        Disk::Saved(_) => ("Deterministic · Saved", pk::OK),
        Disk::Quarantined(_) => ("Config Error (Quarantined)", pk::ERR),
    };
    label(tree, content, "ProjFontConfigStateBadge", name, color);
    if state.is_playing { label(tree, content, "ProjFontPlayLock", "Read only while playing", pk::WARN); }
    if let Disk::Quarantined(error) = &settings.disk {
        let card = card(tree, content, "ProjFontConfigError", pk::ERR, ERROR_BG);
        label(tree, card, "ProjFontConfigError::message", error, pk::ERR);
        button(tree, state, card, "ProjFontReloadDiskBtn", "Reload from Disk", Some(width - 16.0), true, false);
        button(tree, state, card, "ProjFontOverwriteDefaultBtn", "Overwrite with Defaults", Some(width - 16.0), !state.is_playing, true);
        return;
    }
    let actions = row(tree, content, "ProjFontHistoryRow", 24.0, 4.0);
    button(tree, state, actions, "ProjFontUndoBtn", "Undo", None, writable && !settings.undo.is_empty(), false);
    button(tree, state, actions, "ProjFontRedoBtn", "Redo", None, writable && !settings.redo.is_empty(), false);
    let legacy = matches!(settings.disk, Disk::Legacy);
    button(tree, state, actions, if legacy { "ProjFontInitDeterministicBtn" } else { "ProjFontResetDefaultsBtn" },
        if legacy { "Initialize Deterministic" } else { "Reset Defaults" }, None, writable, false);
    font_ui::stack_controls(tree, content, app, state, &stack(&draft), true, width, writable && bridge::backend(app).is_some());
    let system = legacy || draft.allow_system_fallback;
    let system_row = row(tree, content, "ProjFontSystemRow", 24.0, 0.0);
    button(tree, state, system_row, "ProjFontSystemFallbackToggle",
        if system { "☑ Allow System Fallback" } else { "☐ Allow System Fallback" }, None, writable, false);
    if system { label(tree, content, "ProjFontSysFallbackWarn", "Host fonts can change wrapping across platforms.", pk::WARN); }
    if bridge::backend(app).is_none() { label(tree, content, "ProjFontBridgeUnavailable", "Shared font registry is unavailable.", pk::MUTED); }
}

pub(crate) fn pick(state: &mut EditorState, app: &App, placement: Placement, reference: Option<FontRef>) {
    if state.is_playing { return; }
    let Some(backend) = bridge::backend(app) else { return };
    let mut value = state.font_settings.draft();
    let mut stack = stack(&value);
    if !placement.apply(&mut stack, reference) { return; }
    bridge::deduplicate(&mut stack, |item| backend.resolve(app, item).ok()?.key());
    value.default_font = stack.primary;
    value.fallback_fonts = stack.fallback;
    let result = state.font_settings.apply(value, false);
    done(state, result);
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &App) -> bool {
    match id {
        "SettingsCat_TextFonts" | "UiTextOpenProjFontsBtn" => { open(state); return true; }
        "ProjFontReloadDiskBtn" => { state.font_settings.reload(&state.project_root); return true; }
        _ => {}
    }
    if !active(state) || !id.starts_with("ProjFont") { return false; }
    if state.font_ui.focus_order.borrow().iter().any(|(key, _)| key == id) { state.font_ui.focus = Some(id.into()); }
    if font_ui::locate(id, state, app, &stack(&state.font_settings.draft())) { return true; }
    if state.is_playing { return true; }
    let result = match id {
        "ProjFontUndoBtn" => state.font_settings.history(true),
        "ProjFontRedoBtn" => state.font_settings.history(false),
        "ProjFontOverwriteDefaultBtn" => state.font_settings.apply(Config::default(), true),
        "ProjFontInitDeterministicBtn" | "ProjFontResetDefaultsBtn" => state.font_settings.apply(Config::default(), false),
        "ProjFontSystemFallbackToggle" => {
            let mut value = state.font_settings.draft();
            value.allow_system_fallback = !value.allow_system_fallback && !matches!(state.font_settings.disk, Disk::Legacy);
            state.font_settings.apply(value, false)
        }
        _ => {
            if matches!(state.font_settings.disk, Disk::Quarantined(_)) { return true; }
            let mut value = state.font_settings.draft();
            let mut stack = stack(&value);
            if let Some(place) = font_ui::picker_action(id, true) {
                if bridge::backend(app).is_none() { return true; }
                font_ui::open_picker(state, Target::Project(place), id);
                return true;
            }
            if !font_ui::change_stack(id, &mut stack, true, app) { return false; }
            value.default_font = stack.primary;
            value.fallback_fonts = stack.fallback;
            state.font_settings.apply(value, false)
        }
    };
    done(state, result);
    true
}

fn done(state: &mut EditorState, result: Result<bool, String>) {
    match result {
        Ok(true) => state.font_watcher.request(),
        Err(error) => state.log("ERR", error),
        Ok(false) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_settings_history_restores_absent_legacy_and_protects_corrupt_disk() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = stage.path();
        let mut settings = Settings::default();
        settings.reload(root);
        assert_eq!(settings.disk, Disk::Legacy);
        assert!(!root.join(PATH).exists());
        assert!(settings.apply(Config::default(), false).unwrap());
        assert!(root.join(PATH).is_file());
        assert!(settings.history(true).unwrap());
        assert!(!root.join(PATH).exists());
        assert!(settings.history(false).unwrap());
        fs::write(root.join(PATH), "bad(").unwrap();
        assert!(settings.history(true).is_err());
        settings.reload(root);
        assert!(matches!(settings.disk, Disk::Quarantined(_)));
        assert!(settings.apply(Config::default(), false).is_err());
        assert_eq!(fs::read(root.join(PATH)).unwrap(), b"bad(");
        assert!(settings.apply(Config::default(), true).unwrap());
    }
}
