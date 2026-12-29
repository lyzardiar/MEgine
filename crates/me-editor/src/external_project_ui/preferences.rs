use super::{Dialog, State};
use crate::state::EditorState;
use me_agent::code_chat::Config;
use serde::{Deserialize, Serialize};
use std::{path::Path, time::Duration};
use winit::keyboard::{KeyCode, ModifiersState};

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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shortcut { Save, Play, Maximize }

impl Shortcut {
    pub(super) const ALL: [(Self, &'static str, &'static str); 3] = [
        (Self::Save, "PrefSaveShortcut", "Save Scene"), (Self::Play, "PrefPlayShortcut", "Play / Stop"),
        (Self::Maximize, "PrefMaximizeShortcut", "Maximize Active Panel"),
    ];

    pub(crate) fn default_chord(self) -> &'static str { match self { Self::Save => "Ctrl+S", Self::Play => "Ctrl+P", Self::Maximize => "Shift+Space" } }
}

#[derive(Clone, Serialize, Deserialize)]
struct Copilot { endpoint: String, model: String }

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Saved { slate: bool, autosave: u64, shortcuts: [Option<char>; 3], copilot: Option<Copilot> }

impl Default for Saved {
    fn default() -> Self {
        Self { slate: false, autosave: crate::scene_recovery::DEFAULT_INTERVAL.as_secs(), shortcuts: [None; 3], copilot: None }
    }
}

#[derive(Default)]
pub(crate) struct Preferences {
    saved: Saved,
    api_key: String,
    pub(super) tab: Tab,
    pub(super) capture: Option<Shortcut>,
    pub(super) endpoint: String,
    pub(super) model: String,
    pub(super) key_draft: String,
    pub(super) clear_key: bool,
}

impl Preferences {
    pub(super) fn load(dir: Option<&Path>) -> Self {
        let saved = dir.and_then(|dir| std::fs::read_to_string(dir.join(FILE)).ok())
            .and_then(|text| ron::from_str::<Saved>(&text).ok()).unwrap_or_default();
        let mut saved = saved;
        for i in 0..saved.shortcuts.len() {
            if let Some(key) = saved.shortcuts[i]
                && (!key.is_ascii_uppercase() || RESERVED.contains(key) || saved.shortcuts[..i].contains(&Some(key))) { saved.shortcuts[i] = None; }
        }
        Self { saved, ..Default::default() }
    }

    pub(super) fn begin(&mut self) {
        self.tab = Tab::Projects;
        self.capture = None;
        self.reset_copilot_draft();
    }

    fn reset_copilot_draft(&mut self) {
        self.endpoint = self.saved.copilot.as_ref().map_or_else(String::new, |c| c.endpoint.clone());
        self.model = self.saved.copilot.as_ref().map_or_else(String::new, |c| c.model.clone());
        self.key_draft.clear();
        self.clear_key = false;
    }

    pub(super) fn end(&mut self) {
        self.capture = None;
        self.key_draft.clear();
        self.clear_key = false;
    }

    pub(super) fn field(&mut self, id: &str) -> Option<(&mut String, usize)> {
        match id {
            "PrefEndpoint" => Some((&mut self.endpoint, 2048)), "PrefModel" => Some((&mut self.model, 256)),
            "PrefApiKey" => Some((&mut self.key_draft, 4096)), _ => None,
        }
    }

    pub(super) fn has_api_key(&self) -> bool { !self.api_key.is_empty() && !self.clear_key && self.saved.copilot.as_ref().is_some_and(|c| c.endpoint == self.endpoint.trim().trim_end_matches('/')) }
    pub(crate) fn slate(&self) -> bool { self.saved.slate }
    pub(super) fn autosave_label(&self) -> String { match self.saved.autosave { 0 => "Off".into(), value => format!("{value} s") } }
    pub(crate) fn interval(&self) -> Option<Duration> { (self.saved.autosave != 0).then(|| Duration::from_secs(self.saved.autosave)) }
    pub(crate) fn shortcut_label(&self, shortcut: Shortcut) -> String {
        self.saved.shortcuts[shortcut as usize].map_or_else(|| shortcut.default_chord().into(), |letter| format!("Ctrl+Shift+{letter}"))
    }
    pub(crate) fn is_default(&self, shortcut: Shortcut) -> bool { self.saved.shortcuts[shortcut as usize].is_none() }

    pub(crate) fn shortcut(&self, code: KeyCode, modifiers: ModifiersState) -> Option<Shortcut> {
        let letter = letter(code, modifiers)?;
        Shortcut::ALL.iter().find_map(|&(shortcut, _, _)| (self.saved.shortcuts[shortcut as usize] == Some(letter)).then_some(shortcut))
    }

    fn config(&self) -> Result<Config, String> {
        let Some(copilot) = &self.saved.copilot else { return Config::from_env(); };
        Config::new(&copilot.endpoint, &copilot.model)?.with_api_key(&self.api_key)
    }
}

impl EditorState {
    pub(crate) fn copilot_config(&self) -> Result<Config, String> { self.external_projects.preferences.config() }

    pub(crate) fn log_help_shortcuts(&mut self) {
        let prefs = &self.external_projects.preferences;
        let play = prefs.shortcut_label(Shortcut::Play);
        let maximize = prefs.shortcut_label(Shortcut::Maximize);
        self.log("INFO", format!("Unity Nav: Alt+LMB Orbit · Alt+RMB Zoom · MMB/Space+LMB Pan · RMB+WASD/QE Fly (Shift 3x, Wheel Speed) · Q/W/E/R Tools · X/Z Space/Pivot · F Frame · {play} Play · {maximize} Maximize"));
    }
}

fn letter(code: KeyCode, modifiers: ModifiersState) -> Option<char> {
    if modifiers != (ModifiersState::CONTROL | ModifiersState::SHIFT) { return None; }
    LETTERS.iter().position(|&key| key == code).map(|index| char::from(b'A' + index as u8))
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
        let Some(letter) = letter(code, modifiers) else { ui.error = Some("Use Ctrl+Shift and a letter. Backspace restores the default.".into()); return true; };
        if RESERVED.contains(letter) || Shortcut::ALL.iter().any(|&(other, _, _)| other as usize != shortcut as usize && saved.shortcuts[other as usize] == Some(letter)) {
            ui.error = Some(format!("Ctrl+Shift+{letter} is already assigned."));
            return true;
        }
        Some(letter)
    };
    saved.shortcuts[shortcut as usize] = key;
    ui.error = persist(ui, saved).err();
    if ui.error.is_none() { ui.preferences.capture = None; }
    true
}

pub(super) fn command(name: &str, state: &mut EditorState) -> bool {
    if !matches!(state.external_projects.dialog, Some(Dialog::Settings)) || !name.starts_with("Pref") { return false; }
    let copilot_busy = state.agent_busy();
    let ui = &mut state.external_projects;
    ui.focus(name);
    ui.error = None;
    ui.preferences.capture = None;
    if let Some(&(tab, _, _)) = Tab::ALL.iter().find(|&&(_, id, _)| id == name) { ui.preferences.tab = tab; return true; }
    if let Some(&(shortcut, _, _)) = Shortcut::ALL.iter().find(|&&(_, id, _)| id == name) { ui.preferences.capture = Some(shortcut); return true; }
    let mut saved = ui.preferences.saved.clone();
    match name {
        "PrefTheme" => saved.slate = !saved.slate,
        "PrefAutosave" => {
            let index = INTERVALS.iter().position(|&value| value == saved.autosave).map_or(0, |i| (i + 1) % INTERVALS.len());
            saved.autosave = INTERVALS[index];
        }
        "PrefEndpoint" | "PrefModel" | "PrefApiKey" => return true,
        "PrefClearKey" => { ui.preferences.key_draft.clear(); ui.preferences.clear_key = true; return true; }
        "PrefCopilotSave" | "PrefCopilotReset" if copilot_busy => { ui.error = Some("Wait for the current Copilot request to finish.".into()); return true; }
        "PrefCopilotSave" => {
            let endpoint = ui.preferences.endpoint.trim().trim_end_matches('/').to_owned();
            let model = ui.preferences.model.trim().to_owned();
            let key = if !ui.preferences.key_draft.trim().is_empty() {
                ui.preferences.key_draft.trim().to_owned()
            } else if ui.preferences.has_api_key() { ui.preferences.api_key.clone() } else { String::new() };
            if let Err(error) = Config::new(&endpoint, &model).and_then(|c| c.with_api_key(&key)) {
                ui.error = Some(error);
                return true;
            }
            saved.copilot = Some(Copilot { endpoint, model });
            ui.error = persist(ui, saved).err();
            if ui.error.is_none() { ui.preferences.api_key = key; ui.preferences.reset_copilot_draft(); state.agent_ui.code.model = None; }
            return true;
        }
        "PrefCopilotReset" => {
            saved.copilot = None;
            ui.error = persist(ui, saved).err();
            if ui.error.is_none() { ui.preferences.api_key.clear(); ui.preferences.reset_copilot_draft(); state.agent_ui.code.model = None; }
            return true;
        }
        _ => return false,
    }
    ui.error = persist(ui, saved).err();
    if name == "PrefAutosave" && ui.error.is_none() {
        let interval = ui.preferences.interval();
        state.set_scene_recovery_interval(interval);
    }
    true
}
