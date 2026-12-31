use super::{Dialog, State};
use crate::state::EditorState;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path, time::Duration};
use winit::keyboard::{KeyCode, ModifiersState};

mod profiles;
mod shortcuts;
pub(crate) use shortcuts::Shortcut;
pub(super) const SHORTCUT_PAGE_SIZE: usize = 6;

const FILE: &str = "editor-preferences.ron";
const LETTERS: &[KeyCode] = &[
    KeyCode::KeyA, KeyCode::KeyB, KeyCode::KeyC, KeyCode::KeyD, KeyCode::KeyE, KeyCode::KeyF, KeyCode::KeyG, KeyCode::KeyH, KeyCode::KeyI,
    KeyCode::KeyJ, KeyCode::KeyK, KeyCode::KeyL, KeyCode::KeyM, KeyCode::KeyN, KeyCode::KeyO, KeyCode::KeyP, KeyCode::KeyQ, KeyCode::KeyR,
    KeyCode::KeyS, KeyCode::KeyT, KeyCode::KeyU, KeyCode::KeyV, KeyCode::KeyW, KeyCode::KeyX, KeyCode::KeyY, KeyCode::KeyZ,
];
const RESERVED: &str = "ABCDFGNPRSUVWXYZ";
const INTERVALS: &[u64] = &[0, 30, 60, 120, 300];

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Tab { #[default] Projects, General, Shortcuts, Copilot }

impl Tab {
    pub(super) const ALL: [(Self, &'static str, &'static str); 4] = [
        (Self::Projects, "PrefProjects", "Projects"), (Self::General, "PrefGeneral", "General"),
        (Self::Shortcuts, "PrefShortcuts", "Shortcuts"), (Self::Copilot, "PrefCopilot", "Copilot"),
    ];
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    slate: bool,
    autosave: u64,
    #[serde(skip_serializing_if = "legacy_empty")]
    shortcuts: [Option<char>; 3],
    global_shortcuts: BTreeMap<Shortcut, char>,
    #[serde(skip_serializing_if = "Option::is_none")]
    copilot: Option<profiles::LegacyProfile>,
    copilot_profiles: Vec<profiles::Profile>,
    copilot_active: Option<u64>,
}

impl Default for Saved {
    fn default() -> Self {
        Self { slate: false, autosave: crate::scene_recovery::DEFAULT_INTERVAL.as_secs(), shortcuts: [None; 3], global_shortcuts: BTreeMap::new(), copilot: None,
            copilot_profiles: Vec::new(), copilot_active: None }
    }
}

fn legacy_empty(value: &[Option<char>; 3]) -> bool { value.iter().all(Option::is_none) }

#[derive(Default)]
pub(crate) struct Preferences {
    saved: Saved,
    copilot_session: profiles::Session,
    pub(super) tab: Tab,
    pub(super) capture: Option<Shortcut>,
    pub(super) shortcut_page: usize,
    pub(super) endpoint: String,
    pub(super) model: String,
    pub(super) key_draft: String,
}

impl Preferences {
    pub(super) fn load(dir: Option<&Path>) -> Self {
        let saved = dir.and_then(|dir| std::fs::read_to_string(dir.join(FILE)).ok())
            .and_then(|text| ron::from_str::<Saved>(&text).ok()).unwrap_or_default();
        let mut saved = saved;
        profiles::migrate(&mut saved);
        for (shortcut, key) in [Shortcut::Save, Shortcut::Play, Shortcut::Maximize].into_iter().zip(std::mem::take(&mut saved.shortcuts)) {
            if let Some(key) = key { saved.global_shortcuts.entry(shortcut).or_insert(key); }
        }
        let mut used = std::collections::HashSet::new();
        saved.global_shortcuts.retain(|_, key| valid_custom(*key) && used.insert(*key));
        Self { saved, ..Default::default() }
    }

    pub(super) fn begin(&mut self) {
        self.tab = Tab::Projects;
        self.shortcut_page = 0;
        self.capture = None;
        self.open_copilot_draft(self.saved.copilot_active.or_else(|| self.saved.copilot_profiles.first().map(|profile| profile.id)));
    }

    pub(super) fn end(&mut self) {
        self.capture = None;
        self.open_copilot_draft(None);
    }

    pub(crate) fn slate(&self) -> bool { self.saved.slate }
    pub(super) fn autosave_label(&self) -> String { match self.saved.autosave { 0 => "Off".into(), value => format!("{value} s") } }
    pub(crate) fn interval(&self) -> Option<Duration> { (self.saved.autosave != 0).then(|| Duration::from_secs(self.saved.autosave)) }
    pub(crate) fn shortcut_label(&self, shortcut: Shortcut) -> String {
        self.saved.global_shortcuts.get(&shortcut).map_or_else(|| shortcut.default_chord().into(), |&letter| label(letter))
    }

    pub(crate) fn binding(&self, shortcut: Shortcut) -> (KeyCode, ModifiersState) {
        self.saved.global_shortcuts.get(&shortcut).and_then(|&letter| custom_binding(letter)).unwrap_or_else(|| shortcut.default_binding())
    }

    pub(crate) fn shortcut(&self, code: KeyCode, modifiers: ModifiersState) -> Option<Shortcut> {
        Shortcut::ALL.iter().map(|entry| entry.action).find(|&shortcut| self.binding(shortcut) == (code, modifiers))
    }

}

impl EditorState {
    pub(crate) fn log_help_shortcuts(&mut self) {
        let prefs = &self.external_projects.preferences;
        let play = prefs.shortcut_label(Shortcut::Play);
        let maximize = prefs.shortcut_label(Shortcut::Maximize);
        self.log("INFO", format!("Unity Nav: Alt+LMB Orbit · Alt+RMB Zoom · MMB/Space+LMB Pan · RMB+WASD/QE Fly (Shift 3x, Wheel Speed) · Q/W/E/R Tools · X/Z Space/Pivot · F Frame · {play} Play · {maximize} Maximize"));
    }
}

fn letter(code: KeyCode, modifiers: ModifiersState) -> Option<char> {
    let base = ModifiersState::CONTROL | ModifiersState::SHIFT;
    let offset = if modifiers == base { b'A' } else if modifiers == (base | ModifiersState::ALT) { b'a' } else { return None; };
    LETTERS.iter().position(|&key| key == code).map(|index| char::from(offset + index as u8))
}

fn valid_custom(key: char) -> bool { key.is_ascii_lowercase() || key.is_ascii_uppercase() && !RESERVED.contains(key) }

fn label(key: char) -> String {
    if key.is_ascii_lowercase() { format!("Ctrl+Shift+Alt+{}", key.to_ascii_uppercase()) } else { format!("Ctrl+Shift+{key}") }
}

fn custom_binding(key: char) -> Option<(KeyCode, ModifiersState)> {
    let code = LETTERS.get((key.to_ascii_uppercase() as usize).checked_sub(b'A' as usize)?)?;
    let mut mods = ModifiersState::CONTROL | ModifiersState::SHIFT;
    mods.set(ModifiersState::ALT, key.is_ascii_lowercase());
    Some((*code, mods))
}

fn persist(ui: &mut State, saved: Saved) -> Result<(), String> {
    if let Some(dir) = ui.registry.user_settings_dir() {
        std::fs::create_dir_all(dir).map_err(|error| error.to_string())
            .and_then(|()| me_project::atomic_ron(&dir.join(FILE), &saved, true).map_err(|error| error.to_string()))
            .map_err(|error| format!("Could not save editor preferences: {error}"))?;
    }
    ui.preferences.saved = saved;
    Ok(())
}

pub(super) fn capture(ui: &mut State, code: Option<KeyCode>, modifiers: ModifiersState, repeat: bool) -> bool {
    let Some(shortcut) = ui.preferences.capture else { return false; };
    let Some(code) = code else { return true; };
    if repeat || matches!(code, KeyCode::ControlLeft | KeyCode::ControlRight | KeyCode::ShiftLeft | KeyCode::ShiftRight | KeyCode::AltLeft | KeyCode::AltRight | KeyCode::SuperLeft | KeyCode::SuperRight) { return true; }
    if code == KeyCode::Escape {
        ui.preferences.capture = None;
        ui.error = None;
        return true;
    }
    let mut saved = ui.preferences.saved.clone();
    let key = if code == KeyCode::Backspace && modifiers.is_empty() { None } else {
        let Some(letter) = letter(code, modifiers) else { ui.error = Some("Use Ctrl+Shift or Ctrl+Shift+Alt with a letter.".into()); return true; };
        if (code, modifiers) == shortcut.default_binding() { None } else {
            if !valid_custom(letter) || saved.global_shortcuts.iter().any(|(&other, &key)| other != shortcut && key == letter) {
                ui.error = Some(format!("{} is already assigned.", label(letter)));
                return true;
            }
            Some(letter)
        }
    };
    if let Some(letter) = key { saved.global_shortcuts.insert(shortcut, letter); }
    else { saved.global_shortcuts.remove(&shortcut); }
    ui.error = persist(ui, saved).err();
    if ui.error.is_none() { ui.preferences.capture = None; }
    true
}

pub(super) fn command(name: &str, state: &mut EditorState) -> bool {
    if !matches!(state.external_projects.dialog, Some(Dialog::Settings)) || !name.starts_with("Pref") { return false; }
    let ui = &mut state.external_projects;
    ui.focus(name);
    ui.error = None;
    ui.preferences.capture = None;
    if let Some(&(tab, _, _)) = Tab::ALL.iter().find(|&&(_, id, _)| id == name) {
        if tab != Tab::Copilot { ui.preferences.cancel_copilot_probe(); }
        ui.preferences.tab = tab;
        return true;
    }
    if let Some(entry) = Shortcut::ALL.iter().find(|entry| entry.setting == name) { ui.preferences.capture = Some(entry.action); return true; }
    let page = &mut ui.preferences.shortcut_page;
    match name {
        "PrefShortcutPrev" => { *page = page.saturating_sub(1); return true; }
        "PrefShortcutNext" => { *page = (*page + 1).min((Shortcut::ALL.len() - 1) / SHORTCUT_PAGE_SIZE); return true; }
        _ => {}
    }
    let mut saved = ui.preferences.saved.clone();
    match name {
        "PrefTheme" => saved.slate = !saved.slate,
        "PrefAutosave" => {
            let index = INTERVALS.iter().position(|&value| value == saved.autosave).map_or(0, |i| (i + 1) % INTERVALS.len());
            saved.autosave = INTERVALS[index];
        }
        _ => return profiles::command(name, state),
    }
    ui.error = persist(ui, saved).err();
    if name == "PrefAutosave" && ui.error.is_none() {
        let interval = ui.preferences.interval();
        state.set_scene_recovery_interval(interval);
    }
    true
}
