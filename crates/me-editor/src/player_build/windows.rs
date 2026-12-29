use super::{package, report};
use crate::{keyboard::EditorKeyInput, state::{ActiveModal, BuildTarget, EditorState, layout_file}};
use me_ui::text_edit::{TextEdit, TextMove};
use serde::{Deserialize, Serialize};
use std::{cell::Cell, collections::BTreeSet, io, path::{Path, PathBuf}, process::Command};
use winit::{keyboard::{KeyCode, ModifiersState}, window::Window};

mod form;
#[cfg(windows)]
mod picker;
pub(crate) use form::draw;

const FILE: &str = "Library/EditorLayouts/windows-player-build.ron";
const MAX_SETTINGS_BYTES: u64 = 256 * 1024;
pub(super) const DEFAULT_EXE: &str = "me-player.exe";

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub(super) struct Settings {
    pub(super) exe_name: String,
    pub(super) player: Option<PathBuf>,
    pub(super) runtimes: Vec<PathBuf>,
}

impl Settings {
    fn load(root: &Path) -> io::Result<Self> {
        match layout_file::read(root, FILE, MAX_SETTINGS_BYTES) {
            Ok(text) => ron::from_str(&text).map_err(io::Error::other),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    fn save(&self, root: &Path) -> io::Result<()> {
        let text = ron::to_string(self).map_err(io::Error::other)?;
        if text.len() as u64 > MAX_SETTINGS_BYTES { return Err(io::Error::other("Windows build settings are too large.")); }
        layout_file::write(root, FILE, &text)
    }

    pub(super) fn output_name(&self) -> Result<String, String> {
        if self.exe_name.is_empty() { return Ok(DEFAULT_EXE.into()); }
        if self.exe_name.starts_with("--") { return Err("The EXE name cannot begin with --.".into()); }
        validate_basename(&self.exe_name)?;
        let name = if has_extension(Path::new(&self.exe_name), "exe") { self.exe_name.clone() } else { format!("{}.exe", self.exe_name) };
        validate_basename(&name)?;
        Ok(name)
    }

    pub(super) fn validate(&self) -> Result<(), String> {
        self.output_name()?;
        if let Some(player) = &self.player { check_source(player, "exe")?; }
        check_runtimes(&self.runtimes)
    }

    pub(super) fn args(&self, command: &mut Command) {
        if !self.exe_name.is_empty() { command.args(["--exe-name", &self.exe_name]); }
        if let Some(path) = &self.player { command.arg("--player").arg(path); }
        for path in &self.runtimes { command.arg("--runtime").arg(path); }
    }
}

fn validate_basename(name: &str) -> Result<(), String> {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let numbered_device = stem.strip_prefix("COM").or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|suffix| matches!(suffix, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"));
    if name.is_empty() || name.starts_with('.') || name.ends_with(['.', ' ']) || name.encode_utf16().count() > 255
        || name.chars().any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
        || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") || numbered_device
    { return Err(format!("Use a valid Windows filename: {name}")); }
    Ok(())
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension().and_then(|value| value.to_str()).is_some_and(|value| value.eq_ignore_ascii_case(extension))
}

pub(super) fn source_name<'a>(path: &'a Path, extension: &str) -> Result<&'a str, String> {
    if !path.is_absolute() || !has_extension(path, extension) { return Err(format!("Choose a full path to a .{extension} file: {}", path.display())); }
    let name = path.file_name().and_then(|name| name.to_str()).ok_or_else(|| format!("Invalid .{extension} filename: {}", path.display()))?;
    validate_basename(name)?;
    Ok(name)
}

fn check_source<'a>(path: &'a Path, extension: &str) -> Result<&'a str, String> {
    let name = source_name(path, extension)?;
    let readable = me_project::open_plain_file(path, false, false).and_then(|file| file.metadata())
        .map_err(|error| format!("Cannot read {}: {error}", path.display()))?;
    if readable.len() == 0 { return Err(format!("File is empty: {}", path.display())); }
    Ok(name)
}

fn check_runtimes(runtimes: &[PathBuf]) -> Result<(), String> {
    let mut names = BTreeSet::new();
    for path in runtimes {
        let name = check_source(path, "dll")?;
        if !names.insert(name.to_uppercase()) { return Err(format!("Runtime DLL filename is already selected: {name}")); }
    }
    Ok(())
}

#[derive(Default)]
pub(super) struct Ui {
    pub(super) settings: Settings,
    name: Option<NameDraft>,
    browse: Option<Browse>,
}

#[derive(Clone, Copy)]
enum Browse { Player, Runtimes }

struct NameDraft {
    value: String,
    edit: TextEdit,
    scroll: Cell<f32>,
    preedit_cursor: Option<(usize, usize)>,
}

fn active(state: &EditorState) -> bool {
    cfg!(windows) && state.active_modal == ActiveModal::BuildSettings && state.build_target == BuildTarget::WindowsX64
}

pub(super) fn open(state: &mut EditorState) {
    if !cfg!(windows) || state.player_build.running() { return; }
    cancel_name(state);
    state.player_build.windows.browse = None;
    match Settings::load(&state.project_root) {
        Ok(settings) => state.player_build.windows.settings = settings,
        Err(error) => {
            state.player_build.windows.settings = Settings::default();
            report(state, "WARN", format!("Could not load Windows export settings: {error}"));
        }
    }
}

fn save(state: &mut EditorState, settings: Settings) -> bool {
    if let Err(error) = settings.save(&state.project_root) {
        report(state, "ERROR", format!("Could not save Windows export settings: {error}"));
        return false;
    }
    state.player_build.windows.settings = settings;
    state.player_build.status.clear();
    state.player_build.hint = None;
    state.player_build.published = None;
    true
}

pub(super) fn cancel_name(state: &mut EditorState) {
    if state.player_build.windows.name.take().is_some() { state.ime_preedit.clear(); }
}

pub(super) fn commit_name(state: &mut EditorState) -> bool {
    if !active(state) { return true; }
    let Some(draft) = &state.player_build.windows.name else { return true; };
    let mut settings = state.player_build.windows.settings.clone();
    settings.exe_name.clone_from(&draft.value);
    if let Err(error) = settings.output_name() {
        report(state, "ERROR", error);
        return false;
    }
    if settings != state.player_build.windows.settings && !save(state, settings) { return false; }
    cancel_name(state);
    true
}

pub(crate) fn action(state: &mut EditorState, name: &str) -> bool {
    if !active(state) || state.player_build.running() { return false; }
    match name {
        form::EXE_NAME => {
            if state.player_build.windows.name.is_none() {
                state.close_menus();
                state.focused_input = crate::state::FocusedInput::None;
                let value = state.player_build.windows.settings.exe_name.clone();
                let mut edit = TextEdit::default();
                edit.select_all(&value);
                state.player_build.windows.name = Some(NameDraft { value, edit, scroll: Cell::default(), preedit_cursor: None });
            }
        }
        form::EXE_APPLY => { commit_name(state); }
        form::EXE_CANCEL => cancel_name(state),
        form::PLAYER_PICK => state.player_build.windows.browse = Some(Browse::Player),
        form::RUNTIMES_PICK => state.player_build.windows.browse = Some(Browse::Runtimes),
        form::PLAYER_RESET | form::RUNTIMES_CLEAR => {
            let mut settings = state.player_build.windows.settings.clone();
            if name == form::PLAYER_RESET { settings.player = None; } else { settings.runtimes.clear(); }
            save(state, settings);
        }
        "CloseModalBtn" | "ModalBackdrop" => { cancel_name(state); return false; }
        _ => return false,
    }
    true
}

pub(crate) fn editing(state: &EditorState) -> bool {
    active(state) && !state.player_build.running() && state.player_build.windows.name.is_some()
}

pub(crate) fn preedit(state: &mut EditorState, value: String, cursor: Option<(usize, usize)>) {
    if let Some(draft) = &mut state.player_build.windows.name { draft.preedit_cursor = cursor; }
    state.ime_preedit = value;
}

pub(crate) fn place_cursor(state: &mut EditorState, tree: &me_ui::UiTree, [x, y]: [f32; 2]) -> bool {
    if !editing(state) { return false; }
    let Some(rect) = crate::workspace::find_rect(tree, "BuildWindowsExeName::input").filter(|rect| rect.contains(x, y)) else { return false; };
    if state.ime_preedit.is_empty() {
        let draft = state.player_build.windows.name.as_mut().unwrap();
        let offset = crate::kit::text_offset(&draft.value, x - rect.x + draft.scroll.get());
        draft.edit.move_to(&draft.value, offset, false);
    }
    true
}

pub(crate) fn text(state: &mut EditorState, value: &str) -> bool {
    if !editing(state) { return false; }
    if !value.chars().any(char::is_control) && value.len() <= 1024 {
        let draft = state.player_build.windows.name.as_mut().unwrap();
        draft.edit.insert(&mut draft.value, value, Default::default());
    }
    true
}

pub(crate) fn key(state: &mut EditorState, event: EditorKeyInput<'_>, modifiers: ModifiersState) -> bool {
    if !editing(state) || !event.pressed { return false; }
    if !state.ime_preedit.is_empty() {
        if event.code == Some(KeyCode::Escape) { state.ime_preedit.clear(); }
        return true;
    }
    let ctrl = modifiers.control_key() || modifiers.super_key();
    let draft = state.player_build.windows.name.as_mut().unwrap();
    match event.code {
        Some(KeyCode::Escape) => cancel_name(state),
        Some(KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Tab) if !event.repeat && !ctrl => { commit_name(state); }
        Some(KeyCode::KeyA) if ctrl => draft.edit.select_all(&draft.value),
        Some(KeyCode::KeyV) if ctrl && !event.repeat => {
            if let Some(value) = crate::inspector_panel::script_console::paste_text() { text(state, &value); }
        }
        Some(KeyCode::Backspace | KeyCode::Delete) => { draft.edit.delete(&mut draft.value, event.code == Some(KeyCode::Backspace), Default::default()); }
        Some(code @ (KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Home | KeyCode::End)) => {
            let direction = match code {
                KeyCode::ArrowLeft => TextMove::Left,
                KeyCode::ArrowRight => TextMove::Right,
                KeyCode::Home => TextMove::Home,
                _ => TextMove::End,
            };
            draft.edit.move_caret(&draft.value, direction, modifiers.shift_key());
        }
        _ if !ctrl && !modifiers.alt_key() => { if let Some(value) = event.text { text(state, value); } }
        _ => {}
    }
    true
}

pub(super) fn poll(state: &mut EditorState, window: Option<&Window>) {
    let Some(browse) = state.player_build.windows.browse.take() else { return; };
    let Some(window) = window.filter(|_| active(state) && !state.player_build.running()) else { return; };
    #[cfg(windows)]
    let chosen = picker::choose(window, browse);
    #[cfg(not(windows))]
    let chosen: Result<Vec<PathBuf>, String> = { let _ = (window, browse); Ok(Vec::new()) };
    match chosen {
        Ok(paths) if !paths.is_empty() => {
            let mut settings = state.player_build.windows.settings.clone();
            let result = match browse {
                Browse::Player => check_source(&paths[0], "exe").and_then(|_| package::require_x64_player(&paths[0])).map(|()| settings.player = paths.into_iter().next()),
                Browse::Runtimes => {
                    for path in paths { if !settings.runtimes.contains(&path) { settings.runtimes.push(path); } }
                    check_runtimes(&settings.runtimes)
                }
            };
            match result {
                Ok(()) => { save(state, settings); }
                Err(error) => report(state, "ERROR", error),
            }
        }
        Ok(_) => {}
        Err(error) => report(state, "ERROR", error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn windows_export_settings_are_per_project_and_validate_saved_sources() {
        let staging = crate::player_build::tests::staging();
        let project = staging.path().canonicalize().unwrap();
        let other = project.join("other");
        fs::create_dir(&other).unwrap();
        let player = project.join("LAN Player.EXE");
        let runtime = project.join("Engine Runtime.DLL");
        let duplicate = other.join("engine runtime.dll");
        for file in [&player, &runtime, &duplicate] { fs::write(file, b"fixture").unwrap(); }

        assert_eq!(Settings::load(&project).unwrap(), Settings::default());
        let mut settings = Settings { exe_name: "霜境 Demo".into(), player: Some(player), runtimes: vec![runtime.clone()] };
        settings.validate().unwrap();
        settings.save(&project).unwrap();
        assert_eq!(Settings::load(&project).unwrap(), settings);
        assert_eq!(Settings::load(&other).unwrap(), Settings::default());
        assert_eq!(settings.output_name().unwrap(), "霜境 Demo.exe");

        settings.runtimes.push(duplicate);
        assert!(settings.validate().unwrap_err().contains("already selected"));
        settings.runtimes.pop();
        fs::remove_file(runtime).unwrap();
        assert!(settings.validate().unwrap_err().contains("Cannot read"));
        Settings::default().save(&project).unwrap();
        assert_eq!(Settings::load(&project).unwrap(), Settings::default());
    }

    #[test]
    fn windows_export_exe_name_rejects_paths_and_reserved_names() {
        assert_eq!(Settings::default().output_name().unwrap(), DEFAULT_EXE);
        let mut settings = Settings { exe_name: "霜境.EXE".into(), ..Default::default() };
        assert_eq!(settings.output_name().unwrap(), "霜境.EXE");
        for invalid in ["../Game", "sub\\Game", "C:Game.exe", "Game. ", "NUL.exe", "LPT¹", ".exe", "bad|name", "--runtime"] {
            settings.exe_name = invalid.into();
            assert!(settings.output_name().is_err(), "{invalid}");
        }
        settings.exe_name = "a".repeat(255);
        assert!(settings.output_name().is_err());
    }
}
