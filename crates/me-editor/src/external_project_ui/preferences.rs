use super::{Dialog, State};
use crate::state::EditorState;
use serde::{Deserialize, Serialize};
use std::{path::Path, time::Duration};
use winit::keyboard::{KeyCode, ModifiersState};

mod profiles;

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
#[serde(default)]
struct Saved {
    slate: bool,
    autosave: u64,
    shortcuts: [Option<char>; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    copilot: Option<profiles::LegacyProfile>,
    copilot_profiles: Vec<profiles::Profile>,
    copilot_active: Option<u64>,
}

impl Default for Saved {
    fn default() -> Self {
        Self { slate: false, autosave: crate::scene_recovery::DEFAULT_INTERVAL.as_secs(), shortcuts: [None; 3], copilot: None,
            copilot_profiles: Vec::new(), copilot_active: None }
    }
}

#[derive(Default)]
pub(crate) struct Preferences {
    saved: Saved,
    copilot_session: profiles::Session,
    pub(super) tab: Tab,
    pub(super) capture: Option<Shortcut>,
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
        for i in 0..saved.shortcuts.len() {
            if let Some(key) = saved.shortcuts[i]
                && (!key.is_ascii_uppercase() || RESERVED.contains(key) || saved.shortcuts[..i].contains(&Some(key))) { saved.shortcuts[i] = None; }
        }
        Self { saved, ..Default::default() }
    }

    pub(super) fn begin(&mut self) {
        self.tab = Tab::Projects;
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
        self.saved.shortcuts[shortcut as usize].map_or_else(|| shortcut.default_chord().into(), |letter| format!("Ctrl+Shift+{letter}"))
    }
    pub(crate) fn is_default(&self, shortcut: Shortcut) -> bool { self.saved.shortcuts[shortcut as usize].is_none() }

    pub(crate) fn shortcut(&self, code: KeyCode, modifiers: ModifiersState) -> Option<Shortcut> {
        let letter = letter(code, modifiers)?;
        Shortcut::ALL.iter().find_map(|&(shortcut, _, _)| (self.saved.shortcuts[shortcut as usize] == Some(letter)).then_some(shortcut))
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
    let ui = &mut state.external_projects;
    ui.focus(name);
    ui.error = None;
    ui.preferences.capture = None;
    if let Some(&(tab, _, _)) = Tab::ALL.iter().find(|&&(_, id, _)| id == name) {
        if tab != Tab::Copilot { ui.preferences.cancel_copilot_probe(); }
        ui.preferences.tab = tab;
        return true;
    }
    if let Some(&(shortcut, _, _)) = Shortcut::ALL.iter().find(|&&(_, id, _)| id == name) { ui.preferences.capture = Some(shortcut); return true; }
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
